use crate::{activity::GameMode, localization::tr};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    AfkStages,
    SeasonLegendTrial,
    UnionCampaign,
    DurasTrials,
    Arena,
    SupremeArena,
    Daily,
    AfkRewards,
    FreeHourglasses,
    DiamondHourglasses,
    StageRewards,
    SeasonRankingRewards,
    DreamRealm,
    FriendRewards,
    MailRewards,
    BattlePassRewards,
    DailyQuestRewards,
    GuildQuestRewards,
    CollectAffinity,
    LevelUpHeroes,
    EquipNewEquipment,
    Emporium,
    SinglePull,
    EssenceSwap,
    HeroScan,
    GuildScan,
    HeroDatabase,
    HeroBoxScan,
    Fishing,
    ForgeEquipment,
    HomesteadRequests,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DailyCategory {
    Rewards,
    Battles,
    Heroes,
    Shop,
}

impl DailyCategory {
    pub const ALL: [Self; 4] = [Self::Rewards, Self::Battles, Self::Heroes, Self::Shop];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rewards => tr!("routine-rewards"),
            Self::Battles => tr!("routine-battles"),
            Self::Heroes => tr!("routine-heroes"),
            Self::Shop => tr!("routine-shop"),
        }
    }

    pub fn actions(self) -> &'static [Action] {
        match self {
            Self::Rewards => &[
                Action::AfkRewards,
                Action::FreeHourglasses,
                Action::DiamondHourglasses,
                Action::StageRewards,
                Action::SeasonRankingRewards,
                Action::FriendRewards,
                Action::MailRewards,
                Action::BattlePassRewards,
                Action::DailyQuestRewards,
                Action::GuildQuestRewards,
                Action::HomesteadRequests,
            ],
            Self::Battles => &[
                Action::AfkStages,
                Action::SeasonLegendTrial,
                Action::UnionCampaign,
                Action::DurasTrials,
                Action::Arena,
                Action::SupremeArena,
                Action::DreamRealm,
            ],
            Self::Heroes => &[
                Action::CollectAffinity,
                Action::LevelUpHeroes,
                Action::EquipNewEquipment,
            ],
            Self::Shop => &[Action::Emporium, Action::SinglePull, Action::EssenceSwap],
        }
    }
}

