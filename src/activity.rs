use crate::localization::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GameMode {
    SeasonAfkStages,
    AfkStages,
    SeasonLegendTrial(LegendTower),
    UnionCampaign,
    DurasTrials,
    Arena,
    SupremeArena,
    DreamRealm,
    AfkRewards,
    FreeHourglasses,
    DiamondHourglasses,
    StageRewards,
    SeasonRankingRewards(RankingScope),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RankingScope {
    District,
    Server,
    Guild,
}

impl RankingScope {
    pub const ALL: [Self; 3] = [Self::District, Self::Server, Self::Guild];
    pub fn label(self) -> &'static str {
        match self {
            Self::District => "District",
            Self::Server => "Server",
            Self::Guild => "Guild",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LegendTower {
    Lightbearer,
    Wilder,
    Graveborn,
    Mauler,
}

impl LegendTower {
    pub const ALL: [Self; 4] = [
        Self::Lightbearer,
        Self::Wilder,
        Self::Graveborn,
        Self::Mauler,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lightbearer => "Lightbearer",
            Self::Wilder => "Wilder",
            Self::Graveborn => "Graveborn",
            Self::Mauler => "Mauler",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Lightbearer => "lightbearer",
            Self::Wilder => "wilder",
            Self::Graveborn => "graveborn",
            Self::Mauler => "mauler",
        }
    }
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::SeasonAfkStages => tr!("activity-season-afk-stages"),
            Self::AfkStages => tr!("activity-afk-stages"),
            Self::SeasonLegendTrial(LegendTower::Lightbearer) => "Legend Trial · Lightbearer",
            Self::SeasonLegendTrial(LegendTower::Wilder) => "Legend Trial · Wilder",
            Self::SeasonLegendTrial(LegendTower::Graveborn) => "Legend Trial · Graveborn",
            Self::SeasonLegendTrial(LegendTower::Mauler) => "Legend Trial · Mauler",
            Self::UnionCampaign => "Union Campaign",
            Self::DurasTrials => "Dura’s Trials",
            Self::Arena => "Arena",
            Self::SupremeArena => "Supreme Arena",
            Self::DreamRealm => "Dream Realm",
            Self::AfkRewards => tr!("activity-afk-rewards"),
            Self::FreeHourglasses => tr!("activity-free-hourglasses"),
            Self::DiamondHourglasses => tr!("activity-diamond-hourglasses"),
            Self::StageRewards => tr!("activity-afk-stage-rewards"),
            Self::FriendRewards => tr!("activity-friend-rewards"),
            Self::MailRewards => tr!("activity-mail-rewards"),
            Self::BattlePassRewards => tr!("activity-battle-pass-rewards"),
            Self::DailyQuestRewards => tr!("activity-daily-quest-rewards"),
            Self::GuildQuestRewards => tr!("activity-guild-quest-rewards"),
            Self::CollectAffinity => tr!("activity-collect-affinity"),
            Self::LevelUpHeroes => tr!("activity-level-up-all-heroes"),
            Self::EquipNewEquipment => tr!("activity-equip-new-equipment"),
            Self::Emporium => tr!("activity-emporium-purchases"),
            Self::SinglePull => tr!("activity-noble-tavern-single-pull"),
            Self::EssenceSwap => tr!("activity-essence-swap"),
            Self::HeroScan => "AFKJ Tracker Scan",
            Self::GuildScan => "Guild Manager Scan",
            Self::HeroDatabase => tr!("activity-hero-database"),
            Self::HeroBoxScan => tr!("activity-hero-box-scan"),
            Self::Fishing => tr!("activity-fishing"),
            Self::ForgeEquipment => tr!("activity-forge-equipment"),
            Self::HomesteadRequests => tr!("activity-homestead-requests"),
            Self::SeasonRankingRewards(RankingScope::District) => {
                tr!("activity-season-rewards-district")
            }
            Self::SeasonRankingRewards(RankingScope::Server) => {
                tr!("activity-season-rewards-server")
            }
            Self::SeasonRankingRewards(RankingScope::Guild) => {
                tr!("activity-season-rewards-guild")
            }
        }
    }

    pub fn is_legend_trial(self) -> bool {
        matches!(self, Self::SeasonLegendTrial(_))
    }

    pub fn is_pvp(self) -> bool {
        matches!(self, Self::Arena | Self::SupremeArena)
    }

    pub fn is_collection(self) -> bool {
        matches!(
            self,
            Self::AfkRewards
                | Self::FreeHourglasses
                | Self::DiamondHourglasses
                | Self::StageRewards
                | Self::SeasonRankingRewards(_)
                | Self::FriendRewards
                | Self::MailRewards
                | Self::BattlePassRewards
                | Self::DailyQuestRewards
                | Self::GuildQuestRewards
                | Self::CollectAffinity
                | Self::LevelUpHeroes
                | Self::EquipNewEquipment
                | Self::Emporium
                | Self::SinglePull
                | Self::EssenceSwap
                | Self::HeroScan
                | Self::GuildScan
                | Self::HeroDatabase
                | Self::HeroBoxScan
                | Self::Fishing
                | Self::ForgeEquipment
                | Self::HomesteadRequests
        )
    }

    pub fn has_external_progression(self) -> bool {
        self.is_legend_trial() || matches!(self, Self::UnionCampaign | Self::DurasTrials)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum BattleOutcome {
    Won,
    Lost,
    Scored,
    Unclear,
}

#[derive(Clone, Copy, Debug)]
pub enum ActivityEvent {
    ModeOpening(GameMode),
    ModeEntered(GameMode),
    BattleStarted(GameMode),
    BattleFinished(GameMode, BattleOutcome),
    StageCleared(GameMode),
    Swept(GameMode, u32),
    Collected(GameMode, u32),
    DiamondHourglassesStopped(HourglassStop),
    InviteLetterOverBudget { price: u32, budget: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HourglassStop {
    Disabled,
    FreeAvailable,
    Exhausted,
    LimitReached,
    InsufficientDiamonds {
        price: u32,
        balance: u32,
    },
    OfferUnreadable,
    BalanceUnreadable,
    OfferChanged,
    /// The weekly diamond prompt named another amount than the planned
    /// price. It was cancelled; nothing was bought.
    DiamondPromptOtherCharge {
        price: u32,
    },
}

impl HourglassStop {
    pub fn message(self) -> String {
        match self {
            Self::Disabled => tr!("activity-the-purchase-count-or-budget-is"),
            Self::FreeAvailable => tr!("activity-free-instant-afk-attempts-are-still"),
            Self::Exhausted => tr!("activity-no-instant-afk-attempts-remain"),
            Self::LimitReached => tr!("activity-the-daily-hourglass-count-or-diamond"),
            Self::OfferUnreadable => tr!("activity-the-instant-afk-offer-could-not"),
            Self::BalanceUnreadable => tr!("activity-the-diamond-balance-could-not-be"),
            Self::OfferChanged => tr!("activity-the-instant-afk-offer-changed-during"),
            Self::DiamondPromptOtherCharge { price } => {
                return tr!("activity-diamond-prompt-other-charge", price = price)
            }
            Self::InsufficientDiamonds { price, balance } => {
                return tr!(
                    "activity-insufficient-diamonds-offer-price-balance-balance",
                    price = price,
                    balance = balance
                )
            }
        }
        .into()
    }
}

#[derive(Default, Debug)]
pub struct ModeStats {
    pub attempts: u64,
    pub cleared: u64,
    pub wins: u64,
    pub losses: u64,
    pub scored: u64,
    pub sweeps: u64,
    pub collected: u64,
    pub hourglass_stop: Option<HourglassStop>,
    attempts_for_cleared: u64,
    battle_pending: bool,
    clear_pending: bool,
    /// When the mode first appeared in this run (1, 2, …).
    order: u64,
}

#[derive(Default)]
pub struct RunActivity {
    pub modes: BTreeMap<GameMode, ModeStats>,
    pub current_mode: Option<GameMode>,
    pub target: Option<GameMode>,
    pub stage_history: Vec<StagePoint>,
    last_entered_mode: Option<GameMode>,
    started: Option<Instant>,
    finished: Option<Instant>,
    /// Number of modes that appeared so far, for `ModeStats::order`.
    modes_seen: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct StagePoint {
    pub elapsed: Duration,
    pub cleared: u64,
}

impl RunActivity {
    pub fn start(&mut self, target: GameMode, now: Instant) {
        *self = Self {
            target: Some(target),
            started: Some(now),
            ..Self::default()
        };
        self.stage_history.push(StagePoint {
            elapsed: Duration::ZERO,
            cleared: 0,
        });
    }

    pub fn is_running(&self) -> bool {
        self.started.is_some() && self.finished.is_none()
    }

    pub fn finish(&mut self, now: Instant) {
        if self.is_running() {
            self.finished = Some(now);
            if self.current_mode.is_none() {
                self.current_mode = self.last_entered_mode;
            }
        }
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        self.started
            .map(|start| {
                self.finished
                    .unwrap_or(now)
                    .saturating_duration_since(start)
            })
            .unwrap_or_default()
    }

    pub fn apply(&mut self, event: ActivityEvent) {
        self.apply_at(event, Instant::now());
    }

    fn apply_at(&mut self, event: ActivityEvent, now: Instant) {
        if !self.is_running() {
            return;
        }
        if let ActivityEvent::ModeOpening(mode) = event {
            self.target = Some(mode);
            self.current_mode = None;
            return;
        }
        if let ActivityEvent::ModeEntered(mode) = event {
            self.current_mode = Some(mode);
            self.last_entered_mode = Some(mode);
            self.stats_mut(mode);
            return;
        }
        let mode = match event {
            ActivityEvent::BattleStarted(mode)
            | ActivityEvent::BattleFinished(mode, _)
            | ActivityEvent::StageCleared(mode) => mode,
            ActivityEvent::Swept(mode, _) | ActivityEvent::Collected(mode, _) => mode,
            ActivityEvent::DiamondHourglassesStopped(_) => GameMode::DiamondHourglasses,
            ActivityEvent::InviteLetterOverBudget { .. } => return,
            ActivityEvent::ModeEntered(_) | ActivityEvent::ModeOpening(_) => unreachable!(),
        };
        let stats = self.stats_mut(mode);
        let mut cleared = false;
        match event {
            ActivityEvent::DiamondHourglassesStopped(reason) => {
                stats.hourglass_stop = Some(reason);
            }
            ActivityEvent::Swept(_, count) => {
                stats.sweeps = stats.sweeps.saturating_add(u64::from(count));
            }
            ActivityEvent::Collected(_, count) => {
                stats.collected = stats.collected.saturating_add(u64::from(count));
            }
            ActivityEvent::BattleStarted(_) if !stats.battle_pending => {
                stats.attempts = stats.attempts.saturating_add(1);
                stats.battle_pending = true;
                stats.clear_pending = false;
            }
            ActivityEvent::BattleFinished(_, outcome) if stats.battle_pending => {
                stats.battle_pending = false;
                match outcome {
                    BattleOutcome::Won => {
                        stats.wins = stats.wins.saturating_add(1);
                        stats.clear_pending = !mode.is_pvp();
                        cleared = mode.is_pvp();
                    }
                    BattleOutcome::Lost => stats.losses = stats.losses.saturating_add(1),
                    BattleOutcome::Scored => stats.scored = stats.scored.saturating_add(1),
                    BattleOutcome::Unclear => {}
                }
            }
            ActivityEvent::StageCleared(_) if stats.clear_pending => {
                stats.cleared = stats.cleared.saturating_add(1);
                stats.attempts_for_cleared = stats.attempts;
                stats.clear_pending = false;
                cleared = true;
            }
            _ => {}
        }
        if cleared {
            let total = self
                .modes
                .iter()
                .map(|(mode, s)| if mode.is_pvp() { s.wins } else { s.cleared })
                .sum();
            let elapsed = self.elapsed(now).max(
                self.stage_history
                    .last()
                    .map(|p| p.elapsed)
                    .unwrap_or_default(),
            );
            self.stage_history.push(StagePoint {
                elapsed,
                cleared: total,
            });
        }
    }

    fn stats_mut(&mut self, mode: GameMode) -> &mut ModeStats {
        let seen = &mut self.modes_seen;
        self.modes.entry(mode).or_insert_with(|| {
            *seen += 1;
            ModeStats {
                order: *seen,
                ..ModeStats::default()
            }
        })
    }

    pub fn outcomes(&self) -> (u64, u64) {
        self.modes.values().fold((0, 0), |(wins, losses), s| {
            (wins + s.wins, losses + s.losses)
        })
    }

    pub fn is_pvp_run(&self) -> bool {
        self.target.is_some_and(GameMode::is_pvp) || self.modes.keys().any(|mode| mode.is_pvp())
    }

    pub fn success_rate(&self) -> Option<f64> {
        let (wins, losses) = self.outcomes();
        (wins + losses > 0).then(|| 100.0 * wins as f64 / (wins + losses) as f64)
    }

    pub fn attempts_per_clear(&self) -> Option<f64> {
        let (attempts, cleared) = self.modes.values().fold((0, 0), |(a, c), s| {
            (a + s.attempts_for_cleared, c + s.cleared)
        });
        (cleared > 0).then(|| attempts as f64 / cleared as f64)
    }
}

/// The Activity panel as display-ready text: what the Windows panel draws and
/// what the phone shows. Labels are in the PC's UI language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityView {
    /// "CURRENT GAME MODE" while running, otherwise "LAST GAME MODE".
    pub header: String,
    /// The mode label, "Opening game mode …" or "No mode started yet".
    pub mode: String,
    /// `mode` is a mode label (drawn highlighted).
    pub mode_is_label: bool,
    /// "Target: …" while a mode is being opened.
    pub sub: Option<String>,
    /// One card per mode of the run, in the panel's order.
    pub cards: Vec<ActivityCard>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityCard {
    pub label: String,
    /// The mode that is running right now.
    pub active: bool,
    pub metrics: Vec<ActivityMetric>,
    /// Why Diamond Hourglasses stopped, if they did.
    pub note: Option<String>,
    /// When the mode first appeared in the run; not sent, only used to drop
    /// the oldest cards first when a message gets too big.
    #[serde(skip)]
    pub order: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityMetric {
    pub label: String,
    pub value: String,
}

fn metric(label: &str, value: u64) -> ActivityMetric {
    ActivityMetric {
        label: label.to_string(),
        value: value.to_string(),
    }
}

/// Counters of one mode card, as the Activity panel shows them.
fn mode_metrics(mode: GameMode, stats: &ModeStats) -> Vec<ActivityMetric> {
    if mode.is_collection() {
        let label = match mode {
            GameMode::CollectAffinity => tr!("app-dashboard-heroes-visited"),
            GameMode::LevelUpHeroes => tr!("app-dashboard-levels-gained"),
            GameMode::EquipNewEquipment => tr!("app-dashboard-classes-equipped"),
            GameMode::Emporium => tr!("app-dashboard-purchases"),
            GameMode::SinglePull => tr!("app-dashboard-recruits"),
            GameMode::EssenceSwap => tr!("app-dashboard-swaps"),
            GameMode::HeroScan => tr!("app-dashboard-heroes-scanned"),
            GameMode::GuildScan => tr!("app-dashboard-rows-exported"),
            GameMode::Fishing => tr!("app-dashboard-caught"),
            GameMode::ForgeEquipment => tr!("app-dashboard-items-forged"),
            GameMode::HomesteadRequests => tr!("app-dashboard-requests-delivered"),
            _ => tr!("app-dashboard-collected"),
        };
        return vec![metric(label, stats.collected)];
    }
    let mut metrics = vec![metric(tr!("app-dashboard-attempts"), stats.attempts)];
    if mode == GameMode::DreamRealm {
        metrics.push(metric(tr!("app-dashboard-completed"), stats.scored));
        metrics.push(metric(tr!("app-dashboard-collected"), stats.collected));
        return metrics;
    }
    if mode.is_pvp() {
        metrics.push(metric(tr!("app-dashboard-wins"), stats.wins));
    } else {
        metrics.push(metric(tr!("app-dashboard-cleared"), stats.cleared));
    }
    if mode == GameMode::DurasTrials {
        metrics.push(metric(tr!("app-dashboard-sweeps"), stats.sweeps));
    }
    metrics
}

/// What the Activity panel shows for a run, shared by the Windows panel and
/// the phone so the two never drift apart.
pub fn activity_view(activity: &RunActivity) -> ActivityView {
    let running = activity.is_running();
    let header = if running {
        tr!("app-dashboard-current-game-mode")
    } else {
        tr!("app-dashboard-last-game-mode")
    };
    let (mode, mode_is_label, sub) = match activity.current_mode {
        Some(mode) => (mode.label().to_string(), true, None),
        None if running => (
            tr!("app-dashboard-opening-game-mode").to_string(),
            false,
            activity.target.map(|target| {
                tr!("app-dashboard-target-label", label = target.label()).to_string()
            }),
        ),
        None => (
            tr!("app-dashboard-no-mode-started-yet").to_string(),
            false,
            None,
        ),
    };
    let cards = activity
        .modes
        .iter()
        .map(|(mode, stats)| ActivityCard {
            label: mode.label().to_string(),
            active: running && activity.current_mode == Some(*mode),
            metrics: mode_metrics(*mode, stats),
            note: stats
                .hourglass_stop
                .map(|reason| reason.message().to_string()),
            order: stats.order,
        })
        .collect();
    ActivityView {
        header: header.to_string(),
        mode,
        mode_is_label,
        sub,
        cards,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pvp_victories_feed_graphs_without_creating_stage_clears() {
        for mode in [GameMode::Arena, GameMode::SupremeArena] {
            let mut run = RunActivity::default();
            run.start(mode, Instant::now());
            run.apply(ActivityEvent::ModeEntered(mode));
            run.apply(ActivityEvent::BattleStarted(mode));
            run.apply(ActivityEvent::BattleFinished(mode, BattleOutcome::Won));
            run.apply(ActivityEvent::StageCleared(mode));
            run.apply(ActivityEvent::BattleStarted(mode));
            run.apply(ActivityEvent::BattleFinished(mode, BattleOutcome::Unclear));
            assert_eq!(run.modes[&mode].attempts, 2);
            assert_eq!(run.modes[&mode].wins, 1);
            assert_eq!(run.modes[&mode].cleared, 0);
            assert_eq!(run.stage_history.last().unwrap().cleared, 1);
            assert!(run.is_pvp_run());
            assert_eq!(run.attempts_per_clear(), None);
        }
    }
    const SEASON: GameMode = GameMode::SeasonAfkStages;

    #[test]
    fn diamond_hourglass_reason_stays_visible_after_daily_moves_on() {
        let mut run = RunActivity::default();
        let now = Instant::now();
        run.start(GameMode::DiamondHourglasses, now);
        run.apply(ActivityEvent::ModeEntered(GameMode::DiamondHourglasses));
        run.apply(ActivityEvent::DiamondHourglassesStopped(
            HourglassStop::BalanceUnreadable,
        ));
        run.apply(ActivityEvent::ModeEntered(GameMode::UnionCampaign));
        run.finish(now);

        let stats = &run.modes[&GameMode::DiamondHourglasses];
        assert_eq!(stats.collected, 0);
        assert_eq!(stats.hourglass_stop, Some(HourglassStop::BalanceUnreadable));
        assert_eq!(run.current_mode, Some(GameMode::UnionCampaign));
    }

    #[test]
    fn collection_counts_do_not_become_battles_clears_or_wins() {
        let mut run = RunActivity::default();
        run.start(GameMode::AfkRewards, Instant::now());
        run.apply(ActivityEvent::ModeEntered(GameMode::AfkRewards));
        run.apply(ActivityEvent::Collected(GameMode::AfkRewards, 2));
        run.apply(ActivityEvent::ModeEntered(GameMode::FreeHourglasses));
        run.apply(ActivityEvent::Collected(GameMode::FreeHourglasses, 3));
        assert_eq!(run.modes[&GameMode::AfkRewards].collected, 2);
        assert_eq!(run.modes[&GameMode::FreeHourglasses].collected, 3);
        assert_eq!(run.outcomes(), (0, 0));
        assert_eq!(run.success_rate(), None);
        assert_eq!(run.attempts_per_clear(), None);
        assert_eq!(run.stage_history.len(), 1);
    }

    #[test]
    fn counters_survive_switches_and_results_stay_with_their_mode() {
        let mut run = RunActivity::default();
        run.start(SEASON, Instant::now());
        assert_eq!(run.current_mode, None);
        run.apply(ActivityEvent::ModeEntered(SEASON));
        run.apply(ActivityEvent::BattleStarted(SEASON));
        run.apply(ActivityEvent::ModeOpening(GameMode::AfkStages));
        assert_eq!(run.current_mode, None);
        assert_eq!(run.target, Some(GameMode::AfkStages));
        assert_eq!(run.modes[&SEASON].attempts, 1);
        run.apply(ActivityEvent::ModeEntered(GameMode::AfkStages));
        run.apply(ActivityEvent::BattleFinished(SEASON, BattleOutcome::Won));
        run.apply(ActivityEvent::StageCleared(SEASON));
        run.apply(ActivityEvent::ModeEntered(SEASON));
        assert_eq!(run.modes[&SEASON].attempts, 1);
        assert_eq!(run.modes[&SEASON].cleared, 1);
        assert_eq!(run.modes[&GameMode::AfkStages].attempts, 0);
    }

    #[test]
    fn ratios_exclude_pending_unclear_and_unfinished_stages() {
        let mut run = RunActivity::default();
        run.start(SEASON, Instant::now());
        assert_eq!(run.success_rate(), None);
        assert_eq!(run.attempts_per_clear(), None);
        for outcome in [BattleOutcome::Lost, BattleOutcome::Won] {
            run.apply(ActivityEvent::BattleStarted(SEASON));
            run.apply(ActivityEvent::BattleFinished(SEASON, outcome));
        }
        run.apply(ActivityEvent::StageCleared(SEASON));
        run.apply(ActivityEvent::StageCleared(SEASON));
        run.apply(ActivityEvent::BattleFinished(SEASON, BattleOutcome::Won));
        run.apply(ActivityEvent::BattleStarted(SEASON));
        run.apply(ActivityEvent::BattleFinished(
            SEASON,
            BattleOutcome::Unclear,
        ));
        run.apply(ActivityEvent::BattleStarted(SEASON));
        assert_eq!(run.success_rate(), Some(50.0));
        assert_eq!(run.attempts_per_clear(), Some(2.0));
        assert_eq!(run.modes[&SEASON].cleared, 1);
    }

    #[test]
    fn stopping_freezes_duration_and_a_new_run_resets_stats() {
        let now = Instant::now();
        let mut run = RunActivity::default();
        run.start(SEASON, now);
        run.apply(ActivityEvent::BattleStarted(SEASON));
        run.finish(now + Duration::from_secs(12));
        run.apply(ActivityEvent::StageCleared(SEASON));
        assert_eq!(
            run.elapsed(now + Duration::from_secs(100)),
            Duration::from_secs(12)
        );
        run.start(SEASON, now + Duration::from_secs(100));
        assert!(run.modes.is_empty());
        assert_eq!(run.current_mode, None);
        assert_eq!(
            run.elapsed(now + Duration::from_secs(101)),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn chart_history_records_only_confirmed_clears_across_modes_and_resets() {
        let now = Instant::now();
        let mut run = RunActivity::default();
        run.start(SEASON, now);
        assert_eq!(run.stage_history.len(), 1);
        assert_eq!(run.stage_history[0].cleared, 0);
        run.apply_at(
            ActivityEvent::BattleStarted(SEASON),
            now + Duration::from_secs(1),
        );
        run.apply_at(
            ActivityEvent::BattleFinished(SEASON, BattleOutcome::Lost),
            now + Duration::from_secs(2),
        );
        assert_eq!(run.stage_history.len(), 1);
        for (mode, time) in [(SEASON, 4), (GameMode::AfkStages, 10)] {
            run.apply_at(
                ActivityEvent::ModeEntered(mode),
                now + Duration::from_secs(time),
            );
            run.apply_at(
                ActivityEvent::BattleStarted(mode),
                now + Duration::from_secs(time),
            );
            run.apply_at(
                ActivityEvent::BattleFinished(mode, BattleOutcome::Won),
                now + Duration::from_secs(time),
            );
            run.apply_at(
                ActivityEvent::StageCleared(mode),
                now + Duration::from_secs(time),
            );
            run.apply_at(
                ActivityEvent::StageCleared(mode),
                now + Duration::from_secs(time),
            );
        }
        assert_eq!(run.stage_history.len(), 3);
        assert_eq!(run.stage_history[1].elapsed, Duration::from_secs(4));
        assert_eq!(run.stage_history[1].cleared, 1);
        assert_eq!(run.stage_history[2].elapsed, Duration::from_secs(10));
        assert_eq!(run.stage_history[2].cleared, 2);
        run.finish(now + Duration::from_secs(12));
        run.apply_at(
            ActivityEvent::StageCleared(SEASON),
            now + Duration::from_secs(15),
        );
        assert_eq!(run.stage_history.len(), 3);
        run.start(SEASON, now + Duration::from_secs(20));
        assert_eq!(run.stage_history.len(), 1);
        assert_eq!(run.stage_history[0].cleared, 0);
    }

    fn pairs(card: &ActivityCard) -> Vec<(&str, &str)> {
        card.metrics
            .iter()
            .map(|m| (m.label.as_str(), m.value.as_str()))
            .collect()
    }

    #[test]
    fn view_without_a_run_shows_the_empty_state() {
        let view = activity_view(&RunActivity::default());
        assert_eq!(view.header, tr!("app-dashboard-last-game-mode"));
        assert_eq!(view.mode, tr!("app-dashboard-no-mode-started-yet"));
        assert!(!view.mode_is_label);
        assert_eq!(view.sub, None);
        assert!(view.cards.is_empty());
    }

    #[test]
    fn view_while_a_mode_opens_shows_the_target() {
        let mut run = RunActivity::default();
        run.start(GameMode::DreamRealm, Instant::now());
        let view = activity_view(&run);
        assert_eq!(view.header, tr!("app-dashboard-current-game-mode"));
        assert_eq!(view.mode, tr!("app-dashboard-opening-game-mode"));
        assert!(!view.mode_is_label);
        assert_eq!(
            view.sub,
            Some(tr!(
                "app-dashboard-target-label",
                label = GameMode::DreamRealm.label()
            ))
        );
        assert!(view.cards.is_empty());
    }

    #[test]
    fn view_of_a_collection_mode_has_one_mode_specific_counter() {
        let mut run = RunActivity::default();
        run.start(GameMode::Fishing, Instant::now());
        run.apply(ActivityEvent::ModeEntered(GameMode::Fishing));
        run.apply(ActivityEvent::Collected(GameMode::Fishing, 3));
        run.apply(ActivityEvent::ModeEntered(GameMode::AfkRewards));
        run.apply(ActivityEvent::Collected(GameMode::AfkRewards, 1));
        let view = activity_view(&run);
        let [rewards, fishing] = view.cards.as_slice() else {
            panic!("two cards: {:?}", view.cards);
        };
        assert_eq!(rewards.label, GameMode::AfkRewards.label());
        assert_eq!(pairs(rewards), vec![(tr!("app-dashboard-collected"), "1")]);
        assert_eq!(fishing.label, GameMode::Fishing.label());
        assert_eq!(pairs(fishing), vec![(tr!("app-dashboard-caught"), "3")]);
        assert!(rewards.active && !fishing.active);
        assert_eq!((rewards.order, fishing.order), (2, 1), "first seen first");
    }

    #[test]
    fn view_of_pvp_shows_attempts_and_wins() {
        let mut run = RunActivity::default();
        run.start(GameMode::Arena, Instant::now());
        run.apply(ActivityEvent::ModeEntered(GameMode::Arena));
        for outcome in [BattleOutcome::Won, BattleOutcome::Lost, BattleOutcome::Won] {
            run.apply(ActivityEvent::BattleStarted(GameMode::Arena));
            run.apply(ActivityEvent::BattleFinished(GameMode::Arena, outcome));
        }
        let view = activity_view(&run);
        assert_eq!(view.mode, GameMode::Arena.label());
        assert!(view.mode_is_label);
        assert_eq!(
            pairs(&view.cards[0]),
            vec![
                (tr!("app-dashboard-attempts"), "3"),
                (tr!("app-dashboard-wins"), "2"),
            ]
        );
    }

    #[test]
    fn view_of_dream_realm_shows_completed_and_collected() {
        let mut run = RunActivity::default();
        run.start(GameMode::DreamRealm, Instant::now());
        run.apply(ActivityEvent::ModeEntered(GameMode::DreamRealm));
        run.apply(ActivityEvent::BattleStarted(GameMode::DreamRealm));
        run.apply(ActivityEvent::BattleFinished(
            GameMode::DreamRealm,
            BattleOutcome::Scored,
        ));
        run.apply(ActivityEvent::Collected(GameMode::DreamRealm, 1));
        let view = activity_view(&run);
        assert_eq!(
            pairs(&view.cards[0]),
            vec![
                (tr!("app-dashboard-attempts"), "1"),
                (tr!("app-dashboard-completed"), "1"),
                (tr!("app-dashboard-collected"), "1"),
            ]
        );
    }

    #[test]
    fn view_of_stages_and_duras_trials_shows_cleared_and_sweeps() {
        let mut run = RunActivity::default();
        run.start(GameMode::AfkStages, Instant::now());
        run.apply(ActivityEvent::ModeEntered(GameMode::AfkStages));
        run.apply(ActivityEvent::BattleStarted(GameMode::AfkStages));
        run.apply(ActivityEvent::BattleFinished(
            GameMode::AfkStages,
            BattleOutcome::Won,
        ));
        run.apply(ActivityEvent::StageCleared(GameMode::AfkStages));
        run.apply(ActivityEvent::ModeEntered(GameMode::DurasTrials));
        run.apply(ActivityEvent::Swept(GameMode::DurasTrials, 2));
        let view = activity_view(&run);
        let stages = &view.cards[0];
        assert_eq!(
            pairs(stages),
            vec![
                (tr!("app-dashboard-attempts"), "1"),
                (tr!("app-dashboard-cleared"), "1"),
            ]
        );
        assert_eq!(
            pairs(&view.cards[1]),
            vec![
                (tr!("app-dashboard-attempts"), "0"),
                (tr!("app-dashboard-cleared"), "0"),
                (tr!("app-dashboard-sweeps"), "2"),
            ]
        );
    }

    #[test]
    fn view_marks_the_running_mode_and_a_finished_run_marks_none() {
        let mut run = RunActivity::default();
        let now = Instant::now();
        run.start(GameMode::DiamondHourglasses, now);
        run.apply(ActivityEvent::ModeEntered(GameMode::DiamondHourglasses));
        run.apply(ActivityEvent::DiamondHourglassesStopped(
            HourglassStop::BalanceUnreadable,
        ));
        run.apply(ActivityEvent::ModeEntered(GameMode::UnionCampaign));
        let running = activity_view(&run);
        assert_eq!(running.header, tr!("app-dashboard-current-game-mode"));
        assert_eq!(running.mode, GameMode::UnionCampaign.label());
        let active: Vec<bool> = running.cards.iter().map(|c| c.active).collect();
        // Cards follow the panel's order (by mode), not the order they appeared in.
        assert_eq!(running.cards[0].label, GameMode::UnionCampaign.label());
        assert_eq!(running.cards[1].label, GameMode::DiamondHourglasses.label());
        assert_eq!(active, vec![true, false]);
        assert_eq!(running.cards[0].note, None);
        assert_eq!(
            running.cards[1].note,
            Some(HourglassStop::BalanceUnreadable.message())
        );
        assert_eq!((running.cards[0].order, running.cards[1].order), (2, 1));

        run.finish(now);
        let finished = activity_view(&run);
        assert_eq!(finished.header, tr!("app-dashboard-last-game-mode"));
        assert_eq!(finished.mode, GameMode::UnionCampaign.label());
        assert!(finished.mode_is_label);
        assert!(finished.cards.iter().all(|c| !c.active));
        assert_eq!(finished.cards.len(), 2);
    }
}
