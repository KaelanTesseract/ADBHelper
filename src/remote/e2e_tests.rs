//! Headless end-to-end check against a real relay (spec §8, §6.4).
//!
//! This test plays the app: it runs the real worker with [`HttpRelay`] and
//! answers commands like `remote_bridge` does. `relay/tests/e2e_phone.mjs`
//! plays the phone with the page's own `crypto.js`. Both talk through files in
//! `ADBHELPER_E2E_DIR`:
//!
//! - `secret` (app): the pairing secret, as in the QR code
//! - `phase1.done` (phone): watch, last Daily, start, stop, activity, `get_settings`
//!   and `set_action` checked
//! - `worker.stopped` (app): the first worker is gone ("PC shut down")
//! - `stale.sent` (phone): commands sent while no worker runs
//! - `done` (phone): the restarted worker dropped them and took fresh ones
//!
//! Run (debug build, so a `http://localhost` relay is allowed):
//! `ADBHELPER_E2E_RELAY=http://localhost:8099/api.php ADBHELPER_E2E_DIR=<dir>
//! cargo test e2e -- --ignored --nocapture`, then start the Node script with
//! the same two variables.

use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

use super::crypto::Secret;
use super::protocol::{
    Ack, ActionInfo, DailyResult, DeviceInfo, LastDailyMessage, ModeStats, RemoteAction,
    RemoteCommand, StateMessage, StepResult, PROTO,
};
use super::relay::HttpRelay;
use super::settings_msg::{
    ActionPatch, ArenaPatch, DiamondDto, EmporiumDto, RoutineDto, SettingsMessage,
};
use super::worker::{AppUpdate, RemoteHandle, WorkerEvent};
use crate::activity::{activity_view, ActivityEvent, BattleOutcome, GameMode, RunActivity};

const PHASE_TIMEOUT: Duration = Duration::from_secs(180);

/// The app side: keeps the state the phone sees and answers commands.
struct FakeApp {
    busy: Option<RemoteAction>,
    activity: RunActivity,
    commands: Vec<(String, RemoteCommand)>,
    /// Arena settings the phone can change with `set_action`.
    arena_attempts: u32,
    arena_claim_free: bool,
    rev: u64,
}

impl FakeApp {
    fn attach(handle: &RemoteHandle) -> FakeApp {
        let app = FakeApp {
            busy: None,
            activity: RunActivity::default(),
            commands: Vec::new(),
            arena_attempts: 5,
            arena_claim_free: false,
            rev: 1,
        };
        let _ = handle.updates.send(AppUpdate::State(app.state()));
        let _ = handle.updates.send(AppUpdate::Settings(app.settings()));
        let _ = handle.updates.send(AppUpdate::LastDaily(last_daily()));
        app
    }

    fn state(&self) -> StateMessage {
        StateMessage {
            t: "state".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: PROTO,
            ch: String::new(),
            device: DeviceInfo {
                connected: true,
                name: "127.0.0.1:16384".into(),
            },
            busy: self.busy.is_some(),
            action: self.busy.map(|a| a.id().to_string()),
            daily: None,
            actions: RemoteAction::ALL
                .into_iter()
                .map(|a| ActionInfo {
                    id: a.id().into(),
                    label: a.action().label().into(),
                })
                .collect(),
            activity: activity_view(&self.activity),
            acks: Vec::new(),
        }
    }

