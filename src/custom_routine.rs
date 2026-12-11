//! Named custom routines: up to `MAX_ROUTINES` lists of non-battle Daily steps,
//! stored in `custom-routines.json`.

use crate::localization::tr;
use crate::routine::{
    custom_routine_allows, Action, DiamondHourglassSettings, EmporiumSettings, Routine,
};
use crate::settings_limits as limits;
use serde::{Deserialize, Serialize};

pub const MAX_ROUTINES: usize = 10;
pub const MAX_NAME_CHARS: usize = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomRoutine {
    pub id: u32,
    pub name: String,
    pub routine: Routine,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomRoutines {
    next_id: u32,
    list: Vec<CustomRoutine>,
}

/// One entry as stored; steps stay raw so one unknown step does not cost the
/// whole entry.
#[derive(Deserialize)]
struct RawEntry {
    id: u32,
    name: String,
    routine: RawRoutine,
}

#[derive(Deserialize)]
struct RawRoutine {
    #[serde(default)]
    steps: Vec<serde_json::Value>,
    #[serde(default)]
    diamond_hourglasses: DiamondHourglassSettings,
    #[serde(default)]
    emporium: EmporiumSettings,
    #[serde(default)]
    homestead: crate::routine::HomesteadSettings,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawFile {
    next_id: u32,
    list: Vec<serde_json::Value>,
}

impl RawEntry {
    /// The entry with only its allowed, distinct steps, or `None` when its
    /// name or settings are invalid.
    fn sanitize(self) -> Option<CustomRoutine> {
        let mut steps = Vec::new();
        for value in self.routine.steps {
            if let Ok(action) = serde_json::from_value::<Action>(value) {
                if custom_routine_allows(action) && !steps.contains(&action) {
                    steps.push(action);
                }
            }
        }
        let routine = Routine {
            steps,
            diamond_hourglasses: self.routine.diamond_hourglasses,
            emporium: self.routine.emporium,
            homestead: self.routine.homestead,
        };
        check_steps(&routine).ok()?;
        Some(CustomRoutine {
            id: self.id,
            name: clean_name(&self.name).ok()?,
            routine,
        })
    }
}

const FILE: &str = "custom-routines.json";

impl CustomRoutines {
    /// The stored routines; an empty list when there is no file yet.
    pub fn load() -> Result<Self, String> {
        Self::load_from(FILE)
    }

    fn load_from(file: &str) -> Result<Self, String> {
        let path = crate::settings::file(file).map_err(|e| e.to_string())?;
        match std::fs::read(path) {
            Ok(bytes) => Self::parse(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Reads a file, dropping entries that are invalid, repeat an id or exceed
    /// `MAX_ROUTINES`, and steps that are not allowed or repeat.
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let raw: RawFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut list: Vec<CustomRoutine> = Vec::new();
        for value in raw.list {
            if list.len() >= MAX_ROUTINES {
                break;
            }
            let Some(entry) = serde_json::from_value::<RawEntry>(value)
                .ok()
                .and_then(RawEntry::sanitize)
            else {
                continue;
            };
            if list.iter().all(|kept| kept.id != entry.id) {
                list.push(entry);
            }
        }
        let next_id = list
            .iter()
            .map(|entry| entry.id.saturating_add(1))
            .fold(raw.next_id, u32::max);
        Ok(Self { next_id, list })
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(FILE)
    }

    fn save_to(&self, file: &str) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::settings::write(file, &bytes).map_err(|e| e.to_string())
    }

    pub fn list(&self) -> &[CustomRoutine] {
        &self.list
    }

    pub fn get(&self, id: u32) -> Option<&CustomRoutine> {
        self.list.iter().find(|entry| entry.id == id)
    }

    pub fn create(&mut self, name: &str, routine: Routine) -> Result<u32, String> {
        if self.list.len() >= MAX_ROUTINES {
            return Err(tr!("custom-routine-too-many", max = MAX_ROUTINES));
        }
        let name = clean_name(name)?;
        check_steps(&routine)?;
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| tr!("custom-routine-too-many", max = MAX_ROUTINES))?;
        self.list.push(CustomRoutine { id, name, routine });
        Ok(id)
    }

    pub fn replace(&mut self, id: u32, name: &str, routine: Routine) -> Result<(), String> {
        let name = clean_name(name)?;
        check_steps(&routine)?;
        let entry = self
            .list
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| String::from(tr!("custom-routine-unknown")))?;
        entry.name = name;
        entry.routine = routine;
        Ok(())
    }

    pub fn remove(&mut self, id: u32) -> Result<(), String> {
        let before = self.list.len();
        self.list.retain(|entry| entry.id != id);
        if self.list.len() == before {
            return Err(tr!("custom-routine-unknown").into());
        }
        Ok(())
    }
}

/// The trimmed name, or an error for an empty, too long or control-character
/// name.
pub fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(tr!("custom-routine-name-invalid", max = MAX_NAME_CHARS));
    }
    Ok(name.to_string())
}

