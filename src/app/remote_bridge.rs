//! The app side of remote control (spec §8.4–§8.6): runs phone commands
//! through the same paths as the dashboard buttons and feeds the worker with
//! state (including the Activity panel), acks and the last Daily.

use super::*;
use crate::activity::activity_view;
use crate::remote::protocol::{
    Ack, ActionInfo, DailyProgress, DailyResult, DeviceInfo, ModeStats, RemoteAction,
    RemoteCommand, StepResult, PROTO,
};
use crate::remote::settings_msg::{
    ActionPatch, AfkStagesPatch, ArenaPatch, BattleDto, CatalogEntry, DiamondDto, DreamRealmPatch,
    DurasTrialsPatch, EmporiumDto, LegendTrialPatch, OpponentDto, RoutineDto, RoutineEntry,
    SettingsMessage, SupremeArenaPatch, UnionCampaignPatch,
};
use crate::remote::worker::{AppUpdate, WorkerEvent};
use crate::routine::custom_routine_allows;
use crate::settings_limits as limits;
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
        // A new worker has no settings yet; they go out with a higher `rev`.
        self.remote_sent_settings = None;
    }

    /// Stops the worker; nothing is sent any more.
    pub(super) fn detach_remote(&mut self) {
        if let Some(handle) = self.remote.take() {
            handle.stop();
        }
        self.remote_status = RemoteStatus::Connecting;
        self.remote_sent_state = None;
        self.remote_sent_at = None;
        self.remote_sent_settings = None;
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
                WorkerEvent::SettingsTooLarge { bytes, limit } => {
                    self.log(tr!(
                        "remote-settings-too-large",
                        bytes = bytes,
                        limit = limit
                    ));
                }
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
        self.send_settings_if_changed();
    }

    /// Sends the settings with a higher `rev` when they differ from the last
    /// ones sent. This also catches changes made in the PC dialogs.
    fn send_settings_if_changed(&mut self) {
        let settings = self.settings_message();
        if self.remote_sent_settings.as_ref() == Some(&settings) {
            return;
        }
        self.remote_settings_rev += 1;
        self.send_remote(AppUpdate::Settings(SettingsMessage {
            rev: self.remote_settings_rev,
            ..settings.clone()
        }));
        self.remote_sent_settings = Some(settings);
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
            RemoteCommand::StartRoutine(id) => Some(self.start_routine_from_phone(dev, id)),
            RemoteCommand::Watch | RemoteCommand::LastDaily | RemoteCommand::GetSettings => None,
            command @ (RemoteCommand::SetAction(_)
            | RemoteCommand::SetDaily(_)
            | RemoteCommand::SetRoutine { .. }
            | RemoteCommand::DeleteRoutine(_)) => Some(self.apply_remote_settings(dev, command)),
        }
    }

    /// A custom routine's Start, with the same guards as `start_from_phone`.
    fn start_routine_from_phone(&mut self, dev: &str, id: u32) -> Result<(), String> {
        if self.update_installing() {
            return Err(tr!("remote-error-update-running").into());
        }
        self.start_custom_routine(id)?;
        let label = self
            .custom_routines
            .get(id)
            .map_or_else(String::new, |custom| custom.name.clone());
        self.log(tr!("remote-started-from-phone", label = label, dev = dev));
        Ok(())
    }

    /// Applies a settings change from the phone (spec §6.3): refused while
    /// busy or while an update installs; every value is checked before
    /// anything changes; then the fields the PC dialogs edit are set and
    /// saved through the dialogs' save paths. A failed save keeps the new
    /// value and is reported in the ack.
    pub(super) fn apply_remote_settings(
        &mut self,
        dev: &str,
        command: RemoteCommand,
    ) -> Result<(), String> {
        if self.update_installing() {
            return Err(tr!("remote-error-update-running").into());
        }
        // A run may have started after the worker forwarded the command.
        if self.busy {
            return Err(tr!("remote-error-busy").into());
        }
        let (area, saved) = match command {
            RemoteCommand::SetAction(patch) => self.apply_action_patch(patch)?,
            RemoteCommand::SetDaily(dto) => {
                let homestead = self.daily_routine.homestead;
                self.daily_routine = daily_routine(&dto)?;
                self.daily_routine.homestead = homestead;
                let saved = self.daily_routine.save();
                self.daily_settings_error = saved.clone().err();
                (StageAction::Daily.label().to_string(), saved)
            }
            RemoteCommand::SetRoutine { id, name, routine } => {
                let mut routine = custom_routine_steps(&routine)?;
                if let Some(existing) = id.and_then(|id| self.custom_routines.get(id)) {
                    routine.homestead = existing.routine.homestead;
                }
                let id = match id {
                    Some(id) => self
                        .custom_routines
                        .replace(id, &name, routine)
                        .map(|()| id),
                    None => self.custom_routines.create(&name, routine),
                }?;
                let area = self
                    .custom_routines
                    .get(id)
                    .map_or_else(String::new, |custom| custom.name.clone());
                (area, self.save_custom_routines())
            }
            RemoteCommand::DeleteRoutine(id) => {
                let area = self
                    .custom_routines
                    .get(id)
                    .map(|custom| custom.name.clone())
                    .ok_or_else(|| String::from(tr!("custom-routine-unknown")))?;
                self.custom_routines.remove(id)?;
                self.custom_error = self.custom_error.take().filter(|(failed, _)| *failed != id);
                (area, self.save_custom_routines())
            }
            RemoteCommand::Watch
            | RemoteCommand::Start(_)
            | RemoteCommand::Stop
            | RemoteCommand::LastDaily
            | RemoteCommand::GetSettings
            | RemoteCommand::StartRoutine(_) => return Ok(()),
        };
        self.log(tr!(
            "remote-settings-changed-from-phone",
            area = area,
            dev = dev
        ));
        saved.map_err(|error| tr!("remote-error-not-saved", error = error))
    }

    fn save_custom_routines(&mut self) -> Result<(), String> {
        let saved = self.custom_routines.save();
        self.custom_routines_error = saved.clone().err();
        saved
    }

    /// Checks the whole patch, then writes it to the action's dialog fields.
    /// Returns the action's label and the result of saving.
    fn apply_action_patch(
        &mut self,
        patch: ActionPatch,
    ) -> Result<(String, Result<(), String>), String> {
        let action = match patch {
            ActionPatch::AfkStages(patch) => {
                if !patch.season && !patch.normal {
                    return Err(tr!("afk-stages-select-at-least-one-stage-type").into());
                }
                let battle = battle_options(patch.battle)?;
                self.stage_selection.season = patch.season;
                self.stage_selection.normal = patch.normal;
                self.set_battle_options(StageAction::AfkStages, battle)
            }
            ActionPatch::LegendTrial(patch) => {
                let battle = battle_options(patch.battle)?;
                self.tower_selection.enabled = patch.towers;
                self.set_battle_options(StageAction::SeasonLegendTrial, battle)
            }
            ActionPatch::UnionCampaign(patch) => {
                let battle = battle_options(patch.battle)?;
                self.set_battle_options(StageAction::UnionCampaign, battle)
            }
            ActionPatch::DurasTrials(patch) => {
                let battle = battle_options(patch.battle)?;
                self.dura_sweep_when_available = patch.sweep;
                self.set_battle_options(StageAction::DurasTrials, battle)
            }
            ActionPatch::Arena(patch) => {
                let what = labelled(
                    StageAction::Arena,
                    tr!("app-action-settings-available-attempts"),
                );
                self.arena_settings.attempts =
                    limits::check(&limits::ARENA_ATTEMPTS, patch.attempts, &what)?;
                self.arena_settings.claim_free_attempts = patch.claim_free;
                StageAction::Arena
            }
            ActionPatch::SupremeArena(patch) => {
                let what = labelled(
                    StageAction::SupremeArena,
                    tr!("app-action-settings-maximum-battles"),
                );
                self.supreme_settings.attempts =
                    limits::check(&limits::SUPREME_ATTEMPTS, patch.attempts, &what)?;
                self.supreme_settings.opponent = match patch.opponent {
                    OpponentDto::Left => OpponentPosition::Left,
                    OpponentDto::Middle => OpponentPosition::Middle,
                    OpponentDto::Right => OpponentPosition::Right,
                };
                StageAction::SupremeArena
            }
            ActionPatch::DreamRealm(patch) => {
                let limit_label = tr!("app-action-settings-maximum-battles-per-run");
                let what = labelled(StageAction::DreamRealm, limit_label);
                let limit = limits::check(&limits::DREAM_BATTLES, patch.battle_limit, &what)?;
                self.dream_battle_limit = limit;
                self.dream_spend_gold = patch.spend_gold;
                // Two files: the ack names the one that could not be saved.
                // The dialog shows the bare error, the ack names the field.
                self.dream_battle_limit_error = dream_realm::save_battle_limit(limit)
                    .err()
                    .map(|error| error.to_string());
                let limit_saved = match &self.dream_battle_limit_error {
                    Some(error) => Err(format!("{limit_label}: {error}")),
                    None => Ok(()),
                };
                let settings_saved = saved_settings::save_from_app(self).map_err(|error| {
                    format!(
                        "{}: {error}",
                        tr!("app-action-settings-spend-gold-on-extra-attempts")
                    )
                });
                let saved = match (limit_saved, settings_saved) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                    (Err(limit), Err(settings)) => Err(format!("{limit}; {settings}")),
                };
                return Ok((StageAction::DreamRealm.label().to_string(), saved));
            }
        };
        Ok((
            action.label().to_string(),
            saved_settings::save_from_app(self),
        ))
    }

    fn set_battle_options(
        &mut self,
        action: StageAction,
        options: ActionBattleOptions,
    ) -> StageAction {
        self.battle_options[action.index()] = options;
        action
    }

    /// Everything the phone's settings editor shows (spec §6.1). The worker
    /// fills in session, counter, time and version; `rev` is set when sent.
    pub(super) fn settings_message(&self) -> SettingsMessage {
        let battle = |action: StageAction| battle_dto(self.battle_options[action.index()]);
        let patches = [
            ActionPatch::AfkStages(AfkStagesPatch {
                season: self.stage_selection.season,
                normal: self.stage_selection.normal,
                battle: battle(StageAction::AfkStages),
            }),
            ActionPatch::LegendTrial(LegendTrialPatch {
                towers: self.tower_selection.enabled,
                battle: battle(StageAction::SeasonLegendTrial),
            }),
            ActionPatch::UnionCampaign(UnionCampaignPatch {
                battle: battle(StageAction::UnionCampaign),
            }),
            ActionPatch::DurasTrials(DurasTrialsPatch {
                sweep: self.dura_sweep_when_available,
                battle: battle(StageAction::DurasTrials),
            }),
            ActionPatch::Arena(ArenaPatch {
                attempts: self.arena_settings.attempts,
                claim_free: self.arena_settings.claim_free_attempts,
            }),
            ActionPatch::SupremeArena(SupremeArenaPatch {
                attempts: self.supreme_settings.attempts,
                opponent: match self.supreme_settings.opponent {
                    OpponentPosition::Left => OpponentDto::Left,
                    OpponentPosition::Middle => OpponentDto::Middle,
                    OpponentPosition::Right => OpponentDto::Right,
                },
            }),
            ActionPatch::DreamRealm(DreamRealmPatch {
                battle_limit: self.dream_battle_limit,
                spend_gold: self.dream_spend_gold,
            }),
        ];
        let actions = patches
            .into_iter()
            .filter_map(|patch| {
                // `{"a": id, "v": fields}`, the same shape `set_action` takes.
                let serde_json::Value::Object(mut wire) =
                    serde_json::to_value(patch).expect("serializable")
                else {
                    return None;
                };
                let id = wire.remove("a")?.as_str()?.to_string();
                Some((id, wire.remove("v")?))
            })
            .collect();
        let catalog = DailyCategory::ALL
            .into_iter()
            .flat_map(|category| {
                category.actions().iter().map(move |&action| CatalogEntry {
                    id: step_id(action),
                    label: action.label().into(),
                    category: category.label().into(),
                    custom: custom_routine_allows(action),
                })
            })
            .collect();
        SettingsMessage {
            t: "settings".into(),
            s: String::new(),
            q: 0,
            time: 0,
            ver: String::new(),
            proto: PROTO,
            rev: 0,
            busy: self.busy,
            actions,
            daily: routine_dto(&self.daily_routine),
            routines: self
                .custom_routines
                .list()
                .iter()
                .map(|custom| {
                    let dto = routine_dto(&custom.routine);
                    RoutineEntry {
                        id: custom.id,
                        name: custom.name.clone(),
                        steps: dto.steps,
                        emporium: dto.emporium,
                        diamond: dto.diamond,
                    }
                })
                .collect(),
            catalog,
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
        // A custom routine runs as the Daily; the phone sees `routine:<id>`
        // and finds its name in `actions`.
        let routine = self
            .running_routine
            .filter(|_| self.active_action.is_some())
            .map(|id| ActionInfo {
                id: format!("routine:{id}"),
                label: self
                    .custom_routines
                    .get(id)
                    .map_or_else(|| id.to_string(), |custom| custom.name.clone()),
            });
        let action = match &routine {
            Some(routine) => Some(routine.id.clone()),
            None => self.active_action.and_then(|active| {
                RemoteAction::ALL
                    .into_iter()
                    .find(|remote| remote.action() == active)
                    .map(|remote| remote.id().to_string())
            }),
        };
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
                .chain(routine)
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

/// `what` of a range error: the action and the dialog's field label.
fn labelled(action: StageAction, field: &str) -> String {
    format!("{} · {field}", action.label())
}

fn battle_dto(options: ActionBattleOptions) -> BattleDto {
    BattleDto {
        suggested: options.suggested_formations,
        current_first: options.current_team_first,
        skip_manual: options.skip_manual_formations,
        max_formations: options.max_formations,
        attempts_per_formation: options.attempts_per_formation,
    }
}

/// The battle options of a patch, with the ranges of the dialog.
fn battle_options(dto: BattleDto) -> Result<ActionBattleOptions, String> {
    Ok(ActionBattleOptions {
        suggested_formations: dto.suggested,
        current_team_first: dto.current_first,
        skip_manual_formations: dto.skip_manual,
        max_formations: limits::check(
            &limits::MAX_FORMATIONS,
            dto.max_formations,
            tr!("app-action-settings-recommended-teams"),
        )?,
        attempts_per_formation: limits::check(
            &limits::ATTEMPTS_PER_FORMATION,
            dto.attempts_per_formation,
            tr!("app-action-settings-attempts-per-team"),
        )?,
    })
}

/// The wire id of a step: its serde name.
fn step_id(action: StageAction) -> String {
    match serde_json::to_value(action) {
        Ok(serde_json::Value::String(id)) => id,
        _ => String::new(),
    }
}

fn routine_dto(routine: &Routine) -> RoutineDto {
    RoutineDto {
        steps: routine.steps.iter().copied().map(step_id).collect(),
        emporium: EmporiumDto::from(&routine.emporium),
        diamond: DiamondDto::from(&routine.diamond_hourglasses),
    }
}

/// A new Daily from the phone: only steps of the Daily categories (no
/// `daily`, scans or fishing), each once, budgets inside the ranges.
fn daily_routine(dto: &RoutineDto) -> Result<Routine, String> {
    let invalid = || String::from(tr!("routine-the-daily-routine-contains-an-invalid"));
    let routine = dto.to_routine().map_err(|_| invalid())?;
    let in_daily = |action: &StageAction| {
        DailyCategory::ALL
            .iter()
            .any(|category| category.actions().contains(action))
    };
    if !routine.steps.iter().all(in_daily) {
        return Err(invalid());
    }
    routine.validate()?;
    custom_routine::check_budgets(&routine)?;
    Ok(routine)
}

/// The routine of a custom routine from the phone; `CustomRoutines::create`
/// and `replace` check its steps, budgets and name.
fn custom_routine_steps(dto: &RoutineDto) -> Result<Routine, String> {
    dto.to_routine()
        .map_err(|_| tr!("custom-routine-step-invalid").into())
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

    // --- Remote settings (Task 6) ---

    fn ok_ack() -> Vec<Ack> {
        vec![Ack {
            id: URL_SAFE_NO_PAD.encode(ID),
            ok: true,
            msg: String::new(),
        }]
    }

    fn settings_sent(updates: &Receiver<AppUpdate>) -> Vec<SettingsMessage> {
        updates
            .try_iter()
            .filter_map(|update| match update {
                AppUpdate::Settings(message) => Some(message),
                _ => None,
            })
            .collect()
    }

    fn arena(attempts: u32) -> RemoteCommand {
        RemoteCommand::SetAction(ActionPatch::Arena(ArenaPatch {
            attempts,
            claim_free: false,
        }))
    }

    fn battle_dto() -> BattleDto {
        BattleDto {
            suggested: false,
            current_first: true,
            skip_manual: true,
            max_formations: 3,
            attempts_per_formation: 2,
        }
    }

    fn routine_dto(steps: &[&str]) -> RoutineDto {
        RoutineDto {
            steps: steps.iter().map(|step| (*step).into()).collect(),
            emporium: EmporiumDto {
                diamonds: 10,
                pal_coins: 20,
                dream_fragments: 30,
                full_price_affinity: true,
            },
            diamond: DiamondDto {
                purchases: 2,
                budget: 100,
            },
        }
    }

    fn set_routine(id: Option<u32>, name: &str, steps: &[&str]) -> RemoteCommand {
        RemoteCommand::SetRoutine {
            id,
            name: name.into(),
            routine: routine_dto(steps),
        }
    }

    fn custom(steps: &[StageAction]) -> Routine {
        Routine {
            steps: steps.to_vec(),
            ..Routine::default()
        }
    }

    fn run(app: &mut PlayerApp, events: &Sender<WorkerEvent>, command: RemoteCommand) {
        send(events, command);
        app.handle_remote();
    }

    #[test]
    fn set_action_out_of_range_is_refused_and_changes_nothing() {
        let (mut app, events, updates) = attached();
        run(&mut app, &events, arena(6));
        let what = labelled(
            StageAction::Arena,
            tr!("app-action-settings-available-attempts"),
        );
        let error = limits::check(&limits::ARENA_ATTEMPTS, 6, &what).unwrap_err();
        assert_eq!(acks(&updates), error_ack(&error));
        assert_eq!(
            app.arena_settings.attempts,
            ArenaSettings::default().attempts
        );
        assert!(app.arena_settings.claim_free_attempts);
    }

    #[test]
    fn set_action_in_range_applies_to_the_dialog_fields() {
        let (mut app, events, updates) = attached();
        run(&mut app, &events, arena(3));
        assert_eq!(acks(&updates), ok_ack());
        assert_eq!(app.arena_settings.attempts, 3);
        assert!(!app.arena_settings.claim_free_attempts);
        assert_eq!(
            app.saved_settings,
            saved_settings::SavedSettings::from_app(&app),
            "saved at once"
        );
        let logged = tr!(
            "remote-settings-changed-from-phone",
            area = StageAction::Arena.label(),
            dev = DEV
        );
        assert!(app.logs.iter().any(|line| line.contains(&logged)));
    }

    #[test]
    fn every_action_patch_applies_and_comes_back_in_the_settings() {
        let (mut app, events, updates) = attached();
        let patches = [
            ActionPatch::AfkStages(AfkStagesPatch {
                season: false,
                normal: true,
                battle: battle_dto(),
            }),
            ActionPatch::LegendTrial(LegendTrialPatch {
                towers: [true, false, true, false],
                battle: battle_dto(),
            }),
            ActionPatch::UnionCampaign(UnionCampaignPatch {
                battle: battle_dto(),
            }),
            ActionPatch::DurasTrials(DurasTrialsPatch {
                sweep: false,
                battle: battle_dto(),
            }),
            ActionPatch::Arena(ArenaPatch {
                attempts: 2,
                claim_free: false,
            }),
            ActionPatch::SupremeArena(SupremeArenaPatch {
                attempts: 7,
                opponent: OpponentDto::Right,
            }),
            ActionPatch::DreamRealm(DreamRealmPatch {
                battle_limit: 12,
                spend_gold: true,
            }),
        ];
        for patch in patches {
            run(&mut app, &events, RemoteCommand::SetAction(patch));
            assert_eq!(acks(&updates), ok_ack(), "{patch:?}");
            let value = serde_json::to_value(patch).unwrap();
            let id = value["a"].as_str().unwrap();
            assert_eq!(app.settings_message().actions[id], value["v"], "{id}");
        }
        assert!(!app.stage_selection.season);
        assert_eq!(app.tower_selection.enabled, [true, false, true, false]);
        assert!(!app.dura_sweep_when_available);
        assert_eq!(app.supreme_settings.opponent, OpponentPosition::Right);
        assert_eq!(app.dream_battle_limit, 12);
        assert!(app.dream_spend_gold);
        assert_eq!(
            app.battle_options[StageAction::DurasTrials.index()].max_formations,
            3
        );
    }

    #[test]
    fn invalid_action_values_are_refused() {
        let (mut app, events, updates) = attached();
        let before = app.settings_message();
        for patch in [
            ActionPatch::AfkStages(AfkStagesPatch {
                season: false,
                normal: false,
                battle: battle_dto(),
            }),
            ActionPatch::UnionCampaign(UnionCampaignPatch {
                battle: BattleDto {
                    max_formations: 11,
                    ..battle_dto()
                },
            }),
            ActionPatch::DurasTrials(DurasTrialsPatch {
                sweep: true,
                battle: BattleDto {
                    attempts_per_formation: 0,
                    ..battle_dto()
                },
            }),
            ActionPatch::SupremeArena(SupremeArenaPatch {
                attempts: 11,
                opponent: OpponentDto::Left,
            }),
            ActionPatch::DreamRealm(DreamRealmPatch {
                battle_limit: dream_realm::MAX_BATTLES + 1,
                spend_gold: true,
            }),
            ActionPatch::DreamRealm(DreamRealmPatch {
                battle_limit: 0,
                spend_gold: true,
            }),
        ] {
            run(&mut app, &events, RemoteCommand::SetAction(patch));
            let sent = acks(&updates);
            assert_eq!(sent.len(), 1);
            assert!(!sent[0].ok && !sent[0].msg.is_empty(), "{patch:?}");
        }
        assert_eq!(app.settings_message(), before);
    }

    #[test]
    fn settings_commands_while_busy_change_nothing() {
        let (mut app, events, updates) = attached();
        let id = app
            .custom_routines
            .create("Mine", custom(&[StageAction::AfkRewards]))
            .unwrap();
        app.busy = true;
        let before = app.settings_message();
        for command in [
            arena(3),
            RemoteCommand::SetDaily(routine_dto(&["mail_rewards"])),
            set_routine(Some(id), "Renamed", &["mail_rewards"]),
            set_routine(None, "New", &["mail_rewards"]),
            RemoteCommand::DeleteRoutine(id),
            RemoteCommand::StartRoutine(id),
        ] {
            run(&mut app, &events, command);
            assert_eq!(acks(&updates), error_ack(tr!("remote-error-busy")));
        }
        assert_eq!(app.settings_message(), before);
    }

    #[test]
    fn settings_commands_while_an_update_installs_are_refused() {
        let (mut app, events, updates) = attached();
        app.installer_progress = Some(10);
        run(&mut app, &events, arena(3));
        assert_eq!(
            acks(&updates),
            error_ack(tr!("remote-error-update-running"))
        );
        assert_eq!(
            app.arena_settings.attempts,
            ArenaSettings::default().attempts
        );
    }

    #[test]
    fn set_routine_with_an_unknown_id_is_refused() {
        let (mut app, events, updates) = attached();
        app.custom_routines
            .create("Mine", custom(&[StageAction::AfkRewards]))
            .unwrap();
        run(
            &mut app,
            &events,
            set_routine(Some(99), "Other", &["mail_rewards"]),
        );
        assert_eq!(acks(&updates), error_ack(tr!("custom-routine-unknown")));
        assert_eq!(app.custom_routines.list().len(), 1);
        assert_eq!(app.custom_routines.list()[0].name, "Mine");
    }

    #[test]
    fn set_routine_refuses_battles_utilities_and_unknown_steps() {
        let (mut app, events, updates) = attached();
        for steps in [
            &["afk_rewards", "arena"][..],
            &["daily"],
            &["fishing"],
            &["hero_scan"],
            &["afk_rewards", "afk_rewards"],
            &["nope"],
        ] {
            run(&mut app, &events, set_routine(None, "Mine", steps));
            assert_eq!(
                acks(&updates),
                error_ack(tr!("custom-routine-step-invalid")),
                "{steps:?}"
            );
        }
        assert!(app.custom_routines.list().is_empty());
    }

    #[test]
    fn set_routine_refuses_bad_names_and_budgets() {
        let (mut app, events, updates) = attached();
        run(&mut app, &events, set_routine(None, "  ", &["afk_rewards"]));
        assert!(!acks(&updates)[0].ok);
        let mut command = set_routine(None, "Mine", &["afk_rewards"]);
        if let RemoteCommand::SetRoutine { routine, .. } = &mut command {
            routine.diamond.purchases = 11;
        }
        run(&mut app, &events, command);
        assert!(!acks(&updates)[0].ok);
        assert!(app.custom_routines.list().is_empty());
    }

    #[test]
    fn set_routine_creates_and_replaces() {
        let (mut app, events, updates) = attached();
        run(
            &mut app,
            &events,
            set_routine(None, " Morning ", &["mail_rewards", "emporium"]),
        );
        assert_eq!(acks(&updates), ok_ack());
        let created = app.custom_routines.list()[0].clone();
        assert_eq!(created.name, "Morning");
        assert_eq!(
            created.routine,
            routine_dto(&["mail_rewards", "emporium"])
                .to_routine()
                .unwrap()
        );
        run(
            &mut app,
            &events,
            set_routine(Some(created.id), "Evening", &["afk_rewards"]),
        );
        assert_eq!(acks(&updates), ok_ack());
        assert_eq!(app.custom_routines.list().len(), 1);
        assert_eq!(app.custom_routines.list()[0].name, "Evening");
        assert_eq!(
            app.custom_routines.list()[0].routine.steps,
            [StageAction::AfkRewards]
        );
    }

    #[test]
    fn an_eleventh_routine_is_refused() {
        let (mut app, events, updates) = attached();
        for index in 0..custom_routine::MAX_ROUTINES {
            app.custom_routines
                .create(&format!("R{index}"), custom(&[StageAction::AfkRewards]))
                .unwrap();
        }
        run(
            &mut app,
            &events,
            set_routine(None, "Eleven", &["afk_rewards"]),
        );
        assert_eq!(
            acks(&updates),
            error_ack(&tr!(
                "custom-routine-too-many",
                max = custom_routine::MAX_ROUTINES
            ))
        );
        assert_eq!(
            app.custom_routines.list().len(),
            custom_routine::MAX_ROUTINES
        );
    }

    #[test]
    fn delete_routine_removes_it() {
        let (mut app, events, updates) = attached();
        let keep = app
            .custom_routines
            .create("Keep", custom(&[StageAction::AfkRewards]))
            .unwrap();
        let id = app
            .custom_routines
            .create("Gone", custom(&[StageAction::AfkRewards]))
            .unwrap();
        run(&mut app, &events, RemoteCommand::DeleteRoutine(id));
        assert_eq!(acks(&updates), ok_ack());
        assert!(app.custom_routines.get(id).is_none());
        assert!(app.custom_routines.get(keep).is_some());
        run(&mut app, &events, RemoteCommand::DeleteRoutine(id));
        assert_eq!(acks(&updates), error_ack(tr!("custom-routine-unknown")));
    }

    #[test]
    fn set_daily_allows_daily_steps_only() {
        let (mut app, events, updates) = attached();
        let before = app.daily_routine.clone();
        for steps in [
            &["afk_rewards", "daily"][..],
            &["hero_scan"],
            &["guild_scan"],
            &["hero_database"],
            &["hero_box_scan"],
            &["fishing"],
            &["arena", "arena"],
            &["nope"],
        ] {
            run(
                &mut app,
                &events,
                RemoteCommand::SetDaily(routine_dto(steps)),
            );
            assert_eq!(
                acks(&updates),
                error_ack(tr!("routine-the-daily-routine-contains-an-invalid")),
                "{steps:?}"
            );
        }
        let mut too_much = routine_dto(&["afk_rewards"]);
        too_much.emporium.pal_coins = 100_001;
        run(&mut app, &events, RemoteCommand::SetDaily(too_much));
        assert!(!acks(&updates)[0].ok);
        assert_eq!(app.daily_routine, before);

        // Battles are fine in the Daily.
        let daily = routine_dto(&["arena", "afk_rewards", "emporium"]);
        run(&mut app, &events, RemoteCommand::SetDaily(daily.clone()));
        assert_eq!(acks(&updates), ok_ack());
        assert_eq!(app.daily_routine, daily.to_routine().unwrap());
        assert_eq!(app.settings_message().daily, daily);
    }

    #[test]
    fn start_routine_uses_the_start_guards() {
        let (mut app, events, updates) = attached();
        let id = app
            .custom_routines
            .create("Mine", custom(&[StageAction::AfkRewards]))
            .unwrap();
        app.update_progress = Some(5);
        run(&mut app, &events, RemoteCommand::StartRoutine(id));
        assert_eq!(
            acks(&updates),
            error_ack(tr!("remote-error-update-running"))
        );
        app.update_progress = None;
        run(&mut app, &events, RemoteCommand::StartRoutine(99));
        assert_eq!(acks(&updates), error_ack(tr!("custom-routine-unknown")));
        assert!(app.stage_cancel.is_none());
    }

    #[test]
    fn settings_go_out_first_and_again_after_a_pc_change() {
        let (mut app, _events, updates) = attached();
        app.handle_remote();
        let first = settings_sent(&updates);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].rev, 1);
        app.handle_remote();
        assert!(settings_sent(&updates).is_empty(), "unchanged: nothing new");
        app.dura_sweep_when_available = !app.dura_sweep_when_available;
        app.handle_remote();
        let second = settings_sent(&updates);
        assert_eq!(second.len(), 1);
        assert!(second[0].rev > first[0].rev);
        assert_eq!(
            second[0].actions["duras_trials"]["sweep"],
            app.dura_sweep_when_available
        );
    }

    #[test]
    fn rev_never_goes_down_across_remote_off_and_on() {
        let (mut app, _events, updates) = attached();
        app.handle_remote();
        let before = settings_sent(&updates)[0].rev;
        app.detach_remote();
        let (handle, _events, updates) = RemoteHandle::detached();
        app.attach_remote(handle);
        app.handle_remote();
        let after = settings_sent(&updates);
        assert_eq!(after.len(), 1, "a new worker gets the settings at once");
        assert!(after[0].rev > before);
    }

    #[test]
    fn settings_message_lists_routines_and_the_catalog() {
        let mut app = PlayerApp::for_tests();
        let id = app
            .custom_routines
            .create(
                "Mine",
                custom(&[StageAction::MailRewards, StageAction::Emporium]),
            )
            .unwrap();
        let message = app.settings_message();
        assert_eq!(message.routines.len(), 1);
        assert_eq!(message.routines[0].id, id);
        assert_eq!(message.routines[0].name, "Mine");
        assert_eq!(message.routines[0].steps, ["mail_rewards", "emporium"]);
        let expected: Vec<StageAction> = DailyCategory::ALL
            .iter()
            .flat_map(|category| category.actions().iter().copied())
            .collect();
        assert_eq!(message.catalog.len(), expected.len());
        for (entry, action) in message.catalog.iter().zip(expected) {
            assert_eq!(entry.custom, custom_routine_allows(action));
            assert_eq!(entry.label, action.label());
            assert_eq!(
                serde_json::to_value(action).unwrap(),
                serde_json::Value::String(entry.id.clone())
            );
        }
        assert_eq!(message.actions.len(), RemoteAction::ALL.len() - 1);
        for (id, value) in &message.actions {
            assert!(ActionPatch::from_wire(id, value.clone()).is_some(), "{id}");
        }
    }

    #[test]
    fn state_during_a_custom_run_names_the_routine() {
        let mut app = PlayerApp::for_tests();
        let steps = [StageAction::MailRewards, StageAction::Emporium];
        let id = app.custom_routines.create("Mine", custom(&steps)).unwrap();
        app.busy = true;
        app.active_action = Some(StageAction::Daily);
        app.running_routine = Some(id);
        app.daily_step = Some(1);
        let state = app.remote_state();
        let wire = format!("routine:{id}");
        assert_eq!(state.action.as_deref(), Some(wire.as_str()));
        assert!(state.actions.contains(&ActionInfo {
            id: wire,
            label: "Mine".into(),
        }));
        assert_eq!(
            state.daily,
            Some(DailyProgress {
                step: 1,
                steps: steps.iter().map(|step| step.label().to_string()).collect(),
            })
        );
    }
}
