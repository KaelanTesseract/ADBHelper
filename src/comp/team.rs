//! Teams and comps: placement rules for the arena formations.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::board::{Board, Brush, Side};
use super::data::{maps, MapPreset};
use crate::localization::tr;

pub const MAX_HEROES_PER_SIDE: usize = 5;

/// Most teams one comp can hold; "+" is off there.
pub const MAX_TEAMS: usize = 30;
/// Longest team name, in characters.
pub const MAX_NAME_CHARS: usize = 40;
/// Longest team comment, in characters.
pub const MAX_COMMENT_CHARS: usize = 500;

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
    /// Shown on the tab and as the picture title; plain text once set.
    pub name: String,
    /// Free text under the picture title; empty draws nothing.
    pub comment: String,
    pub map: String,
    pub board: Board,
    pub units: BTreeMap<u8, Placed>,
    /// `[own, enemy]`, each with one entry per artifact slot of the map.
    pub artifacts: [Vec<Option<String>>; 2],
    /// The boss the team is for (key in `data/bosses.json`); `None` draws
    /// no boss.
    pub boss: Option<String>,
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
            name: String::new(),
            comment: String::new(),
            map: String::new(),
            board: Board::default(),
            units: BTreeMap::new(),
            artifacts: [Vec::new(), Vec::new()],
            boss: None,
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

    /// Units, artifacts and map back to the start; name, comment and boss
    /// stay.
    pub fn clear_all(&mut self) {
        let name = std::mem::take(&mut self.name);
        let comment = std::mem::take(&mut self.comment);
        let boss = self.boss.take();
        *self = Team {
            name,
            comment,
            boss,
            ..Team::new()
        };
    }

    /// The name for tabs and titles; an empty name falls back to the default
    /// name of position `index`.
    pub fn title(&self, index: usize) -> String {
        match self.name.trim() {
            "" => default_team_name(index + 1),
            name => name.to_owned(),
        }
    }

    /// A file name stem from the name: letters, digits, `-` and `_`; spaces
    /// and dots become `-`. Falls back to `team-N` when nothing usable is
    /// left or the stem is a reserved Windows device name.
    pub fn file_stem(&self, index: usize) -> String {
        let mut stem = String::new();
        for c in self.name.trim().chars() {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                stem.push(c);
            } else if !stem.ends_with('-') {
                stem.push('-');
            }
        }
        let stem = stem.trim_matches('-');
        let upper = stem.to_uppercase();
        let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
            || ((upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.chars().count() == 4
                && upper.ends_with(|c: char| c.is_ascii_digit()));
        if stem.is_empty() || reserved {
            format!("team-{}", index + 1)
        } else {
            stem.to_owned()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
            && self.boss.is_none()
            && self.artifacts.iter().flatten().all(Option::is_none)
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

/// "Team N" in the current language.
pub fn default_team_name(number: usize) -> String {
    tr!("comp-team-default-name", number = number)
}

impl Comp {
    /// One empty team.
    pub fn new() -> Comp {
        let mut comp = Comp {
            teams: Vec::new(),
            options: ViewOptions::default(),
            style: PlayerStyle::default(),
        };
        comp.add_team();
        comp
    }

    /// The default name with the lowest number no team uses yet.
    pub fn next_default_name(&self) -> String {
        (1..)
            .map(default_team_name)
            .find(|name| self.teams.iter().all(|team| team.name.trim() != name))
            .expect("some number is free")
    }

    /// Puts a team from the library into the comp: it replaces team
    /// `current` when that one is completely empty (a boss counts), else it
    /// becomes a new team at the end. Gives the team's index, or `None` when
    /// a new team is needed at `MAX_TEAMS`.
    pub fn load_team(&mut self, current: usize, team: Team) -> Option<usize> {
        let index = match self.teams.get(current) {
            Some(shown) if shown.is_empty() => current,
            _ => self.add_team()?,
        };
        self.teams[index] = team;
        Some(index)
    }

    /// Appends a new empty team with the next default name; its index, or
    /// `None` at `MAX_TEAMS`.
    pub fn add_team(&mut self) -> Option<usize> {
        if self.teams.len() >= MAX_TEAMS {
            return None;
        }
        let team = Team {
            name: self.next_default_name(),
            ..Team::new()
        };
        self.teams.push(team);
        Some(self.teams.len() - 1)
    }

    /// Removes a team; the last remaining team never goes.
    pub fn remove_team(&mut self, index: usize) -> bool {
        if self.teams.len() <= 1 || index >= self.teams.len() {
            return false;
        }
        self.teams.remove(index);
        true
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
        assert_eq!(comp.teams.len(), 1);
        comp.add_team();
        comp.add_team();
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
        comp.add_team();
        comp.add_team();
        comp.teams[2].set_map("arena2");
        comp.teams[2].set_artifact(Side::Player, 0, Some("x".into()));
        let tile = tiles_of(&comp.teams[2], Side::Player)[0];
        comp.teams[2].place(tile, hero("a")).unwrap();
        comp.clear_all_units();
        assert!(comp.teams[2].is_empty());
        assert_eq!(comp.teams[2].map, "arena2");
    }

    #[test]
    fn a_new_comp_has_one_team_and_teams_get_free_default_names() {
        let mut comp = Comp::new();
        assert_eq!(comp.teams.len(), 1);
        assert_eq!(comp.teams[0].name, "Team 1");
        assert_eq!(comp.add_team(), Some(1));
        assert_eq!(comp.teams[1].name, "Team 2");
        comp.teams[0].name = "Push".into();
        assert_eq!(comp.add_team(), Some(2));
        assert_eq!(comp.teams[2].name, "Team 1");
    }

    #[test]
    fn teams_stop_at_the_limit_and_the_last_one_stays() {
        let mut comp = Comp::new();
        while comp.add_team().is_some() {}
        assert_eq!(comp.teams.len(), MAX_TEAMS);
        assert!(!comp.remove_team(MAX_TEAMS));
        comp.teams[3].name = "keep".into();
        assert!(comp.remove_team(2));
        assert_eq!(comp.teams[2].name, "keep");
        while comp.teams.len() > 1 {
            assert!(comp.remove_team(0));
        }
        assert!(!comp.remove_team(0));
        assert_eq!(comp.teams.len(), 1);
    }

    #[test]
    fn clearing_a_team_keeps_its_name_and_comment() {
        let mut team = Team::new();
        team.name = "Push".into();
        team.comment = "Burst first".into();
        team.place(1, hero("a")).unwrap();
        team.clear_all();
        assert!(team.is_empty());
        assert_eq!(
            (team.name.as_str(), team.comment.as_str()),
            ("Push", "Burst first")
        );
    }

    #[test]
    fn file_names_come_from_the_team_name() {
        let named = |name: &str| Team {
            name: name.into(),
            ..Team::new()
        };
        assert_eq!(named("Team 2").file_stem(1), "Team-2");
        assert_eq!(named("  A1 ").file_stem(0), "A1");
        assert_eq!(
            named("Böse: Angriff / v2.0").file_stem(0),
            "Böse-Angriff-v2-0"
        );
        assert_eq!(named("<>:\"/\\|?*").file_stem(4), "team-5");
        assert_eq!(named("").file_stem(2), "team-3");
        assert_eq!(named("con").file_stem(0), "team-1");
        assert_eq!(named("COM1").file_stem(6), "team-7");
        assert_eq!(named("").title(2), "Team 3");
        assert_eq!(named(" Push ").title(2), "Push");
    }

    #[test]
    fn a_team_with_only_a_boss_is_not_empty() {
        let mut team = Team::new();
        assert!(team.is_empty());
        team.boss = Some("novik".into());
        assert!(!team.is_empty());
    }

    fn saved(name: &str) -> Team {
        let mut team = Team::new();
        team.name = name.into();
        team.place(tiles_of(&team, Side::Player)[0], hero("a"))
            .unwrap();
        team
    }

    #[test]
    fn loading_into_an_empty_team_replaces_it() {
        let mut comp = Comp::new();
        comp.add_team();
        assert_eq!(comp.load_team(1, saved("Push")), Some(1));
        assert_eq!(comp.teams.len(), 2);
        assert_eq!(comp.teams[1].name, "Push");
        assert_eq!(comp.teams[1].units.len(), 1);
    }

    #[test]
    fn loading_into_a_used_team_adds_a_new_one() {
        let mut comp = Comp::new();
        comp.teams[0] = saved("First");
        assert_eq!(comp.load_team(0, saved("Push")), Some(1));
        assert_eq!(comp.teams.len(), 2);
        assert_eq!(comp.teams[0].name, "First");
        assert_eq!(comp.teams[1].name, "Push");
        // A team with only a boss is used, too.
        comp.teams[1] = Team::new();
        comp.teams[1].boss = Some("novik".into());
        assert_eq!(comp.load_team(1, saved("Third")), Some(2));
        assert_eq!(comp.teams[1].boss.as_deref(), Some("novik"));
    }

    #[test]
    fn loading_stops_at_the_team_limit() {
        let mut comp = Comp::new();
        comp.teams[0] = saved("First");
        while comp.add_team().is_some() {}
        comp.teams[MAX_TEAMS - 1] = saved("Last");
        assert_eq!(comp.load_team(MAX_TEAMS - 1, saved("Push")), None);
        assert_eq!(comp.teams.len(), MAX_TEAMS);
        assert_eq!(comp.teams[MAX_TEAMS - 1].name, "Last");
        // An empty shown team is still replaced at the limit.
        comp.teams[5] = Team::new();
        assert_eq!(comp.load_team(5, saved("Push")), Some(5));
    }
}
