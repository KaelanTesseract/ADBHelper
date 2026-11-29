//! `comps.json`: the teams with their names and comments, the view options
//! and the player style.

use std::collections::BTreeSet;
use std::path::Path;

use super::data::{maps, special_units};
use super::team::{Comp, Team, UnitId, MAX_COMMENT_CHARS, MAX_NAME_CHARS};

const FILE: &str = "comps.json";

/// The fixed tabs of files from before named teams; a migrated team is
/// named after the tab it stood on.
const OLD_TABS: [&str; 15] = [
    "A1", "A2", "A3", "A4", "A5", "B1", "B2", "B3", "B4", "B5", "C1", "C2", "C3", "C4", "C5",
];

/// What reading `comps.json` gave.
#[derive(Debug)]
pub struct Loaded {
    pub comp: Comp,
    pub warning: Option<String>,
    /// `false` when the file is there but could not be read (locked, no
    /// access): saving would overwrite the real teams, so it stays off for
    /// this session.
    pub can_save: bool,
}

/// Reads `comps.json`. A file that cannot be read as JSON is moved to
/// `comps.json.broken`, the warning says so, and an empty comp starts.
pub fn load() -> Loaded {
    let known: BTreeSet<String> =
        crate::afk_journey::progression::hero_db::HeroDatabase::load_quietly()
            .heroes
            .into_keys()
            .collect();
    match crate::settings::file(FILE) {
        Ok(path) => load_from(&path, &known, read_file),
        Err(error) => Loaded {
            comp: Comp::new(),
            warning: Some(error.to_string()),
            can_save: false,
        },
    }
}

fn read_file(path: &Path) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}

pub fn save(comp: &Comp) -> Result<(), String> {
    crate::settings::write(FILE, &to_bytes(comp)?).map_err(|e| e.to_string())
}

fn load_from(
    path: &Path,
    known_heroes: &BTreeSet<String>,
    read: impl Fn(&Path) -> std::io::Result<Vec<u8>>,
) -> Loaded {
    let empty = |warning: Option<String>, can_save: bool| Loaded {
        comp: Comp::new(),
        warning,
        can_save,
    };
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return empty(None, true),
        Err(error) => return empty(Some(format!("{}: {error}", path.display())), false),
    };
    match parse(&bytes, known_heroes) {
        Ok(comp) => Loaded {
            comp,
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

pub fn to_bytes(comp: &Comp) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(comp).map_err(|e| e.to_string())
}

/// Reads a comp and repairs it: unknown maps become `arena1`, artifact lists
/// get the slot count of the map, units on tiles that are no longer side
/// tiles or with unknown ids are dropped, and names and comments are cut to
/// their limits. Heroes beyond five per side or twice in a team lose out in
/// tile order. The saved teams stay as they are; no team at all gives one
/// new team.
///
/// A file from before named teams (no team has a `name`) had fifteen fixed
/// tabs: only the teams with units, artifacts or another map than `arena1`
/// are kept, in their order and named after their tab ("A1", "B3", ...).
///
/// If `known_heroes` is empty (fresh install, no hero database yet) there is
/// nothing to check against, so every hero unit is kept.
pub fn parse(bytes: &[u8], known_heroes: &BTreeSet<String>) -> Result<Comp, String> {
    let mut comp: Comp = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if is_old_file(bytes) {
        comp.teams = migrate(std::mem::take(&mut comp.teams));
    }
    let specials: BTreeSet<&str> = special_units().iter().map(|s| s.key.as_str()).collect();
    comp.teams = comp
        .teams
        .into_iter()
        .map(|team| normalize(team, known_heroes, &specials))
        .collect();
    if comp.teams.is_empty() {
        comp.add_team();
    }
    Ok(comp)
}

/// The file has teams and none of them has a `name`: written before teams
/// had names.
fn is_old_file(bytes: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    value
        .get("teams")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|teams| {
            !teams.is_empty() && teams.iter().all(|team| team.get("name").is_none())
        })
}

/// Keeps the used teams of an old file, named after their tab. A team with
/// units always stays, even with units that are dropped later. Nothing used
/// gives no team; `parse` then adds one with the default name.
fn migrate(teams: Vec<Team>) -> Vec<Team> {
    teams
        .into_iter()
        .enumerate()
        .filter(|(_, team)| {
            !team.units.is_empty()
                || team.artifacts.iter().flatten().any(Option::is_some)
                || team.map != "arena1"
        })
        .map(|(index, team)| Team {
            name: OLD_TABS
                .get(index)
                .map_or_else(|| format!("team-{}", index + 1), |tab| (*tab).to_owned()),
            ..team
        })
        .collect()
}

