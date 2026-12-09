//! The app side of remote control (spec §8.4–§8.6): runs phone commands
//! through the same paths as the dashboard buttons and feeds the worker with
//! state (including the Activity panel), acks and the last Daily.

use super::*;
use crate::activity::activity_view;
use crate::remote::protocol::{
    Ack, ActionInfo, DailyProgress, DailyResult, DeviceInfo, ModeStats, RemoteAction,
    RemoteCommand, StepResult, PROTO,
};
use crate::remote::worker::{AppUpdate, WorkerEvent};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

/// Changes that only touch the Activity panel go out at most this often.
const ACTIVITY_INTERVAL: Duration = Duration::from_secs(1);

/// Who asked for a stop; the log names the phone.
pub(super) enum StopSource {
    Pc,
    Phone { dev: String },
}

/// How a Daily ended, sent by the run thread.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DailyRun {
    pub(super) steps: Vec<StageAction>,
    /// Index of the last step that was started.
    pub(super) reached: usize,
    /// Steps that failed but did not end the run, with their error.
    pub(super) failed: Vec<(StageAction, String)>,
    /// Why the run ended early, if it did.
    pub(super) error: Option<String>,
    /// Stop was pressed.
    pub(super) stopped: bool,
}

impl PlayerApp {
    /// Takes over a started worker. Its `wake` should be `ctx.request_repaint()`
    /// so `logic` runs (and drains its commands) even while minimized.
    ///
    /// The worker gets the last Daily kept so far; the state follows with the
    /// next `handle_remote`.
    pub(super) fn attach_remote(&mut self, handle: RemoteHandle) {
        let _ = handle.updates.send(AppUpdate::LastDaily(
            self.last_daily
                .clone()
                .unwrap_or_else(|| last_daily_message(None)),
        ));
        self.remote = Some(handle);
        self.remote_status = RemoteStatus::Connecting;
        self.remote_sent_state = None;
        self.remote_sent_at = None;
    }

    /// Stops the worker; nothing is sent any more.
    pub(super) fn detach_remote(&mut self) {
        if let Some(handle) = self.remote.take() {
            handle.stop();
        }
        self.remote_status = RemoteStatus::Connecting;
        self.remote_sent_state = None;
        self.remote_sent_at = None;
    }

