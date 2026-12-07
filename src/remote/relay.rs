//! Client for the PHP relay (`api.php`, spec §10.2): one POST endpoint with
//! `put`/`get` operations. Mailbox ids travel only in the JSON body.

use std::time::Duration;

use serde::Deserialize;

/// The relay endpoint. Not configurable.
pub const RELAY_URL: &str = "https://dennis-guse.de/adbhelper/remote/api.php";

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TIMEOUT: Duration = Duration::from_secs(10);
/// Response bodies larger than this are rejected.
const MAX_RESPONSE_BYTES: u64 = 256 * 1024;

const DEFAULT_IDLE_SECS: u64 = 15;
const DEFAULT_ACTIVE_SECS: u64 = 1;
const IDLE_RANGE: (u64, u64) = (1, 60);
const ACTIVE_RANGE: (u64, u64) = (1, 10);

/// How often to poll, as hinted by the relay (spec §10.6), always clamped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PollHint {
    pub idle: Duration,
    pub active: Duration,
}

impl PollHint {
    /// A hint with `idle` clamped to 1–60 s and `active` clamped to 1–10 s.
    pub fn clamped(idle: Duration, active: Duration) -> Self {
        let clamp = |d: Duration, (lo, hi): (u64, u64)| {
            d.clamp(Duration::from_secs(lo), Duration::from_secs(hi))
        };
        Self {
            idle: clamp(idle, IDLE_RANGE),
            active: clamp(active, ACTIVE_RANGE),
        }
    }
}

impl Default for PollHint {
    fn default() -> Self {
        Self {
            idle: Duration::from_secs(DEFAULT_IDLE_SECS),
            active: Duration::from_secs(DEFAULT_ACTIVE_SECS),
        }
    }
}

/// Answer to a `get`: messages after the cursor (ascending), the newest id and
/// the poll hint.
#[derive(Clone, Debug, PartialEq)]
pub struct GetReply {
    pub msgs: Vec<(u64, String)>,
    pub last: u64,
    pub poll: PollHint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelayError {
    /// 429; wait at least this long (`Retry-After`, zero if absent).
    RateLimited(Duration),
    /// 503 (global cap reached); wait at least this long.
    Unavailable(Duration),
    Other(String),
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RelayError::RateLimited(_) => write!(f, "HTTP 429"),
            RelayError::Unavailable(_) => write!(f, "HTTP 503"),
            RelayError::Other(text) => write!(f, "{text}"),
        }
    }
}

pub trait Relay: Send {
    fn get(&mut self, box_id: &str, after: u64) -> Result<GetReply, RelayError>;
    fn put(&mut self, box_id: &str, blob: &str) -> Result<(), RelayError>;
}

/// The relay over HTTPS, using the same `ureq` setup as the updater.
pub struct HttpRelay {
    url: String,
    agent: ureq::Agent,
}

impl HttpRelay {
    pub fn new(base_url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .https_only(!allows_plain_http(base_url))
            // The relay never redirects; never follow one (also not to plain HTTP).
            .max_redirects(0)
            .timeout_global(Some(TIMEOUT))
            // 429/503 must be read with their `Retry-After` header.
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            url: base_url.to_string(),
            agent,
        }
    }

    fn post(&self, body: &serde_json::Value) -> Result<String, RelayError> {
        let mut response = self
            .agent
            .post(&self.url)
            .header("User-Agent", &user_agent())
            .send_json(body)
            .map_err(|e| RelayError::Other(e.to_string()))?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_retry_after);
        if let Some(error) = status_error(status, retry_after) {
            return Err(error);
        }
        response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BYTES)
            .read_to_string()
            .map_err(|e| RelayError::Other(e.to_string()))
    }
}

impl Relay for HttpRelay {
    fn get(&mut self, box_id: &str, after: u64) -> Result<GetReply, RelayError> {
        parse_get_reply(&self.post(&get_body(box_id, after))?)
    }

    fn put(&mut self, box_id: &str, blob: &str) -> Result<(), RelayError> {
        let body = serde_json::json!({ "op": "put", "box": box_id, "msg": blob });
        self.post(&body).map(|_| ())
    }
}

/// Body of a `get`. `"r":"pc"` tells the relay's usage counts that a PC polls
/// (numbers only; the relay ignores unknown roles).
fn get_body(box_id: &str, after: u64) -> serde_json::Value {
    serde_json::json!({ "op": "get", "box": box_id, "after": after, "r": "pc" })
}

/// Debug builds may talk plain HTTP to a relay on this machine (local
/// end-to-end test via `ADBHELPER_RELAY_URL`); release builds never do.
/// The authority must be exactly `localhost`, `127.0.0.1` or `[::1]` with an
/// optional numeric port; userinfo (`@`) is refused.
fn allows_plain_http(url: &str) -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        authority.strip_prefix(host).is_some_and(|port| {
            port.is_empty()
                || port
                    .strip_prefix(':')
                    .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
    })
}

/// A neutral identification without personal data.
fn user_agent() -> String {
    format!("ADBHelper/{VERSION}")
}

