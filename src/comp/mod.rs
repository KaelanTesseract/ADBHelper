//! Comp Builder model: UI-free data and rules for arena formations.

pub mod board;
pub mod bosses;
pub mod data;
pub mod saved;
pub mod store;
pub mod team;

pub use board::{Brush, Tile, TileKind};

pub use team::{
    Comp, PlaceError, PlayerStyle, Team, UnitId, ViewOptions, MAX_COMMENT_CHARS,
    MAX_HEROES_PER_SIDE, MAX_NAME_CHARS, MAX_TEAMS,
};
