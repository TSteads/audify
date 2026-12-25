//! Web requests with sensible limits, retries and readable errors.

use std::sync::LazyLock;
use std::time::Duration;

use serde_json::Value;
use ureq::http::{Response, StatusCode};
use ureq::config::RedirectAuthHeaders;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body, RequestBuilder};

use crate::error::{Error, Result};

const TRIES: u32 = 4;
/// Longer waits are reported to the user instead of being sat out.
const LONGEST_WAIT: u64 = 60;

static AGENT: LazyLock<Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(30))));
/// Without a limit on the whole transfer, as songs can take a while.
static DOWNLOADS: LazyLock<Agent> = LazyLock::new(|| agent(None));

fn agent(whole_request: Option<Duration>) -> Agent {
    Agent::config_builder()
        // Windows' own TLS, which also knows certificates added by the user.
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent(concat!("Audify/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(25)))
        .timeout_global(whole_request)
        .max_redirects(8)
        .redirect_auth_headers(RedirectAuthHeaders::SameHost)
        .build()
        .into()
}

/// Development builds can send every request to a stand-in server instead:
/// `AUDIFY_TEST_SERVER=http://127.0.0.1:9444` turns `https://host/path` into
/// `http://127.0.0.1:9444/host/path`.
pub fn address(url: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(server) = std::env::var("AUDIFY_TEST_SERVER") {
        if let Some(rest) = url.strip_prefix("https://") {
            return format!("{}/{rest}", server.trim_end_matches('/'));
        }
    }
    url.to_string()
}

pub fn offline(error: ureq::Error) -> Error {
    log::warn!("request failed: {error}");
    Error::msg(match error {
        ureq::Error::Timeout(_) => "The website took too long to answer".to_string(),
        ureq::Error::HostNotFound => {
            "That website could not be found. Check the link and your internet connection.".into()
        }
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed => {
            "The website could not be reached. Check your internet connection.".into()
        }
        ureq::Error::BadUri(_) => "That is not a valid link".into(),
        other => format!("The website could not be read ({other})"),
    })
}

/// An answer from a service. Error statuses are answers, too.
pub struct Answer {
    pub status: StatusCode,
    pub body: Value,
}

/// Waits as long as a service asks us to, unless `stop` says otherwise.
fn pause(seconds: u64, stop: &dyn Fn() -> bool) -> bool {
    for _ in 0..seconds * 10 {
        if stop() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

fn retry_after(response: &Response<Body>) -> Option<u64> {
    response.headers().get("retry-after")?.to_str().ok()?.trim().parse().ok()
}

fn read(mut response: Response<Body>) -> Result<Answer> {
    let status = response.status();
    let text = response
        .body_mut()
        .with_config()
        .limit(30 * 1024 * 1024)
        .read_to_string()
        .map_err(offline)?;
    Ok(Answer { status, body: serde_json::from_str(&text).unwrap_or(Value::Null) })
}

/// Fetches JSON, waiting and trying again when a service is busy.
pub fn get(url: &str, authorization: Option<&str>, stop: &dyn Fn() -> bool) -> Result<Answer> {
    let mut tries = 0;
    loop {
        tries += 1;
        let mut request = AGENT.get(address(url)).header("Accept", "application/json");
        if let Some(value) = authorization {
            request = request.header("Authorization", value);
        }
        let response = request.call().map_err(offline)?;
        let status = response.status();
        if status == StatusCode::TOO_MANY_REQUESTS {
            let wait = retry_after(&response).unwrap_or(2u64.pow(tries));
            let answer = read(response)?;
            // Spotify marks a used-up allowance; trying again would not help.
            let used_up = answer.body.pointer("/error/reason") == Some(&"QUOTA_EXCEEDED".into())
                || answer.body.get("reason") == Some(&"QUOTA_EXCEEDED".into());
            if used_up || tries >= TRIES || wait > LONGEST_WAIT {
                return Err(Error::msg(format!(
                    "The service is limiting requests. Please try again {}.",
                    waiting_time(wait)
                )));
            }
            log::info!("asked to wait {wait} s before the next request");
            if !pause(wait.max(1), stop) {
                return Err(Error::msg("Stopped"));
            }
            continue;
        }
        if status.is_server_error() && tries < TRIES {
            if !pause(tries.into(), stop) {
                return Err(Error::msg("Stopped"));
            }
            continue;
        }
        return read(response);
    }
}

fn waiting_time(seconds: u64) -> String {
    match seconds {
        0..=90 => "in a minute".into(),
        91..=5400 => format!("in {} minutes", seconds.div_ceil(60)),
        _ => format!("in {} hours", seconds.div_ceil(3600)),
    }
}

/// Sends a form, as used for signing in.
pub fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Answer> {
    read(AGENT.post(address(url)).send_form(fields.iter().copied()).map_err(offline)?)
}

pub fn post_empty(url: &str, authorization: &str) -> Result<Answer> {
    let request = AGENT.post(address(url)).header("Authorization", authorization);
    read(request.send_empty().map_err(offline)?)
}

/// Starts fetching a file. The body is left for the caller to read.
pub fn open(url: &str) -> Result<Response<Body>> {
    let request: RequestBuilder<_> = DOWNLOADS.get(address(url)).header("Accept", "audio/*, */*;q=0.5");
    request.call().map_err(offline)
}