impl Action {
    pub fn index(self) -> usize {
        match self {
            Self::AfkStages => 0,
            Self::SeasonLegendTrial => 1,
            Self::UnionCampaign => 2,
            Self::DurasTrials => 3,
            Self::Arena => 4,
            Self::SupremeArena => 5,
            Self::Daily => 6,
            Self::AfkRewards => 7,
            Self::FreeHourglasses => 8,
            Self::DiamondHourglasses => 9,
            Self::StageRewards => 10,
            Self::SeasonRankingRewards => 11,
            Self::DreamRealm => 12,
            Self::FriendRewards => 13,
            Self::MailRewards => 14,
            Self::BattlePassRewards => 15,
            Self::DailyQuestRewards => 16,
            Self::GuildQuestRewards => 17,
            Self::CollectAffinity => 18,
            Self::LevelUpHeroes => 19,
            Self::EquipNewEquipment => 20,
            Self::Emporium => 21,
            Self::SinglePull => 22,
            Self::EssenceSwap => 23,
            Self::HeroScan => 24,
            Self::GuildScan => 25,
            Self::Fishing => 26,
            Self::HeroDatabase => 27,
            Self::HeroBoxScan => 28,
            Self::ForgeEquipment => 29,
            Self::HomesteadRequests => 30,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AfkStages => GameMode::AfkStages.label(),
            Self::SeasonLegendTrial => "Season Legend Trial",
            Self::UnionCampaign => "Union Campaign",
            Self::DurasTrials => "Dura’s Trials",
            Self::Arena => "Arena",
            Self::SupremeArena => "Supreme Arena",
            Self::DreamRealm => GameMode::DreamRealm.label(),
            Self::FriendRewards => GameMode::FriendRewards.label(),
            Self::MailRewards => GameMode::MailRewards.label(),
            Self::BattlePassRewards => GameMode::BattlePassRewards.label(),
            Self::DailyQuestRewards => GameMode::DailyQuestRewards.label(),
            Self::GuildQuestRewards => GameMode::GuildQuestRewards.label(),
            Self::CollectAffinity => GameMode::CollectAffinity.label(),
            Self::LevelUpHeroes => GameMode::LevelUpHeroes.label(),
            Self::EquipNewEquipment => GameMode::EquipNewEquipment.label(),
            Self::Emporium => GameMode::Emporium.label(),
            Self::SinglePull => GameMode::SinglePull.label(),
            Self::EssenceSwap => GameMode::EssenceSwap.label(),
            Self::HeroScan => GameMode::HeroScan.label(),
            Self::GuildScan => GameMode::GuildScan.label(),
            Self::HeroDatabase => GameMode::HeroDatabase.label(),
            Self::HeroBoxScan => GameMode::HeroBoxScan.label(),
            Self::Fishing => GameMode::Fishing.label(),
            Self::ForgeEquipment => GameMode::ForgeEquipment.label(),
            Self::HomesteadRequests => GameMode::HomesteadRequests.label(),
            Self::Daily => "Daily",
            Self::AfkRewards => tr!("routine-afk-rewards-2-claims"),
            Self::FreeHourglasses => tr!("routine-free-hourglasses-up-to-3"),
            Self::DiamondHourglasses => tr!("activity-diamond-hourglasses"),
            Self::StageRewards => tr!("activity-afk-stage-rewards"),
            Self::SeasonRankingRewards => tr!("routine-season-phase-ranking-rewards"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub steps: Vec<Action>,
    #[serde(default)]
    pub diamond_hourglasses: DiamondHourglassSettings,
    #[serde(default)]
    pub emporium: EmporiumSettings,
    #[serde(default)]
    pub homestead: HomesteadSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmporiumSettings {
    pub diamonds: u32,
    pub pal_coins: u32,
    pub dream_fragments: u32,
    pub full_price_affinity: bool,
}

/// How far Homestead Requests goes in one run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomesteadGoal {
    /// Until the Requests bar shows the daily maximum.
    #[default]
    DailyReward,
    /// Until the Stamina no longer covers a crafting batch.
    AllStamina,
}

/// Older routines stored a craft limit here; those fields are ignored and
/// load as the default goal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomesteadSettings {
    pub goal: HomesteadGoal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiamondHourglassSettings {
    pub purchases: u32,
    pub budget: u32,
}

impl Default for DiamondHourglassSettings {
    fn default() -> Self {
        Self {
            purchases: 1,
            budget: 50,
        }
    }
}

impl DiamondHourglassSettings {
    pub fn permits(self, count: u32, reserved: u32, price: u32) -> bool {
        price > 0
            && count < self.purchases.min(10)
            && reserved
                .checked_add(price)
                .is_some_and(|cost| cost <= self.budget.min(5000))
    }
}

impl Default for Routine {
    fn default() -> Self {
        Self {
            steps: vec![Action::AfkRewards, Action::FreeHourglasses],
            diamond_hourglasses: DiamondHourglassSettings::default(),
            emporium: EmporiumSettings::default(),
            homestead: HomesteadSettings::default(),
        }
    }
}

/// Why a step of a routine ended without finishing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    /// Only this step failed. A Daily notes it and goes on with its next step.
    Step(String),
    /// Going on is pointless, so the whole run ends: Stop was pressed, the ADB
    /// device stayed gone after the reconnect attempts, or the game could not
    /// be restarted after the restart attempts.
    Fatal(String),
}

/// What a routine did when it ran to its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutineOutcome {
    pub total: u32,
    /// Steps that failed, in order, with their error.
    pub failed: Vec<(Action, String)>,
}

impl Routine {
    /// Runs every step in order. A step that fails with [`StepError::Step`]
    /// is noted; `after_failure` then gets the game back to a known screen
    /// before the next step (it is told there is none after the last step).
    /// The run ends early only when Stop is pressed, a step fails with
    /// [`StepError::Fatal`], or `after_failure` fails: without a known screen
    /// every later step would start from a guess.
    pub fn run(
        &self,
        cancelled: &std::sync::atomic::AtomicBool,
        mut execute: impl FnMut(usize, Action) -> Result<u32, StepError>,
        mut after_failure: impl FnMut(Action, &str, Option<Action>) -> Result<(), StepError>,
    ) -> Result<RoutineOutcome, String> {
        self.validate()?;
        let mut outcome = RoutineOutcome::default();
        for (index, step) in self.steps.iter().copied().enumerate() {
            crate::afk_journey::vision::ensure_not_cancelled(cancelled)?;
            let error = match execute(index, step) {
                Ok(count) => {
                    outcome.total = outcome.total.saturating_add(count);
                    continue;
                }
                Err(StepError::Fatal(error)) => return Err(format!("{} · {error}", step.label())),
                Err(StepError::Step(error)) => error,
            };
            if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(format!("{} · {error}", step.label()));
            }
            let next = self.steps.get(index + 1).copied();
            if let Err(StepError::Step(reason) | StepError::Fatal(reason)) =
                after_failure(step, &error, next)
            {
                return Err(format!("{} · {error} · {reason}", step.label()));
            }
            outcome.failed.push((step, error));
        }
        Ok(outcome)
    }
    pub fn validate(&self) -> Result<(), String> {
        for (index, action) in self.steps.iter().enumerate() {
            if *action == Action::Daily || self.steps[..index].contains(action) {
                return Err(tr!("routine-the-daily-routine-contains-an-invalid").into());
            }
        }
        Ok(())
    }

