use super::*;
use crate::telemetry::{Meter, Store};
use caelum_protocol::StatsProvider;

mod pilot;

fn turn() -> Record {
    Record {
        execution: None,
        pr: Some(42),
        pr_branch: Some("private-branch".into()),
        project: "/private-checkout".into(),
        provider: StatsProvider::Codex,
        session: "private-session".into(),
        turn: "private-turn".into(),
        model: "private-model".into(),
        timestamp: 1700000000000,
        duration: 2000,
        steps: 1,
        meter: Meter {
            input: 20,
            read: 3,
            write: 5,
            output: 11,
            reasoning: 8,
            cost: Some(0.25),
            ..Default::default()
        },
        estimated: false,
        outcome: Some("failure"),
    }
}

#[test]
fn matches_history_import_and_omits_private_values() {
    let mut row = turn();
    let body = encode(&row, "demo", None).unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("private"));
    let request = ExportTraceServiceRequest::decode(body.as_slice()).unwrap();
    let span = &request.resource_spans[0].scope_spans[0].spans[0];
    assert_eq!(span.name, "model");
    assert_eq!(
        span.end_time_unix_nano - span.start_time_unix_nano,
        2_000_000_000
    );
    assert_eq!(hex(&span.trace_id), "4c3331a25d6eb3e17130df80fc03ff25");
    assert_eq!(hex(&span.span_id), "97c949d8fb032b81");
    for (k, v) in [
        ("pr", 42),
        ("input_tokens", 28),
        ("output_tokens", 19),
        ("cost_usd_micros", 250000),
    ] {
        assert!(span
            .attributes
            .contains(&attr(&format!("resonance.{k}"), Value::IntValue(v))));
    }
    assert!(span.attributes.contains(&attr(
        "resonance.outcome",
        Value::StringValue("failure".into())
    )));
    row.meter.estimated_cost = true;
    row.pr = None;
    let without_pr =
        ExportTraceServiceRequest::decode(encode(&row, "demo", None).unwrap().as_slice()).unwrap();
    assert!(!without_pr.resource_spans[0].scope_spans[0].spans[0]
        .attributes
        .iter()
        .any(|a| a.key == "resonance.pr"));
    assert!(
        !String::from_utf8_lossy(&encode(&row, "demo", None).unwrap()).contains("cost_usd_micros")
    );
    row.estimated = true;
    assert!(encode(&row, "demo", None).is_none());
    row.estimated = false;
    row.outcome = None;
    assert!(encode(&row, "demo", None).is_none());
}

#[test]
fn only_new_measured_records_reach_the_export_queue() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::default();
    let (exporter, rx) = queue();
    assert!(store.export.set(Some(exporter)).is_ok());
    store.open(&dir.path().join("workspace-v1.json"));
    store.record(turn());
    store.record(turn());
    store.record(Record {
        turn: "estimated".into(),
        estimated: true,
        ..turn()
    });
    store.record(Record {
        turn: "unknown".into(),
        outcome: None,
        ..turn()
    });
    let count = store
        .jobs
        .get()
        .unwrap()
        .call(|db| {
            db.as_ref()
                .unwrap()
                .query_row("SELECT count(*) FROM turns", [], |r| r.get::<_, u64>(0))
                .unwrap()
        })
        .unwrap();
    assert_eq!(count, 3);
    assert_eq!(rx.len(), 1);
}

fn queue() -> (Exporter, mpsc::Receiver<Record>) {
    Exporter::queue(Projects::from([
        (turn().project, "demo".into()),
        ("/excluded".into(), "".into()),
    ]))
}

#[test]
#[ignore = "manual matched enqueue timings"]
fn matched_enqueue() {
    use std::hint::black_box;
    for saturated in [false, true] {
        let mut times = [vec![], vec![]];
        for round in 0..22 {
            for i in 0..2 {
                let new = (i + round) % 2;
                let (tx, rx) = std::sync::mpsc::sync_channel(64);
                let (exporter, mut worker) = queue();
                let submit = |row: Record| {
                    if new == 1 {
                        exporter.submit(row);
                    } else if !row.estimated && row.outcome.is_some() {
                        let _ = tx.try_send(row);
                    }
                };
                if saturated {
                    for _ in 0..64 {
                        submit(turn());
                    }
                }
                let mut elapsed = Duration::ZERO;
                for _ in 0..512 {
                    let rows: Vec<_> = (0..64).map(|_| turn()).collect();
                    let start = Instant::now();
                    for row in rows {
                        submit(black_box(row));
                    }
                    elapsed += start.elapsed();
                    if !saturated {
                        assert_eq!(rx.try_iter().count() + worker.len(), 64);
                        while worker.try_recv().is_ok() {}
                    }
                }
                if round > 1 {
                    times[new].push(elapsed.as_nanos() as f64 / 32768.);
                }
            }
        }
        for mut results in times {
            results.sort_by(f64::total_cmp);
            println!(
                "saturated={saturated} median ns {} p95 {}",
                (results[9] + results[10]) / 2.,
                results[18]
            );
        }
    }
}

