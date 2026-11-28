//! `comps.json`: all fifteen teams, the view options and the player style.

use std::collections::BTreeSet;
use std::path::Path;

use super::data::{maps, special_units};
use super::team::{Comp, Team, UnitId, TEAM_NAMES};

const FILE: &str = "comps.json";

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
/// tiles or with unknown ids are dropped, and the 15 teams are padded or cut.
/// Heroes beyond five per side or twice in a team lose out in tile order.
///
/// If `known_heroes` is empty (fresh install, no hero database yet) there is
/// nothing to check against, so every hero unit is kept.
pub fn parse(bytes: &[u8], known_heroes: &BTreeSet<String>) -> Result<Comp, String> {
    let mut comp: Comp = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let specials: BTreeSet<&str> = special_units().iter().map(|s| s.key.as_str()).collect();
    comp.teams = comp
        .teams
        .into_iter()
        .take(TEAM_NAMES.len())
        .map(|team| normalize(team, known_heroes, &specials))
        .collect();
    while comp.teams.len() < TEAM_NAMES.len() {
        comp.teams.push(Team::new());
    }
    Ok(comp)
}

fn normalize(loaded: Team, known_heroes: &BTreeSet<String>, specials: &BTreeSet<&str>) -> Team {
    let mut team = Team::new();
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
        comp.teams[3].set_map("double-artifacts");
        comp.teams[3].place(1, UnitId::Hero("a".into())).unwrap();
        comp.teams[3].units.get_mut(&1).unwrap().ascension = Some("Mythic+".into());
        comp.teams[3].units.get_mut(&1).unwrap().ex_level = Some(30);
        comp.teams[3].set_artifact(Side::Enemy, 1, Some("x".into()));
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
        assert_eq!(comp.teams.len(), 15);
        assert_eq!(comp.teams[0].map, "arena1");
        assert_eq!(comp.teams[0].artifacts[0].len(), 1);
        assert!(comp.options.numbers && !comp.options.grid);
    }

    #[test]
    fn too_many_teams_are_cut() {
        let bytes = serde_json::to_vec(&Comp {
            teams: vec![Team::new(); 20],
            ..Comp::new()
        })
        .unwrap();
        assert_eq!(parse(&bytes, &heroes(&[])).unwrap().teams.len(), 15);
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
