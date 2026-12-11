//! Running actions on the device thread and reporting their progress.

use super::*;
use crate::afk_journey::error::ActionError;
use crate::routine::{RoutineOutcome, StepError};

impl PlayerApp {
    pub(super) fn run_device_action<F>(&mut self, label: &'static str, action: F)
    where
        F: FnOnce(String) -> Result<String, String> + Send + 'static,
    {
        let Some(serial) = self.selected_serial() else {
            self.log(tr!("app-run-select-a-connected-device-first"));
            return;
        };
        self.busy = true;
        self.log(format!("{label} …"));
        let sender = self.sender.clone();
        thread::spawn(move || {
            let message = match action(serial) {
                Ok(details) => format!("{label}: {details}"),
                Err(error) => {
                    tr!("app-run-label-failed-error", label = label, error = error)
                }
            };
            let _ = sender.send(Event::log(message));
            let _ = sender.send(Event::Busy(false));
        });
    }

    /// Starts `action` on the selected device. An error is the text the
    /// dashboard shows (most also set `action_error`); the phone gets it as ack.
    pub(super) fn start_action(&mut self, action: StageAction) -> Result<(), String> {
        if self.busy {
            return Err(tr!("remote-error-busy").into());
        }
        // Fishing is still work in progress: ask every time before it starts.
        // The phone cannot start it (no such remote action).
        if action == StageAction::Fishing && !std::mem::take(&mut self.fishing_warning_accepted) {
            self.fishing_warning_open = true;
            return Ok(());
        }
        self.clear_run_notices();
        if action == StageAction::Daily {
            self.daily_notice = None;
        }
        if matches!(
            action,
            StageAction::HeroScan
                | StageAction::GuildScan
                | StageAction::HeroDatabase
                | StageAction::HeroBoxScan
        ) {
            self.scan_exports.retain(|(owner, _)| *owner != action);
        }
        let (routine, kind) = if action == StageAction::Daily {
            (self.daily_routine.clone(), RunKind::Daily)
        } else {
            let routine = Routine {
                steps: vec![action],
                ..self.daily_routine.clone()
            };
            (routine, RunKind::Single(action))
        };
        self.launch(routine, kind, action.label().to_string())
            .inspect_err(|error| self.action_error = Some((action, error.clone())))
    }

    /// Starts the custom routine `id` with the Daily runner. Its steps are
    /// copied now; `running_routine` names it until the run ends.
    pub(super) fn start_custom_routine(&mut self, id: u32) -> Result<(), String> {
        if self.busy {
            return Err(tr!("remote-error-busy").into());
        }
        let Some(custom) = self.custom_routines.get(id).cloned() else {
            return Err(tr!("custom-routine-unknown").into());
        };
        self.clear_run_notices();
        self.launch(custom.routine, RunKind::Custom(id), custom.name)
            .inspect_err(|error| self.custom_error = Some((id, error.clone())))
    }

    fn clear_run_notices(&mut self) {
        self.action_error = None;
        self.custom_error = None;
        self.recovery_notice = None;
        self.daily_step = None;
    }

    /// Checks `routine` and runs its steps on a new thread. `label` names the
    /// run in the log.
    fn launch(&mut self, routine: Routine, kind: RunKind, label: String) -> Result<(), String> {
        if routine.steps.is_empty() {
            return Err(match kind {
                RunKind::Custom(_) => tr!("app-run-add-at-least-one-step-routine"),
                _ => tr!("app-run-add-at-least-one-step-in"),
            }
            .into());
        }
        let settings = RunSettings {
            selection: self.stage_selection,
            towers: self.tower_selection,
            dura_sweep: self.dura_sweep_when_available,
            dream_spend_gold: self.dream_spend_gold,
            dream_battle_limit: self.dream_battle_limit,
            battle: self.battle_options,
            arena: self.arena_settings,
            supreme: self.supreme_settings,
            diamond_hourglasses: routine.diamond_hourglasses,
            emporium: routine.emporium,
            homestead: routine.homestead,
            guild_scan: self.guild_scan.clone(),
            hero_db_max_age_days: self.hero_db_max_age_days,
        };
        for step in &routine.steps {
            if settings.mode(*step).is_none() {
                return Err(tr!(
                    "app-run-select-stages-or-towers-for-label",
                    label = step.label()
                ));
            }
        }
        let Some(serial) = self.selected_serial() else {
            return Err(tr!("app-run-connect-a-device-in-settings-first").into());
        };
        self.activity.start(
            settings.mode(routine.steps[0]).expect("steps validated"),
            Instant::now(),
        );
        let cancelled = Arc::new(AtomicBool::new(false));
        self.stage_cancel = Some(cancelled.clone());
        let action = kind.action();
        self.active_action = Some(action);
        if let RunKind::Custom(id) = kind {
            self.running_routine = Some(id);
        }
        self.busy = true;
        self.log(tr!("app-run-label-started", label = label.as_str()));
        let sender = self.sender.clone();
        thread::spawn(move || {
            let mut progression = progression::RunState::default();
            let daily_steps = routine.steps.clone();
            let is_routine = kind.is_routine();
            let mut reached = 0;
            let mut failed = Vec::new();
            let outcome = routine.run(
                &cancelled,
                |index, step| {
                    reached = index;
                    if is_routine {
                        let _ = sender.send(Event::DailyStep(index));
                    }
                    run_step(
                        &serial,
                        step,
                        is_routine,
                        &settings,
                        &mut progression,
                        &cancelled,
                        &sender,
                    )
                },
                |step, error, next| {
                    let result = after_failed_step(&serial, step, error, next, &cancelled, &sender);
                    if result.is_ok() {
                        failed.push((step, error.to_string()));
                    }
                    result
                },
            );
            let result = outcome.and_then(|outcome| failed_steps(&label, is_routine, &outcome));
            let ended_early = result.as_ref().err().cloned();
            let (message, error) = match result {
                Ok(None) => (tr!("app-run-label-finished", label = label.as_str()), None),
                // A routine with failed steps shows its summary where errors appear.
                Ok(Some(summary)) => (summary.clone(), Some(summary)),
                Err(error) => (
                    tr!(
                        "app-run-label-stopped-error",
                        label = label.as_str(),
                        error = error
                    ),
                    Some(error),
                ),
            };
            let _ = sender.send(Event::log(message));
            if kind == RunKind::Daily {
                let _ = sender.send(Event::DailyFinished(remote_bridge::DailyRun {
                    steps: daily_steps,
                    reached,
                    failed,
                    error: ended_early,
                    stopped: cancelled.load(Ordering::Relaxed),
                }));
            }
            let error = error.filter(|_| !cancelled.load(Ordering::Relaxed));
            let _ = sender.send(Event::StagesFinished(action, error));
            let _ = sender.send(Event::Busy(false));
        });
        Ok(())
    }
}

/// What a run started: one action, the Daily, or a custom routine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunKind {
    Single(StageAction),
    Daily,
    Custom(u32),
}

