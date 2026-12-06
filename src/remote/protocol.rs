//! Remote control wire protocol: allowlist, parsing, replay guard, outgoing messages.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use crate::routine::Action;

/// Largest plaintext the PC parses from the phone.
pub const MAX_INCOMING_BYTES: usize = 4 * 1024;
/// Plaintext limit per outgoing message so the sealed blob stays under 16 384 chars.
pub const MAX_OUTGOING_PLAINTEXT: usize = 12_000;
/// How often the challenge rotates.
pub const CHALLENGE_ROTATION: Duration = Duration::from_secs(30);
/// Protocol version put into every state message.
pub const PROTO: u32 = 1;

/// The only actions the phone may start (spec §7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteAction {
    Daily,
    AfkStages,
    LegendTrial,
    UnionCampaign,
    DurasTrials,
    Arena,
    SupremeArena,
    DreamRealm,
}

impl RemoteAction {
    pub const ALL: [Self; 8] = [
        Self::Daily,
        Self::AfkStages,
        Self::LegendTrial,
        Self::UnionCampaign,
        Self::DurasTrials,
        Self::Arena,
        Self::SupremeArena,
        Self::DreamRealm,
    ];

    /// Wire id.
    pub fn id(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::AfkStages => "afk_stages",
            Self::LegendTrial => "legend_trial",
            Self::UnionCampaign => "union_campaign",
            Self::DurasTrials => "duras_trials",
            Self::Arena => "arena",
            Self::SupremeArena => "supreme_arena",
            Self::DreamRealm => "dream_realm",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn action(self) -> Action {
        match self {
            Self::Daily => Action::Daily,
            Self::AfkStages => Action::AfkStages,
            Self::LegendTrial => Action::SeasonLegendTrial,
            Self::UnionCampaign => Action::UnionCampaign,
            Self::DurasTrials => Action::DurasTrials,
            Self::Arena => Action::Arena,
            Self::SupremeArena => Action::SupremeArena,
            Self::DreamRealm => Action::DreamRealm,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    Watch { log_after: i64 },
    Start(RemoteAction),
    Stop,
    LastDaily,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    /// Command id (16 bytes). All zero for `watch`/`last_daily` sent without an id.
    pub id: [u8; 16],
    /// Validated phone label, `[0-9A-F]{4}`.
    pub dev: String,
    pub challenge: Option<String>,
    pub command: RemoteCommand,
}

#[derive(Deserialize)]
struct RawIncoming {
    t: String,
    id: Option<String>,
    ch: Option<String>,
    dev: Option<String>,
    a: Option<String>,
    log_after: Option<i64>,
}

fn valid_dev(dev: &str) -> bool {
    dev.len() == 4 && dev.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'))
}

fn decode_id(text: &str) -> Option<[u8; 16]> {
    URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()
}

/// Parses decrypted phone plaintext into a typed command. Anything unexpected is `None`.
pub fn parse_incoming(plaintext: &[u8]) -> Option<Incoming> {
    if plaintext.len() > MAX_INCOMING_BYTES {
        return None;
    }
    let raw: RawIncoming = serde_json::from_slice(plaintext).ok()?;
    let dev = raw.dev?;
    if !valid_dev(&dev) {
        return None;
    }
    let needs_id = matches!(raw.t.as_str(), "start" | "stop");
    let id = match raw.id {
        Some(text) => decode_id(&text)?,
        None if needs_id => return None,
        None => [0; 16],
    };
    let command = match raw.t.as_str() {
        "watch" => RemoteCommand::Watch {
            log_after: raw.log_after.unwrap_or(-1),
        },
        "start" => RemoteCommand::Start(RemoteAction::from_id(&raw.a?)?),
        "stop" => RemoteCommand::Stop,
        "last_daily" => RemoteCommand::LastDaily,
        _ => return None,
    };
    Some(Incoming {
        id,
        dev,
        challenge: raw.ch,
        command,
    })
}

/// Clock-free replay protection: rotating challenge plus seen command ids.
pub struct ReplayGuard {
    rng: SystemRandom,
    current: String,
    previous: Option<String>,
    rotated_at: Option<Instant>,
    seen_current: HashSet<[u8; 16]>,
    seen_previous: HashSet<[u8; 16]>,
}

impl ReplayGuard {
    pub fn new() -> Self {
        let rng = SystemRandom::new();
        let current = new_challenge(&rng);
        Self {
            rng,
            current,
            previous: None,
            rotated_at: None,
            seen_current: HashSet::new(),
            seen_previous: HashSet::new(),
        }
    }

    /// The challenge to publish. Call `rotate_if_due(now)` first so it is fresh.
    pub fn current(&self) -> &str {
        &self.current
    }

    /// Rotates the challenge per elapsed 30 s period. After two or more periods
    /// (an idle gap) every old challenge and seen id is dropped. The caller must
    /// call this before publishing `current()`.
    pub fn rotate_if_due(&mut self, now: Instant) {
        let Some(last) = self.rotated_at else {
            self.rotated_at = Some(now);
            return;
        };
        let periods = now.saturating_duration_since(last).as_secs() / CHALLENGE_ROTATION.as_secs();
        if periods == 0 {
            return;
        }
        let fresh = new_challenge(&self.rng);
        if periods == 1 {
            self.previous = Some(std::mem::replace(&mut self.current, fresh));
            self.seen_previous = std::mem::take(&mut self.seen_current);
        } else {
            self.current = fresh;
            self.previous = None;
            self.seen_current.clear();
            self.seen_previous.clear();
        }
        self.rotated_at = Some(now);
    }

    /// Whether the command may run. Start/Stop need a live challenge and an unseen id.
    pub fn accept(&mut self, incoming: &Incoming, now: Instant) -> bool {
        self.rotate_if_due(now);
        if matches!(
            incoming.command,
            RemoteCommand::Watch { .. } | RemoteCommand::LastDaily
        ) {
            return true;
        }
        let Some(ch) = incoming.challenge.as_deref() else {
            return false;
        };
        let live = ch == self.current || self.previous.as_deref() == Some(ch);
        if !live {
            return false;
        }
        if self.seen_current.contains(&incoming.id) || self.seen_previous.contains(&incoming.id) {
            return false;
        }
        // Remember under the challenge it arrived with, so it expires together with it.
        if ch == self.current {
            self.seen_current.insert(incoming.id);
        } else {
            self.seen_previous.insert(incoming.id);
        }
        true
    }
}

impl Default for ReplayGuard {
    fn default() -> Self {
        Self::new()
    }
}

fn new_challenge(rng: &SystemRandom) -> String {
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes)
        .expect("the OS random number generator failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

// ---------------------------------------------------------------- outgoing

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LogLine {
    pub n: u64,
    pub time: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ack {
    pub id: String,
    pub ok: bool,
    pub msg: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeviceInfo {
    pub connected: bool,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ActionInfo {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DailyProgress {
    pub step: usize,
    pub steps: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StateMessage {
    pub t: String,
    /// Session id (random per ADBHelper start).
    pub s: String,
    /// Message counter within the session.
    pub q: u64,
    /// Unix time in milliseconds.
    pub time: u64,
    pub ver: String,
    pub proto: u32,
    pub ch: String,
    pub device: DeviceInfo,
    pub busy: bool,
    pub action: Option<String>,
    pub daily: Option<DailyProgress>,
    pub actions: Vec<ActionInfo>,
    pub log: Vec<LogLine>,
    pub acks: Vec<Ack>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StepResult {
    pub label: String,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModeStats {
    pub mode: String,
    pub attempts: u32,
    pub cleared: u32,
    pub wins: u32,
    pub losses: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DailyResult {
    pub finished: String,
    pub stopped: bool,
    pub steps: Vec<StepResult>,
    pub stats: Vec<ModeStats>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LastDailyMessage {
    pub t: String,
    pub s: String,
    pub q: u64,
    pub time: u64,
    pub ver: String,
    pub proto: u32,
    pub result: Option<DailyResult>,
}

/// Splits a state message so each serialized part stays within `limit` plaintext bytes.
///
/// Every part repeats the full state; the log lines are distributed in order, acks
/// only travel with the first part. Part `i` gets `q = base.q + i`, so the caller
/// must advance its counter by the number of parts returned.
pub fn split_state(base: StateMessage, log: &[LogLine], limit: usize) -> Vec<StateMessage> {
    let mut head = StateMessage {
        log: Vec::new(),
        ..base
    };
    // Slack for the `q` counter growing by a few digits.
    let base_len = serde_json::to_vec(&head).expect("serializable").len() + 20;
    let acks = std::mem::take(&mut head.acks);
    let acks_len = serde_json::to_vec(&acks).expect("serializable").len();

    let mut groups: Vec<Vec<LogLine>> = vec![Vec::new()];
    let mut size = base_len + acks_len;
    for line in log {
        let mut line = line.clone();
        let mut len = serde_json::to_vec(&line).expect("serializable").len() + 1;
        let max_line = limit.saturating_sub(base_len + acks_len);
        while len > max_line && !line.text.is_empty() {
            // Over-long line: cut its text on a char boundary and mark it.
            let target = line.text.len().saturating_sub((len - max_line).max(4));
            let mut cut = target.min(line.text.len().saturating_sub(1));
            while !line.text.is_char_boundary(cut) {
                cut -= 1;
            }
            line.text.truncate(cut);
            line.text.push('\u{2026}');
            len = serde_json::to_vec(&line).expect("serializable").len() + 1;
            if len > max_line {
                line.text.pop();
            }
        }
        let group = groups.last_mut().expect("at least one group");
        if !group.is_empty() && size + len > limit {
            groups.push(Vec::new());
            size = base_len;
        }
        groups
            .last_mut()
            .expect("at least one group")
            .push(line.clone());
        size += len;
    }

    let first_acks = acks;
    groups
        .into_iter()
        .enumerate()
        .map(|(i, lines)| StateMessage {
            q: head.q + i as u64,
            log: lines,
            acks: if i == 0 {
                first_acks.clone()
            } else {
                Vec::new()
            },
            ..head.clone()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::crypto::{Direction, Keys, Secret, MAX_BLOB_CHARS};

    fn b64(bytes: [u8; 16]) -> String {
        URL_SAFE_NO_PAD.encode(bytes)
    }

    fn start_cmd(id: u8, ch: &str) -> Incoming {
        Incoming {
            id: [id; 16],
            dev: "7F3A".into(),
            challenge: Some(ch.to_string()),
            command: RemoteCommand::Start(RemoteAction::Daily),
        }
    }

    fn json_start(dev: &str, t: &str, a: &str) -> Vec<u8> {
        format!(
            r#"{{"t":"{t}","id":"{}","ch":"x","dev":"{dev}","a":"{a}"}}"#,
            b64([1; 16])
        )
        .into_bytes()
    }

    #[test]
    fn allowlist_has_exactly_the_eight_ids() {
        let ids: Vec<&str> = RemoteAction::ALL.iter().map(|a| a.id()).collect();
        assert_eq!(
            ids,
            [
                "daily",
                "afk_stages",
                "legend_trial",
                "union_campaign",
                "duras_trials",
                "arena",
                "supreme_arena",
                "dream_realm"
            ]
        );
        for a in RemoteAction::ALL {
            assert_eq!(RemoteAction::from_id(a.id()), Some(a));
        }
        assert_eq!(
            RemoteAction::LegendTrial.action(),
            Action::SeasonLegendTrial
        );
        assert_eq!(RemoteAction::Daily.action(), Action::Daily);
    }

    #[test]
    fn scans_and_fishing_are_not_mappable() {
        for id in ["fishing", "hero_scan", "guild_scan", "", "Daily", "daily "] {
            assert_eq!(RemoteAction::from_id(id), None, "{id}");
        }
    }

    #[test]
    fn parses_valid_start() {
        let inc = parse_incoming(&json_start("7F3A", "start", "arena")).unwrap();
        assert_eq!(inc.id, [1; 16]);
        assert_eq!(inc.dev, "7F3A");
        assert_eq!(inc.challenge.as_deref(), Some("x"));
        assert_eq!(inc.command, RemoteCommand::Start(RemoteAction::Arena));
    }

    #[test]
    fn rejects_bad_dev_label() {
        for dev in ["7f3a", "7F3", "7F3A0", "7F3G", "", "<b>x", "7F 3"] {
            assert!(
                parse_incoming(&json_start(dev, "start", "daily")).is_none(),
                "{dev}"
            );
        }
    }

    #[test]
    fn rejects_unknown_type() {
        assert!(parse_incoming(&json_start("7F3A", "format_disk", "daily")).is_none());
        assert!(parse_incoming(&json_start("7F3A", "start", "fishing")).is_none());
        assert!(parse_incoming(b"not json").is_none());
        let huge = format!(
            r#"{{"t":"watch","dev":"7F3A","pad":"{}"}}"#,
            "a".repeat(MAX_INCOMING_BYTES)
        );
        assert!(parse_incoming(huge.as_bytes()).is_none());
    }

    #[test]
    fn start_needs_current_or_previous_challenge() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        g.rotate_if_due(t0);
        let c0 = g.current().to_string();
        assert!(g.accept(&start_cmd(1, &c0), t0));
        g.rotate_if_due(t0 + Duration::from_secs(31));
        assert_ne!(g.current(), c0);
        // previous still valid
        assert!(g.accept(&start_cmd(2, &c0), t0 + Duration::from_secs(32)));
        let c1 = g.current().to_string();
        assert!(g.accept(&start_cmd(3, &c1), t0 + Duration::from_secs(32)));
        // wrong / missing challenge
        assert!(!g.accept(&start_cmd(4, "bogus"), t0 + Duration::from_secs(32)));
        let mut none = start_cmd(5, &c1);
        none.challenge = None;
        assert!(!g.accept(&none, t0 + Duration::from_secs(32)));
        let mut stop = start_cmd(6, &c1);
        stop.command = RemoteCommand::Stop;
        assert!(g.accept(&stop, t0 + Duration::from_secs(32)));
    }

    #[test]
    fn challenge_older_than_two_rotations_is_rejected() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        g.rotate_if_due(t0);
        let c0 = g.current().to_string();
        g.rotate_if_due(t0 + Duration::from_secs(30));
        g.rotate_if_due(t0 + Duration::from_secs(60));
        assert!(!g.accept(&start_cmd(1, &c0), t0 + Duration::from_secs(61)));
    }

    #[test]
    fn idle_gap_drops_old_challenges() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        g.rotate_if_due(t0);
        let c0 = g.current().to_string();
        assert!(!g.accept(&start_cmd(1, &c0), t0 + Duration::from_secs(95)));
        let c1 = g.current().to_string();
        assert_ne!(c0, c1);
        assert!(g.accept(&start_cmd(2, &c1), t0 + Duration::from_secs(95)));
    }

    #[test]
    fn duplicate_command_id_is_rejected() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        let c = g.current().to_string();
        assert!(g.accept(&start_cmd(1, &c), t0));
        assert!(!g.accept(&start_cmd(1, &c), t0));
        // still rejected after rotation (challenge in the previous slot)
        assert!(!g.accept(&start_cmd(1, &c), t0 + Duration::from_secs(31)));
    }

    #[test]
    fn stale_challenge_from_previous_session_is_rejected() {
        let t0 = Instant::now();
        let old = ReplayGuard::new();
        let mut fresh = ReplayGuard::new();
        assert!(!fresh.accept(&start_cmd(1, old.current()), t0));
    }

    #[test]
    fn watch_needs_no_challenge() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        for command in [
            RemoteCommand::Watch { log_after: -1 },
            RemoteCommand::LastDaily,
        ] {
            let inc = Incoming {
                id: [9; 16],
                dev: "0000".into(),
                challenge: None,
                command,
            };
            assert!(g.accept(&inc, t0));
            assert!(g.accept(&inc, t0));
        }
        let w = parse_incoming(br#"{"t":"watch","dev":"0A0A"}"#).unwrap();
        assert_eq!(w.command, RemoteCommand::Watch { log_after: -1 });
    }

    #[test]
    fn log_catch_up_is_split_under_blob_limit() {
        let lines: Vec<LogLine> = (0..300)
            .map(|n| LogLine {
                n,
                time: "12:03:04".into(),
                text: format!("<script>{}", "x".repeat(191)),
            })
            .collect();
        let base = StateMessage {
            t: "state".into(),
            s: "sess".into(),
            q: 41,
            time: 1_765_000_000_000,
            ver: "0.8.0".into(),
            proto: PROTO,
            ch: new_challenge(&SystemRandom::new()),
            device: DeviceInfo {
                connected: true,
                name: "127.0.0.1:16384".into(),
            },
            busy: true,
            action: Some("daily".into()),
            daily: Some(DailyProgress {
                step: 3,
                steps: vec!["AFK Stages".into()],
            }),
            actions: vec![ActionInfo {
                id: "daily".into(),
                label: "Daily".into(),
            }],
            log: Vec::new(),
            acks: vec![Ack {
                id: "a".into(),
                ok: false,
                msg: "Another action is running.".into(),
            }],
        };
        let parts = split_state(base, &lines, MAX_OUTGOING_PLAINTEXT);
        assert!(parts.len() > 1);
        let keys = Keys::derive(&Secret::generate());
        let mut seen = Vec::new();
        for (i, p) in parts.iter().enumerate() {
            assert_eq!(p.q, 41 + i as u64);
            let json = serde_json::to_vec(p).unwrap();
            assert!(json.len() <= MAX_OUTGOING_PLAINTEXT);
            let sealed = keys.seal(Direction::ToPhone, &json);
            assert!(sealed.len() < MAX_BLOB_CHARS, "{}", sealed.len());
            seen.extend(p.log.iter().map(|l| l.n));
        }
        assert_eq!(seen, (0..300).collect::<Vec<u64>>());
        assert_eq!(parts[0].acks.len(), 1);
        assert!(parts[1..].iter().all(|p| p.acks.is_empty()));
    }

    #[test]
    fn oversized_log_line_is_truncated() {
        let line = LogLine {
            n: 7,
            time: "12:00:00".into(),
            text: "\u{e4}".repeat(20_000),
        };
        let base = StateMessage {
            t: "state".into(),
            s: "s".into(),
            q: 1,
            time: 0,
            ver: "0".into(),
            proto: PROTO,
            ch: "c".into(),
            device: DeviceInfo {
                connected: false,
                name: String::new(),
            },
            busy: false,
            action: None,
            daily: None,
            actions: Vec::new(),
            log: Vec::new(),
            acks: Vec::new(),
        };
        let parts = split_state(base, &[line], MAX_OUTGOING_PLAINTEXT);
        let keys = Keys::derive(&Secret::generate());
        let all: Vec<&LogLine> = parts.iter().flat_map(|p| p.log.iter()).collect();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].n, 7);
        assert!(all[0].text.ends_with('\u{2026}') && all[0].text.len() < 20_000);
        for p in &parts {
            let json = serde_json::to_vec(p).unwrap();
            assert!(json.len() <= MAX_OUTGOING_PLAINTEXT);
            assert!(keys.seal(Direction::ToPhone, &json).len() < MAX_BLOB_CHARS);
        }
    }
}