    fn settings(&self) -> SettingsMessage {
        let mut actions = serde_json::Map::new();
        actions.insert(
            "arena".into(),
            serde_json::json!({
                "attempts": self.arena_attempts,
                "claim_free": self.arena_claim_free,
            }),
        );
        SettingsMessage {
            t: "settings".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: PROTO,
            rev: self.rev,
            busy: self.busy.is_some(),
            actions,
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

    fn answer(&mut self, handle: &RemoteHandle, id: [u8; 16], dev: String, cmd: RemoteCommand) {
        eprintln!("[app] command from {dev}: {cmd:?}");
        self.commands.push((dev.clone(), cmd.clone()));
        let result = match cmd {
            RemoteCommand::Start(action) if self.busy.is_none() => {
                self.busy = Some(action);
                // One battle in the started mode, as the run thread would report.
                let mode = match action {
                    RemoteAction::Arena => GameMode::Arena,
                    _ => GameMode::AfkStages,
                };
                self.activity.start(mode, Instant::now());
                self.activity.apply(ActivityEvent::ModeEntered(mode));
                self.activity.apply(ActivityEvent::BattleStarted(mode));
                self.activity
                    .apply(ActivityEvent::BattleFinished(mode, BattleOutcome::Won));
                Ok(())
            }
            RemoteCommand::Start(_) => Err("Another action is running.".to_string()),
            RemoteCommand::Stop if self.busy.is_some() => {
                self.busy = None;
                self.activity.finish(Instant::now());
                Ok(())
            }
            RemoteCommand::Stop => Err("Nothing is running.".to_string()),
            RemoteCommand::SetAction(ActionPatch::Arena(arena)) if self.busy.is_none() => {
                self.arena_attempts = arena.attempts;
                self.arena_claim_free = arena.claim_free;
                self.rev += 1;
                let _ = handle.updates.send(AppUpdate::Settings(self.settings()));
                Ok(())
            }
            RemoteCommand::SetAction(_) => Err("Not supported by the test app.".to_string()),
            _ => return,
        };
        let (ok, msg) = match result {
            Ok(()) => (true, String::new()),
            Err(error) => (false, error),
        };
        let _ = handle.updates.send(AppUpdate::Ack(Ack {
            id: URL_SAFE_NO_PAD.encode(id),
            ok,
            msg,
        }));
        let _ = handle.updates.send(AppUpdate::State(self.state()));
    }

    /// Pumps worker events until `marker` exists.
    fn run_until(&mut self, handle: &RemoteHandle, marker: &Path) {
        let deadline = Instant::now() + PHASE_TIMEOUT;
        while !marker.exists() {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {marker:?}"
            );
            match handle.events.recv_timeout(Duration::from_millis(200)) {
                Ok(WorkerEvent::Command { id, dev, command }) => {
                    self.answer(handle, id, dev, command);
                }
                Ok(WorkerEvent::Status(status)) => eprintln!("[app] status {status:?}"),
                Ok(event @ WorkerEvent::SettingsTooLarge { .. }) => eprintln!("[app] {event:?}"),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => panic!("worker thread ended"),
            }
        }
    }
}

fn last_daily() -> LastDailyMessage {
    LastDailyMessage {
        t: "last_daily".into(),
        s: String::new(),
        q: 0,
        time: 0,
        ver: String::new(),
        proto: PROTO,
        result: Some(DailyResult {
            finished: "2026-12-07 08:00".into(),
            stopped: false,
            steps: vec![StepResult {
                label: "Arena".into(),
                ok: true,
                error: None,
            }],
            stats: vec![ModeStats {
                mode: "Arena".into(),
                attempts: 5,
                cleared: 0,
                wins: 4,
                losses: 1,
            }],
        }),
    }
}

fn wait_for(marker: &Path) {
    let deadline = Instant::now() + PHASE_TIMEOUT;
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {marker:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn worker(url: &str, secret: &str) -> RemoteHandle {
    let secret = Secret::from_b64(secret).expect("own secret");
    RemoteHandle::start(secret, Box::new(HttpRelay::new(url)), || {})
}

#[test]
#[ignore = "needs a local relay: set ADBHELPER_E2E_RELAY and ADBHELPER_E2E_DIR"]
fn phone_controls_the_worker_through_a_real_relay() {
    let Ok(url) = std::env::var("ADBHELPER_E2E_RELAY") else {
        eprintln!("ADBHELPER_E2E_RELAY not set, skipped");
        return;
    };
    let dir = PathBuf::from(std::env::var("ADBHELPER_E2E_DIR").expect("ADBHELPER_E2E_DIR"));
    std::fs::create_dir_all(&dir).expect("e2e dir");
    for name in [
        "secret",
        "phase1.done",
        "worker.stopped",
        "stale.sent",
        "done",
    ] {
        let _ = std::fs::remove_file(dir.join(name));
    }

    let secret = Secret::generate().to_b64();
    let first = worker(&url, &secret);
    let mut app = FakeApp::attach(&first);
    let tmp = dir.join("secret.tmp");
    std::fs::write(&tmp, &secret).expect("write secret");
    std::fs::rename(&tmp, dir.join("secret")).expect("publish secret");
    eprintln!("[app] worker 1 running, secret written");

    app.run_until(&first, &dir.join("phase1.done"));
    assert_eq!(
        app.commands,
        vec![
            (
                "7F3A".to_string(),
                RemoteCommand::Start(RemoteAction::Arena)
            ),
            ("7F3A".to_string(), RemoteCommand::Stop),
            (
                "7F3A".to_string(),
                RemoteCommand::SetAction(ActionPatch::Arena(ArenaPatch {
                    attempts: 4,
                    claim_free: true,
                })),
            ),
        ]
    );
    assert_eq!((app.arena_attempts, app.arena_claim_free), (4, true));

    // "PC shut down": stop the worker and let a request in flight finish.
    first.stop();
    std::thread::sleep(Duration::from_secs(2));
    std::fs::write(dir.join("worker.stopped"), "").expect("marker");
    eprintln!("[app] worker 1 stopped");
    wait_for(&dir.join("stale.sent"));

    // "PC restarted": same secret, new session and new challenges.
    let second = worker(&url, &secret);
    let mut app = FakeApp::attach(&second);
    eprintln!("[app] worker 2 running");
    app.run_until(&second, &dir.join("done"));
    // The stale commands (dream_realm start, stop) and the old session's
    // arena start/stop still in the relay were dropped; only the fresh pair ran.
    assert_eq!(
        app.commands,
        vec![
            (
                "7F3A".to_string(),
                RemoteCommand::Start(RemoteAction::AfkStages)
            ),
            ("7F3A".to_string(), RemoteCommand::Stop),
        ]
    );
    second.stop();
    eprintln!("[app] e2e passed");
}
