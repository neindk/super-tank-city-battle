//! Terrain grid, directions and collision helpers for the 208x208 playfield.
//!
//! The map is stored as a 26x26 grid of 8x8 px sub-cells. Tanks are 16x16 px
//! and are aligned to the 8 px grid, so bricks can be demolished in
//! quarter-tile pieces while tanks always occupy 2x2 cells.

use crate::{CELL, FIELD_H, FIELD_W, GRID_N};

/// Tolerance used for overlap tests (logical pixels).
pub const EPS: f32 = 0.01;
const BOUND_EPS: f32 = 0.001;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Cell {
    Empty = 0,
    Brick = 1,
    Steel = 2,
    Water = 3,
    Trees = 4,
    Ice = 5,
    Base = 6,
    /// Tall brush: hides tanks like trees, but 3+ star shells cut it away.
    Brush = 7,
}

impl Cell {
    /// Whether tanks are stopped by this cell.
    pub fn blocks_tank(self) -> bool {
        matches!(self, Cell::Brick | Cell::Steel | Cell::Water | Cell::Base)
    }

    /// Whether shells are stopped by this cell.
    pub fn blocks_bullet(self) -> bool {
        matches!(self, Cell::Brick | Cell::Steel | Cell::Base)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Dir {
    Up,
    Right,
    Down,
    Left,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

    pub fn dx(self) -> f32 {
        match self {
            Dir::Left => -1.0,
            Dir::Right => 1.0,
            _ => 0.0,
        }
    }

    pub fn dy(self) -> f32 {
        match self {
            Dir::Up => -1.0,
            Dir::Down => 1.0,
            _ => 0.0,
        }
    }

    pub fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Dir::Left | Dir::Right)
    }

    pub fn index(self) -> usize {
        match self {
            Dir::Up => 0,
            Dir::Right => 1,
            Dir::Down => 2,
            Dir::Left => 3,
        }
    }

    pub fn from_index(i: usize) -> Dir {
        Dir::ALL[i % 4]
    }
}

/// Base (eagle) geometry in sub-cell coordinates.
pub const BASE_CELL_X: usize = 12;
pub const BASE_CELL_Y: usize = 24;
/// Top-left pixel position of the base sprite.
pub const BASE_X: f32 = 96.0;
pub const BASE_Y: f32 = 192.0;
/// Base centre point.
pub const BASE_CENTER_X: f32 = 104.0;
pub const BASE_CENTER_Y: f32 = 200.0;

/// Ring of brick cells protecting the base (8 cells, 1 sub-cell thick).
pub const BASE_RING: [(usize, usize); 8] = [
    (11, 23),
    (12, 23),
    (13, 23),
    (14, 23),
    (11, 24),
    (14, 24),
    (11, 25),
    (14, 25),
];

/// Cells covered by the base eagle (2x2).
pub const BASE_CELLS: [(usize, usize); 4] = [(12, 24), (13, 24), (12, 25), (13, 25)];

/// Enemy spawn points (top-left pixel of the 16x16 tank).
pub const SPAWN_POINTS: [(f32, f32); 3] = [(0.0, 0.0), (96.0, 0.0), (192.0, 0.0)];
/// Player 1 starting position.
pub const PLAYER_START: (f32, f32) = (64.0, 192.0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    /// Indexed `cells[y][x]`.
    pub cells: [[Cell; GRID_N]; GRID_N],
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    pub fn new() -> Self {
        Self {
            cells: [[Cell::Empty; GRID_N]; GRID_N],
        }
    }

    pub fn from_cells(cells: [[Cell; GRID_N]; GRID_N]) -> Self {
        Self { cells }
    }

    #[inline]
    pub fn get(&self, cx: usize, cy: usize) -> Cell {
        if cx < GRID_N && cy < GRID_N {
            self.cells[cy][cx]
        } else {
            Cell::Empty
        }
    }

    #[inline]
    pub fn set(&mut self, cx: usize, cy: usize, c: Cell) {
        if cx < GRID_N && cy < GRID_N {
            self.cells[cy][cx] = c;
        }
    }

    /// Cell containing logical pixel `(px, py)`.
    #[inline]
    pub fn cell_at_px(&self, px: f32, py: f32) -> Cell {
        if px < 0.0 || py < 0.0 || px >= FIELD_W || py >= FIELD_H {
            return Cell::Empty;
        }
        let cx = (px / CELL) as usize;
        let cy = (py / CELL) as usize;
        self.cells[cy.min(GRID_N - 1)][cx.min(GRID_N - 1)]
    }

    /// True when the rect overlaps a cell that blocks tanks, or leaves the field.
    pub fn rect_hits_blocking_tank(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if x < -BOUND_EPS
            || y < -BOUND_EPS
            || x + w > FIELD_W + BOUND_EPS
            || y + h > FIELD_H + BOUND_EPS
        {
            return true;
        }
        let x0 = ((x + EPS).max(0.0) / CELL).floor() as usize;
        let y0 = ((y + EPS).max(0.0) / CELL).floor() as usize;
        let x1 = (((x + w - EPS).max(0.0)) / CELL).floor() as usize;
        let y1 = (((y + h - EPS).max(0.0)) / CELL).floor() as usize;
        let x0 = x0.min(GRID_N - 1);
        let y0 = y0.min(GRID_N - 1);
        let x1 = x1.min(GRID_N - 1);
        let y1 = y1.min(GRID_N - 1);
        for row in &self.cells[y0..=y1] {
            for cell in &row[x0..=x1] {
                if cell.blocks_tank() {
                    return true;
                }
            }
        }
        false
    }

    /// Standard brick ring + base cells.
    pub fn place_base(&mut self) {
        and_clear_base_area(self);
        for (x, y) in BASE_RING {
            self.cells[y][x] = Cell::Brick;
        }
        for (x, y) in BASE_CELLS {
            self.cells[y][x] = Cell::Base;
        }
    }

    /// Replace every ring cell with `cell` (used by the shovel power-up).
    pub fn set_ring(&mut self, cell: Cell) {
        for (x, y) in BASE_RING {
            self.cells[y][x] = cell;
        }
    }

    /// Remove the base eagle (after its destruction).
    pub fn destroy_base(&mut self) {
        for (x, y) in BASE_CELLS {
            self.cells[y][x] = Cell::Empty;
        }
    }

    /// True if any base cell is still present.
    pub fn base_cells_alive(&self) -> bool {
        BASE_CELLS
            .iter()
            .any(|&(x, y)| self.cells[y][x] == Cell::Base)
    }

    /// True if the given point lies on ice.
    pub fn is_ice_at(&self, px: f32, py: f32) -> bool {
        self.cell_at_px(px, py) == Cell::Ice
    }
}

