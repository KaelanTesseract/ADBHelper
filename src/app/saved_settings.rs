//! Action and connection settings kept across restarts in `settings.json`.
//! The daily routine, language, Dream Realm limit, and Guild Manager access
//! have their own files.

use super::{ActionBattleOptions, PlayerApp};
use crate::afk_journey::arena::OpponentPosition;
use crate::settings_limits as limits;
use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SavedBattle {
    suggested_formations: bool,
    current_team_first: bool,
    skip_manual_formations: bool,
    max_formations: u32,
    attempts_per_formation: u32,
}

impl Default for SavedBattle {
    fn default() -> Self {
        Self::from(ActionBattleOptions::default())
    }
}

impl From<ActionBattleOptions> for SavedBattle {
    fn from(options: ActionBattleOptions) -> Self {
        Self {
            suggested_formations: options.suggested_formations,
            current_team_first: options.current_team_first,
            skip_manual_formations: options.skip_manual_formations,
            max_formations: options.max_formations,
            attempts_per_formation: options.attempts_per_formation,
        }
    }
}

impl From<SavedBattle> for ActionBattleOptions {
    fn from(saved: SavedBattle) -> Self {
        Self {
            suggested_formations: saved.suggested_formations,
            current_team_first: saved.current_team_first,
            skip_manual_formations: saved.skip_manual_formations,
            max_formations: saved.max_formations.clamp(
                *limits::MAX_FORMATIONS.start(),
                *limits::MAX_FORMATIONS.end(),
            ),
            attempts_per_formation: saved.attempts_per_formation.clamp(
                *limits::ATTEMPTS_PER_FORMATION.start(),
                *limits::ATTEMPTS_PER_FORMATION.end(),
            ),
        }
    }
}

/// Everything the user sets in the action dialogs and the ADB path they
/// applied. A missing or unknown field keeps its default, so older files load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SavedSettings {
    afk_normal: bool,
    afk_season: bool,
    towers: [bool; 4],
    dura_sweep: bool,
    dream_spend_gold: bool,
    battle: [SavedBattle; 6],
    arena_attempts: u32,
    arena_claim_free_attempts: bool,
    supreme_attempts: u32,
    /// 0 left, 1 middle, 2 right.
    supreme_opponent: usize,
    guild_dream_days: u8,
    guild_supreme_arena: bool,
    guild_activeness: bool,
    guild_afk_stages: bool,
    /// Only a path the user applied; without one ADBHelper keeps finding ADB
    /// itself, also after an emulator update moved it.
    adb_path: Option<String>,
    /// Hero database scan: only heroes without stats or older than this.
    hero_db_max_age_days: Option<u32>,
    /// The name at the top of the Hero Box picture.
    player_name: String,
    /// Remote control is on; off by default and in files from older versions.
    remote_enabled: bool,
}

impl Default for SavedSettings {
    fn default() -> Self {
        let selection = crate::afk_journey::afk_stages::StageSelection::default();
        let arena = crate::afk_journey::arena::ArenaSettings::default();
        let supreme = crate::afk_journey::arena::SupremeSettings::default();
        let guild = crate::afk_journey::progression::scanner::GuildSettings::default();
        Self {
            afk_normal: selection.normal,
            afk_season: selection.season,
            towers: crate::afk_journey::legend_trial::TowerSelection::default().enabled,
            dura_sweep: true,
            dream_spend_gold: false,
            battle: [SavedBattle::default(); 6],
            arena_attempts: arena.attempts,
            arena_claim_free_attempts: arena.claim_free_attempts,
            supreme_attempts: supreme.attempts,
            supreme_opponent: opponent_index(supreme.opponent),
            guild_dream_days: guild.dream_days,
            guild_supreme_arena: guild.supreme_arena,
            guild_activeness: guild.activeness,
            guild_afk_stages: guild.afk_stages,
            adb_path: None,
            hero_db_max_age_days: Some(7),
            player_name: String::new(),
            remote_enabled: false,
        }
    }
}

fn opponent_index(opponent: OpponentPosition) -> usize {
    OpponentPosition::ALL
        .iter()
        .position(|&known| known == opponent)
        .unwrap_or(0)
}

/// Writes the app's settings now and remembers them as saved, so
/// `save_settings_if_changed` does not write them again.
pub(super) fn save_from_app(app: &mut PlayerApp) -> Result<(), String> {
    let current = SavedSettings::from_app(app);
    current.save()?;
    app.saved_settings = current;
    app.settings_save_error = None;
    Ok(())
}