    /// Runs the phone's commands and sends the state when it changed. Called
    /// from `logic`, so it also runs while the window is minimized.
    pub(super) fn handle_remote(&mut self) {
        let Some(remote) = &self.remote else {
            return;
        };
        let mut events = Vec::new();
        let mut died = false;
        loop {
            match remote.events.try_recv() {
                Ok(event) => events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    died = true;
                    break;
                }
            }
        }
        for event in events {
            match event {
                WorkerEvent::Status(status) => self.remote_status = status,
                WorkerEvent::Command { id, dev, command } => {
                    if let Some(result) = self.run_remote_command(&dev, command) {
                        self.send_remote(AppUpdate::Ack(ack(id, result)));
                    }
                }
            }
        }
        if died {
            self.remote_worker_died();
            return;
        }
        let state = self.remote_state();
        let now = Instant::now();
        if state_due(
            self.remote_sent_state.as_ref(),
            &state,
            self.remote_sent_at,
            now,
        ) {
            self.send_remote(AppUpdate::State(state.clone()));
            self.remote_sent_state = Some(state);
            self.remote_sent_at = Some(now);
        }
    }

    /// `None` for the commands the worker answers itself.
    fn run_remote_command(
        &mut self,
        dev: &str,
        command: RemoteCommand,
    ) -> Option<Result<(), String>> {
        match command {
            RemoteCommand::Start(action) => Some(self.start_from_phone(dev, action)),
            RemoteCommand::Stop => Some(self.request_stop(StopSource::Phone { dev: dev.into() })),
            RemoteCommand::Watch | RemoteCommand::LastDaily => None,
            // Task 6: the settings commands are applied here later.
            RemoteCommand::GetSettings
            | RemoteCommand::SetAction(_)
            | RemoteCommand::SetDaily(_)
            | RemoteCommand::SetRoutine { .. }
            | RemoteCommand::DeleteRoutine(_)
            | RemoteCommand::StartRoutine(_) => None,
        }
    }

    /// The dashboard's Start with its guards (spec §8.5); refused while an
    /// update is downloaded or installed.
    fn start_from_phone(&mut self, dev: &str, action: RemoteAction) -> Result<(), String> {
        if self.update_installing() {
            return Err(tr!("remote-error-update-running").into());
        }
        let action = action.action();
        self.start_action(action)?;
        self.log(tr!(
            "remote-started-from-phone",
            label = action.label(),
            dev = dev
        ));
        Ok(())
    }

    fn update_installing(&self) -> bool {
        self.update_progress.is_some() || self.installer_progress.is_some() || self.close_for_update
    }

    /// What the phone shows; the worker fills in session, counter, time,
    /// version and challenge.
    pub(super) fn remote_state(&self) -> StateMessage {
        let daily = (self.active_action == Some(StageAction::Daily)).then(|| DailyProgress {
            step: self.daily_step.unwrap_or(0),
            steps: self
                .running_steps()
                .iter()
                .map(|step| step.label().to_string())
                .collect(),
        });
        let action = self.active_action.and_then(|active| {
            RemoteAction::ALL
                .into_iter()
                .find(|remote| remote.action() == active)
                .map(|remote| remote.id().to_string())
        });
        StateMessage {
            t: "state".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: PROTO,
            ch: String::new(),
            device: DeviceInfo {
                connected: self.selected_serial.as_ref().is_some_and(|serial| {
                    self.devices.iter().any(|device| &device.serial == serial)
                }),
                name: self.selected_serial.clone().unwrap_or_default(),
            },
            busy: self.busy,
            action,
            daily,
            actions: RemoteAction::ALL
                .into_iter()
                .map(|remote| ActionInfo {
                    id: remote.id().into(),
                    label: remote.action().label().into(),
                })
                .collect(),
            activity: activity_view(&self.activity),
            acks: Vec::new(),
        }
    }

    /// Stops the running action like the dashboard Stop button.
    pub(super) fn request_stop(&mut self, source: StopSource) -> Result<(), String> {
        let (Some(cancel), Some(action)) = (self.stage_cancel.clone(), self.active_action) else {
            return Err(tr!("remote-error-not-running").into());
        };
        cancel.store(true, Ordering::Relaxed);
        self.log(match source {
            StopSource::Pc => tr!(
                "app-dashboard-stop-requested-for-label",
                label = self
                    .running_routine
                    .and_then(|id| self.custom_routines.get(id))
                    .map_or(action.label(), |custom| custom.name.as_str())
            ),
            StopSource::Phone { dev } => tr!("remote-stop-from-phone", dev = dev),
        });
        Ok(())
    }

    /// Keeps the result of a finished Daily for the phone's "Last Daily".
    pub(super) fn daily_finished(&mut self, run: DailyRun) {
        let stamp = crate::logfile::Stamp::now();
        let finished = format!("{} {}", stamp.date(), stamp.time());
        let message = last_daily_message(Some(daily_result(&run, &self.activity, finished)));
        self.send_remote(AppUpdate::LastDaily(message.clone()));
        self.last_daily = Some(message);
    }

    /// A worker that has stopped (or a full channel) never blocks the app.
    fn send_remote(&self, update: AppUpdate) {
        if let Some(remote) = &self.remote {
            let _ = remote.updates.send(update);
        }
    }
}

/// Whether the state goes to the worker now: the first one and every change
/// at once (start, stop, device, Daily step, …), except changes of the
/// Activity panel alone, which go out at most once per `ACTIVITY_INTERVAL`.
fn state_due(
    sent: Option<&StateMessage>,
    state: &StateMessage,
    sent_at: Option<Instant>,
    now: Instant,
) -> bool {
    let Some(sent) = sent else {
        return true;
    };
    if sent == state {
        return false;
    }
    if sent.activity == state.activity {
        return true;
    }
    let rest_changed = StateMessage {
        activity: sent.activity.clone(),
        ..state.clone()
    } != *sent;
    rest_changed || sent_at.is_none_or(|at| now.saturating_duration_since(at) >= ACTIVITY_INTERVAL)
}

fn ack(id: [u8; 16], result: Result<(), String>) -> Ack {
    let (ok, msg) = match result {
        Ok(()) => (true, String::new()),
        Err(error) => (false, error),
    };
    Ack {
        id: URL_SAFE_NO_PAD.encode(id),
        ok,
        msg,
    }
}

