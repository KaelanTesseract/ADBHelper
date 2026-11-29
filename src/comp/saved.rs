//! `saved-teams.json`: the library of single teams the player keeps to use
//! again. A saved team is a whole [`Team`] (its map is the team's `map`) and
//! the time it was saved.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::store::repair;
use super::team::Team;
use super::UnitId;

const FILE: &str = "saved-teams.json";
/// Written into the file; a file with a higher number comes from a newer
/// version and is left alone.
const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTeam {
    pub team: Team,
    /// Seconds since 1970-01-01 UTC.
    pub saved_at: u64,
}

impl SavedTeam {
    /// Heroes in the team (special units do not count).
    pub fn hero_count(&self) -> usize {
        self.team
            .units
            .values()
            .filter(|placed| matches!(placed.unit, UnitId::Hero(_)))
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub version: u32,
    pub teams: Vec<SavedTeam>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: VERSION,
            teams: Vec::new(),
        }
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Library {
    /// Index of the saved team called `name`, upper and lower case alike.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.teams
            .iter()
            .position(|saved| same_name(&saved.team.name, name))
    }

    /// Saves `team` under its name, replacing a saved team of the same name.
    pub fn put(&mut self, team: Team, saved_at: u64) {
        let entry = SavedTeam { team, saved_at };
        match self.find(&entry.team.name) {
            Some(index) => self.teams[index] = entry,
            None => self.teams.push(entry),
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.teams.len() {
            self.teams.remove(index);
        }
    }

    /// Indices of the saved teams whose name, comment or boss name contains
    /// `search` (upper and lower case alike), newest first. `boss_name`
    /// turns a boss key into its shown name.
    pub fn matching(&self, search: &str, boss_name: impl Fn(&str) -> String) -> Vec<usize> {
        let search = search.trim().to_lowercase();
        let mut found: Vec<usize> = (0..self.teams.len())
            .filter(|&index| {
                let team = &self.teams[index].team;
                let boss = team.boss.as_deref().map(&boss_name).unwrap_or_default();
                search.is_empty()
                    || [team.name.as_str(), team.comment.as_str(), boss.as_str()]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&search))
            })
            .collect();
        // Teams saved in the same second: the later one in the file first.
        found.reverse();
        found.sort_by_key(|&index| std::cmp::Reverse(self.teams[index].saved_at));
        found
    }
}

/// What reading `saved-teams.json` gave.
#[derive(Debug)]
pub struct Loaded {
    pub library: Library,
    pub warning: Option<String>,
    /// `false` when the file is there but could not be read or comes from a
    /// newer version: saving would overwrite it, so it stays off.
    pub can_save: bool,
}

/// Reads `saved-teams.json`. A file that is not valid JSON is moved to
/// `saved-teams.json.broken` and the library starts empty.
pub fn load() -> Loaded {
    let known: BTreeSet<String> =
        crate::afk_journey::progression::hero_db::HeroDatabase::load_quietly()
            .heroes
            .into_keys()
            .collect();
    match crate::settings::file(FILE) {
        Ok(path) => load_from(&path, &known, |path| std::fs::read(path)),
        Err(error) => Loaded {
            library: Library::default(),
            warning: Some(error.to_string()),
            can_save: false,
        },
    }
}

pub fn save(library: &Library) -> Result<(), String> {
    crate::settings::write(FILE, &to_bytes(library)?).map_err(|e| e.to_string())
}

fn to_bytes(library: &Library) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(library).map_err(|e| e.to_string())
}

/// Reads a library and repairs its teams like `comps.json` does.
fn parse(bytes: &[u8], known_heroes: &BTreeSet<String>) -> Result<Library, String> {
    let mut library: Library = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    library.teams = library
        .teams
        .into_iter()
        .map(|saved| SavedTeam {
            team: repair(saved.team, known_heroes),
            saved_at: saved.saved_at,
        })
        .collect();
    Ok(library)
}