/// `Retry-After` in seconds (the relay never sends an HTTP date).
fn parse_retry_after(value: &str) -> Option<Duration> {
    value.trim().parse::<u64>().ok().map(Duration::from_secs)
}

/// The error for a non-200 status, `None` for 200.
fn status_error(status: u16, retry_after: Option<Duration>) -> Option<RelayError> {
    let wait = retry_after.unwrap_or(Duration::ZERO);
    match status {
        200 => None,
        429 => Some(RelayError::RateLimited(wait)),
        503 => Some(RelayError::Unavailable(wait)),
        other => Some(RelayError::Other(format!("HTTP {other}"))),
    }
}

#[derive(Deserialize)]
struct RawMsg {
    id: u64,
    msg: String,
}

#[derive(Deserialize, Default)]
struct RawPoll {
    idle: Option<u64>,
    active: Option<u64>,
}

#[derive(Deserialize)]
struct RawGet {
    #[serde(default)]
    msgs: Vec<RawMsg>,
    last: u64,
    #[serde(default)]
    poll: Option<RawPoll>,
}

fn parse_get_reply(text: &str) -> Result<GetReply, RelayError> {
    let raw: RawGet = serde_json::from_str(text)
        .map_err(|_| RelayError::Other("invalid relay response".into()))?;
    let poll = raw.poll.unwrap_or_default();
    Ok(GetReply {
        msgs: raw.msgs.into_iter().map(|m| (m.id, m.msg)).collect(),
        last: raw.last,
        poll: PollHint::clamped(
            Duration::from_secs(poll.idle.unwrap_or(DEFAULT_IDLE_SECS)),
            Duration::from_secs(poll.active.unwrap_or(DEFAULT_ACTIVE_SECS)),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_body_says_pc() {
        assert_eq!(
            get_body("abc", 7),
            serde_json::json!({ "op": "get", "box": "abc", "after": 7, "r": "pc" })
        );
    }

    #[test]
    fn parses_get_reply_with_poll_hint() {
        let reply = parse_get_reply(
            r#"{"msgs":[{"id":121,"msg":"abc"},{"id":123,"msg":"def"}],"last":123,"poll":{"idle":20,"active":2}}"#,
        )
        .unwrap();
        assert_eq!(reply.msgs, vec![(121, "abc".into()), (123, "def".into())]);
        assert_eq!(reply.last, 123);
        assert_eq!(reply.poll.idle, Duration::from_secs(20));
        assert_eq!(reply.poll.active, Duration::from_secs(2));
    }

    #[test]
    fn poll_hint_defaults_and_clamps() {
        let reply = parse_get_reply(r#"{"msgs":[],"last":0}"#).unwrap();
        assert_eq!(reply.poll, PollHint::default());
        let reply =
            parse_get_reply(r#"{"msgs":[],"last":0,"poll":{"idle":0,"active":99}}"#).unwrap();
        assert_eq!(reply.poll.idle, Duration::from_secs(1));
        assert_eq!(reply.poll.active, Duration::from_secs(10));
        let hint = PollHint::clamped(Duration::from_secs(600), Duration::ZERO);
        assert_eq!(hint.idle, Duration::from_secs(60));
        assert_eq!(hint.active, Duration::from_secs(1));
    }

    #[test]
    fn rejects_malformed_reply() {
        assert!(matches!(
            parse_get_reply("<html>"),
            Err(RelayError::Other(_))
        ));
    }

    #[test]
    fn maps_status_codes() {
        assert_eq!(status_error(200, None), None);
        assert_eq!(
            status_error(429, parse_retry_after(" 7 ")),
            Some(RelayError::RateLimited(Duration::from_secs(7)))
        );
        assert_eq!(
            status_error(503, None),
            Some(RelayError::Unavailable(Duration::ZERO))
        );
        assert_eq!(
            status_error(400, None),
            Some(RelayError::Other("HTTP 400".into()))
        );
    }

    #[test]
    fn plain_http_only_for_loopback_in_debug_builds() {
        for url in [
            RELAY_URL,
            "http://dennis-guse.de/adbhelper/remote/api.php",
            "http://localhost.example.com/api.php",
            "http://127.0.0.10:8099/api.php",
            "https://localhost:8099/api.php",
            // userinfo: the real host is evil.com
            "http://localhost:80@evil.com/",
            "http://127.0.0.1:8099@evil.com/",
            "http://localhost@evil.com",
            "http://[::1]@evil.com/",
            "http://localhost:abc",
            "http://localhost:",
            "http://localhost:80:81/",
        ] {
            assert!(!allows_plain_http(url), "{url}");
        }
        for url in [
            "http://localhost:8099/api.php",
            "http://localhost",
            "http://127.0.0.1/api.php",
            "http://[::1]:8099/api.php",
            "http://localhost?x=1",
            // the fragment is not part of the authority: the host is localhost
            "http://localhost#@evil.com",
        ] {
            assert_eq!(allows_plain_http(url), cfg!(debug_assertions), "{url}");
        }
    }

    #[test]
    fn relay_url_is_https() {
        assert!(RELAY_URL.starts_with("https://"));
    }
}
