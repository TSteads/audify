//! Signing in through the browser: OAuth with PKCE. Audify never sees the
//! password; the service sends the browser back to a page on this PC.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use super::{http, Service};
use crate::db::now_ms;
use crate::error::{Error, Result};

/// Has to match the address registered with the service.
pub const PORT: u16 = 43821;
const PATIENCE: Duration = Duration::from_secs(5 * 60);

pub fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

struct Endpoints {
    authorize: &'static str,
    token: &'static str,
    scope: Option<&'static str>,
}

fn endpoints(service: Service) -> Endpoints {
    match service {
        Service::Spotify => Endpoints {
            authorize: "https://accounts.spotify.com/authorize",
            token: "https://accounts.spotify.com/api/token",
            // Reading only. Audify never changes anything in the account.
            scope: Some("playlist-read-private user-library-read user-follow-read"),
        },
        Service::Soundcloud => Endpoints {
            authorize: "https://secure.soundcloud.com/authorize",
            token: "https://secure.soundcloud.com/oauth/token",
            scope: None,
        },
        Service::Youtube => Endpoints {
            authorize: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            scope: Some("https://www.googleapis.com/auth/youtube.readonly"),
        },
    }
}

/// The app registration at the service.
#[derive(Clone, Debug, Default)]
pub struct Client {
    pub id: String,
    pub secret: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    pub expires_at: i64,
}

/// Why a sign-in could not be renewed.
pub enum RefreshError {
    /// The user has to sign in again.
    Expired,
    /// The sign-in may be fine; try again later.
    Other(Error),
}

fn random() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 48]>())
}

fn challenge(verifier: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn parse_tokens(body: &Value) -> Option<Tokens> {
    Some(Tokens {
        access: body.get("access_token")?.as_str()?.to_string(),
        refresh: body.get("refresh_token").and_then(Value::as_str).map(String::from),
        expires_at: now_ms() + body.get("expires_in").and_then(Value::as_i64).unwrap_or(3600) * 1000,
    })
}

/// Opens the service's own sign-in page and waits for the answer.
pub fn sign_in(
    service: Service,
    client: &Client,
    cancel: &AtomicBool,
    open_browser: &dyn Fn(&str) -> Result<()>,
) -> Result<Tokens> {
    let listener = TcpListener::bind(("127.0.0.1", PORT))
        .or_else(|error| match service {
            // These accept any port on this PC, as long as the rest matches.
            Service::Spotify | Service::Youtube => TcpListener::bind(("127.0.0.1", 0)),
            Service::Soundcloud => Err(error),
        })
        .map_err(|_| {
            Error::msg(format!("Another program is using port {PORT}, which signing in needs"))
        })?;
    listener.set_nonblocking(true)?;
    let redirect = redirect_uri(listener.local_addr()?.port());

    let points = endpoints(service);
    let (verifier, state) = (random(), random());
    let mut address = Url::parse(&http::address(points.authorize)).expect("a valid address");
    address
        .query_pairs_mut()
        .append_pair("client_id", &client.id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge(&verifier))
        .append_pair("state", &state);
    if let Some(scope) = points.scope {
        address.query_pairs_mut().append_pair("scope", scope);
    }
    open_browser(address.as_str())?;

    let code = wait_for_code(&listener, &state, cancel, service.name())?;
    let mut fields = vec![
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("client_id", &client.id),
        ("code_verifier", &verifier),
    ];
    if let Some(secret) = &client.secret {
        fields.push(("client_secret", secret));
    }
    let answer = http::post_form(points.token, &fields)?;
    if !answer.status.is_success() {
        return Err(Error::msg(token_problem(service, &answer.body)));
    }
    parse_tokens(&answer.body)
        .ok_or_else(|| Error::msg(format!("{} sent an unexpected answer", service.name())))
}

fn token_problem(service: Service, body: &Value) -> String {
    let name = service.name();
    match body.get("error").and_then(Value::as_str) {
        Some("invalid_client") => {
            format!("{name} does not recognise the client ID or secret. Please check them.")
        }
        code => {
            let detail = body.get("error_description").and_then(Value::as_str).or(code);
            match detail {
                Some(detail) => format!("{name} refused the sign-in: {detail}"),
                None => format!("{name} refused the sign-in"),
            }
        }
    }
}

pub fn refresh(service: Service, client: &Client, token: &str) -> Result<Tokens, RefreshError> {
    let mut fields = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", token),
        ("client_id", client.id.as_str()),
    ];
    if let Some(secret) = &client.secret {
        fields.push(("client_secret", secret));
    }
    let answer =
        http::post_form(endpoints(service).token, &fields).map_err(RefreshError::Other)?;
    if answer.status.is_success() {
        let mut tokens = parse_tokens(&answer.body).ok_or_else(|| {
            RefreshError::Other(Error::msg(format!("{} sent an unexpected answer", service.name())))
        })?;
        // Services only send a new refresh token when the old one was replaced.
        tokens.refresh = tokens.refresh.or_else(|| Some(token.to_string()));
        return Ok(tokens);
    }
    match answer.body.get("error").and_then(Value::as_str) {
        Some("invalid_grant") => Err(RefreshError::Expired),
        _ if answer.status.as_u16() == 401 => Err(RefreshError::Expired),
        _ => Err(RefreshError::Other(Error::msg(token_problem(service, &answer.body)))),
    }
}

fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
    name: &str,
) -> Result<String> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::msg("Signing in was cancelled"));
        }
        if Instant::now() > deadline {
            return Err(Error::msg("Signing in took too long. Please try again."));
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = answer(stream, state, name) {
                    return result;
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Handles one visit to our page. `None` means it was something else, such as
/// the browser asking for an icon.
fn answer(mut stream: TcpStream, state: &str, name: &str) -> Option<Result<String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut request = Vec::new();
    let mut chunk = [0u8; 2048];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 32 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
        }
    }
    let text = String::from_utf8_lossy(&request);
    let result = read_callback(text.lines().next().unwrap_or(""), state, name);
    let (status, title, message) = match &result {
        None => ("404 Not Found", "Nothing here", "This page is only used for signing in.".into()),
        Some(Ok(_)) => {
            ("200 OK", "You’re connected", "You can close this tab and go back to Audify.".into())
        }
        Some(Err(error)) => ("200 OK", "Not connected", error.to_string()),
    };
    let page = page(title, &message);
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    result
}

fn read_callback(line: &str, state: &str, name: &str) -> Option<Result<String>> {
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let address = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    if address.path() != "/callback" {
        return None;
    }
    let find = |key: &str| address.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    // Anything without our own random value did not come from this sign-in.
    if find("state").as_deref() != Some(state) {
        return None;
    }
    if let Some(error) = find("error") {
        return Some(Err(Error::msg(if error == "access_denied" {
            format!("Access was not given. Nothing was connected to {name}.")
        } else {
            format!("{name} reported a problem: {error}")
        })));
    }
    find("code").map(Ok)
}

fn page(title: &str, message: &str) -> String {
    let safe = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!doctype html><meta charset=utf-8><title>Audify</title><style>\
         body{{margin:0;height:100vh;display:grid;place-content:center;text-align:center;\
         background:#0b0d0f;color:#eef1f3;font:16px/1.5 'Segoe UI',sans-serif}}\
         h1{{margin:0 0 6px;font-size:26px}}p{{margin:0;color:#a0a9b1}}</style>\
         <main><h1>{}</h1><p>{}</p></main>",
        safe(title),
        safe(message)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_matches_the_published_example() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!((43..=128).contains(&random().len()));
    }

    #[test]
    fn callback_needs_the_right_state() {
        let read = |line: &str| read_callback(line, "s1", "Spotify");
        assert_eq!(read("GET /callback?code=abc&state=s1 HTTP/1.1").unwrap().unwrap(), "abc");
        assert!(read("GET /callback?code=abc&state=other HTTP/1.1").is_none());
        assert!(read("GET /favicon.ico HTTP/1.1").is_none());
        assert!(read("GET /callback?error=access_denied&state=s1 HTTP/1.1").unwrap().is_err());
    }
}
