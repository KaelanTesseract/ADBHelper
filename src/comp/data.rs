//! Stargazer data (MIT, <https://github.com/tmdict/stargazer>) bundled as JSON:
//! hex grid, arena maps, artifacts and special units.

use serde::Deserialize;
use std::sync::OnceLock;

const GRID_JSON: &str = include_str!("../../assets/comp/stargazer/grid.json");
const UNITS_JSON: &str = include_str!("../../assets/comp/units.json");

const ARENAS: &[(&str, &str)] = &[
    (
        "arena1",
        include_str!("../../assets/comp/stargazer/arena/arena1.json"),
    ),
    (
        "arena2",
        include_str!("../../assets/comp/stargazer/arena/arena2.json"),
    ),
    (
        "arena3",
        include_str!("../../assets/comp/stargazer/arena/arena3.json"),
    ),
    (
        "arena4",
        include_str!("../../assets/comp/stargazer/arena/arena4.json"),
    ),
    (
        "arena5",
        include_str!("../../assets/comp/stargazer/arena/arena5.json"),
    ),
    (
        "preset-as1",
        include_str!("../../assets/comp/stargazer/arena/preset-as1.json"),
    ),
    (
        "preset-as2",
        include_str!("../../assets/comp/stargazer/arena/preset-as2.json"),
    ),
    (
        "preset-as3",
        include_str!("../../assets/comp/stargazer/arena/preset-as3.json"),
    ),
    (
        "preset-as4",
        include_str!("../../assets/comp/stargazer/arena/preset-as4.json"),
    ),
    (
        "preset-sr1",
        include_str!("../../assets/comp/stargazer/arena/preset-sr1.json"),
    ),
    (
        "preset-sr2",
        include_str!("../../assets/comp/stargazer/arena/preset-sr2.json"),
    ),
    (
        "preset-sr3",
        include_str!("../../assets/comp/stargazer/arena/preset-sr3.json"),
    ),
    (
        "preset-sr4",
        include_str!("../../assets/comp/stargazer/arena/preset-sr4.json"),
    ),
    (
        "preset-sr5",
        include_str!("../../assets/comp/stargazer/arena/preset-sr5.json"),
    ),
    (
        "preset-sr6",
        include_str!("../../assets/comp/stargazer/arena/preset-sr6.json"),
    ),
    (
        "preset-sr7",
        include_str!("../../assets/comp/stargazer/arena/preset-sr7.json"),
    ),
    (
        "preset-sr8",
        include_str!("../../assets/comp/stargazer/arena/preset-sr8.json"),
    ),
    (
        "preset-sr9",
        include_str!("../../assets/comp/stargazer/arena/preset-sr9.json"),
    ),
    (
        "preset-sr10",
        include_str!("../../assets/comp/stargazer/arena/preset-sr10.json"),
    ),
    (
        "preset-sr11",
        include_str!("../../assets/comp/stargazer/arena/preset-sr11.json"),
    ),
    (
        "preset-sr12",
        include_str!("../../assets/comp/stargazer/arena/preset-sr12.json"),
    ),
    (
        "preset-sr13",
        include_str!("../../assets/comp/stargazer/arena/preset-sr13.json"),
    ),
];

const PRE_SEASON_ARTIFACTS: &[(&str, &str)] = &[
    (
        "awakening",
        include_str!("../../assets/comp/stargazer/artifact/awakening.json"),
    ),
    (
        "blazing",
        include_str!("../../assets/comp/stargazer/artifact/blazing.json"),
    ),
    (
        "confining",
        include_str!("../../assets/comp/stargazer/artifact/confining.json"),
    ),
    (
        "enlightening",
        include_str!("../../assets/comp/stargazer/artifact/enlightening.json"),
    ),
    (
        "ironwall",
        include_str!("../../assets/comp/stargazer/artifact/ironwall.json"),
    ),
    (
        "starshard",
        include_str!("../../assets/comp/stargazer/artifact/starshard.json"),
    ),
];

const SEASON_ARTIFACTS: &[(&str, &str)] = &[
    (
        "bladestorm",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/bladestorm.json"),
    ),
    (
        "bladesummon",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/bladesummon.json"),
    ),
    (
        "candleflame",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/candleflame.json"),
    ),
    (
        "coreforge",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/coreforge.json"),
    ),
    (
        "healwind",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/healwind.json"),
    ),
    (
        "hurricane",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/hurricane.json"),
    ),
    (
        "meteorfall",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/meteorfall.json"),
    ),
    (
        "soulbound",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/soulbound.json"),
    ),
    (
        "soulshock",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/soulshock.json"),
    ),
    (
        "synergy",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/synergy.json"),
    ),
    (
        "thundermight",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/thundermight.json"),
    ),
    (
        "tidesurge",
        include_str!("../../assets/comp/stargazer/seasonal/artifact/tidesurge.json"),
    ),
];