/// Whether `routine` may be a custom routine: only allowed, distinct steps and
/// budgets inside the settings ranges.
pub fn check_steps(routine: &Routine) -> Result<(), String> {
    if routine
        .steps
        .iter()
        .any(|action| !custom_routine_allows(*action))
    {
        return Err(tr!("custom-routine-step-invalid").into());
    }
    // A duplicate step: name the custom routine's rule, not the Daily's.
    routine
        .validate()
        .map_err(|_| String::from(tr!("custom-routine-step-invalid")))?;
    check_budgets(routine)
}

/// Whether the diamond and Emporium budgets of `routine` lie inside the
/// settings ranges. Shared by custom routines and the Daily.
pub fn check_budgets(routine: &Routine) -> Result<(), String> {
    limits::check(
        &limits::HOMESTEAD_ITEMS,
        routine.homestead.item_limit,
        tr!("custom-routine-homestead-items"),
    )?;
    limits::check(
        &limits::HOMESTEAD_STAMINA,
        routine.homestead.stamina_target,
        tr!("custom-routine-homestead-stamina"),
    )?;
    let hourglasses = &routine.diamond_hourglasses;
    limits::check(
        &limits::DIAMOND_PURCHASES,
        hourglasses.purchases,
        tr!("custom-routine-diamond-purchases"),
    )?;
    limits::check(
        &limits::DIAMOND_BUDGET,
        hourglasses.budget,
        tr!("custom-routine-diamond-budget"),
    )?;
    let emporium = &routine.emporium;
    let budget = &limits::EMPORIUM_BUDGET;
    limits::check(
        budget,
        emporium.diamonds,
        tr!("custom-routine-emporium-diamonds"),
    )?;
    limits::check(
        budget,
        emporium.pal_coins,
        tr!("custom-routine-emporium-pal-coins"),
    )?;
    limits::check(
        budget,
        emporium.dream_fragments,
        tr!("custom-routine-emporium-dream-fragments"),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routine(steps: &[Action]) -> Routine {
        Routine {
            steps: steps.to_vec(),
            ..Routine::default()
        }
    }

    #[test]
    fn create_replace_and_remove_round_trip() {
        let mut routines = CustomRoutines::default();
        let id = routines
            .create("  Morning ", routine(&[Action::AfkRewards]))
            .unwrap();
        assert_eq!(routines.get(id).unwrap().name, "Morning");
        routines
            .replace(id, "Evening", routine(&[Action::FreeHourglasses]))
            .unwrap();
        assert_eq!(routines.get(id).unwrap().name, "Evening");
        assert_eq!(
            routines.get(id).unwrap().routine.steps,
            [Action::FreeHourglasses]
        );
        assert!(routines
            .replace(id + 99, "x", routine(&[Action::AfkRewards]))
            .is_err());
        routines.remove(id).unwrap();
        assert!(routines.get(id).is_none());
        assert!(routines.remove(id).is_err());
    }

    #[test]
    fn ids_are_never_reused() {
        let mut routines = CustomRoutines::default();
        let first = routines
            .create("a", routine(&[Action::AfkRewards]))
            .unwrap();
        routines.remove(first).unwrap();
        let second = routines
            .create("b", routine(&[Action::AfkRewards]))
            .unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn the_eleventh_routine_is_rejected() {
        let mut routines = CustomRoutines::default();
        for index in 0..MAX_ROUTINES {
            routines
                .create(&format!("r{index}"), routine(&[Action::AfkRewards]))
                .unwrap();
        }
        assert!(routines
            .create("x", routine(&[Action::AfkRewards]))
            .is_err());
    }

    #[test]
    fn names_are_trimmed_and_limited() {
        assert_eq!(clean_name("  ab  "), Ok("ab".to_string()));
        assert!(clean_name("   ").is_err());
        assert!(clean_name(&"a".repeat(31)).is_err());
        assert!(clean_name(&"a".repeat(30)).is_ok());
        assert!(clean_name(&"😀".repeat(30)).is_ok());
        assert!(clean_name("\u{7}").is_err());
        assert!(clean_name("a\nb").is_err());
    }

    #[test]
    fn check_steps_rejects_battles_and_bad_budgets() {
        assert!(check_steps(&routine(&[Action::AfkRewards, Action::Emporium])).is_ok());
        assert!(check_steps(&routine(&[Action::Arena])).is_err());
        assert!(check_steps(&routine(&[Action::AfkRewards, Action::AfkRewards])).is_err());
        let mut bad = routine(&[Action::AfkRewards]);
        bad.diamond_hourglasses.purchases = 11;
        assert!(check_steps(&bad).is_err());
        let mut bad = routine(&[Action::AfkRewards]);
        bad.emporium.pal_coins = 100_001;
        assert!(check_steps(&bad).is_err());
    }

    #[test]
    fn parse_keeps_the_valid_rest_of_a_damaged_file() {
        let mut list = vec![
            serde_json::json!({"id": 1, "name": "ok", "routine": {"steps": ["afk_rewards"]}}),
            serde_json::json!({"id": 2, "name": "battle", "routine": {"steps": ["afk_rewards", "arena"]}}),
            serde_json::json!({"id": 3, "name": "dup", "routine": {"steps": ["afk_rewards", "afk_rewards"]}}),
            serde_json::json!({"id": 4, "name": "a".repeat(200), "routine": {"steps": ["afk_rewards"]}}),
            serde_json::json!({"id": 1, "name": "same id", "routine": {"steps": ["afk_rewards"]}}),
            serde_json::json!("junk"),
        ];
        for id in 10..22 {
            list.push(serde_json::json!({"id": id, "name": format!("n{id}"), "routine": {"steps": ["afk_rewards"]}}));
        }
        let bytes = serde_json::to_vec(&serde_json::json!({"next_id": 0, "list": list})).unwrap();
        let routines = CustomRoutines::parse(&bytes).unwrap();
        assert_eq!(routines.list().len(), MAX_ROUTINES);
        assert_eq!(routines.get(1).unwrap().name, "ok");
        assert_eq!(routines.get(2).unwrap().routine.steps, [Action::AfkRewards]);
        assert_eq!(routines.get(3).unwrap().routine.steps, [Action::AfkRewards]);
        assert!(routines.get(4).is_none());
        let highest = routines.list().iter().map(|entry| entry.id).max().unwrap();
        assert!(routines.next_id > highest);
        assert!(CustomRoutines::parse(b"not json").is_err());
        assert_eq!(CustomRoutines::parse(b"{}").unwrap().list().len(), 0);
    }

    #[test]
    fn saved_routines_come_back_and_a_missing_file_is_empty() {
        let name = "custom-routines-test-round-trip.json";
        assert!(CustomRoutines::load_from(name).unwrap().list().is_empty());
        let mut routines = CustomRoutines::default();
        routines
            .create("Morning", routine(&[Action::AfkRewards, Action::Emporium]))
            .unwrap();
        routines.save_to(name).unwrap();
        assert_eq!(CustomRoutines::load_from(name).unwrap(), routines);
    }
}
