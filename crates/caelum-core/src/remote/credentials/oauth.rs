use super::Credential;
use boat_sdk::oauth::{BoatOAuth, Tokens};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

const CLIENT: &str = "boatapp_hdOW7yURSThSxMj6aC2ef3dL";
const REDIRECT: &str = "http://localhost/callback";
const SCOPES: &[&str] = &[
    "account.read",
    "sandbox.read",
    "sandbox.create",
    "sandbox.resume",
    "sandbox.stop",
    "sandbox.update",
    "sandbox.delete",
    "environment.read",
    "environment.write",
    "exec",
    "agent.prompt",
    "ssh",
];

#[derive(Serialize, Deserialize)]
pub(super) struct Grant<'a> {
    pub access: &'a str,
    pub refresh: &'a str,
    pub expires: u64,
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn grant(key: &Credential) -> Result<Option<Grant<'_>>, String> {
    if !key.0.starts_with('{') {
        return Ok(None);
    }
    serde_json::from_str(&key.0)
        .map(Some)
        .map_err(|_| "Sign in with Boat again.".into())
}

fn encode(tokens: Tokens) -> Result<Credential, String> {
    if !["account.read", "sandbox.read"]
        .iter()
        .all(|s| tokens.scopes.iter().any(|v| v == s))
    {
        return Err("Allow account.read and sandbox.read when signing in with Boat.".into());
    }
    serde_json::to_string(&Grant {
        access: tokens.access_token.expose_secret(),
        refresh: tokens.refresh_token.expose_secret(),
        expires: now().saturating_add(tokens.expires_in),
    })
    .map(Credential::new)
    .map_err(|e| e.to_string())
}

async fn client(redirect: &str) -> Result<BoatOAuth, String> {
    BoatOAuth::public(CLIENT, redirect)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn refresh(token: &str) -> Result<Credential, String> {
    let tokens = client(REDIRECT)
        .await?
        .refresh(&boat_sdk::SecretString::new(token))
        .await
        .map_err(|e| format!("{e}. Sign in with Boat again."))?;
    encode(tokens)
}

pub(super) async fn revoke(token: &str) -> Result<(), String> {
    client(REDIRECT)
        .await?
        .revoke(&boat_sdk::SecretString::new(token))
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn sign_in() -> Result<Credential, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://localhost:{port}/callback");
    let pending = client(&redirect)
        .await?
        .begin(SCOPES)
        .map_err(|e| e.to_string())?;
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = tokio::process::Command::new(opener)
        .arg(pending.authorization_url().as_str())
        .spawn()
        .map_err(|e| format!("Could not open Boat in your browser: {e}"))?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let Ok(Some(query)) =
            tokio::time::timeout(Duration::from_secs(3), callback(&mut stream, port)).await
        else {
            continue;
        };
        let result = pending
            .exchange(&format!("{redirect}?{query}"))
            .await
            .map_err(|e| e.to_string())
            .and_then(encode);
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Caelum to finish signing in.").await;
        return result;
    }
}

async fn callback(stream: &mut TcpStream, port: u16) -> Option<String> {
    let mut lines = BufReader::new(stream.take(16384)).lines();
    let request = lines.next_line().await.ok()??;
    let query = request
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut local = false;
    while let Some(line) = lines.next_line().await.ok()? {
        if line.is_empty() {
            return local.then(|| query.to_owned());
        }
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("host") {
            local = value.trim() == format!("localhost:{port}");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_inventory_access_and_preserves_both_tokens() {
        let tokens = |scopes: &[&str]| Tokens {
            access_token: boat_sdk::SecretString::new("access"),
            refresh_token: boat_sdk::SecretString::new("refresh"),
            expires_in: 3600,
            scopes: scopes.iter().map(|s| s.to_string()).collect(),
        };
        assert!(encode(tokens(&["account.read"])).is_err());
        let key = encode(tokens(&["account.read", "sandbox.read"])).unwrap();
        let saved = grant(&key).unwrap().unwrap();
        assert_eq!((saved.access, saved.refresh), ("access", "refresh"));
        assert!(saved.expires > now());
        assert!(grant(&Credential::new("legacy-key".into()))
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn callback_only_accepts_the_local_redirect() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        for (path, host, expected) in [
            ("callback", "localhost", Some("code=a%2Bb&state=test")),
            ("callback", "example.org", None),
            ("other", "localhost", None),
        ] {
            let mut browser = TcpStream::connect(addr).await.unwrap();
            let request = format!(
                "GET /{path}?code=a%2Bb&state=test HTTP/1.1\r\nHost: {host}:{}\r\n\r\n",
                addr.port()
            );
            browser.write_all(request.as_bytes()).await.unwrap();
            let (mut stream, _) = listener.accept().await.unwrap();
            assert_eq!(
                callback(&mut stream, addr.port()).await.as_deref(),
                expected
            );
        }
    }
}