const PHANTIMALS: &[(&str, &str)] = &[
    (
        "crystal-beetle",
        include_str!("../../assets/comp/stargazer/seasonal/phantimal/crystal-beetle.json"),
    ),
    (
        "gervan",
        include_str!("../../assets/comp/stargazer/seasonal/phantimal/gervan.json"),
    ),
    (
        "plague-creeper",
        include_str!("../../assets/comp/stargazer/seasonal/phantimal/plague-creeper.json"),
    ),
    (
        "seralyth",
        include_str!("../../assets/comp/stargazer/seasonal/phantimal/seralyth.json"),
    ),
    (
        "wedge-of-matter",
        include_str!("../../assets/comp/stargazer/seasonal/phantimal/wedge-of-matter.json"),
    ),
];

/// Axial position of a hex tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HexPos {
    pub q: i32,
    pub r: i32,
}

/// A map layout: which tiles belong to whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPreset {
    pub key: String,
    pub label: String,
    pub ally: Vec<u8>,
    pub enemy: Vec<u8>,
    pub blocked: Vec<u8>,
    pub breakable: Vec<u8>,
    pub artifact_slots: u8,
}

/// An artifact a team can carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactInfo {
    pub key: String,
    pub name: String,
    pub seasonal: bool,
    pub season: u32,
    pub stargazer_id: u32,
}

/// A non-hero unit (phantimal or summon).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecialUnit {
    pub key: String,
    pub name: String,
    pub faction: String,
    pub class: String,
}

#[derive(Deserialize)]
struct GridFile {
    hex: Vec<Vec<u8>>,
    #[serde(rename = "qOffset")]
    q_offset: Vec<i32>,
}

#[derive(Deserialize)]
struct ArenaFile {
    name: String,
    grid: ArenaGrid,
}

#[derive(Deserialize)]
struct ArenaGrid {
    ally: Vec<u8>,
    enemy: Vec<u8>,
    blocked: Vec<u8>,
    breakable: Vec<u8>,
}

#[derive(Deserialize)]
struct ArtifactFile {
    id: u32,
    season: u32,
}

#[derive(Deserialize)]
struct UnitFile {
    key: String,
    name: String,
    faction: String,
    class: String,
}

#[derive(Deserialize)]
struct PhantimalFile {
    faction: String,
    class: String,
}

/// All 45 tile ids with their axial position (the row index is `r`, `q`
/// follows the row's `qOffset`), sorted by id.
pub fn grid() -> &'static [(u8, HexPos)] {
    static GRID: OnceLock<Vec<(u8, HexPos)>> = OnceLock::new();
    GRID.get_or_init(|| {
        let file: GridFile = serde_json::from_str(GRID_JSON).expect("bundled grid.json");
        let mut tiles = Vec::new();
        for (row, ids) in file.hex.iter().enumerate() {
            for (col, id) in ids.iter().enumerate() {
                let pos = HexPos {
                    q: file.q_offset[row] + col as i32,
                    r: row as i32,
                };
                tiles.push((*id, pos));
            }
        }
        tiles.sort_by_key(|(id, _)| *id);
        tiles
    })
}

/// Arena maps in menu order, followed by `custom` and `double-artifacts`.
pub fn maps() -> &'static [MapPreset] {
    static MAPS: OnceLock<Vec<MapPreset>> = OnceLock::new();
    MAPS.get_or_init(|| {
        let mut maps = Vec::new();
        for (key, json) in ARENAS {
            let file: ArenaFile = serde_json::from_str(json).expect("bundled arena json");
            let label = if let Some(n) = key.strip_prefix("preset-as") {
                format!("Arena Template {n}")
            } else if let Some(n) = key.strip_prefix("preset-sr") {
                format!("Supreme Arena {n}")
            } else {
                format!("Arena {}", file.name)
            };
            maps.push(MapPreset {
                key: (*key).to_string(),
                label,
                ally: file.grid.ally,
                enemy: file.grid.enemy,
                blocked: file.grid.blocked,
                breakable: file.grid.breakable,
                artifact_slots: 1,
            });
        }
        let mut double = maps[0].clone();
        double.key = "double-artifacts".into();
        double.label = "Double Artifacts".into();
        double.artifact_slots = 2;
        maps.push(MapPreset {
            key: "custom".into(),
            label: "Custom".into(),
            ally: Vec::new(),
            enemy: Vec::new(),
            blocked: Vec::new(),
            breakable: Vec::new(),
            artifact_slots: 1,
        });
        maps.push(double);
        maps
    })
}

