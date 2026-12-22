use super::*;
use crate::telemetry::{Meter, Store};
use caelum_protocol::StatsProvider;

fn turn() -> Record {
    Record {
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
    let body = encode(&row, "demo").unwrap();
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
        ExportTraceServiceRequest::decode(encode(&row, "demo").unwrap().as_slice()).unwrap();
    assert!(!without_pr.resource_spans[0].scope_spans[0].spans[0]
        .attributes
        .iter()
        .any(|a| a.key == "resonance.pr"));
    assert!(!String::from_utf8_lossy(&encode(&row, "demo").unwrap()).contains("cost_usd_micros"));
    row.estimated = true;
    assert!(encode(&row, "demo").is_none());
    row.estimated = false;
    row.outcome = None;
    assert!(encode(&row, "demo").is_none());
}

#[test]
fn only_new_measured_records_reach_the_export_queue() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::default();
    let (tx, rx) = mpsc::sync_channel(4);
    assert!(store.export.set(Some(Exporter(tx))).is_ok());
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
    assert_eq!(rx.try_iter().count(), 1);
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
    use wiremock::{
        matchers::{body_bytes, header, method},
        Mock, MockServer, ResponseTemplate,
    };
    let server = MockServer::start().await;
    let body = encode(&turn(), "demo").unwrap();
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
    assert!(!upload(&client, &server.uri(), b"bad", &body).await);
    assert!(upload(&client, &server.uri(), b"synthetic:token", &body).await);
}
