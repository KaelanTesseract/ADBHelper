//! Remote control wire protocol: allowlist, parsing, replay guard, outgoing messages.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use crate::activity::ActivityView;
use crate::remote::settings_msg::{ActionPatch, RoutineDto, SetRoutineBody};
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
    Watch,
    Start(RemoteAction),
    Stop,
    LastDaily,
    GetSettings,
    SetAction(ActionPatch),
    SetDaily(RoutineDto),
    SetRoutine {
        id: Option<u32>,
        name: String,
        routine: RoutineDto,
    },
    DeleteRoutine(u32),
    StartRoutine(u32),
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
    v: Option<serde_json::Value>,
    rid: Option<u32>,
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
    let needs_id = matches!(
        raw.t.as_str(),
        "start"
            | "stop"
            | "set_action"
            | "set_daily"
            | "set_routine"
            | "delete_routine"
            | "start_routine"
    );
    let id = match raw.id {
        Some(text) => decode_id(&text)?,
        None if needs_id => return None,
        None => [0; 16],
    };
    let command = match raw.t.as_str() {
        "watch" => RemoteCommand::Watch,
        "start" => RemoteCommand::Start(RemoteAction::from_id(&raw.a?)?),
        "stop" => RemoteCommand::Stop,
        "last_daily" => RemoteCommand::LastDaily,
        "get_settings" => RemoteCommand::GetSettings,
        "set_action" => RemoteCommand::SetAction(ActionPatch::from_wire(&raw.a?, raw.v?)?),
        "set_daily" => RemoteCommand::SetDaily(serde_json::from_value(raw.v?).ok()?),
        "set_routine" => {
            let body: SetRoutineBody = serde_json::from_value(raw.v?).ok()?;
            RemoteCommand::SetRoutine {
                id: body.id,
                name: body.name,
                routine: RoutineDto {
                    steps: body.steps,
                    emporium: body.emporium,
                    diamond: body.diamond,
                },
            }
        }
        "delete_routine" => RemoteCommand::DeleteRoutine(raw.rid?),
        "start_routine" => RemoteCommand::StartRoutine(raw.rid?),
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
            RemoteCommand::Watch | RemoteCommand::LastDaily | RemoteCommand::GetSettings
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
    /// The Activity panel of the PC, display-ready.
    pub activity: ActivityView,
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

/// Keeps a state message within `limit` plaintext bytes: drops the oldest
/// inactive activity cards first, then the oldest remaining ones.
pub fn fit_state(message: &mut StateMessage, limit: usize) {
    // Slack for the `q` counter and `time` the worker fills in later.
    const SLACK: usize = 40;
    let len = |m: &StateMessage| serde_json::to_vec(m).expect("serializable").len() + SLACK;
    while len(message) > limit && !message.activity.cards.is_empty() {
        let cards = &message.activity.cards;
        let oldest = |pick: &dyn Fn(&crate::activity::ActivityCard) -> bool| {
            cards
                .iter()
                .enumerate()
                .filter(|(_, card)| pick(card))
                .min_by_key(|(_, card)| card.order)
                .map(|(i, _)| i)
        };
        let drop = oldest(&|card| !card.active)
            .or_else(|| oldest(&|_| true))
            .expect("cards is not empty");
        message.activity.cards.remove(drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityCard, ActivityMetric};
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
        for command in [RemoteCommand::Watch, RemoteCommand::LastDaily] {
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
        assert_eq!(w.command, RemoteCommand::Watch);
    }

    fn card(n: u64, active: bool) -> ActivityCard {
        ActivityCard {
            label: format!("<script>Mode {n}</script>{}", "x".repeat(150)),
            active,
            metrics: vec![
                ActivityMetric {
                    label: "ATTEMPTS".into(),
                    value: n.to_string(),
                },
                ActivityMetric {
                    label: "CLEARED".into(),
                    value: "0".into(),
                },
            ],
            note: None,
            order: n,
        }
    }

    fn state(cards: Vec<ActivityCard>) -> StateMessage {
        StateMessage {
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
            activity: ActivityView {
                header: "CURRENT GAME MODE".into(),
                mode: "Mode 5".into(),
                mode_is_label: true,
                sub: None,
                cards,
            },
            acks: vec![Ack {
                id: "a".into(),
                ok: false,
                msg: "Another action is running.".into(),
            }],
        }
    }

    #[test]
    fn small_state_is_left_alone() {
        let mut message = state(vec![card(1, false), card(2, true)]);
        let before = message.clone();
        fit_state(&mut message, MAX_OUTGOING_PLAINTEXT);
        assert_eq!(message, before);
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.contains(r#""activity":{"header":"CURRENT GAME MODE""#));
        assert!(!json.contains("order"), "the drop order stays on the PC");
        assert!(!json.contains(r#""log""#));
    }

    #[test]
    fn oversized_activity_drops_the_oldest_inactive_cards_first() {
        // Card 5 is the running mode and also one of the oldest.
        let cards: Vec<ActivityCard> = (1..=200).map(|n| card(n, n == 5)).collect();
        let mut message = state(cards);
        assert!(serde_json::to_vec(&message).unwrap().len() > MAX_OUTGOING_PLAINTEXT);
        fit_state(&mut message, MAX_OUTGOING_PLAINTEXT);

        let json = serde_json::to_vec(&message).unwrap();
        assert!(json.len() <= MAX_OUTGOING_PLAINTEXT);
        let sealed = Keys::derive(&Secret::generate()).seal(Direction::ToPhone, &json);
        assert!(sealed.len() < MAX_BLOB_CHARS, "{}", sealed.len());

        let kept: Vec<u64> = message.activity.cards.iter().map(|c| c.order).collect();
        assert!(kept.contains(&5), "the active card stays");
        let first_inactive = kept.iter().copied().find(|&n| n != 5).unwrap();
        // Everything after the oldest kept inactive card is still there, in order.
        let expected: Vec<u64> = std::iter::once(5).chain(first_inactive..=200).collect();
        assert_eq!(kept, expected);
        assert!(first_inactive > 6, "older inactive cards went first");
        assert_eq!(message.acks.len(), 1);
    }

    #[test]
    fn active_card_goes_last() {
        let mut message = state(vec![card(1, true), card(2, false)]);
        fit_state(&mut message, 10);
        assert!(message.activity.cards.is_empty());
        let mut message = state(vec![card(1, true), card(2, false)]);
        let one_card = serde_json::to_vec(&state(vec![card(1, true)]))
            .unwrap()
            .len();
        fit_state(&mut message, one_card + 40);
        let kept: Vec<u64> = message.activity.cards.iter().map(|c| c.order).collect();
        assert_eq!(kept, vec![1]);
    }

    fn settings_cmd(t: &str, extra: &str) -> Vec<u8> {
        format!(
            r#"{{"t":"{t}","id":"{}","ch":"x","dev":"7F3A"{extra}}}"#,
            b64([2; 16])
        )
        .into_bytes()
    }

    const ROUTINE_V: &str = r#"{"name":"Mine","steps":["afk_rewards"],"emporium":{"diamonds":1,"pal_coins":2,"dream_fragments":3,"full_price_affinity":false},"diamond":{"purchases":1,"budget":50}}"#;

    #[test]
    fn settings_commands_parse() {
        let get = parse_incoming(br#"{"t":"get_settings","dev":"0A0A"}"#).unwrap();
        assert_eq!(get.command, RemoteCommand::GetSettings);
        let action = parse_incoming(&settings_cmd(
            "set_action",
            r#","a":"arena","v":{"attempts":3,"claim_free":true}"#,
        ))
        .unwrap();
        assert!(matches!(
            action.command,
            RemoteCommand::SetAction(ActionPatch::Arena(_))
        ));
        let routine = parse_incoming(&settings_cmd(
            "set_routine",
            &format!(r#","v":{ROUTINE_V}"#),
        ))
        .unwrap();
        assert!(matches!(
            routine.command,
            RemoteCommand::SetRoutine { id: None, ref name, .. } if name == "Mine"
        ));
        let daily_v = ROUTINE_V.replace(r#""name":"Mine","#, "");
        let daily =
            parse_incoming(&settings_cmd("set_daily", &format!(r#","v":{daily_v}"#))).unwrap();
        assert!(matches!(daily.command, RemoteCommand::SetDaily(_)));
        let del = parse_incoming(&settings_cmd("delete_routine", r#","rid":4"#)).unwrap();
        assert_eq!(del.command, RemoteCommand::DeleteRoutine(4));
        let start = parse_incoming(&settings_cmd("start_routine", r#","rid":4"#)).unwrap();
        assert_eq!(start.command, RemoteCommand::StartRoutine(4));
    }

    #[test]
    fn settings_commands_reject_bad_input() {
        let arena_v = r#","a":"arena","v":{"attempts":3,"claim_free":true}"#;
        // missing field, unknown field, daily, missing v, missing rid
        for extra in [
            r#","a":"arena","v":{"attempts":3}"#,
            r#","a":"arena","v":{"attempts":3,"claim_free":true,"x":1}"#,
            r#","a":"daily","v":{"attempts":3,"claim_free":true}"#,
            r#","a":"arena""#,
        ] {
            assert!(
                parse_incoming(&settings_cmd("set_action", extra)).is_none(),
                "{extra}"
            );
        }
        assert!(parse_incoming(&settings_cmd("delete_routine", "")).is_none());
        assert!(parse_incoming(&settings_cmd("set_routine", "")).is_none());
        // id required for all but get_settings
        let no_id = format!(r#"{{"t":"set_action","dev":"7F3A"{arena_v}}}"#);
        assert!(parse_incoming(no_id.as_bytes()).is_none());
    }

    #[test]
    fn set_commands_need_a_challenge() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        let raw = br#"{"t":"delete_routine","id":"AQEBAQEBAQEBAQEBAQEBAQ","dev":"7F3A","rid":1}"#;
        let no_challenge = parse_incoming(raw).unwrap();
        assert!(!g.accept(&no_challenge, t0));
        let mut with = no_challenge;
        with.challenge = Some(g.current().to_string());
        assert!(g.accept(&with, t0));
        assert!(!g.accept(&with, t0));
        let set = parse_incoming(&settings_cmd(
            "set_routine",
            &format!(r#","v":{ROUTINE_V}"#),
        ))
        .unwrap();
        assert!(!g.accept(&set, t0));
    }

    #[test]
    fn state_changing_settings_commands_without_ch_are_not_accepted() {
        let t0 = Instant::now();
        let mut g = ReplayGuard::new();
        let routine = format!(r#","v":{ROUTINE_V}"#);
        let daily = format!(r#","v":{}"#, ROUTINE_V.replace(r#""name":"Mine","#, ""));
        let cases = [
            (
                "set_action",
                r#","a":"arena","v":{"attempts":3,"claim_free":true}"#.to_string(),
            ),
            ("set_daily", daily),
            ("set_routine", routine),
            ("delete_routine", r#","rid":1"#.to_string()),
            ("start_routine", r#","rid":1"#.to_string()),
        ];
        for (t, extra) in cases {
            let raw = String::from_utf8(settings_cmd(t, &extra))
                .unwrap()
                .replace(r#""ch":"x","#, "");
            assert!(!raw.contains(r#""ch""#));
            let inc = parse_incoming(raw.as_bytes()).unwrap();
            assert_eq!(inc.challenge, None, "{t}");
            assert!(!g.accept(&inc, t0), "{t}");
        }
    }
}