fn title_case(key: &str) -> String {
    let mut chars = key.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// Season artifacts first, then pre-season ones, each sorted by key.
pub fn artifacts() -> &'static [ArtifactInfo] {
    static ARTIFACTS: OnceLock<Vec<ArtifactInfo>> = OnceLock::new();
    ARTIFACTS.get_or_init(|| {
        let mut list = Vec::new();
        for (seasonal, files) in [(true, SEASON_ARTIFACTS), (false, PRE_SEASON_ARTIFACTS)] {
            for (key, json) in files {
                let file: ArtifactFile = serde_json::from_str(json).expect("bundled artifact json");
                list.push(ArtifactInfo {
                    key: (*key).to_string(),
                    name: title_case(key),
                    seasonal,
                    season: file.season,
                    stargazer_id: file.id,
                });
            }
        }
        list
    })
}

fn display_name(key: &str) -> String {
    key.split('-').map(title_case).collect::<Vec<_>>().join(" ")
}

/// Phantimals from Stargazer plus the summons in `units.json`.
pub fn special_units() -> &'static [SpecialUnit] {
    static UNITS: OnceLock<Vec<SpecialUnit>> = OnceLock::new();
    UNITS.get_or_init(|| {
        let mut list = Vec::new();
        for (key, json) in PHANTIMALS {
            let file: PhantimalFile = serde_json::from_str(json).expect("bundled phantimal json");
            list.push(SpecialUnit {
                key: (*key).to_string(),
                name: display_name(key),
                faction: file.faction,
                class: file.class,
            });
        }
        let extra: Vec<UnitFile> = serde_json::from_str(UNITS_JSON).expect("bundled units.json");
        list.extend(extra.into_iter().map(|unit| SpecialUnit {
            key: unit.key,
            name: unit.name,
            faction: unit.faction,
            class: unit.class,
        }));
        list
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_grid_has_45_tiles_with_unique_positions() {
        let tiles = grid();
        assert_eq!(tiles.len(), 45);
        let ids: HashSet<u8> = tiles.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, (1..=45).collect::<HashSet<u8>>());
        let positions: HashSet<HexPos> = tiles.iter().map(|(_, pos)| *pos).collect();
        assert_eq!(positions.len(), 45);
    }

    #[test]
    fn arena_one_matches_yaphallas_layout() {
        let arena = maps().iter().find(|m| m.key == "arena1").unwrap();
        assert_eq!(arena.ally, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 16]);
        assert_eq!(arena.ally.len(), 13);
        assert_eq!(arena.enemy.len(), 13);
        assert_eq!(arena.label, "Arena I");
    }

    #[test]
    fn maps_come_in_menu_order_with_custom_and_double_artifacts() {
        let keys: Vec<&str> = maps().iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys.len(), 24);
        assert_eq!(&keys[..2], ["arena1", "arena2"]);
        assert_eq!(keys[5], "preset-as1");
        assert_eq!(keys[9], "preset-sr1");
        assert_eq!(keys[21], "preset-sr13");
        assert_eq!(&keys[22..], ["custom", "double-artifacts"]);
        let custom = &maps()[22];
        assert!(custom.ally.is_empty() && custom.enemy.is_empty());
        let double = &maps()[23];
        assert_eq!(double.artifact_slots, 2);
        assert_eq!(double.ally, maps()[0].ally);
        assert!(maps()[..22].iter().all(|m| m.artifact_slots == 1));
    }

    #[test]
    fn every_map_uses_known_tiles() {
        for map in maps() {
            let mut seen = HashSet::new();
            for id in map
                .ally
                .iter()
                .chain(&map.enemy)
                .chain(&map.blocked)
                .chain(&map.breakable)
            {
                assert!((1..=45).contains(id), "{}: tile {id}", map.key);
                assert!(seen.insert(*id), "{}: tile {id} listed twice", map.key);
            }
        }
    }

    #[test]
    fn artifacts_cover_season_and_pre_season() {
        let list = artifacts();
        let seasonal: Vec<&str> = list
            .iter()
            .filter(|a| a.seasonal)
            .map(|a| a.name.as_str())
            .collect();
        let pre: Vec<&str> = list
            .iter()
            .filter(|a| !a.seasonal)
            .map(|a| a.name.as_str())
            .collect();
        assert_eq!(seasonal.len(), 12);
        assert!(seasonal.contains(&"Bladestorm") && seasonal.contains(&"Tidesurge"));
        assert_eq!(
            pre,
            [
                "Awakening",
                "Blazing",
                "Confining",
                "Enlightening",
                "Ironwall",
                "Starshard"
            ]
        );
        let blazing = list.iter().find(|a| a.key == "blazing").unwrap();
        assert_eq!((blazing.season, blazing.stargazer_id), (0, 4));
    }

    #[test]
    fn special_units_include_phantimals_and_summons() {
        let units = special_units();
        for key in [
            "gervan",
            "seralyth",
            "crystal-beetle",
            "zanie-turret",
            "phraesto-clone",
        ] {
            assert!(units.iter().any(|u| u.key == key), "missing {key}");
        }
        let beetle = units.iter().find(|u| u.key == "crystal-beetle").unwrap();
        assert_eq!(beetle.name, "Crystal Beetle");
    }

    #[derive(Deserialize)]
    struct YaphallaHexes {
        heroes: std::collections::BTreeMap<String, String>,
        units: std::collections::BTreeMap<String, String>,
        missing: std::collections::BTreeMap<String, String>,
    }

    #[test]
    fn yaphalla_hex_manifest_covers_heroes_and_units() {
        let hexes: YaphallaHexes =
            serde_json::from_str(include_str!("../../assets/comp/yaphalla-hexes.json")).unwrap();
        for id in [
            "lucca",
            "lily-may",
            "smokey-and-meerky",
            "galahad",
            "natsu-dragneel",
            "lucy-heartfilia",
            "elijah-&-lailah",
            "taichi-&-agumon",
            "granny-dahnie",
            "tephesia",
            "grezhul",
        ] {
            assert!(hexes.heroes.contains_key(id), "no hex for {id}");
        }
        for unit in special_units() {
            assert!(
                hexes.units.contains_key(&unit.key) || hexes.missing.contains_key(&unit.key),
                "unit {} neither matched nor listed as missing",
                unit.key
            );
        }
        for file in hexes.heroes.values().chain(hexes.units.values()) {
            assert!(is_hex_path(file), "odd path {file}");
        }
        for id in hexes.missing.keys() {
            assert!(
                !hexes.heroes.contains_key(id) && !hexes.units.contains_key(id),
                "{id} is both matched and missing"
            );
        }
    }

    fn is_hex_path(file: &str) -> bool {
        file.starts_with("unit/")
            && file.ends_with(".png")
            && !file.contains("..")
            && !file.contains('\\')
    }

    #[derive(Deserialize)]
    struct UgcFiles {
        artifacts: std::collections::BTreeMap<String, String>,
        units: std::collections::BTreeMap<String, String>,
        missing: std::collections::BTreeMap<String, String>,
    }

    #[test]
    fn ugc_files_name_only_known_artifacts_and_units() {
        let files: UgcFiles =
            serde_json::from_str(include_str!("../../assets/comp/ugc-files.json")).unwrap();
        let artifact_keys: HashSet<&str> = artifacts().iter().map(|a| a.key.as_str()).collect();
        let unit_keys: HashSet<&str> = special_units().iter().map(|u| u.key.as_str()).collect();
        for key in files.artifacts.keys() {
            assert!(
                artifact_keys.contains(key.as_str()),
                "unknown artifact {key}"
            );
        }
        for key in files.units.keys() {
            assert!(unit_keys.contains(key.as_str()), "unknown unit {key}");
        }
        for (key, reason) in &files.missing {
            assert!(
                artifact_keys.contains(key.as_str()) || unit_keys.contains(key.as_str()),
                "unknown missing key {key}"
            );
            assert!(
                !files.artifacts.contains_key(key) && !files.units.contains_key(key),
                "{key} is both mapped and missing"
            );
            assert!(!reason.trim().is_empty(), "{key} has no reason");
        }
        for key in artifact_keys.iter().chain(unit_keys.iter()) {
            let cut_from_game = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/comp/game")
                .join(if artifact_keys.contains(*key) {
                    "artifacts"
                } else {
                    "units"
                })
                .join(format!("{key}.png"))
                .is_file();
            assert!(
                files.artifacts.contains_key(*key)
                    || files.units.contains_key(*key)
                    || files.missing.contains_key(*key)
                    || cut_from_game,
                "{key} is neither mapped, cut from the game nor listed as missing"
            );
            assert!(
                !(cut_from_game && files.missing.contains_key(*key)),
                "{key} is cut from the game but still listed as missing"
            );
        }
        for id in files.artifacts.values().chain(files.units.values()) {
            assert!(
                id.len() >= 25
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
                "bad drive id {id}"
            );
        }
    }
}
