use super::*;
use caelum_core::application::{Provider, Scope};
use reqwest::blocking::Client;
use std::os::unix::fs::PermissionsExt;

#[test]
fn authenticated_requests_reach_the_live_workspace_and_stop_with_it() {
    let path = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let (tx, rx) = std::sync::mpsc::channel();
    let mut server = Server::start(path.clone(), move || {
        let _ = tx.send(());
    })
    .unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut app = Workspace::default();
    let index = app.new_session(Scope {
        project: "/repo".into(),
        provider: Provider::Codex,
    });
    let worker = thread::spawn(move || {
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let url = format!("http://127.0.0.1:{}/api/sessions", record["port"]);
        let token = record["token"].as_str().unwrap();
        assert_eq!(client.get(&url).send().unwrap().status(), 401);
        let sessions: Value = client
            .get(&url)
            .bearer_auth(token)
            .send()
            .unwrap()
            .json()
            .unwrap();
        let id = sessions[0]["id"].as_str().unwrap();
        let result = client
            .post(format!("{url}/{id}/prompt"))
            .bearer_auth(token)
            .json(&json!({"prompt":"review"}))
            .send()
            .unwrap();
        assert_eq!(result.status(), 202);
    });
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(8)).unwrap();
        server.poll(&mut app, false);
    }
    worker.join().unwrap();
    assert!(app.sessions[index].submitting());
    drop(server);
    assert!(!path.exists());
}

#[test]
fn invalid_creation_and_stale_handles_cannot_target_another_session() {
    use routes::Request;
    let mut app = Workspace::default();
    let scope = Scope {
        provider: Provider::OpenCode,
        project: "/unknown".into(),
    };
    assert_eq!(Request::Create(scope.clone(), None).apply(&mut app).0, 409);
    assert!(app.sessions.is_empty());
    let index = app.new_session(scope);
    assert_eq!(
        Request::Prompt(Uuid::new_v4(), "wrong".into())
            .apply(&mut app)
            .0,
        404
    );
    assert!(!app.sessions[index].working());
    assert_eq!(
        routes::spec()["paths"]["/api/sessions"]["post"]["operationId"],
        "sessions_create"
    );
}
