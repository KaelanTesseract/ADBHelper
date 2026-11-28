//! Comp Builder model: UI-free data and rules for arena formations.

// The model is built ahead of the tabs that use it; drop this once they do.
#![allow(dead_code)]

pub mod board;
pub mod data;
pub mod store;
pub mod team;

#[allow(unused_imports)]
pub use board::{Board, Brush, Side, Tile, TileKind};

#[allow(unused_imports)]
pub use team::{
    Comp, PlaceError, Placed, PlayerStyle, Team, UnitId, ViewOptions, MAX_HEROES_PER_SIDE,
    TEAM_NAMES,
};
