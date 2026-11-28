//! The arena board: 45 hexes, each with a kind and an optional hero-swap mark.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::data::MapPreset;

const TILE_COUNT: usize = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TileKind {
    #[default]
    Empty,
    Player,
    Enemy,
    Breakable,
    Unbreakable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tile {
    pub kind: TileKind,
    pub hero_swap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brush {
    Player,
    Enemy,
    Breakable,
    Unbreakable,
    HeroSwap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(deserialize_with = "fixed_tiles")]
    tiles: Vec<Tile>,
}

/// Always yields exactly 45 tiles, so a damaged file cannot break indexing.
fn fixed_tiles<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Tile>, D::Error> {
    let mut tiles = Vec::<Tile>::deserialize(d)?;
    tiles.resize(TILE_COUNT, Tile::default());
    Ok(tiles)
}

impl Default for Board {
    fn default() -> Self {
        Self {
            tiles: vec![Tile::default(); TILE_COUNT],
        }
    }
}

impl Board {
    pub fn from_map(map: &MapPreset) -> Board {
        let mut board = Board::default();
        let sets: [(&[u8], TileKind); 4] = [
            (&map.ally, TileKind::Player),
            (&map.enemy, TileKind::Enemy),
            (&map.blocked, TileKind::Unbreakable),
            (&map.breakable, TileKind::Breakable),
        ];
        for (ids, kind) in sets {
            for &id in ids {
                if let Some(tile) = board.slot_mut(id) {
                    tile.kind = kind;
                }
            }
        }
        board
    }

    fn slot_mut(&mut self, id: u8) -> Option<&mut Tile> {
        let index = usize::from(id).checked_sub(1)?;
        self.tiles.get_mut(index)
    }

    /// The tile with this id; ids outside 1..=45 give an empty tile.
    pub fn tile(&self, id: u8) -> Tile {
        usize::from(id)
            .checked_sub(1)
            .and_then(|i| self.tiles.get(i))
            .copied()
            .unwrap_or_default()
    }

    pub fn paint(&mut self, id: u8, brush: Brush) {
        let Some(tile) = self.slot_mut(id) else {
            return;
        };
        let kind = match brush {
            Brush::HeroSwap => {
                if matches!(tile.kind, TileKind::Player | TileKind::Enemy) {
                    tile.hero_swap = !tile.hero_swap;
                }
                return;
            }
            Brush::Player => TileKind::Player,
            Brush::Enemy => TileKind::Enemy,
            Brush::Breakable => TileKind::Breakable,
            Brush::Unbreakable => TileKind::Unbreakable,
        };
        let new_kind = if tile.kind == kind {
            TileKind::Empty
        } else {
            kind
        };
        *tile = Tile {
            kind: new_kind,
            hero_swap: false,
        };
    }

    pub fn side(&self, id: u8) -> Option<Side> {
        match self.tile(id).kind {
            TileKind::Player => Some(Side::Player),
            TileKind::Enemy => Some(Side::Enemy),
            _ => None,
        }
    }

    /// Own tiles count up by id from 1, enemy tiles continue downward by id.
    pub fn numbers(&self) -> BTreeMap<u8, u32> {
        let ids = |side| (1..=TILE_COUNT as u8).filter(move |&id| self.side(id) == Some(side));
        let own: Vec<u8> = ids(Side::Player).collect();
        let enemy: Vec<u8> = ids(Side::Enemy).collect();
        let mut map = BTreeMap::new();
        let mut n = 0;
        for id in own {
            n += 1;
            map.insert(id, n);
        }
        for id in enemy.into_iter().rev() {
            n += 1;
            map.insert(id, n);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::data::maps;

    fn arena1() -> Board {
        Board::from_map(maps().iter().find(|m| m.key == "arena1").unwrap())
    }

    #[test]
    fn arena_one_is_numbered_like_yaphalla() {
        let board = arena1();
        let nums = board.numbers();
        assert_eq!(nums[&1], 1);
        assert_eq!(nums[&16], 13);
        let enemy: Vec<u8> = (1..=45)
            .filter(|&i| board.side(i) == Some(Side::Enemy))
            .collect();
        assert_eq!(enemy.len(), 13);
        assert_eq!(nums[enemy.last().unwrap()], 14);
        assert_eq!(nums[&enemy[0]], 26);
    }

    #[test]
    fn painting_the_same_kind_twice_clears_the_tile() {
        let mut board = Board::default();
        board.paint(5, Brush::Player);
        assert_eq!(board.tile(5).kind, TileKind::Player);
        board.paint(5, Brush::Player);
        assert_eq!(board.tile(5).kind, TileKind::Empty);
        board.paint(5, Brush::Enemy);
        board.paint(5, Brush::Breakable);
        assert_eq!(board.tile(5).kind, TileKind::Breakable);
        board.paint(0, Brush::Player);
        board.paint(46, Brush::Player);
        assert_eq!(board.tile(46), Tile::default());
    }

    #[test]
    fn hero_swap_marks_only_player_and_enemy_tiles() {
        let mut board = Board::default();
        board.paint(3, Brush::Breakable);
        board.paint(3, Brush::HeroSwap);
        assert!(!board.tile(3).hero_swap);
        board.paint(4, Brush::Player);
        board.paint(9, Brush::Enemy);
        let before = (board.numbers(), board.side(4), board.side(9));
        board.paint(4, Brush::HeroSwap);
        board.paint(9, Brush::HeroSwap);
        assert!(board.tile(4).hero_swap && board.tile(9).hero_swap);
        assert_eq!(before, (board.numbers(), board.side(4), board.side(9)));
        board.paint(4, Brush::HeroSwap);
        assert!(!board.tile(4).hero_swap);
    }

    #[test]
    fn custom_numbering_follows_painted_tiles() {
        let mut board = Board::default();
        for id in [10, 2] {
            board.paint(id, Brush::Player);
        }
        for id in [30, 20, 25] {
            board.paint(id, Brush::Enemy);
        }
        let nums = board.numbers();
        assert_eq!((nums[&2], nums[&10]), (1, 2));
        assert_eq!((nums[&30], nums[&25], nums[&20]), (3, 4, 5));
    }
}