#[test]
fn saturated_queue_counts_rejections_but_not_exclusions() {
    let (exporter, rx) = queue();
    for _ in 0..67 {
        exporter.submit(turn());
    }
    exporter.submit(Record {
        project: "/excluded".into(),
        ..turn()
    });
    let mut window = Window::new();
    window.collect(&exporter.observations, &exporter.projects);
    let report: serde_json::Value = serde_json::from_str(&window.header(rx.len(), 12)).unwrap();
    assert_eq!(report["depth"], 64);
    assert_eq!(report["dropped"], 3);
    assert_eq!(report["samples"], 67);
}

#[test]
fn rejected_checkouts_are_resolved_off_the_writer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap()
        .success());
    let child = root.join("nested");
    std::fs::create_dir(&child).unwrap();
    let (exporter, rx) = Exporter::queue(Projects::from([(
        root.to_str().unwrap().into(),
        "demo".into(),
    )]));
    drop(rx);
    for path in [&child, &child, &root.join("missing")] {
        exporter.submit(Record {
            project: path.to_str().unwrap().into(),
            ..turn()
        });
    }
    let mut window = Window::new();
    window.collect(&exporter.observations, &exporter.projects);
    let report: serde_json::Value = serde_json::from_str(&window.header(0, 10)).unwrap();
    assert_eq!(report["dropped"], 2);
    assert_eq!(report["samples"], 3);
}

#[test]
fn incomplete_rejection_counts_are_omitted() {
    let obs = Observations::default();
    for i in 0..65 {
        obs.rejected(format!("synthetic-{i}"), false);
    }
    let mut window = Window::new();
    window.collect(&obs, &Projects::new());
    let report: serde_json::Value = serde_json::from_str(&window.header(0, 10)).unwrap();
    assert!(report.get("dropped").is_none());
}

#[test]
fn recent_samples_and_failures_survive_until_ack() {
    let obs = Observations::default();
    let mut window = Window::new();
    for us in 1..=300 {
        obs.observe(Duration::from_micros(us));
    }
    window.collect(&obs, &Projects::new());
    window.failed(false);
    window.failed(true);
    window.failed(true);
    let header = window.header(4, usize::MAX);
    assert!(header.is_ascii() && header.len() <= 512);
    let report: serde_json::Value = serde_json::from_str(&header).unwrap();
    assert_eq!(
        report,
        serde_json::json!({
            "v": 1, "since_ms": report["since_ms"], "at_ms": report["at_ms"],
            "samples": 256, "p95_us": 288, "errors": 3, "dropped": 2, "depth": 4,
            "bytes": 9007199254740991u64
        })
    );
    assert!(report["since_ms"].as_u64().unwrap() <= report["at_ms"].as_u64().unwrap());
    obs.rejected("demo".into(), true);
    window.acknowledged();
    window.collect(&obs, &Projects::new());
    let next: serde_json::Value = serde_json::from_str(&window.header(0, 10)).unwrap();
    assert_eq!(next["since_ms"], report["at_ms"]);
    assert_eq!(next["errors"], 0);
    assert_eq!(next["dropped"], 1);
    assert!(next.get("samples").is_none() && next.get("p95_us").is_none());
}

#[test]
fn explicit_aliases_only() {
    let projects = Projects::from([
        ("/repo".into(), "demo".into()),
        ("/denied".into(), "".into()),
        ("boat".into(), "user/path".into()),
    ]);
    assert_eq!(alias(&projects, "/repo"), Some("demo"));
    assert_eq!(alias(&projects, "/denied"), None);
    assert_eq!(alias(&projects, "boat"), None);
    assert_eq!(alias(&projects, "unknown"), None);
}

#[tokio::test]
async fn delivery_requires_access_and_protobuf_acknowledgement() {
    check_upload(encode(&turn(), "demo", None).unwrap()).await;
    check_upload(pilot::body()).await;
}

async fn check_upload(body: Vec<u8>) {
    use wiremock::{
        matchers::{body_bytes, header, method},
        Mock, MockServer, ResponseTemplate,
    };
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("cf-access-client-id", "synthetic"))
        .and(header("cf-access-client-secret", "token"))
        .and(header("content-type", MIME))
        .and(body_bytes(body.clone()))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", MIME))
        .expect(1)
        .mount(&server)
        .await;
    let client = Client::new();
    let health = Window::new().header(0, body.len());
    assert!(!upload(&client, &server.uri(), b"bad", &body, &health).await);
    assert!(upload(&client, &server.uri(), b"synthetic:token", &body, &health).await);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let headers = requests[0].headers.get_all("x-resonance-health");
    assert_eq!(headers.iter().count(), 1);
    let report: serde_json::Value =
        serde_json::from_slice(headers.iter().next().unwrap().as_bytes()).unwrap();
    assert_eq!(report["v"], 1);
    assert_eq!(report["bytes"], body.len());
}
