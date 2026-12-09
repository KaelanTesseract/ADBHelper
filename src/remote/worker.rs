//! The remote worker (spec §8.3, §8.6): polls `to-pc`, forwards valid
//! commands to the app and publishes state to `to-phone` while a phone watches.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};

use super::crypto::{Direction, Keys, Secret};
use super::protocol::{
    fit_state, parse_incoming, Ack, LastDailyMessage, RemoteCommand, ReplayGuard, StateMessage,
    MAX_OUTGOING_PLAINTEXT, PROTO,
};
use super::relay::{GetReply, PollHint, Relay, RelayError};
use super::settings_msg::SettingsMessage;

/// How long a `watch` keeps the PC publishing.
const WATCH_WINDOW: Duration = Duration::from_secs(60);
/// Changed state goes out at most this often.
const MIN_STATE_INTERVAL: Duration = Duration::from_secs(1);
/// Unchanged state is repeated this often while watched (carries the challenge).
const HEARTBEAT: Duration = Duration::from_secs(10);
/// Pending acks kept for the next message; older ones are stale anyway.
const MAX_PENDING_ACKS: usize = 20;
const BACKOFF_START: Duration = Duration::from_secs(2);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// Upper bound for a relay's `Retry-After`, so a bad header cannot stall the worker.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(300);
/// A `get` returns at most this many messages; a full page means more are waiting.
const GET_PAGE: usize = 50;
/// Granularity of the stop check while sleeping.
const SLEEP_SLICE: Duration = Duration::from_millis(100);
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteStatus {
    Connecting,
    Ok {
        phone_seen: Option<(String, Instant)>,
    },
    Backoff {
        until: Instant,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkerEvent {
    Command {
        id: [u8; 16],
        dev: String,
        command: RemoteCommand,
    },
    Status(RemoteStatus),
    /// A settings message did not fit into one relay message and was not
    /// sent; reported once until a settings message fits again.
    SettingsTooLarge {
        bytes: usize,
        limit: usize,
    },
}

/// What the app sends to the worker.
#[derive(Clone, Debug)]
pub enum AppUpdate {
    State(StateMessage),
    Ack(Ack),
    LastDaily(LastDailyMessage),
    Settings(SettingsMessage),
}

/// Everything the worker keeps between poll cycles.
pub struct WorkerState {
    keys: Keys,
    guard: ReplayGuard,
    events: Sender<WorkerEvent>,
    updates: Receiver<AppUpdate>,
    wake: Box<dyn Fn() + Send>,
    /// Cursor for `to-pc`.
    after: u64,
    session: String,
    q: u64,
    poll: PollHint,
    failures: u32,
    connected: bool,
    watch_until: Option<Instant>,
    phone_seen: Option<(String, Instant)>,
    latest: Option<StateMessage>,
    dirty: bool,
    last_put: Option<Instant>,
    /// A `watch` arrived that is still to be answered with a state.
    watch_pending: bool,
    acks: Vec<Ack>,
    last_daily: Option<LastDailyMessage>,
    last_daily_wanted: bool,
    /// Latest settings the app sent; `s`, `q` and `time` are set when published.
    settings: Option<SettingsMessage>,
    /// The phone wants the settings and they were not published yet.
    settings_wanted: bool,
    /// An oversized settings message was reported; cleared when one fits.
    settings_too_large_reported: bool,
    more_waiting: bool,
}

impl WorkerState {
    pub fn new(
        secret: &Secret,
        events: Sender<WorkerEvent>,
        updates: Receiver<AppUpdate>,
        wake: Box<dyn Fn() + Send>,
    ) -> Self {
        Self {
            keys: Keys::derive(secret),
            guard: ReplayGuard::new(),
            events,
            updates,
            wake,
            after: 0,
            session: new_session_id(),
            q: 0,
            poll: PollHint::default(),
            failures: 0,
            connected: false,
            watch_until: None,
            phone_seen: None,
            latest: None,
            dirty: false,
            last_put: None,
            watch_pending: false,
            acks: Vec::new(),
            last_daily: None,
            last_daily_wanted: false,
            settings: None,
            settings_wanted: false,
            settings_too_large_reported: false,
            more_waiting: false,
        }
    }
}

fn new_session_id() -> String {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system random source");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// One poll cycle: read `to-pc`, handle commands, publish if watched.
/// Returns how long to sleep before the next cycle.
pub fn run_once(state: &mut WorkerState, relay: &mut dyn Relay, now: Instant) -> Duration {
    state.drain_updates(now);
    state.guard.rotate_if_due(now);
    match state.cycle(relay, now) {
        Ok(()) => {
            state.failures = 0;
            if state.is_watched(now) || state.more_waiting {
                state.poll.active
            } else {
                state.poll.idle
            }
        }
        Err(error) => state.back_off(error, now),
    }
}

impl WorkerState {
    fn drain_updates(&mut self, now: Instant) {
        while let Ok(update) = self.updates.try_recv() {
            match update {
                AppUpdate::State(message) => {
                    self.latest = Some(message);
                    self.dirty = true;
                }
                AppUpdate::Ack(ack) => {
                    self.acks.push(ack);
                    if self.acks.len() > MAX_PENDING_ACKS {
                        self.acks.drain(..self.acks.len() - MAX_PENDING_ACKS);
                    }
                    self.dirty = true;
                }
                AppUpdate::LastDaily(message) => self.last_daily = Some(message),
                AppUpdate::Settings(message) => {
                    let newer = self
                        .settings
                        .as_ref()
                        .is_none_or(|old| message.rev > old.rev);
                    self.settings = Some(message);
                    if newer && self.is_watched(now) {
                        self.settings_wanted = true;
                    }
                }
            }
        }
    }

    fn is_watched(&self, now: Instant) -> bool {
        self.watch_until.is_some_and(|until| now < until)
    }

    fn emit(&self, event: WorkerEvent) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn cycle(&mut self, relay: &mut dyn Relay, now: Instant) -> Result<(), RelayError> {
        let reply = relay.get(&self.keys.box_to_pc, self.after)?;
        self.poll = PollHint::clamped(reply.poll.idle, reply.poll.active);
        self.more_waiting = reply.msgs.len() >= GET_PAGE;
        if !self.connected {
            self.connected = true;
            self.emit(WorkerEvent::Status(RemoteStatus::Ok {
                phone_seen: self.phone_seen.clone(),
            }));
        }
        let newest = reply.msgs.iter().map(|(id, _)| *id).max().unwrap_or(0);
        // Forged or broken blobs are skipped, but the cursor still moves past them.
        // A full page may end before `last`: then continue after the page only.
        let next = if self.more_waiting {
            newest
        } else {
            newest.max(reply.last)
        };
        self.after = self.after.max(next);
        for (_, blob) in &reply.msgs {
            self.handle_blob(blob, now);
        }
        self.publish(relay, now)
    }

    fn handle_blob(&mut self, blob: &str, now: Instant) {
        let Some(plain) = self.keys.open(Direction::ToPc, blob) else {
            return;
        };
        let Some(incoming) = parse_incoming(&plain) else {
            return;
        };
        if !self.guard.accept(&incoming, now) {
            return;
        }
        self.phone_seen = Some((incoming.dev.clone(), now));
        self.emit(WorkerEvent::Status(RemoteStatus::Ok {
            phone_seen: self.phone_seen.clone(),
        }));
        match incoming.command {
            RemoteCommand::Watch => {
                if !self.is_watched(now) {
                    // A new watch window starts with the settings.
                    self.settings_wanted = true;
                }
                self.watch_until = Some(now + WATCH_WINDOW);
                self.watch_pending = true;
            }
            RemoteCommand::LastDaily => self.last_daily_wanted = true,
            RemoteCommand::GetSettings => self.settings_wanted = true,
            command @ (RemoteCommand::Start(_)
            | RemoteCommand::Stop
            | RemoteCommand::SetAction(_)
            | RemoteCommand::SetDaily(_)
            | RemoteCommand::SetRoutine { .. }
            | RemoteCommand::DeleteRoutine(_)
            | RemoteCommand::StartRoutine(_)) => {
                self.emit(WorkerEvent::Command {
                    id: incoming.id,
                    dev: incoming.dev,
                    command,
                });
            }
        }
    }

    fn publish(&mut self, relay: &mut dyn Relay, now: Instant) -> Result<(), RelayError> {
        if self.last_daily_wanted {
            // Without a Daily in this session the phone gets `result: None`.
            let message = LastDailyMessage {
                t: "last_daily".into(),
                s: self.session.clone(),
                q: self.q,
                time: unix_millis(),
                ver: VERSION.into(),
                proto: PROTO,
                result: self.last_daily.as_ref().and_then(|m| m.result.clone()),
            };
            let json = serde_json::to_vec(&message).expect("serializable");
            relay.put(
                &self.keys.box_to_phone,
                &self.keys.seal(Direction::ToPhone, &json),
            )?;
            self.q += 1;
            self.last_daily_wanted = false;
        }

        // Without settings from the app nothing is sent; they follow on arrival.
        if self.settings_wanted {
            if let Some(settings) = &self.settings {
                let message = SettingsMessage {
                    t: "settings".into(),
                    s: self.session.clone(),
                    q: self.q,
                    time: unix_millis(),
                    ver: VERSION.into(),
                    proto: PROTO,
                    ..settings.clone()
                };
                let json = serde_json::to_vec(&message).expect("serializable");
                if json.len() <= MAX_OUTGOING_PLAINTEXT {
                    relay.put(
                        &self.keys.box_to_phone,
                        &self.keys.seal(Direction::ToPhone, &json),
                    )?;
                    self.q += 1;
                    self.settings_too_large_reported = false;
                } else if !self.settings_too_large_reported {
                    self.settings_too_large_reported = true;
                    self.emit(WorkerEvent::SettingsTooLarge {
                        bytes: json.len(),
                        limit: MAX_OUTGOING_PLAINTEXT,
                    });
                }
                self.settings_wanted = false;
            }
        }

        if !self.is_watched(now) {
            // Nobody waits for these any more.
            self.watch_pending = false;
            self.acks.clear();
            return Ok(());
        }
        let Some(latest) = &self.latest else {
            return Ok(());
        };
        let since_put = self.last_put.map(|at| now.saturating_duration_since(at));
        let due = self.watch_pending
            || match since_put {
                None => true,
                Some(since) => (self.dirty && since >= MIN_STATE_INTERVAL) || since >= HEARTBEAT,
            };
        if !due {
            return Ok(());
        }

        let mut message = StateMessage {
            t: "state".into(),
            s: self.session.clone(),
            q: self.q,
            time: unix_millis(),
            ver: VERSION.into(),
            proto: PROTO,
            ch: self.guard.current().to_string(),
            acks: self.acks.clone(),
            ..latest.clone()
        };
        fit_state(&mut message, MAX_OUTGOING_PLAINTEXT);
        let json = serde_json::to_vec(&message).expect("serializable");
        relay.put(
            &self.keys.box_to_phone,
            &self.keys.seal(Direction::ToPhone, &json),
        )?;
        // Counted per stored message, so a retry never reuses a `q`.
        self.q += 1;
        self.last_put = Some(now);
        self.dirty = false;
        self.watch_pending = false;
        self.acks.clear();
        Ok(())
    }

    fn back_off(&mut self, error: RelayError, now: Instant) -> Duration {
        self.failures = self.failures.saturating_add(1);
        self.connected = false;
        let exponent = (self.failures - 1).min(6);
        let mut wait = (BACKOFF_START * 2u32.pow(exponent)).min(BACKOFF_MAX);
        if let RelayError::RateLimited(at_least) | RelayError::Unavailable(at_least) = &error {
            wait = wait.max((*at_least).min(MAX_RETRY_AFTER));
        }
        self.emit(WorkerEvent::Status(RemoteStatus::Backoff {
            until: now + wait,
            reason: error.to_string(),
        }));
        wait
    }
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The running worker thread, owned by the app.
///
/// `stop` (or dropping the handle) sets a flag the thread checks every 100 ms
/// and before every request; the thread is detached, so stopping never waits
/// for a request in flight.
pub struct RemoteHandle {
    pub events: Receiver<WorkerEvent>,
    pub updates: Sender<AppUpdate>,
    stop: Arc<AtomicBool>,
}

impl RemoteHandle {
    pub fn start(
        secret: Secret,
        relay: Box<dyn Relay>,
        wake: impl Fn() + Send + 'static,
    ) -> RemoteHandle {
        let (event_tx, events) = std::sync::mpsc::channel();
        let (updates, update_rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut state = WorkerState::new(&secret, event_tx, update_rx, Box::new(wake));
        let mut relay = Stoppable {
            inner: relay,
            stop: stop.clone(),
        };
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("remote-worker".into())
            .spawn(move || {
                state.emit(WorkerEvent::Status(RemoteStatus::Connecting));
                while !flag.load(Ordering::SeqCst) {
                    let wait = run_once(&mut state, &mut relay, Instant::now());
                    sleep_unless_stopped(wait, &flag);
                }
            })
            .expect("spawn remote worker");
        RemoteHandle {
            events,
            updates,
            stop,
        }
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// A handle without a thread, for app tests: the test plays the worker
    /// with the returned event sender and update receiver.
    #[cfg(test)]
    pub fn detached() -> (RemoteHandle, Sender<WorkerEvent>, Receiver<AppUpdate>) {
        let (event_tx, events) = std::sync::mpsc::channel();
        let (updates, update_rx) = std::sync::mpsc::channel();
        let handle = RemoteHandle {
            events,
            updates,
            stop: Arc::new(AtomicBool::new(false)),
        };
        (handle, event_tx, update_rx)
    }
}

impl Drop for RemoteHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn sleep_unless_stopped(wait: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + wait;
    while !stop.load(Ordering::SeqCst) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        std::thread::sleep(left.min(SLEEP_SLICE));
    }
}

/// Refuses every request once the worker is stopped, also mid-cycle.
struct Stoppable {
    inner: Box<dyn Relay>,
    stop: Arc<AtomicBool>,
}

impl Stoppable {
    fn check(&self) -> Result<(), RelayError> {
        if self.stop.load(Ordering::SeqCst) {
            Err(RelayError::Other("stopped".into()))
        } else {
            Ok(())
        }
    }
}

impl Relay for Stoppable {
    fn get(&mut self, box_id: &str, after: u64) -> Result<GetReply, RelayError> {
        self.check()?;
        self.inner.get(box_id, after)
    }

    fn put(&mut self, box_id: &str, blob: &str) -> Result<(), RelayError> {
        self.check()?;
        self.inner.put(box_id, blob)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityCard, ActivityMetric, ActivityView};
    use crate::remote::protocol::{ActionInfo, DailyResult, DeviceInfo, RemoteAction};
    use std::collections::{HashMap, VecDeque};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Shared {
        boxes: HashMap<String, Vec<(u64, String)>>,
        next_id: u64,
        errors: VecDeque<RelayError>,
        poll: Option<PollHint>,
        gets: Vec<(String, u64)>,
        puts: Vec<(String, String)>,
    }

    impl Shared {
        fn insert(&mut self, box_id: &str, blob: String) {
            self.next_id += 1;
            let id = self.next_id;
            self.boxes
                .entry(box_id.to_string())
                .or_default()
                .push((id, blob));
        }
    }

    /// In-memory relay with the same `get`/`put` semantics as `api.php`.
    #[derive(Default)]
    struct FakeRelay {
        shared: Arc<Mutex<Shared>>,
        request_seen: Option<Sender<()>>,
        dropped: Option<Sender<()>>,
    }

    impl Drop for FakeRelay {
        fn drop(&mut self) {
            if let Some(tx) = &self.dropped {
                let _ = tx.send(());
            }
        }
    }

    impl Relay for FakeRelay {
        fn get(&mut self, box_id: &str, after: u64) -> Result<GetReply, RelayError> {
            if let Some(tx) = &self.request_seen {
                let _ = tx.send(());
            }
            let mut shared = self.shared.lock().unwrap();
            shared.gets.push((box_id.to_string(), after));
            if let Some(error) = shared.errors.pop_front() {
                return Err(error);
            }
            let pending: Vec<(u64, String)> = shared
                .boxes
                .get(box_id)
                .map(|m| m.iter().filter(|(id, _)| *id > after).cloned().collect())
                .unwrap_or_default();
            // Like api.php: at most 50 per page, `last` is the newest id in the box.
            let last = pending.last().map_or(after, |(id, _)| *id);
            let msgs = pending.into_iter().take(GET_PAGE).collect();
            Ok(GetReply {
                msgs,
                last,
                poll: shared.poll.unwrap_or_default(),
            })
        }

        fn put(&mut self, box_id: &str, blob: &str) -> Result<(), RelayError> {
            if let Some(tx) = &self.request_seen {
                let _ = tx.send(());
            }
            let mut shared = self.shared.lock().unwrap();
            shared.puts.push((box_id.to_string(), blob.to_string()));
            shared.insert(box_id, blob.to_string());
            Ok(())
        }
    }

    struct Harness {
        state: WorkerState,
        relay: FakeRelay,
        keys: Keys,
        events: Receiver<WorkerEvent>,
        updates: Sender<AppUpdate>,
        wakes: Arc<AtomicUsize>,
        t0: Instant,
    }

    fn harness() -> Harness {
        let secret = Secret::generate();
        let keys = Keys::derive(&secret);
        let (event_tx, events) = channel();
        let (updates, update_rx) = channel();
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        let state = WorkerState::new(
            &secret,
            event_tx,
            update_rx,
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        );
        Harness {
            state,
            relay: FakeRelay::default(),
            keys,
            events,
            updates,
            wakes,
            t0: Instant::now(),
        }
    }

    fn state_message(busy: bool) -> StateMessage {
        StateMessage {
            t: "state".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: 0,
            ch: String::new(),
            device: DeviceInfo {
                connected: true,
                name: "127.0.0.1:16384".into(),
            },
            busy,
            action: None,
            daily: None,
            actions: vec![ActionInfo {
                id: "daily".into(),
                label: "Daily".into(),
            }],
            activity: activity(Vec::new()),
            acks: Vec::new(),
        }
    }

    fn activity(cards: Vec<ActivityCard>) -> ActivityView {
        ActivityView {
            header: "LAST GAME MODE".into(),
            mode: "No mode started yet".into(),
            mode_is_label: false,
            sub: None,
            cards,
        }
    }

    fn mode_card(n: u64) -> ActivityCard {
        ActivityCard {
            label: format!("Mode {n} {}", "y".repeat(200)),
            active: false,
            metrics: vec![ActivityMetric {
                label: "ATTEMPTS".into(),
                value: n.to_string(),
            }],
            note: None,
            order: n,
        }
    }

    impl Harness {
        fn at(&self, secs: u64) -> Instant {
            self.t0 + Duration::from_secs(secs)
        }

        fn run(&mut self, secs: u64) -> Duration {
            let now = self.at(secs);
            run_once(&mut self.state, &mut self.relay, now)
        }

        fn phone_sends(&self, json: &str) {
            let blob = self.keys.seal(Direction::ToPc, json.as_bytes());
            self.relay
                .shared
                .lock()
                .unwrap()
                .insert(&self.keys.box_to_pc, blob);
        }

        fn insert_raw(&self, blob: String) {
            self.relay
                .shared
                .lock()
                .unwrap()
                .insert(&self.keys.box_to_pc, blob);
        }

        fn watch(&self) {
            self.phone_sends(r#"{"t":"watch","dev":"7F3A"}"#);
        }

        /// Decrypted messages the PC put to `to-phone`, in order.
        fn published(&self) -> Vec<serde_json::Value> {
            self.relay
                .shared
                .lock()
                .unwrap()
                .puts
                .iter()
                .filter(|(b, _)| *b == self.keys.box_to_phone)
                .map(|(_, blob)| {
                    let plain = self.keys.open(Direction::ToPhone, blob).expect("opens");
                    serde_json::from_slice(&plain).unwrap()
                })
                .collect()
        }

        fn commands(&self) -> Vec<(String, RemoteCommand)> {
            self.events
                .try_iter()
                .filter_map(|e| match e {
                    WorkerEvent::Command { dev, command, .. } => Some((dev, command)),
                    WorkerEvent::Status(_) | WorkerEvent::SettingsTooLarge { .. } => None,
                })
                .collect()
        }

        fn statuses(&self) -> Vec<RemoteStatus> {
            self.events
                .try_iter()
                .filter_map(|e| match e {
                    WorkerEvent::Status(s) => Some(s),
                    WorkerEvent::Command { .. } | WorkerEvent::SettingsTooLarge { .. } => None,
                })
                .collect()
        }

        fn fail_next(&self, errors: impl IntoIterator<Item = RelayError>) {
            self.relay.shared.lock().unwrap().errors.extend(errors);
        }
    }

    fn start_json(id: u8, ch: &str) -> String {
        format!(
            r#"{{"t":"start","id":"{}","ch":"{ch}","dev":"7F3A","a":"daily"}}"#,
            URL_SAFE_NO_PAD.encode([id; 16])
        )
    }

    /// Watches once and returns the challenge from the published state.
    fn current_challenge(h: &mut Harness, secs: u64) -> String {
        h.updates
            .send(AppUpdate::State(state_message(false)))
            .unwrap();
        h.watch();
        h.run(secs);
        let published = h.published();
        published.last().expect("state published")["ch"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn delivers_valid_command_and_wakes_app() {
        let mut h = harness();
        let ch = current_challenge(&mut h, 0);
        let wakes_before = h.wakes.load(Ordering::SeqCst);
        h.phone_sends(&start_json(1, &ch));
        h.run(1);
        assert_eq!(
            h.commands(),
            vec![(
                "7F3A".to_string(),
                RemoteCommand::Start(RemoteAction::Daily)
            )]
        );
        assert!(h.wakes.load(Ordering::SeqCst) > wakes_before);
    }

    #[test]
    fn replayed_command_is_forwarded_once() {
        let mut h = harness();
        let ch = current_challenge(&mut h, 0);
        h.phone_sends(&start_json(1, &ch));
        h.phone_sends(&start_json(1, &ch));
        h.run(1);
        assert_eq!(h.commands().len(), 1);
    }

    #[test]
    fn command_without_valid_challenge_is_dropped() {
        let mut h = harness();
        current_challenge(&mut h, 0);
        h.phone_sends(&start_json(1, "not-the-challenge"));
        h.run(1);
        assert!(h.commands().is_empty());
    }

    #[test]
    fn drops_forged_blob_silently() {
        let mut h = harness();
        let other = Keys::derive(&Secret::generate());
        h.insert_raw("AAAA".into());
        h.insert_raw(other.seal(Direction::ToPc, br#"{"t":"stop","dev":"7F3A"}"#));
        // Right key, wrong direction.
        h.insert_raw(
            h.keys
                .seal(Direction::ToPhone, br#"{"t":"watch","dev":"7F3A"}"#),
        );
        h.run(0);
        assert!(h.commands().is_empty());
        assert!(h.published().is_empty());
        // The cursor moved past the forged blobs.
        h.run(15);
        let gets = h.relay.shared.lock().unwrap().gets.clone();
        assert_eq!(gets[0], (h.keys.box_to_pc.clone(), 0));
        assert_eq!(gets[1], (h.keys.box_to_pc.clone(), 3));
    }

    #[test]
    fn publishes_only_while_watched() {
        let mut h = harness();
        h.updates
            .send(AppUpdate::State(state_message(false)))
            .unwrap();
        h.run(0);
        assert!(h.published().is_empty(), "nobody watches yet");

        h.watch();
        h.run(1);
        assert_eq!(h.published().len(), 1);

        // Unchanged state: no message before the heartbeat is due.
        h.run(5);
        assert_eq!(h.published().len(), 1);
        h.run(11);
        assert_eq!(h.published().len(), 2, "heartbeat after 10 s");

        // Changed state goes out, at most once per second.
        h.updates
            .send(AppUpdate::State(state_message(true)))
            .unwrap();
        h.run(12);
        assert_eq!(h.published().len(), 3);
        h.updates
            .send(AppUpdate::State(state_message(false)))
            .unwrap();
        h.run(12);
        assert_eq!(h.published().len(), 3, "rate limited");
        h.run(13);
        assert_eq!(h.published().len(), 4);

        // 60 s after the last watch: silence, even when the state changes.
        h.run(61);
        let count = h.published().len();
        h.updates
            .send(AppUpdate::State(state_message(true)))
            .unwrap();
        h.run(62);
        h.run(80);
        assert_eq!(h.published().len(), count);

        let published = h.published();
        let qs: Vec<u64> = published.iter().map(|m| m["q"].as_u64().unwrap()).collect();
        assert!(qs.windows(2).all(|w| w[1] > w[0]), "q increases: {qs:?}");
        let s = published[0]["s"].as_str().unwrap();
        assert!(!s.is_empty());
        assert!(published.iter().all(|m| m["s"] == s));
        assert_eq!(published[0]["ver"], VERSION);
        assert_eq!(published[0]["proto"], PROTO);
        assert!(published[0]["time"].as_u64().unwrap() > 0);
    }

    #[test]
    fn watch_is_answered_at_once_with_activity_and_acks() {
        let mut h = harness();
        let mut state = state_message(false);
        state.activity = activity(vec![mode_card(1)]);
        h.updates.send(AppUpdate::State(state)).unwrap();
        h.watch();
        h.run(0);
        assert_eq!(h.published().len(), 1);
        // A second watch within the rate limit is still answered right away,
        // with the ack produced while it was on its way.
        h.watch();
        h.updates
            .send(AppUpdate::Ack(Ack {
                id: "abc".into(),
                ok: true,
                msg: String::new(),
            }))
            .unwrap();
        h.run(0);
        let published = h.published();
        assert_eq!(published.len(), 2);
        assert_eq!(
            published[1]["activity"]["cards"][0]["label"],
            mode_card(1).label
        );
        assert_eq!(
            published[1]["activity"]["cards"][0]["metrics"][0]["value"],
            "1"
        );
        assert!(published[1].get("log").is_none());
        assert!(published[1]["activity"]["cards"][0].get("order").is_none());
        assert_eq!(published[1]["acks"][0]["id"], "abc");

        // Acks are not repeated with the next state.
        h.updates
            .send(AppUpdate::State(state_message(true)))
            .unwrap();
        h.run(2);
        let published = h.published();
        assert_eq!(published.len(), 3);
        assert!(published[2]["acks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn oversized_activity_is_cut_to_one_message() {
        let mut h = harness();
        let mut state = state_message(true);
        state.activity = activity((1..=200).map(mode_card).collect());
        h.updates.send(AppUpdate::State(state)).unwrap();
        h.watch();
        h.run(0);
        let puts: Vec<String> = h
            .relay
            .shared
            .lock()
            .unwrap()
            .puts
            .iter()
            .filter(|(b, _)| *b == h.keys.box_to_phone)
            .map(|(_, blob)| blob.clone())
            .collect();
        assert_eq!(puts.len(), 1);
        let plain = h.keys.open(Direction::ToPhone, &puts[0]).unwrap();
        assert!(plain.len() <= MAX_OUTGOING_PLAINTEXT);
        let published = h.published();
        let cards = published[0]["activity"]["cards"].as_array().unwrap();
        assert!(!cards.is_empty() && cards.len() < 200);
        // The newest cards are kept.
        assert_eq!(cards.last().unwrap()["metrics"][0]["value"], "200");
    }

    #[test]
    fn answers_last_daily_request() {
        let mut h = harness();
        h.phone_sends(r#"{"t":"last_daily","dev":"7F3A"}"#);
        h.run(0);
        let published = h.published();
        assert_eq!(published.len(), 1, "answered even without a Daily");
        assert_eq!(published[0]["t"], "last_daily");
        assert!(published[0]["result"].is_null());
        assert!(!published[0]["s"].as_str().unwrap().is_empty());

        h.updates
            .send(AppUpdate::LastDaily(LastDailyMessage {
                t: "last_daily".into(),
                s: String::new(),
                q: 0,
                time: 0,
                ver: String::new(),
                proto: 0,
                result: Some(DailyResult {
                    finished: "12:30".into(),
                    stopped: false,
                    steps: Vec::new(),
                    stats: Vec::new(),
                }),
            }))
            .unwrap();
        h.phone_sends(r#"{"t":"last_daily","dev":"7F3A"}"#);
        h.run(1);
        let published = h.published();
        assert_eq!(published.len(), 2);
        assert_eq!(published[1]["t"], "last_daily");
        assert_eq!(published[1]["result"]["finished"], "12:30");
        assert!(published[1]["q"].as_u64() > published[0]["q"].as_u64());
        assert!(h.commands().is_empty(), "handled inside the worker");
    }

    fn settings_message(rev: u64) -> SettingsMessage {
        use crate::remote::settings_msg::{DiamondDto, EmporiumDto, RoutineDto};
        SettingsMessage {
            t: "settings".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: 0,
            rev,
            busy: false,
            actions: serde_json::Map::new(),
            daily: RoutineDto {
                steps: Vec::new(),
                emporium: EmporiumDto {
                    diamonds: 0,
                    pal_coins: 0,
                    dream_fragments: 0,
                    full_price_affinity: false,
                },
                diamond: DiamondDto {
                    purchases: 1,
                    budget: 0,
                },
            },
            routines: Vec::new(),
            catalog: Vec::new(),
        }
    }

    fn settings_published(h: &Harness) -> Vec<serde_json::Value> {
        h.published()
            .into_iter()
            .filter(|m| m["t"] == "settings")
            .collect()
    }

    #[test]
    fn first_watch_publishes_settings_once() {
        let mut h = harness();
        h.updates
            .send(AppUpdate::Settings(settings_message(1)))
            .unwrap();
        h.updates
            .send(AppUpdate::State(state_message(false)))
            .unwrap();
        h.watch();
        h.run(0);
        let sent = settings_published(&h);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["rev"], 1);
        assert!(!sent[0]["s"].as_str().unwrap().is_empty());
        assert!(sent[0]["time"].as_u64().unwrap() > 0);
        h.watch();
        h.run(5);
        assert_eq!(settings_published(&h).len(), 1, "same window");
        h.run(100);
        h.watch();
        h.run(101);
        assert_eq!(settings_published(&h).len(), 2, "new window");
        let qs: Vec<u64> = h
            .published()
            .iter()
            .map(|m| m["q"].as_u64().unwrap())
            .collect();
        assert!(qs.windows(2).all(|w| w[0] < w[1]), "q rises: {qs:?}");
    }

    #[test]
    fn watch_before_app_settings_publishes_on_arrival() {
        let mut h = harness();
        h.watch();
        h.run(0);
        assert!(settings_published(&h).is_empty());
        h.updates
            .send(AppUpdate::Settings(settings_message(1)))
            .unwrap();
        h.run(1);
        assert_eq!(settings_published(&h).len(), 1);
        h.run(2);
        assert_eq!(settings_published(&h).len(), 1, "only once");
    }

    #[test]
    fn oversized_settings_are_reported_once() {
        let mut h = harness();
        let mut big = settings_message(1);
        big.catalog = (0..4000)
            .map(|n| crate::remote::settings_msg::CatalogEntry {
                id: format!("step_{n}"),
                label: "x".repeat(40),
                category: String::new(),
                custom: false,
            })
            .collect();
        h.updates.send(AppUpdate::Settings(big.clone())).unwrap();
        h.watch();
        h.run(0);
        big.rev = 2;
        h.updates.send(AppUpdate::Settings(big)).unwrap();
        h.run(1);
        assert!(settings_published(&h).is_empty());
        let reports: Vec<WorkerEvent> = h
            .events
            .try_iter()
            .filter(|e| matches!(e, WorkerEvent::SettingsTooLarge { .. }))
            .collect();
        assert_eq!(reports.len(), 1, "{reports:?}");
        let WorkerEvent::SettingsTooLarge { bytes, limit } = reports[0] else {
            unreachable!()
        };
        assert!(bytes > limit);
        assert_eq!(limit, MAX_OUTGOING_PLAINTEXT);
    }

    #[test]
    fn get_settings_publishes_one() {
        let mut h = harness();
        h.updates
            .send(AppUpdate::Settings(settings_message(1)))
            .unwrap();
        h.phone_sends(r#"{"t":"get_settings","dev":"7F3A"}"#);
        h.run(0);
        assert_eq!(settings_published(&h).len(), 1);
        h.phone_sends(r#"{"t":"get_settings","dev":"7F3A"}"#);
        h.run(1);
        assert_eq!(settings_published(&h).len(), 2);
        assert!(h.commands().is_empty(), "handled inside the worker");
    }

    #[test]
    fn new_rev_publishes_only_while_watched() {
        let mut h = harness();
        h.updates
            .send(AppUpdate::Settings(settings_message(1)))
            .unwrap();
        h.run(0);
        h.updates
            .send(AppUpdate::Settings(settings_message(2)))
            .unwrap();
        h.run(1);
        assert!(settings_published(&h).is_empty(), "unwatched");

        h.watch();
        h.run(2);
        assert_eq!(settings_published(&h).len(), 1);
        h.updates
            .send(AppUpdate::Settings(settings_message(3)))
            .unwrap();
        h.run(3);
        let sent = settings_published(&h);
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1]["rev"], 3);
        h.updates
            .send(AppUpdate::Settings(settings_message(3)))
            .unwrap();
        h.run(4);
        assert_eq!(settings_published(&h).len(), 2, "same rev");
    }

    #[test]
    fn settings_commands_are_forwarded() {
        let mut h = harness();
        let ch = current_challenge(&mut h, 0);
        let id = URL_SAFE_NO_PAD.encode([9u8; 16]);
        let v = r#"{"name":"Mine","steps":["afk_rewards"],"emporium":{"diamonds":1,"pal_coins":2,"dream_fragments":3,"full_price_affinity":false},"diamond":{"purchases":1,"budget":50}}"#;
        h.phone_sends(&format!(
            r#"{{"t":"set_routine","id":"{id}","ch":"{ch}","dev":"7F3A","v":{v}}}"#
        ));
        h.run(1);
        let commands = h.commands();
        assert_eq!(commands.len(), 1);
        assert!(matches!(
            commands[0].1,
            RemoteCommand::SetRoutine { id: None, .. }
        ));
    }

    #[test]
    fn full_page_does_not_skip_messages() {
        let mut h = harness();
        let ch = current_challenge(&mut h, 0);
        h.events.try_iter().count();
        for id in 1..=120u8 {
            h.phone_sends(&start_json(id, &ch));
        }
        // Full pages poll again at the active rate until the box is drained.
        assert_eq!(h.run(1), PollHint::default().active);
        assert_eq!(h.run(2), PollHint::default().active);
        h.run(3);
        assert_eq!(h.commands().len(), 120, "every command delivered");
    }

    #[test]
    fn acks_are_dropped_while_unwatched_and_capped() {
        let ack = |i: u32| {
            AppUpdate::Ack(Ack {
                id: format!("ack{i}"),
                ok: true,
                msg: String::new(),
            })
        };
        let mut h = harness();
        h.updates
            .send(AppUpdate::State(state_message(false)))
            .unwrap();
        for i in 0..100 {
            h.updates.send(ack(i)).unwrap();
        }
        h.run(0);
        h.watch();
        h.run(1);
        let published = h.published();
        assert!(
            published[0]["acks"].as_array().unwrap().is_empty(),
            "stale acks dropped"
        );

        for i in 100..200 {
            h.updates.send(ack(i)).unwrap();
        }
        h.run(1); // drained, not yet due (1/s)
        h.run(3);
        let published = h.published();
        let ids: Vec<&str> = published[1]["acks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        let expected: Vec<String> = (180..200).map(|i| format!("ack{i}")).collect();
        assert_eq!(ids, expected, "newest 20 kept");
    }

    #[test]
    fn phone_seen_is_reported() {
        let mut h = harness();
        h.watch();
        h.run(0);
        let seen = h.statuses().into_iter().any(|s| {
            matches!(s, RemoteStatus::Ok { phone_seen: Some((dev, at)) } if dev == "7F3A" && at == h.at(0))
        });
        assert!(seen);
    }

    #[test]
    fn uses_poll_hint_idle_and_active() {
        let mut h = harness();
        h.relay.shared.lock().unwrap().poll = Some(PollHint::clamped(
            Duration::from_secs(20),
            Duration::from_secs(3),
        ));
        assert_eq!(h.run(0), Duration::from_secs(20));
        h.watch();
        assert_eq!(h.run(1), Duration::from_secs(3));
        assert_eq!(h.run(30), Duration::from_secs(3));
        assert_eq!(h.run(62), Duration::from_secs(20));
    }

    #[test]
    fn backs_off_on_503_and_resumes() {
        let mut h = harness();
        h.fail_next(std::iter::repeat_n(
            RelayError::Unavailable(Duration::ZERO),
            7,
        ));
        let waits: Vec<u64> = (0..7).map(|i| h.run(i).as_secs()).collect();
        assert_eq!(waits, vec![2, 4, 8, 16, 32, 60, 60]);
        assert!(h
            .statuses()
            .iter()
            .any(|s| matches!(s, RemoteStatus::Backoff { .. })));

        assert_eq!(h.run(100), PollHint::default().idle);
        assert!(h
            .statuses()
            .iter()
            .any(|s| matches!(s, RemoteStatus::Ok { .. })));

        h.fail_next([RelayError::Other("timeout".into())]);
        assert_eq!(h.run(200), Duration::from_secs(2), "reset after success");
    }

    #[test]
    fn honours_retry_after_on_429() {
        let mut h = harness();
        h.fail_next([
            RelayError::RateLimited(Duration::from_secs(45)),
            RelayError::RateLimited(Duration::from_secs(1)),
        ]);
        assert_eq!(h.run(0), Duration::from_secs(45));
        assert_eq!(
            h.run(45),
            Duration::from_secs(4),
            "backoff wins when larger"
        );
        match h.statuses().first() {
            Some(RemoteStatus::Backoff { until, .. }) => {
                assert_eq!(*until, h.at(45));
            }
            other => panic!("expected backoff status, got {other:?}"),
        }
    }

    #[test]
    fn no_requests_after_stop() {
        let (seen_tx, seen_rx) = channel();
        let (dropped_tx, dropped_rx) = channel();
        let relay = FakeRelay {
            request_seen: Some(seen_tx),
            dropped: Some(dropped_tx),
            shared: Arc::default(),
        };
        let shared = relay.shared.clone();
        let handle = RemoteHandle::start(Secret::generate(), Box::new(relay), || {});
        seen_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("first poll");
        handle.stop();
        // The thread ends and drops the relay without another request.
        assert_eq!(
            dropped_rx.recv_timeout(Duration::from_secs(5)),
            Ok(()),
            "worker thread ended"
        );
        assert_eq!(shared.lock().unwrap().gets.len(), 1);
        assert_eq!(
            seen_rx.recv_timeout(Duration::from_millis(1)),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
