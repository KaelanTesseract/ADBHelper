//! Teams and comps: placement rules for the arena formations.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::board::{Board, Brush, Side};
use super::data::{maps, MapPreset};

pub const MAX_HEROES_PER_SIDE: usize = 5;

pub const TEAM_NAMES: [&str; 15] = [
    "A1", "A2", "A3", "A4", "A5", "B1", "B2", "B3", "B4", "B5", "C1", "C2", "C3", "C4", "C5",
];

const DEFAULT_MAP: &str = "arena1";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UnitId {
    Hero(String),
    Special(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub unit: UnitId,
    #[serde(default)]
    pub ascension: Option<String>,
    #[serde(default)]
    pub ex_level: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceError {
    NotASideTile,
    SideFull,
    AlreadyInTeam,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Team {
    pub map: String,
    pub board: Board,
    pub units: BTreeMap<u8, Placed>,
    /// `[own, enemy]`, each with one entry per artifact slot of the map.
    pub artifacts: [Vec<Option<String>>; 2],
}

impl Default for Team {
    fn default() -> Self {
        Team::new()
    }
}

fn map_preset(key: &str) -> &'static MapPreset {
    let all = maps();
    all.iter()
        .find(|m| m.key == key)
        .or_else(|| all.iter().find(|m| m.key == DEFAULT_MAP))
        .expect("the arena1 preset exists")
}

fn side_index(side: Side) -> usize {
    match side {
        Side::Player => 0,
        Side::Enemy => 1,
    }
}

impl Team {
    pub fn new() -> Team {
        let mut team = Team {
            map: String::new(),
            board: Board::default(),
            units: BTreeMap::new(),
            artifacts: [Vec::new(), Vec::new()],
        };
        team.set_map(DEFAULT_MAP);
        team
    }

    fn heroes_on(units: &BTreeMap<u8, Placed>, board: &Board, side: Side) -> usize {
        units
            .iter()
            .filter(|(&id, p)| matches!(p.unit, UnitId::Hero(_)) && board.side(id) == Some(side))
            .count()
    }

    pub fn place(&mut self, tile: u8, unit: UnitId) -> Result<(), PlaceError> {
        let side = self.board.side(tile).ok_or(PlaceError::NotASideTile)?;
        let mut units = self.units.clone();
        units.remove(&tile);
        if let UnitId::Hero(_) = unit {
            if units.values().any(|p| p.unit == unit) {
                return Err(PlaceError::AlreadyInTeam);
            }
            if Self::heroes_on(&units, &self.board, side) >= MAX_HEROES_PER_SIDE {
                return Err(PlaceError::SideFull);
            }
        }
        units.insert(
            tile,
            Placed {
                unit,
                ascension: None,
                ex_level: None,
            },
        );
        self.units = units;
        Ok(())
    }

    pub fn move_unit(&mut self, from: u8, to: u8) -> Result<(), PlaceError> {
        if self.board.side(to).is_none() {
            return Err(PlaceError::NotASideTile);
        }
        if from == to || !self.units.contains_key(&from) {
            return Ok(());
        }
        let mut units = self.units.clone();
        let moved = units.remove(&from).expect("checked above");
        if let Some(other) = units.remove(&to) {
            units.insert(from, other);
        }
        units.insert(to, moved);
        for side in [Side::Player, Side::Enemy] {
            if Self::heroes_on(&units, &self.board, side) > MAX_HEROES_PER_SIDE {
                return Err(PlaceError::SideFull);
            }
        }
        self.units = units;
        Ok(())
    }

    pub fn remove(&mut self, tile: u8) {
        self.units.remove(&tile);
    }

    /// Switches the map; units stay only on tiles that keep their side.
    /// An unknown key falls back to `arena1`.
    pub fn set_map(&mut self, key: &str) {
        let preset = map_preset(key);
        let new_board = Board::from_map(preset);
        let old_board = std::mem::replace(&mut self.board, new_board);
        let board = &self.board;
        self.units.retain(|&id, _| {
            let side = board.side(id);
            side.is_some() && side == old_board.side(id)
        });
        self.map = preset.key.clone();
        for list in &mut self.artifacts {
            list.resize(usize::from(preset.artifact_slots), None);
        }
    }

    /// Paints a tile; a unit whose tile changes side or loses it is removed.
    pub fn paint(&mut self, id: u8, brush: Brush) {
        let before = self.board.side(id);
        self.board.paint(id, brush);
        if self.board.side(id) != before {
            self.units.remove(&id);
        }
    }

    pub fn set_artifact(&mut self, side: Side, slot: usize, key: Option<String>) {
        if let Some(entry) = self.artifacts[side_index(side)].get_mut(slot) {
            *entry = key;
        }
    }

    pub fn clear_units(&mut self) {
        self.units.clear();
    }

    pub fn clear_all(&mut self) {
        *self = Team::new();
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.artifacts.iter().flatten().all(Option::is_none)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewOptions {
    pub grid: bool,
    pub enemy: bool,
    pub numbers: bool,
    pub empty_artifacts: bool,
    pub hide_logo: bool,
    pub inverted: bool,
    pub check_all_duplicates: bool,
    pub card_style: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            grid: false,
            enemy: false,
            numbers: true,
            empty_artifacts: true,
            hide_logo: false,
            inverted: false,
            check_all_duplicates: false,
            card_style: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerStyle {
    pub background: usize,
    pub outline: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comp {
    pub teams: Vec<Team>,
    pub options: ViewOptions,
    pub style: PlayerStyle,
}

impl Default for Comp {
    fn default() -> Self {
        Comp::new()
    }
}

impl Comp {
    pub fn new() -> Comp {
        Comp {
            teams: (0..TEAM_NAMES.len()).map(|_| Team::new()).collect(),
            options: ViewOptions::default(),
            style: PlayerStyle::default(),
        }
    }

    /// Hero ids that stand in more than one team; special units never count.
    pub fn duplicates(&self) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut dupes = BTreeSet::new();
        for team in &self.teams {
            let heroes: BTreeSet<&String> = team
                .units
                .values()
                .filter_map(|p| match &p.unit {
                    UnitId::Hero(id) => Some(id),
                    UnitId::Special(_) => None,
                })
                .collect();
            for id in heroes {
                if !seen.insert(id.clone()) {
                    dupes.insert(id.clone());
                }
            }
        }
        dupes
    }

    /// "Clear ALL Units": units and artifacts of every team; maps stay.
    pub fn clear_all_units(&mut self) {
        for team in &mut self.teams {
            team.clear_units();
            team.artifacts
                .iter_mut()
                .flatten()
                .for_each(|slot| *slot = None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::board::TileKind;

    fn hero(id: &str) -> UnitId {
        UnitId::Hero(id.into())
    }

    fn tiles_of(team: &Team, side: Side) -> Vec<u8> {
        (1..=45)
            .filter(|&i| team.board.side(i) == Some(side))
            .collect()
    }

    #[test]
    fn a_hero_stands_once_per_team() {
        let mut team = Team::new();
        team.place(1, hero("a")).unwrap();
        assert_eq!(team.place(2, hero("a")), Err(PlaceError::AlreadyInTeam));
        assert_eq!(team.place(1, hero("a")), Ok(()));
    }

    #[test]
    fn six_heroes_do_not_fit_one_side() {
        let mut team = Team::new();
        let tiles = tiles_of(&team, Side::Player);
        for (i, &t) in tiles.iter().take(5).enumerate() {
            team.place(t, hero(&format!("h{i}"))).unwrap();
        }
        assert_eq!(team.place(tiles[5], hero("h6")), Err(PlaceError::SideFull));
        let sp = UnitId::Special("s".into());
        team.place(tiles[5], sp.clone()).unwrap();
        team.place(tiles[6], sp).unwrap();
        // replacing an occupant does not count against the limit
        team.place(tiles[0], hero("new")).unwrap();
    }

    #[test]
    fn units_only_stand_on_side_tiles() {
        let mut team = Team::new();
        team.paint(3, Brush::Breakable);
        assert_eq!(team.board.tile(3).kind, TileKind::Breakable);
        assert_eq!(team.place(3, hero("a")), Err(PlaceError::NotASideTile));
        assert_eq!(team.place(46, hero("a")), Err(PlaceError::NotASideTile));
    }

    #[test]
    fn moving_onto_a_unit_swaps_them() {
        let mut team = Team::new();
        team.place(1, hero("a")).unwrap();
        team.place(16, hero("b")).unwrap();
        team.move_unit(1, 16).unwrap();
        assert_eq!(team.units[&1].unit, hero("b"));
        assert_eq!(team.units[&16].unit, hero("a"));
        team.move_unit(16, 2).unwrap();
        assert!(!team.units.contains_key(&16));
        assert_eq!(team.units[&2].unit, hero("a"));
    }

    #[test]
    fn moving_across_sides_respects_the_limit() {
        let mut team = Team::new();
        let own = tiles_of(&team, Side::Player);
        let enemy = tiles_of(&team, Side::Enemy);
        for (i, &t) in own.iter().take(5).enumerate() {
            team.place(t, hero(&format!("h{i}"))).unwrap();
        }
        team.place(enemy[0], hero("e")).unwrap();
        assert_eq!(team.move_unit(enemy[0], own[5]), Err(PlaceError::SideFull));
        team.move_unit(enemy[0], own[0]).unwrap();
        assert_eq!(team.units[&enemy[0]].unit, hero("h0"));
    }

    #[test]
    fn changing_the_map_keeps_units_on_matching_tiles() {
        let mut team = Team::new();
        team.place(1, hero("a")).unwrap();
        team.place(16, hero("b")).unwrap();
        team.set_map("preset-as1");
        assert!(team.units.contains_key(&1));
        assert!(!team.units.contains_key(&16));
        team.set_map("does-not-exist");
        assert_eq!(team.map, "arena1");
    }

    #[test]
    fn painting_away_a_side_removes_its_unit() {
        let mut team = Team::new();
        team.place(1, hero("a")).unwrap();
        team.paint(1, Brush::Player);
        assert!(team.units.is_empty());
    }

    #[test]
    fn duplicates_across_teams_count_heroes_only() {
        let mut comp = Comp::new();
        assert_eq!(comp.teams.len(), 15);
        comp.teams[0].place(1, hero("a")).unwrap();
        comp.teams[1].place(1, hero("a")).unwrap();
        comp.teams[0].place(2, UnitId::Special("s".into())).unwrap();
        comp.teams[1].place(2, UnitId::Special("s".into())).unwrap();
        comp.teams[2].place(1, hero("b")).unwrap();
        assert_eq!(comp.duplicates(), BTreeSet::from(["a".to_string()]));
        comp.clear_all_units();
        assert!(comp.duplicates().is_empty());
    }

    #[test]
    fn double_artifacts_give_two_slots_per_side() {
        let mut team = Team::new();
        assert_eq!(team.artifacts[0].len(), 1);
        team.set_artifact(Side::Player, 1, Some("x".into()));
        assert_eq!(team.artifacts[0].len(), 1);
        team.set_map("double-artifacts");
        assert_eq!(team.artifacts[0].len(), 2);
        assert_eq!(team.artifacts[1].len(), 2);
        team.set_artifact(Side::Enemy, 1, Some("x".into()));
        team.set_artifact(Side::Player, 5, Some("y".into()));
        assert_eq!(team.artifacts[1][1].as_deref(), Some("x"));
        team.set_map("arena1");
        assert_eq!(team.artifacts[1].len(), 1);
        assert!(team.artifacts[1][0].is_none());
        team.set_artifact(Side::Player, 0, Some("z".into()));
        assert!(!team.is_empty());
        team.clear_all();
        assert!(team.is_empty());
    }

    #[test]
    fn clearing_all_units_also_empties_artifacts_but_keeps_maps() {
        let mut comp = Comp::new();
        comp.teams[2].set_map("arena2");
        comp.teams[2].set_artifact(Side::Player, 0, Some("x".into()));
        let tile = tiles_of(&comp.teams[2], Side::Player)[0];
        comp.teams[2].place(tile, hero("a")).unwrap();
        comp.clear_all_units();
        assert!(comp.teams[2].is_empty());
        assert_eq!(comp.teams[2].map, "arena2");
    }
}