fn load_from(
    path: &Path,
    known_heroes: &BTreeSet<String>,
    read: impl Fn(&Path) -> std::io::Result<Vec<u8>>,
) -> Loaded {
    let empty = |warning: Option<String>, can_save: bool| Loaded {
        library: Library::default(),
        warning,
        can_save,
    };
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return empty(None, true),
        Err(error) => return empty(Some(format!("{}: {error}", path.display())), false),
    };
    match parse(&bytes, known_heroes) {
        Ok(library) if library.version > VERSION => empty(
            Some(format!("{}: version {}", path.display(), library.version)),
            false,
        ),
        Ok(library) => Loaded {
            library,
            warning: None,
            can_save: true,
        },
        Err(error) => {
            let broken = path.with_extension("json.broken");
            match std::fs::rename(path, &broken) {
                Ok(()) => empty(Some(format!("{}: {error}", broken.display())), true),
                // The broken file is still in place; keep it for the user.
                Err(e) => empty(Some(format!("{}: {error} ({e})", path.display())), false),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::board::Side;

    fn heroes(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    fn team(name: &str) -> Team {
        let mut team = Team::new();
        team.name = name.into();
        team
    }

    fn with_hero(name: &str, id: &str) -> Team {
        let mut team = team(name);
        let tile = (1..=45)
            .find(|&i| team.board.side(i) == Some(Side::Player))
            .unwrap();
        team.place(tile, UnitId::Hero(id.into())).unwrap();
        team
    }

    #[test]
    fn a_saved_team_survives_a_save_and_load() {
        let mut library = Library::default();
        let mut original = with_hero("Push", "a");
        original.comment = "fast".into();
        original.boss = Some("novik".into());
        original.set_map("double-artifacts");
        original.set_artifact(Side::Enemy, 1, Some("x".into()));
        library.put(original, 1_700_000_000);
        let again = parse(&to_bytes(&library).unwrap(), &heroes(&["a"])).unwrap();
        assert_eq!(again, library);
        assert_eq!(again.teams[0].team.map, "double-artifacts");
    }

    #[test]
    fn saving_under_a_known_name_replaces_it_ignoring_case() {
        let mut library = Library::default();
        library.put(with_hero("Push", "a"), 10);
        library.put(team("other"), 11);
        assert_eq!(library.find("PUSH "), Some(0));
        library.put(with_hero("push", "b"), 20);
        assert_eq!(library.teams.len(), 2);
        assert_eq!(library.teams[0].team.name, "push");
        assert_eq!(library.teams[0].saved_at, 20);
        assert_eq!(library.find("nobody"), None);
    }

    #[test]
    fn deleting_removes_only_that_team() {
        let mut library = Library::default();
        library.put(team("a"), 1);
        library.put(team("b"), 2);
        library.remove(7);
        library.remove(0);
        assert_eq!(library.teams.len(), 1);
        assert_eq!(library.teams[0].team.name, "b");
    }

    #[test]
    fn search_finds_name_comment_and_boss_newest_first() {
        let mut library = Library::default();
        let mut a = team("Alpha");
        a.comment = "Quick rush".into();
        let mut b = team("Beta");
        b.boss = Some("k1".into());
        library.put(a, 100);
        library.put(b, 300);
        library.put(team("Gamma"), 200);
        let boss = |key: &str| {
            if key == "k1" {
                "Novik".to_owned()
            } else {
                key.to_owned()
            }
        };
        assert_eq!(library.matching("", boss), vec![1, 2, 0]);
        assert_eq!(library.matching("alp", boss), vec![0]);
        assert_eq!(library.matching("RUSH", boss), vec![0]);
        assert_eq!(library.matching(" novi", boss), vec![1]);
        assert!(library.matching("zzz", boss).is_empty());
    }

    #[test]
    fn hero_count_ignores_special_units() {
        let mut one = with_hero("x", "a");
        let tile = (1..=45)
            .find(|&i| one.board.side(i) == Some(Side::Enemy))
            .unwrap();
        let special = crate::comp::data::special_units()[0].key.clone();
        one.place(tile, UnitId::Special(special)).unwrap();
        let saved = SavedTeam {
            team: one,
            saved_at: 0,
        };
        assert_eq!(saved.team.units.len(), 2);
        assert_eq!(saved.hero_count(), 1);
    }

    #[test]
    fn unknown_heroes_are_dropped_on_load() {
        let mut library = Library::default();
        library.put(with_hero("x", "gone"), 1);
        let again = parse(&to_bytes(&library).unwrap(), &heroes(&["a"])).unwrap();
        assert!(again.teams[0].team.units.is_empty());
    }

    #[test]
    fn a_missing_file_gives_an_empty_library() {
        let path = std::env::temp_dir().join(format!("saved-missing-{}.json", std::process::id()));
        let loaded = load_from(&path, &heroes(&[]), |p| std::fs::read(p));
        assert!(loaded.library.teams.is_empty());
        assert!(loaded.warning.is_none() && loaded.can_save);
    }

    #[test]
    fn a_broken_file_is_set_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("saved-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("saved-teams.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let loaded = load_from(&path, &heroes(&[]), |p| std::fs::read(p));
        assert!(loaded.library.teams.is_empty());
        assert!(loaded.warning.is_some() && loaded.can_save);
        assert!(!path.exists());
        assert_eq!(
            std::fs::read(dir.join("saved-teams.json.broken")).unwrap(),
            b"{ not json"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_or_newer_file_turns_saving_off() {
        let path = Path::new("saved-teams.json");
        let denied = load_from(path, &heroes(&[]), |_| {
            Err(std::io::ErrorKind::PermissionDenied.into())
        });
        assert!(!denied.can_save && denied.warning.is_some());
        let newer = load_from(path, &heroes(&[]), |_| Ok(br#"{"version":99}"#.to_vec()));
        assert!(!newer.can_save && newer.warning.is_some());
        assert!(newer.library.teams.is_empty());
    }

    #[test]
    fn a_file_without_a_version_still_loads() {
        let library = parse(br#"{"teams":[]}"#, &heroes(&[])).unwrap();
        assert_eq!(library.version, VERSION);
    }
}