impl SavedSettings {
    pub(super) fn from_app(app: &PlayerApp) -> Self {
        Self {
            afk_normal: app.stage_selection.normal,
            afk_season: app.stage_selection.season,
            towers: app.tower_selection.enabled,
            dura_sweep: app.dura_sweep_when_available,
            dream_spend_gold: app.dream_spend_gold,
            battle: app.battle_options.map(SavedBattle::from),
            arena_attempts: app.arena_settings.attempts,
            arena_claim_free_attempts: app.arena_settings.claim_free_attempts,
            supreme_attempts: app.supreme_settings.attempts,
            supreme_opponent: opponent_index(app.supreme_settings.opponent),
            guild_dream_days: app.guild_scan.dream_days,
            guild_supreme_arena: app.guild_scan.supreme_arena,
            guild_activeness: app.guild_scan.activeness,
            guild_afk_stages: app.guild_scan.afk_stages,
            adb_path: app.adb_path_applied.clone(),
            hero_db_max_age_days: app.hero_db_max_age_days,
            player_name: app.hero_box.player_name.clone(),
            remote_enabled: app.remote_enabled,
        }
    }

    pub(super) fn apply(&self, app: &mut PlayerApp) {
        app.stage_selection.normal = self.afk_normal;
        app.stage_selection.season = self.afk_season;
        app.tower_selection.enabled = self.towers;
        app.dura_sweep_when_available = self.dura_sweep;
        app.dream_spend_gold = self.dream_spend_gold;
        app.battle_options = self.battle.map(ActionBattleOptions::from);
        app.arena_settings.attempts = self.arena_attempts;
        app.arena_settings.claim_free_attempts = self.arena_claim_free_attempts;
        app.supreme_settings.attempts = self.supreme_attempts;
        app.supreme_settings.opponent = OpponentPosition::ALL
            .get(self.supreme_opponent)
            .copied()
            .unwrap_or(OpponentPosition::ALL[0]);
        app.guild_scan.dream_days = self.guild_dream_days;
        app.guild_scan.supreme_arena = self.guild_supreme_arena;
        app.guild_scan.activeness = self.guild_activeness;
        app.guild_scan.afk_stages = self.guild_afk_stages;
        app.hero_db_max_age_days = self.hero_db_max_age_days.map(|days| days.clamp(1, 60));
        app.hero_box.player_name.clone_from(&self.player_name);
        app.remote_enabled = self.remote_enabled;
        if let Some(path) = self
            .adb_path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
        {
            std::env::set_var("ADB_PATH", path.trim());
            app.adb_path = path.trim().to_owned();
            app.adb_path_applied = Some(path.trim().to_owned());
        }
    }

    /// The saved settings, defaults when there is no file yet.
    pub(super) fn load() -> Result<Self, String> {
        let path = crate::settings::file(FILE).map_err(|e| e.to_string())?;
        match std::fs::read(path) {
            Ok(bytes) => Self::parse(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    pub(super) fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::settings::write(FILE, &bytes).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_settings_come_back_after_a_restart() {
        let mut settings = SavedSettings {
            afk_season: false,
            towers: [true, false, true, false],
            dura_sweep: false,
            supreme_attempts: 3,
            supreme_opponent: 2,
            adb_path: Some("D:\\adb\\adb.exe".into()),
            ..SavedSettings::default()
        };
        settings.battle[4].max_formations = 7;
        settings.battle[4].skip_manual_formations = true;
        let bytes = serde_json::to_vec_pretty(&settings).unwrap();
        assert_eq!(SavedSettings::parse(&bytes).unwrap(), settings);
    }

    #[test]
    fn a_file_from_an_older_version_keeps_defaults_for_new_fields() {
        let settings = SavedSettings::parse(br#"{"dura_sweep": false}"#).unwrap();
        assert!(!settings.dura_sweep);
        assert_eq!(settings.battle, [SavedBattle::default(); 6]);
        assert_eq!(settings.adb_path, None);
        let partial = SavedSettings::parse(br#"{"battle": [{"max_formations": 4}]}"#);
        assert!(partial.is_err(), "the battle list always has six entries");
    }

    #[test]
    fn remote_is_off_in_old_settings_files() {
        let settings = SavedSettings::parse(br#"{"dura_sweep": false}"#).unwrap();
        assert!(!settings.remote_enabled);
        assert!(!SavedSettings::default().remote_enabled);
        let on = SavedSettings {
            remote_enabled: true,
            ..SavedSettings::default()
        };
        let bytes = serde_json::to_vec_pretty(&on).unwrap();
        assert!(SavedSettings::parse(&bytes).unwrap().remote_enabled);
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("secret") && !text.contains("#k="), "{text}");
    }

    #[test]
    fn hero_db_age_is_saved() {
        assert_eq!(SavedSettings::default().hero_db_max_age_days, Some(7));
        for age in [Some(3), None] {
            let settings = SavedSettings {
                hero_db_max_age_days: age,
                ..SavedSettings::default()
            };
            let bytes = serde_json::to_vec(&settings).unwrap();
            assert_eq!(
                SavedSettings::parse(&bytes).unwrap().hero_db_max_age_days,
                age
            );
        }
    }

    #[test]
    fn saved_battle_values_are_kept_in_range() {
        let saved = SavedBattle {
            max_formations: 0,
            attempts_per_formation: 99,
            ..SavedBattle::default()
        };
        let options = ActionBattleOptions::from(saved);
        assert_eq!(options.max_formations, 1);
        assert_eq!(options.attempts_per_formation, 10);
    }
}