/// At most `limit` characters.
fn cut(text: String, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

/// One team repaired as `parse` does it, for the saved-teams library.
pub(super) fn repair(team: Team, known_heroes: &BTreeSet<String>) -> Team {
    let specials: BTreeSet<&str> = special_units().iter().map(|s| s.key.as_str()).collect();
    normalize(team, known_heroes, &specials)
}

fn normalize(loaded: Team, known_heroes: &BTreeSet<String>, specials: &BTreeSet<&str>) -> Team {
    let mut team = Team {
        name: cut(loaded.name, MAX_NAME_CHARS),
        comment: cut(loaded.comment, MAX_COMMENT_CHARS),
        boss: loaded.boss.filter(|key| !key.is_empty()),
        ..Team::new()
    };
    let preset_key = maps()
        .iter()
        .find(|m| m.key == loaded.map)
        .map_or("arena1", |m| m.key.as_str());
    team.set_map(preset_key);
    team.board = loaded.board;
    let slots = team.artifacts[0].len();
    for (side, mut list) in loaded.artifacts.into_iter().enumerate() {
        list.resize(slots, None);
        team.artifacts[side] = list;
    }
    for (tile, placed) in loaded.units {
        let known = match &placed.unit {
            UnitId::Hero(id) => known_heroes.is_empty() || known_heroes.contains(id),
            UnitId::Special(key) => specials.contains(key.as_str()),
        };
        if known && team.place(tile, placed.unit.clone()).is_ok() {
            if let Some(entry) = team.units.get_mut(&tile) {
                entry.ascension = placed.ascension;
                entry.ex_level = placed.ex_level;
            }
        }
    }
    team
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::board::Side;

    fn heroes(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_comp_survives_a_save_and_load() {
        let mut comp = Comp::new();
        comp.options.grid = true;
        comp.style.outline = 2;
        comp.add_team();
        comp.add_team();
        comp.add_team();
        comp.teams[3].name = "Push".into();
        comp.teams[3].comment = "Burst first\nthen the healer".into();
        comp.teams[1].name = String::new();
        comp.teams[3].set_map("double-artifacts");
        comp.teams[3].place(1, UnitId::Hero("a".into())).unwrap();
        comp.teams[3].units.get_mut(&1).unwrap().ascension = Some("Mythic+".into());
        comp.teams[3].units.get_mut(&1).unwrap().ex_level = Some(30);
        comp.teams[3].set_artifact(Side::Enemy, 1, Some("x".into()));
        comp.teams[3].boss = Some("novik".into());
        let bytes = to_bytes(&comp).unwrap();
        assert_eq!(parse(&bytes, &heroes(&["a"])).unwrap(), comp);
    }

    #[test]
    fn old_or_partial_files_load_with_defaults() {
        let comp = parse(b"{}", &heroes(&[])).unwrap();
        assert_eq!(comp, Comp::new());
        let comp = parse(
            br#"{"teams":[{"map":"gone","artifacts":[[],[]]}]}"#,
            &heroes(&[]),
        )
        .unwrap();
        assert_eq!(comp.teams.len(), 1);
        assert_eq!(comp.teams[0].map, "arena1");
        assert_eq!(comp.teams[0].artifacts[0].len(), 1);
        assert_eq!(comp.teams[0].boss, None);
        assert!(comp.options.numbers && !comp.options.grid);
    }

    #[test]
    fn saved_teams_are_kept_as_they_are() {
        let mut comp = Comp::new();
        for _ in 0..19 {
            comp.add_team();
        }
        let bytes = to_bytes(&comp).unwrap();
        let loaded = parse(&bytes, &heroes(&[])).unwrap();
        assert_eq!(loaded.teams.len(), 20);
        assert_eq!(loaded.teams[19].name, "Team 20");
        let empty = parse(br#"{"teams":[]}"#, &heroes(&[])).unwrap();
        assert_eq!(empty.teams.len(), 1);
        assert_eq!(empty.teams[0].name, "Team 1");
    }

    #[test]
    fn names_and_comments_are_cut_to_their_limits() {
        let mut comp = Comp::new();
        comp.teams[0].name = "ä".repeat(60);
        comp.teams[0].comment = "x".repeat(900);
        let loaded = parse(&to_bytes(&comp).unwrap(), &heroes(&[])).unwrap();
        assert_eq!(loaded.teams[0].name.chars().count(), MAX_NAME_CHARS);
        assert_eq!(loaded.teams[0].comment.chars().count(), MAX_COMMENT_CHARS);
    }

    /// A file of the fifteen fixed tabs, without names.
    fn old_file(used: &[(usize, &str)]) -> Vec<u8> {
        let mut json = serde_json::to_value(Comp::new()).unwrap();
        let blank = {
            let mut team = serde_json::to_value(Team::new()).unwrap();
            let fields = team.as_object_mut().unwrap();
            fields.remove("name");
            fields.remove("comment");
            team
        };
        json["teams"] = serde_json::Value::Array(vec![blank; 15]);
        for (index, what) in used {
            match *what {
                "unit" => {
                    json["teams"][index]["units"]["1"] =
                        serde_json::json!({"unit": {"Hero": "gone"}})
                }
                "map" => json["teams"][index]["map"] = "arena2".into(),
                "artifact" => json["teams"][index]["artifacts"][0][0] = "x".into(),
                _ => unreachable!(),
            }
        }
        json.to_string().into_bytes()
    }

    #[test]
    fn an_old_file_keeps_only_its_used_teams_named_after_their_tab() {
        let loaded = parse(&old_file(&[(2, "unit"), (7, "unit")]), &heroes(&["a"])).unwrap();
        let names: Vec<&str> = loaded.teams.iter().map(|t| t.name.as_str()).collect();
        // The unit's hero is unknown and dropped, the team stays all the same.
        assert_eq!(names, ["A3", "B3"]);
        assert!(loaded.teams.iter().all(|t| t.comment.is_empty()));
        let loaded = parse(
            &old_file(&[(0, "map"), (14, "artifact"), (9, "unit")]),
            &heroes(&[]),
        )
        .unwrap();
        let names: Vec<&str> = loaded.teams.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["A1", "B5", "C5"]);
        assert_eq!(loaded.teams[0].map, "arena2");
        assert_eq!(loaded.teams[1].units.len(), 1);
        let loaded = parse(&old_file(&[]), &heroes(&[])).unwrap();
        assert_eq!(loaded.teams.len(), 1);
        assert_eq!(loaded.teams[0].name, "Team 1");
        // Once saved, the names are there and nothing is migrated again.
        let again = parse(&to_bytes(&loaded).unwrap(), &heroes(&[])).unwrap();
        assert_eq!(again, loaded);
    }

    #[test]
    fn unknown_units_are_dropped() {
        let mut comp = Comp::new();
        comp.teams[0].place(1, UnitId::Hero("a".into())).unwrap();
        comp.teams[0].place(2, UnitId::Hero("gone".into())).unwrap();
        let key = special_units()[0].key.clone();
        comp.teams[0].place(3, UnitId::Special(key)).unwrap();
        comp.teams[0]
            .place(4, UnitId::Special("nope".into()))
            .unwrap();
        let bytes = to_bytes(&comp).unwrap();
        let loaded = parse(&bytes, &heroes(&["a"])).unwrap();
        let tiles: Vec<u8> = loaded.teams[0].units.keys().copied().collect();
        assert_eq!(tiles, vec![1, 3]);
        // an empty hero database checks nothing
        let loaded = parse(&bytes, &heroes(&[])).unwrap();
        assert!(loaded.teams[0].units.contains_key(&2));
        assert!(!loaded.teams[0].units.contains_key(&4));
    }

    #[test]
    fn damaged_units_are_repaired() {
        let mut comp = Comp::new();
        comp.teams[0].place(1, UnitId::Hero("a".into())).unwrap();
        let mut json = serde_json::to_value(&comp).unwrap();
        let unit = json["teams"][0]["units"]["1"].clone();
        json["teams"][0]["units"]["2"] = unit.clone(); // same hero twice
        json["teams"][0]["units"]["99"] = unit; // not a tile
        let loaded = parse(json.to_string().as_bytes(), &heroes(&["a"])).unwrap();
        assert_eq!(loaded.teams[0].units.len(), 1);
        assert!(loaded.teams[0].units.contains_key(&1));
    }

    #[test]
    fn a_broken_file_is_set_aside() {
        let folder = std::env::temp_dir().join(format!("comps-broken-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("comps.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let loaded = load_from(&path, &heroes(&[]), read_file);
        assert_eq!(loaded.comp, Comp::new());
        assert!(loaded.warning.unwrap().contains("comps.json.broken"));
        assert!(loaded.can_save);
        assert!(folder.join("comps.json.broken").exists());
        assert!(!path.exists());
        assert_eq!(load_from(&path, &heroes(&[]), read_file).warning, None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_unreadable_file_turns_saving_off() {
        let path = Path::new("comps.json");
        let locked = |_: &Path| -> std::io::Result<Vec<u8>> {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        };
        let loaded = load_from(path, &heroes(&[]), locked);
        assert_eq!(loaded.comp, Comp::new());
        assert!(loaded.warning.unwrap().contains("comps.json"));
        assert!(!loaded.can_save);
        let missing = |_: &Path| -> std::io::Result<Vec<u8>> {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        };
        let loaded = load_from(path, &heroes(&[]), missing);
        assert_eq!((loaded.warning, loaded.can_save), (None, true));
    }
}