impl RunKind {
    /// The action the dashboard and the phone see as running. A custom
    /// routine runs as the Daily; `running_routine` tells them apart.
    fn action(self) -> StageAction {
        match self {
            Self::Single(action) => action,
            Self::Daily | Self::Custom(_) => StageAction::Daily,
        }
    }

    /// Routines report each step and list their failed steps at the end.
    fn is_routine(self) -> bool {
        !matches!(self, Self::Single(_))
    }
}

/// The summary of a run that was not stopped early: `None` when every step
/// finished, the failed steps for a routine. A single action that failed is
/// still reported as stopped with its error.
fn failed_steps(
    label: &str,
    routine: bool,
    outcome: &RoutineOutcome,
) -> Result<Option<String>, String> {
    match outcome.failed.as_slice() {
        [] => Ok(None),
        [(step, error)] if !routine => Err(format!("{} · {error}", step.label())),
        failed => Ok(Some(tr!(
            "app-run-label-finished-failed-steps",
            label = label,
            steps = failed
                .iter()
                .map(|(step, _)| step.label())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Logs a failed Daily step and returns the game to the main screen before
/// the next step. Failing to get there ends the Daily (see `Routine::run`).
fn after_failed_step(
    serial: &str,
    step: StageAction,
    error: &str,
    next: Option<StageAction>,
    cancelled: &AtomicBool,
    sender: &Sender<Event>,
) -> Result<(), StepError> {
    let Some(next) = next else {
        let _ = sender.send(Event::log(tr!(
            "app-run-step-failed",
            step = step.label(),
            error = error
        )));
        return Ok(());
    };
    let _ = sender.send(Event::log(tr!(
        "app-run-step-failed-continuing",
        step = step.label(),
        error = error,
        next = next.label()
    )));
    crate::afk_journey::recovery::run(
        serial,
        cancelled,
        |_, _| {
            crate::afk_journey::afk_stages::return_to_main_screen(
                serial,
                cancelled,
                &mut |message| {
                    let _ = sender.send(Event::log(message));
                },
            )
            .map(|()| 0)
        },
        |message| {
            let _ = sender.send(Event::RecoveryStatus(message));
        },
        |event| {
            let _ = sender.send(Event::Activity(event));
        },
    )
    .map(|_| ())
    .map_err(step_error)
}

/// Only Stop and a recovery that gave up end a Daily; every other error ends
/// just the step that raised it.
fn step_error(error: ActionError) -> StepError {
    if error.ends_the_run() {
        StepError::Fatal(error.into())
    } else {
        StepError::Step(error.into())
    }
}

pub(super) fn run_step(
    serial: &str,
    action: StageAction,
    daily: bool,
    settings: &RunSettings,
    progression: &mut progression::RunState,
    cancelled: &AtomicBool,
    sender: &Sender<Event>,
) -> Result<u32, StepError> {
    let mode = settings.mode(action).ok_or_else(|| {
        StepError::Step(tr!(
            "app-run-select-stages-or-towers-for-label",
            label = action.label()
        ))
    })?;
    let mut log = |message| {
        let _ = sender.send(Event::log(message));
    };
    if matches!(
        mode,
        GameMode::HeroScan | GameMode::GuildScan | GameMode::HeroDatabase | GameMode::HeroBoxScan
    ) {
        return scanner::run(
            serial,
            mode,
            &scanner::ScanOptions {
                guild: &settings.guild_scan,
                hero_db_max_age_days: settings.hero_db_max_age_days,
            },
            cancelled,
            &mut log,
            &mut |event| {
                let _ = sender.send(Event::Activity(event));
            },
            &mut |path| {
                let _ = sender.send(Event::ScanExport(action, path));
            },
        )
        .map_err(step_error);
    }
    let mut collection = crate::afk_journey::daily::Cursor::default();
    let mut extras = crate::afk_journey::daily_extras::Cursor::default();
    let mut ranking = crate::afk_journey::phase_rewards::Cursor::default();
    let mut dream_cursor = dream_realm::Cursor::default();
    let mut menu_cursor = menu_rewards::Cursor::default();
    crate::afk_journey::recovery::run(
        serial,
        cancelled,
        |checkpoint, report| {
            let battle = || settings.battle[action.index()].battle_settings(mode);
            match action {
                StageAction::AfkStages => crate::afk_journey::afk_stages::run_selected(
                    serial,
                    battle(),
                    checkpoint.stages(settings.selection),
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::SeasonLegendTrial => crate::afk_journey::legend_trial::run(
                    serial,
                    battle(),
                    checkpoint.towers(settings.towers),
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::UnionCampaign => crate::afk_journey::union_campaign::run(
                    serial,
                    battle(),
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::DurasTrials => crate::afk_journey::duras_trials::run(
                    serial,
                    battle(),
                    settings.dura_sweep,
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::Arena => crate::afk_journey::arena::run(
                    serial,
                    PvpSettings::Arena(settings.arena),
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::SupremeArena => crate::afk_journey::arena::run(
                    serial,
                    PvpSettings::Supreme(settings.supreme),
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::DreamRealm => dream_realm::run(
                    serial,
                    dream_realm::Settings {
                        daily,
                        spend_gold: settings.dream_spend_gold,
                        max_battles: settings.dream_battle_limit,
                    },
                    &mut dream_cursor,
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::AfkRewards | StageAction::FreeHourglasses => {
                    let kind = if action == StageAction::AfkRewards {
                        crate::afk_journey::daily::Collection::AfkRewards
                    } else {
                        crate::afk_journey::daily::Collection::FreeHourglasses
                    };
                    crate::afk_journey::daily::run(
                        serial,
                        kind,
                        &mut collection,
                        cancelled,
                        &mut log,
                        report,
                    )
                }
                StageAction::DiamondHourglasses | StageAction::StageRewards => {
                    crate::afk_journey::daily_extras::run(
                        serial,
                        mode,
                        settings.diamond_hourglasses,
                        &mut extras,
                        cancelled,
                        &mut log,
                        report,
                    )
                }
                StageAction::SeasonRankingRewards => crate::afk_journey::phase_rewards::run(
                    serial,
                    &mut ranking,
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::FriendRewards
                | StageAction::MailRewards
                | StageAction::BattlePassRewards
                | StageAction::DailyQuestRewards
                | StageAction::GuildQuestRewards => {
                    menu_rewards::run(serial, mode, &mut menu_cursor, cancelled, &mut log, report)
                }
                StageAction::CollectAffinity
                | StageAction::LevelUpHeroes
                | StageAction::EquipNewEquipment
                | StageAction::ForgeEquipment
                | StageAction::HomesteadRequests
                | StageAction::Emporium
                | StageAction::SinglePull
                | StageAction::EssenceSwap => progression::run(
                    serial,
                    mode,
                    progression::StepSettings {
                        emporium: settings.emporium,
                        homestead: settings.homestead,
                    },
                    progression,
                    cancelled,
                    &mut log,
                    report,
                ),
                StageAction::Daily => Err("A Daily routine cannot contain itself.".into()),
                StageAction::Fishing => {
                    crate::afk_journey::fishing::run(serial, cancelled, &mut log, report)
                }
                StageAction::HeroScan
                | StageAction::GuildScan
                | StageAction::HeroDatabase
                | StageAction::HeroBoxScan => {
                    unreachable!()
                }
            }
        },
        |message| {
            let _ = sender.send(Event::RecoveryStatus(message));
        },
        |event| {
            let _ = sender.send(Event::Activity(event));
        },
    )
    .map_err(step_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daily_lists_its_failed_steps_and_a_single_action_still_stops() {
        let mut outcome = RoutineOutcome::default();
        let daily = StageAction::Daily.label();
        assert_eq!(failed_steps(daily, true, &outcome), Ok(None));
        outcome.failed = vec![
            (StageAction::CollectAffinity, "Could not verify".into()),
            (StageAction::Arena, "no opponent".into()),
        ];
        let summary = failed_steps(daily, true, &outcome).unwrap().unwrap();
        assert!(
            summary.contains(StageAction::CollectAffinity.label()),
            "{summary}"
        );
        assert!(summary.contains(StageAction::Arena.label()), "{summary}");
        outcome.failed.truncate(1);
        assert_eq!(
            failed_steps(StageAction::CollectAffinity.label(), false, &outcome),
            Err(format!(
                "{} · Could not verify",
                StageAction::CollectAffinity.label()
            ))
        );
    }

    fn app_with_routine(steps: Vec<StageAction>) -> (PlayerApp, u32) {
        let mut app = PlayerApp::for_tests();
        let id = app
            .custom_routines
            .create(
                "Morning",
                Routine {
                    steps,
                    ..Routine::default()
                },
            )
            .unwrap();
        (app, id)
    }

    #[test]
    fn an_unknown_custom_routine_does_not_start() {
        let mut app = PlayerApp::for_tests();
        assert_eq!(
            app.start_custom_routine(7),
            Err(tr!("custom-routine-unknown").to_string())
        );
        assert!(!app.busy);
        assert_eq!(app.running_routine, None);
    }

    #[test]
    fn an_empty_custom_routine_asks_for_a_step() {
        let (mut app, id) = app_with_routine(Vec::new());
        let error = tr!("app-run-add-at-least-one-step-routine").to_string();
        assert_eq!(app.start_custom_routine(id), Err(error.clone()));
        assert_eq!(app.custom_error, Some((id, error)));
        assert!(!app.busy);
        assert_eq!(app.running_routine, None);
    }

    #[test]
    fn a_custom_routine_does_not_start_while_busy() {
        let (mut app, id) = app_with_routine(vec![StageAction::MailRewards]);
        app.busy = true;
        assert_eq!(
            app.start_custom_routine(id),
            Err(tr!("remote-error-busy").to_string())
        );
        assert_eq!(app.running_routine, None);
        assert!(app.stage_cancel.is_none());
    }

    #[test]
    fn a_custom_routine_needs_a_device_and_shows_the_error_on_its_row() {
        let (mut app, id) = app_with_routine(vec![StageAction::MailRewards]);
        let error = tr!("app-run-connect-a-device-in-settings-first").to_string();
        assert_eq!(app.start_custom_routine(id), Err(error.clone()));
        assert_eq!(app.custom_error, Some((id, error)));
        // The Daily card keeps its own error line.
        assert_eq!(app.action_error, None);
        assert!(!app.busy);
        assert_eq!(app.running_routine, None);
    }

    #[test]
    fn a_routine_run_ends_and_clears_the_running_routine() {
        let (mut app, id) = app_with_routine(vec![StageAction::MailRewards]);
        app.busy = true;
        app.active_action = Some(StageAction::Daily);
        app.running_routine = Some(id);
        app.sender
            .send(Event::StagesFinished(
                StageAction::Daily,
                Some("no mail".into()),
            ))
            .unwrap();
        app.sender.send(Event::Busy(false)).unwrap();
        app.receive_events(&egui::Context::default());
        assert_eq!(app.running_routine, None);
        assert_eq!(app.custom_error, Some((id, "no mail".into())));
        assert_eq!(app.action_error, None);
    }

    #[test]
    fn stopping_a_custom_run_names_the_routine() {
        let (mut app, id) = app_with_routine(vec![StageAction::MailRewards]);
        app.busy = true;
        app.stage_cancel = Some(Arc::new(AtomicBool::new(false)));
        app.active_action = Some(StageAction::Daily);
        app.running_routine = Some(id);
        app.request_stop(remote_bridge::StopSource::Pc).unwrap();
        assert_eq!(
            app.logs.back(),
            Some(&tr!(
                "app-dashboard-stop-requested-for-label",
                label = "Morning"
            ))
        );
    }

    #[test]
    fn only_stop_and_a_failed_recovery_are_fatal_for_a_daily() {
        assert!(matches!(
            step_error(ActionError::Cancelled),
            StepError::Fatal(_)
        ));
        assert!(matches!(
            step_error(ActionError::Unrecoverable(
                "ADB is still unavailable".into()
            )),
            StepError::Fatal(_)
        ));
        assert_eq!(
            step_error("Could not verify the hero profile".into()),
            StepError::Step("Could not verify the hero profile".into())
        );
    }
}