    pub fn place(&mut self, action: Action, mut position: usize) {
        if action == Action::Daily {
            return;
        }
        position = position.min(self.steps.len());
        if let Some(previous) = self.steps.iter().position(|step| *step == action) {
            self.steps.remove(previous);
            if previous < position {
                position -= 1;
            }
        }
        self.steps.insert(position, action);
    }

    pub fn load() -> Result<Self, String> {
        let path = crate::settings::file("daily-routine.json").map_err(|e| e.to_string())?;
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(error) => return Err(error.to_string()),
        };
        let routine: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        routine.validate()?;
        Ok(routine)
    }

    pub fn save(&self) -> Result<(), String> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::settings::write("daily-routine.json", &bytes).map_err(|e| e.to_string())
    }
}

/// Whether an action may be a step of a custom routine: only the rewards,
/// heroes and shop actions, never battles or the scan/utility modes.
pub fn custom_routine_allows(action: Action) -> bool {
    [
        DailyCategory::Rewards,
        DailyCategory::Heroes,
        DailyCategory::Shop,
    ]
    .iter()
    .any(|category| category.actions().contains(&action))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_routine_loads_with_default_homestead_settings() {
        let routine: Routine = serde_json::from_str(r#"{"steps":["afk_rewards"]}"#).unwrap();
        assert_eq!(routine.homestead, HomesteadSettings::default());
    }

    #[test]
    fn a_saved_craft_limit_loads_as_the_daily_goal() {
        let routine: Routine = serde_json::from_str(
            r#"{"steps":[],"homestead":{"stop":"stamina","item_limit":80,"stamina_target":4000}}"#,
        )
        .unwrap();
        assert_eq!(routine.homestead.goal, HomesteadGoal::DailyReward);
        let routine: Routine =
            serde_json::from_str(r#"{"steps":[],"homestead":{"goal":"all_stamina"}}"#).unwrap();
        assert_eq!(routine.homestead.goal, HomesteadGoal::AllStamina);
    }

    #[test]
    fn homestead_requests_is_a_daily_reward_step() {
        assert!(DailyCategory::Rewards
            .actions()
            .contains(&Action::HomesteadRequests));
        assert!(custom_routine_allows(Action::HomesteadRequests));
    }

    #[test]
    fn custom_routine_allows_only_rewards_heroes_and_shop_actions() {
        for category in [
            DailyCategory::Rewards,
            DailyCategory::Heroes,
            DailyCategory::Shop,
        ] {
            for action in category.actions() {
                assert!(custom_routine_allows(*action), "{action:?}");
            }
        }
        for action in DailyCategory::Battles.actions() {
            assert!(!custom_routine_allows(*action), "{action:?}");
        }
        for action in [
            Action::Daily,
            Action::HeroScan,
            Action::GuildScan,
            Action::HeroDatabase,
            Action::HeroBoxScan,
            Action::Fishing,
            Action::ForgeEquipment,
        ] {
            assert!(!custom_routine_allows(action), "{action:?}");
        }
    }

    #[test]
    fn paid_budget_is_bounded_and_old_routines_remain_free_only() {
        let old: Routine =
            serde_json::from_str(r#"{"steps":["afk_rewards","free_hourglasses"]}"#).unwrap();
        assert_eq!(old, Routine::default());
        let settings = DiamondHourglassSettings {
            purchases: 3,
            budget: 150,
        };
        assert!(settings.permits(0, 0, 50));
        assert!(settings.permits(1, 50, 100));
        assert!(!settings.permits(2, 150, 100));
        assert!(!settings.permits(3, 0, 50));
        assert!(!settings.permits(0, 0, 0));
        assert!(!settings.permits(0, u32::MAX, 50));
        assert!(!DiamondHourglassSettings {
            purchases: 1,
            budget: 0
        }
        .permits(0, 0, 50));
    }

    #[test]
    fn moving_steps_preserves_order_and_rejects_nested_or_duplicate_routines() {
        let mut routine = Routine::default();
        routine.place(Action::Arena, 1);
        routine.place(Action::AfkRewards, 3);
        assert_eq!(
            routine.steps,
            [Action::Arena, Action::FreeHourglasses, Action::AfkRewards]
        );
        routine.place(Action::FreeHourglasses, 0);
        routine.place(Action::Daily, 0);
        assert_eq!(
            routine.steps,
            [Action::FreeHourglasses, Action::Arena, Action::AfkRewards]
        );
        let restored: Routine =
            serde_json::from_slice(&serde_json::to_vec(&routine).unwrap()).unwrap();
        assert_eq!(restored, routine);
        routine.steps.push(Action::Arena);
        assert!(routine.validate().is_err());
        routine.steps = vec![Action::Daily];
        assert!(routine.validate().is_err());
    }

    fn three_steps() -> Routine {
        Routine {
            steps: vec![Action::AfkRewards, Action::CollectAffinity, Action::Arena],
            ..Routine::default()
        }
    }

    #[test]
    fn a_failed_step_is_noted_and_the_daily_goes_on_with_the_next_step() {
        use std::sync::atomic::AtomicBool;
        let mut seen = Vec::new();
        let mut recovered = Vec::new();
        let outcome = three_steps()
            .run(
                &AtomicBool::new(false),
                |_, step| {
                    seen.push(step);
                    match step {
                        Action::CollectAffinity => {
                            Err(StepError::Step("Could not verify the hero profile".into()))
                        }
                        _ => Ok(2),
                    }
                },
                |step, error, next| {
                    recovered.push((step, error.to_owned(), next));
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(
            seen,
            [Action::AfkRewards, Action::CollectAffinity, Action::Arena]
        );
        assert_eq!(
            recovered,
            [(
                Action::CollectAffinity,
                "Could not verify the hero profile".to_owned(),
                Some(Action::Arena)
            )]
        );
        assert_eq!(outcome.total, 4);
        assert_eq!(
            outcome.failed,
            [(
                Action::CollectAffinity,
                "Could not verify the hero profile".to_owned()
            )]
        );
    }

    #[test]
    fn a_failed_last_step_is_listed_without_returning_to_the_main_screen() {
        use std::sync::atomic::AtomicBool;
        let mut nexts = Vec::new();
        let outcome = three_steps()
            .run(
                &AtomicBool::new(false),
                |_, step| match step {
                    Action::Arena => Err(StepError::Step("no opponent".into())),
                    _ => Ok(1),
                },
                |_, _, next| {
                    nexts.push(next);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(nexts, [None]);
        assert_eq!(outcome.failed, [(Action::Arena, "no opponent".to_owned())]);
        assert_eq!(outcome.total, 2);
    }

    #[test]
    fn stop_ends_the_daily_before_the_next_step() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let cancelled = AtomicBool::new(false);
        let mut seen = Vec::new();
        // Stop pressed while a step runs: the step's own error is not a reason to go on.
        assert!(three_steps()
            .run(
                &cancelled,
                |_, step| {
                    seen.push(step);
                    cancelled.store(true, Ordering::Relaxed);
                    Err(StepError::Step("Cancelled by user.".into()))
                },
                |_, _, _| panic!("Stop must not lead to the next step"),
            )
            .is_err());
        assert_eq!(seen, [Action::AfkRewards]);
        // Stop pressed after a step finished.
        cancelled.store(false, Ordering::Relaxed);
        seen.clear();
        assert!(three_steps()
            .run(
                &cancelled,
                |_, step| {
                    seen.push(step);
                    cancelled.store(true, Ordering::Relaxed);
                    Ok(1)
                },
                |_, _, _| Ok(()),
            )
            .is_err());
        assert_eq!(seen, [Action::AfkRewards]);
    }

    #[test]
    fn a_fatal_error_or_a_lost_main_screen_ends_the_daily() {
        use std::sync::atomic::AtomicBool;
        let mut seen = Vec::new();
        let error = three_steps()
            .run(
                &AtomicBool::new(false),
                |_, step| {
                    seen.push(step);
                    Err(StepError::Fatal("ADB is still unavailable".into()))
                },
                |_, _, _| panic!("a fatal error must not lead to the next step"),
            )
            .unwrap_err();
        assert_eq!(seen, [Action::AfkRewards]);
        assert!(error.contains("ADB is still unavailable"), "{error}");
        seen.clear();
        let error = three_steps()
            .run(
                &AtomicBool::new(false),
                |_, step| {
                    seen.push(step);
                    Err(StepError::Step("dialog changed".into()))
                },
                |_, _, _| Err(StepError::Step("Could not reach the main screen.".into())),
            )
            .unwrap_err();
        assert_eq!(seen, [Action::AfkRewards]);
        assert!(
            error.contains("Could not reach the main screen."),
            "{error}"
        );
    }
}