/// The worker fills in session, counter, time and version.
fn last_daily_message(result: Option<DailyResult>) -> LastDailyMessage {
    LastDailyMessage {
        t: "last_daily".into(),
        s: String::new(),
        q: 0,
        time: 0,
        ver: String::new(),
        proto: PROTO,
        result,
    }
}

/// The phone's view of a finished Daily: every step that ran, in order, and
/// the counters of each game mode.
pub(super) fn daily_result(
    run: &DailyRun,
    activity: &RunActivity,
    finished: String,
) -> DailyResult {
    let ran = if run.error.is_some() {
        run.reached + 1
    } else {
        run.steps.len()
    };
    let steps = run
        .steps
        .iter()
        .take(ran)
        .enumerate()
        .map(|(index, step)| {
            let error = if run.error.is_some() && index == run.reached {
                run.error.clone()
            } else {
                run.failed
                    .iter()
                    .find(|(failed, _)| failed == step)
                    .map(|(_, error)| error.clone())
            };
            StepResult {
                label: step.label().into(),
                ok: error.is_none(),
                error,
            }
        })
        .collect();
    let count = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
    let stats = activity
        .modes
        .iter()
        .map(|(mode, stats)| ModeStats {
            mode: mode.label().into(),
            attempts: count(stats.attempts),
            cleared: count(stats.cleared),
            wins: count(stats.wins),
            losses: count(stats.losses),
        })
        .collect();
    DailyResult {
        finished,
        stopped: run.stopped,
        steps,
        stats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::GameMode;
    use std::sync::mpsc::{Receiver, Sender};

    const ID: [u8; 16] = [7; 16];
    const DEV: &str = "7F3A";

    fn attached() -> (PlayerApp, Sender<WorkerEvent>, Receiver<AppUpdate>) {
        let mut app = PlayerApp::for_tests();
        let (handle, events, updates) = RemoteHandle::detached();
        app.attach_remote(handle);
        (app, events, updates)
    }

    #[test]
    fn a_dead_worker_switches_remote_off_once() {
        let (mut app, events, _updates) = attached();
        app.remote_enabled = true;
        events
            .send(WorkerEvent::Status(RemoteStatus::Ok { phone_seen: None }))
            .unwrap();
        drop(events);
        app.handle_remote();
        assert!(app.remote.is_none(), "the dead worker is dropped");
        assert!(!app.remote_enabled, "and not restarted");
        let logs = app.logs.len();
        app.handle_remote();
        assert_eq!(app.logs.len(), logs, "reported once");
    }

    fn send(events: &Sender<WorkerEvent>, command: RemoteCommand) {
        events
            .send(WorkerEvent::Command {
                id: ID,
                dev: DEV.into(),
                command,
            })
            .unwrap();
    }

    fn acks(updates: &Receiver<AppUpdate>) -> Vec<Ack> {
        updates
            .try_iter()
            .filter_map(|update| match update {
                AppUpdate::Ack(ack) => Some(ack),
                _ => None,
            })
            .collect()
    }

    fn error_ack(msg: &str) -> Vec<Ack> {
        vec![Ack {
            id: URL_SAFE_NO_PAD.encode(ID),
            ok: false,
            msg: msg.into(),
        }]
    }

    fn last_dailies(updates: &Receiver<AppUpdate>) -> Vec<LastDailyMessage> {
        updates
            .try_iter()
            .filter_map(|update| match update {
                AppUpdate::LastDaily(message) => Some(message),
                _ => None,
            })
            .collect()
    }

    fn states(updates: &Receiver<AppUpdate>) -> Vec<StateMessage> {
        updates
            .try_iter()
            .filter_map(|update| match update {
                AppUpdate::State(state) => Some(state),
                _ => None,
            })
            .collect()
    }

    fn sample_run() -> DailyRun {
        DailyRun {
            steps: vec![
                StageAction::AfkRewards,
                StageAction::FreeHourglasses,
                StageAction::Arena,
            ],
            reached: 2,
            failed: vec![(StageAction::FreeHourglasses, "no button".into())],
            error: None,
            stopped: false,
        }
    }

    #[test]
    fn start_while_busy_returns_error_ack() {
        let (mut app, events, updates) = attached();
        app.busy = true;
        send(&events, RemoteCommand::Start(RemoteAction::Arena));
        app.handle_remote();
        assert_eq!(acks(&updates), error_ack(tr!("remote-error-busy")));
        assert!(app.stage_cancel.is_none());
    }

    #[test]
    fn start_without_device_returns_error_ack() {
        let (mut app, events, updates) = attached();
        send(&events, RemoteCommand::Start(RemoteAction::Arena));
        app.handle_remote();
        let text = tr!("app-run-connect-a-device-in-settings-first");
        assert_eq!(acks(&updates), error_ack(text));
        // The dashboard shows the same error as after a click on Start.
        assert_eq!(
            app.action_error,
            Some((StageAction::Arena, text.to_string()))
        );
        assert!(!app.busy);
    }

    #[test]
    fn start_refused_while_update_installs() {
        let (mut app, events, updates) = attached();
        // Downloading an update also sets `busy`; the phone gets the reason.
        app.busy = true;
        app.update_progress = Some(40);
        send(&events, RemoteCommand::Start(RemoteAction::Daily));
        app.handle_remote();
        assert_eq!(
            acks(&updates),
            error_ack(tr!("remote-error-update-running"))
        );

        let (mut app, events, updates) = attached();
        app.installer_progress = Some(10);
        send(&events, RemoteCommand::Start(RemoteAction::Daily));
        app.handle_remote();
        assert_eq!(
            acks(&updates),
            error_ack(tr!("remote-error-update-running"))
        );
        assert!(app.stage_cancel.is_none());
    }

    #[test]
    fn stop_sets_cancel_flag_and_logs_dev_label() {
        let (mut app, events, updates) = attached();
        let cancel = Arc::new(AtomicBool::new(false));
        app.stage_cancel = Some(cancel.clone());
        app.active_action = Some(StageAction::Arena);
        app.busy = true;
        send(&events, RemoteCommand::Stop);
        app.handle_remote();
        assert!(cancel.load(Ordering::Relaxed));
        let logged = tr!("remote-stop-from-phone", dev = DEV);
        assert!(logged.contains(DEV));
        assert_eq!(app.logs.back(), Some(&logged));
        assert_eq!(
            acks(&updates),
            vec![Ack {
                id: URL_SAFE_NO_PAD.encode(ID),
                ok: true,
                msg: String::new(),
            }]
        );
    }

    #[test]
    fn stop_when_idle_returns_error_ack() {
        let (mut app, events, updates) = attached();
        send(&events, RemoteCommand::Stop);
        app.handle_remote();
        assert_eq!(acks(&updates), error_ack(tr!("remote-error-not-running")));
    }

    #[test]
    fn last_daily_request_answers_with_result_or_none() {
        let (mut app, events, updates) = attached();
        // Attaching hands the worker its answer: no Daily yet.
        let before = last_dailies(&updates);
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].t, "last_daily");
        assert!(before[0].result.is_none());
        // The worker answers `last_daily` itself; it never needs an ack.
        send(&events, RemoteCommand::LastDaily);
        app.handle_remote();
        assert!(acks(&updates).is_empty());

        app.daily_finished(sample_run());
        let after = last_dailies(&updates);
        assert_eq!(after.len(), 1);
        assert!(after[0].result.is_some());

        // A worker started later gets the result at once.
        app.detach_remote();
        let (handle, _events, updates) = RemoteHandle::detached();
        app.attach_remote(handle);
        let again = last_dailies(&updates);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].result, after[0].result);
    }

    #[test]
    fn daily_end_records_last_daily_result() {
        let (mut app, _events, updates) = attached();
        let stats = app.activity.modes.entry(GameMode::Arena).or_default();
        stats.attempts = 5;
        stats.wins = 3;
        stats.losses = 2;
        app.sender.send(Event::DailyFinished(sample_run())).unwrap();
        app.receive_events(&egui::Context::default());

        let result = app.last_daily.as_ref().unwrap().result.clone().unwrap();
        assert!(!result.stopped);
        assert_eq!(
            result.steps,
            vec![
                StepResult {
                    label: StageAction::AfkRewards.label().into(),
                    ok: true,
                    error: None,
                },
                StepResult {
                    label: StageAction::FreeHourglasses.label().into(),
                    ok: false,
                    error: Some("no button".into()),
                },
                StepResult {
                    label: StageAction::Arena.label().into(),
                    ok: true,
                    error: None,
                },
            ]
        );
        assert_eq!(
            result.stats,
            vec![ModeStats {
                mode: GameMode::Arena.label().into(),
                attempts: 5,
                cleared: 0,
                wins: 3,
                losses: 2,
            }]
        );
        assert!(!result.finished.is_empty());
        let sent = last_dailies(&updates);
        assert_eq!(sent.last().and_then(|m| m.result.clone()), Some(result));
    }

    #[test]
    fn a_stopped_daily_lists_the_steps_up_to_the_stop() {
        let run = DailyRun {
            reached: 1,
            failed: Vec::new(),
            error: Some("Stopped".into()),
            stopped: true,
            ..sample_run()
        };
        let result = daily_result(&run, &RunActivity::default(), "12:30".into());
        assert!(result.stopped);
        assert_eq!(result.finished, "12:30");
        assert_eq!(
            result.steps,
            vec![
                StepResult {
                    label: StageAction::AfkRewards.label().into(),
                    ok: true,
                    error: None,
                },
                StepResult {
                    label: StageAction::FreeHourglasses.label().into(),
                    ok: false,
                    error: Some("Stopped".into()),
                },
            ]
        );
    }

    #[test]
    fn activity_changes_go_out_at_most_once_per_second() {
        let (mut app, _events, updates) = attached();
        app.handle_remote();
        assert_eq!(states(&updates).len(), 1);

        // A start goes out at once, with the new activity.
        app.busy = true;
        app.activity.start(GameMode::AfkStages, Instant::now());
        app.handle_remote();
        let sent = states(&updates);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].busy);
        assert_eq!(sent[0].activity, activity_view(&app.activity));

        // An activity change right after waits for the next second.
        app.activity
            .apply(ActivityEvent::ModeEntered(GameMode::AfkStages));
        app.handle_remote();
        assert!(states(&updates).is_empty(), "rate limited");
        app.remote_sent_at = Some(Instant::now() - ACTIVITY_INTERVAL);
        app.handle_remote();
        let sent = states(&updates);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].activity.mode, GameMode::AfkStages.label());
        assert_eq!(sent[0].activity.cards.len(), 1);
        assert!(sent[0].activity.cards[0].active);

        // Unchanged: nothing, even after a second.
        app.remote_sent_at = Some(Instant::now() - ACTIVITY_INTERVAL);
        app.handle_remote();
        assert!(states(&updates).is_empty());
        app.remote_sent_at = Some(Instant::now());

        // The end of the run goes out at once, together with the new activity.
        app.activity
            .apply(ActivityEvent::BattleStarted(GameMode::AfkStages));
        app.handle_remote();
        assert!(states(&updates).is_empty(), "rate limited");
        app.busy = false;
        app.activity.finish(Instant::now());
        app.handle_remote();
        let sent = states(&updates);
        assert_eq!(sent.len(), 1);
        assert!(!sent[0].busy);
        assert!(!sent[0].activity.cards[0].active);
        assert_eq!(sent[0].activity.cards[0].metrics[0].value, "1");
    }

    #[test]
    fn state_goes_out_first_and_again_when_it_changes() {
        let (mut app, _events, updates) = attached();
        app.handle_remote();
        assert_eq!(states(&updates).len(), 1);
        app.handle_remote();
        assert!(states(&updates).is_empty());
        app.busy = true;
        app.handle_remote();
        let sent = states(&updates);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].busy);
    }

    #[test]
    fn state_shows_device_daily_progress_and_the_allowed_actions() {
        let mut app = PlayerApp::for_tests();
        app.selected_serial = Some("127.0.0.1:16384".into());
        app.devices = vec![Device {
            serial: "127.0.0.1:16384".into(),
            details: String::new(),
        }];
        app.busy = true;
        app.active_action = Some(StageAction::Daily);
        app.daily_step = Some(1);
        let state = app.remote_state();
        assert_eq!(
            state.device,
            DeviceInfo {
                connected: true,
                name: "127.0.0.1:16384".into(),
            }
        );
        assert!(state.busy);
        assert_eq!(state.action.as_deref(), Some("daily"));
        assert_eq!(
            state.daily,
            Some(DailyProgress {
                step: 1,
                steps: app
                    .daily_routine
                    .steps
                    .iter()
                    .map(|step| step.label().to_string())
                    .collect(),
            })
        );
        assert_eq!(state.actions.len(), RemoteAction::ALL.len());
        assert_eq!(
            state.actions[0],
            ActionInfo {
                id: "daily".into(),
                label: StageAction::Daily.label().into(),
            }
        );
    }
}
