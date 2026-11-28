//! Comp Builder model: UI-free data and rules for arena formations.

// The model is built ahead of the tabs that use it; drop this once they do.
#![allow(dead_code)]

pub mod board;
pub mod data;

#[allow(unused_imports)]
pub use board::{Board, Brush, Side, Tile, TileKind};
