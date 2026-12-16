use super::Credential;
use crate::remote::Inventory;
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

pub(super) async fn sign_in(
    finish: impl AsyncFnOnce(Credential) -> Result<Inventory, String>,
) -> Result<Inventory, String> {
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
        // A valid grant alone doesn't mean the account was verified and saved.
        let result = match result {
            Ok(key) => finish(key).await,
            Err(error) => Err(error),
        };
        let response = browser_response(result.is_ok());
        let _ = tokio::time::timeout(
            Duration::from_secs(1),
            stream.write_all(response.as_bytes()),
        )
        .await;
        return result;
    }
}

fn browser_response(connected: bool) -> String {
    let (status, title, message, icon) = if connected {
        (
            "200 OK",
            "Boat is connected",
            "You can close this tab and return to Caelum.",
            "M5 12l4 4L19 6",
        )
    } else {
        (
            "400 Bad Request",
            "Boat couldn’t connect",
            "Return to Caelum to review the error and try again.",
            "M6 6l12 12M6 18L18 6",
        )
    };
    let page = include_str!("boat.html")
        .replace("$title", title)
        .replace("$message", message)
        .replace("$icon", icon)
        .replace("$state", if connected { "success" } else { "error" });
    format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len())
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
    fn browser_result_distinguishes_failure_and_does_not_cache_the_callback() {
        for (connected, status) in [(true, "200 OK"), (false, "400 Bad Request")] {
            let response = browser_response(connected);
            let (headers, page) = response.split_once("\r\n\r\n").unwrap();
            assert!(headers.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(headers.contains("Cache-Control: no-store"));
            assert!(headers.contains(&format!("Content-Length: {}", page.len())));
            assert_eq!(page.contains("Boat is connected"), connected);
            assert_eq!(page.contains("Boat couldn’t connect"), !connected);
        }
    }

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