fn and_clear_base_area(grid: &mut Grid) {
    for row in &mut grid.cells[23..GRID_N] {
        for cell in &mut row[11..=14] {
            *cell = Cell::Empty;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_block_tanks() {
        let g = Grid::new();
        assert!(g.rect_hits_blocking_tank(-0.5, 10.0, 16.0, 16.0));
        assert!(g.rect_hits_blocking_tank(10.0, 193.0, 16.0, 16.0));
        assert!(!g.rect_hits_blocking_tank(0.0, 0.0, 16.0, 16.0));
        assert!(!g.rect_hits_blocking_tank(192.0, 192.0, 16.0, 16.0));
    }

    #[test]
    fn terrain_blocking_rules() {
        let mut g = Grid::new();
        // Brick at cell (3, 2) = px 24..32 x 16..24.
        g.set(3, 2, Cell::Brick);
        assert!(g.rect_hits_blocking_tank(16.0, 16.0, 16.0, 16.0)); // [16,32) x [16,32) covers the cell
        assert!(!g.rect_hits_blocking_tank(0.0, 16.0, 16.0, 16.0)); // [0,16) x [16,32) does not
        assert!(!g.rect_hits_blocking_tank(16.0, 0.0, 16.0, 16.0)); // above the brick
        g.set(3, 2, Cell::Water);
        assert!(g.rect_hits_blocking_tank(16.0, 16.0, 16.0, 16.0));
        for passable in [Cell::Empty, Cell::Trees, Cell::Ice, Cell::Brush] {
            g.set(3, 2, passable);
            assert!(!g.rect_hits_blocking_tank(16.0, 16.0, 16.0, 16.0));
        }
    }

    #[test]
    fn exact_edges_do_not_count_as_overlap() {
        let mut g = Grid::new();
        // Brick cell col 3 (px 24..32); a tank at x=8 spans [8,24) and just touches it.
        g.set(3, 2, Cell::Brick);
        assert!(!g.rect_hits_blocking_tank(8.0, 16.0, 16.0, 16.0));
        assert!(g.rect_hits_blocking_tank(8.05, 16.0, 16.0, 16.0));
    }

    #[test]
    fn base_layout() {
        let mut g = Grid::new();
        g.place_base();
        assert!(g.base_cells_alive());
        assert_eq!(g.get(12, 24), Cell::Base);
        assert_eq!(g.get(11, 23), Cell::Brick);
        assert_eq!(g.get(14, 25), Cell::Brick);
        assert_eq!(g.get(12, 23), Cell::Brick);
        assert_eq!(g.get(10, 24), Cell::Empty);
        assert_eq!(g.get(15, 24), Cell::Empty);
        assert!(g.rect_hits_blocking_tank(96.0, 192.0, 16.0, 16.0));
        assert!(g.rect_hits_blocking_tank(88.0, 184.0, 16.0, 16.0));
        g.set_ring(Cell::Steel);
        assert_eq!(g.get(12, 23), Cell::Steel);
        g.destroy_base();
        assert!(!g.base_cells_alive());
        assert!(!g.rect_hits_blocking_tank(96.0, 192.0, 16.0, 16.0));
    }
}
