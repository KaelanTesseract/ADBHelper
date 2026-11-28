//! Comp Builder model: UI-free data and rules for arena formations.

// The tile brushes, artifact slots and team clearing are used by the left
// column of the tab (Task 10); drop this once it is wired.
#![allow(dead_code)]

pub mod board;
pub mod data;
pub mod store;
pub mod team;

pub use board::{Brush, Tile, TileKind};

pub use team::{
    Comp, PlaceError, PlayerStyle, Team, UnitId, ViewOptions, MAX_HEROES_PER_SIDE, TEAM_NAMES,
};
