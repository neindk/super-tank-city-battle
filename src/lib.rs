//! Super Tank City Battle — core library.
//!
//! The `world` / `game` modules contain the deterministic, rendering-free
//! simulation so it can be unit-tested with `cargo test`. `main.rs` drives
//! it with a fixed 60 Hz timestep and renders through Macroquad.

pub mod audio;
pub mod bullet;
pub mod enemy;
pub mod game;
pub mod grid;
pub mod powerup;
pub mod render;
pub mod rng;
pub mod score;
pub mod sprites;
pub mod stage;
pub mod stages;
pub mod tank;
pub mod world;

/// Playfield width in logical pixels (13 tiles * 16 px).
pub const FIELD_W: f32 = 208.0;
/// Playfield height in logical pixels (13 tiles * 16 px).
pub const FIELD_H: f32 = 208.0;
/// Destructible terrain sub-cell size in logical pixels.
pub const CELL: f32 = 8.0;
/// Number of terrain sub-cells per axis.
pub const GRID_N: usize = 26;
/// Tank tile size in logical pixels.
pub const TILE: f32 = 16.0;
/// Tank bounding box size in logical pixels.
pub const TANK_SIZE: f32 = 16.0;
/// Fixed simulation timestep (seconds).
pub const TICK: f32 = 1.0 / 60.0;
/// Number of campaign stages.
pub const STAGE_COUNT: usize = 35;
/// Enemies that must be destroyed to clear a stage.
pub const ENEMIES_PER_STAGE: usize = 20;
/// Maximum enemies active at once in single player.
pub const MAX_ACTIVE_ENEMIES: usize = 4;
/// Score threshold that grants the one-time extra life.
pub const EXTRA_LIFE_SCORE: u32 = 20_000;
/// Starting lives (including the active tank).
pub const START_LIVES: u32 = 3;

/// Virtual canvas size (16:9, scales 4x to exactly 1920x1080).
pub const VIRTUAL_W: f32 = 480.0;
pub const VIRTUAL_H: f32 = 270.0;
