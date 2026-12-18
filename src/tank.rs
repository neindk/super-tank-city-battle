//! Tank entities, movement rules (grid snapping + ice inertia) and the player.

use crate::grid::{Dir, Grid, EPS, PLAYER_START};
use crate::{CELL, FIELD_W, TANK_SIZE};

pub const PLAYER_SPEED: f32 = 48.0;
pub const PLAYER_BULLET_SPEED: f32 = 200.0;
pub const PLAYER_BULLET_FAST_SPEED: f32 = 290.0;
pub const PLAYER_BULLET_ULTRA_SPEED: f32 = 380.0;
/// Highest fire-power level reachable with Star power-ups.
pub const MAX_STAR: u8 = 5;
pub const PLAYER_FIRE_CD: f32 = 0.24;
pub const SPAWN_SHIELD: f32 = 3.0;
pub const RESPAWN_DELAY: f32 = 1.5;

/// Kind of tank. Player tanks and the four enemy classes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TankKind {
    Player,
    Basic,
    Fast,
    Power,
    Armor,
}

impl TankKind {
    pub fn speed(self) -> f32 {
        match self {
            TankKind::Player => PLAYER_SPEED,
            TankKind::Basic => 32.0,
            TankKind::Fast => 60.0,
            TankKind::Power => 44.0,
            TankKind::Armor => 32.0,
        }
    }

    pub fn max_hp(self) -> u8 {
        match self {
            TankKind::Armor => 4,
            _ => 1,
        }
    }

    pub fn score(self) -> u32 {
        match self {
            TankKind::Player => 0,
            TankKind::Basic => 100,
            TankKind::Fast => 200,
            TankKind::Power => 300,
            TankKind::Armor => 400,
        }
    }

    pub fn bullet_speed(self) -> f32 {
        match self {
            TankKind::Player => PLAYER_BULLET_SPEED,
            TankKind::Power => 210.0,
            _ => 140.0,
        }
    }

    /// Cooldown between shots for enemy tanks.
    pub fn fire_cd(self) -> f32 {
        match self {
            TankKind::Power => 0.35,
            _ => 0.7,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tank {
    pub id: u32,
    /// Top-left corner of the 16x16 bounding box in logical pixels.
    pub x: f32,
    pub y: f32,
    pub dir: Dir,
    pub speed: f32,
    /// Current scalar speed along `dir` (only differs from 0/speed on ice).
    pub vel: f32,
    pub kind: TankKind,
    pub hp: u8,
    pub alive: bool,
    /// Distance travelled, used for tread animation.
    pub anim: f32,
}

impl Tank {
    pub fn new(id: u32, x: f32, y: f32, dir: Dir, kind: TankKind) -> Self {
        Self {
            id,
            x,
            y,
            dir,
            speed: kind.speed(),
            vel: 0.0,
            kind,
            hp: kind.max_hp(),
            alive: true,
            anim: 0.0,
        }
    }

    #[inline]
    pub fn cx(&self) -> f32 {
        self.x + TANK_SIZE * 0.5
    }

    #[inline]
    pub fn cy(&self) -> f32 {
        self.y + TANK_SIZE * 0.5
    }
}

/// Axis-aligned rectangle overlap with a small tolerance so flush edges do not count.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn rects_overlap(
    ax: f32,
    ay: f32,
    aw: f32,
    ah: f32,
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
) -> bool {
    ax < bx + bw - EPS && ax + aw > bx + EPS && ay < by + bh - EPS && ay + ah > by + EPS
}

/// True when a 16x16 tank at `(x, y)` clears terrain and all other tanks.
pub fn tank_fits(x: f32, y: f32, grid: &Grid, others: &[(f32, f32)]) -> bool {
    if grid.rect_hits_blocking_tank(x, y, TANK_SIZE, TANK_SIZE) {
        return false;
    }
    for &(ox, oy) in others {
        if rects_overlap(x, y, TANK_SIZE, TANK_SIZE, ox, oy, TANK_SIZE, TANK_SIZE) {
            return false;
        }
    }
    true
}

/// Change facing direction. When turning between the horizontal and vertical
/// axes, the now-fixed axis is snapped to the 8 px grid (trying the nearest
/// aligned positions that fit) so tanks can enter tile-aligned corridors.
pub fn turn_tank(tank: &mut Tank, new_dir: Dir, grid: &Grid, others: &[(f32, f32)]) {
    if new_dir == tank.dir {
        return;
    }
    if new_dir.is_horizontal() != tank.dir.is_horizontal() {
        let snap_x = !new_dir.is_horizontal();
        let value = if snap_x { tank.x } else { tank.y };
        let max = FIELD_W - TANK_SIZE;
        let base = (value / CELL).round() * CELL;
        let floor = (value / CELL).floor() * CELL;
        let ceil = (value / CELL).ceil() * CELL;
        for cand in [base, floor, ceil] {
            let cand = cand.clamp(0.0, max);
            let (nx, ny) = if snap_x {
                (cand, tank.y)
            } else {
                (tank.x, cand)
            };
            if tank_fits(nx, ny, grid, others) {
                tank.x = nx;
                tank.y = ny;
                break;
            }
        }
    }
    tank.dir = new_dir;
    tank.vel = 0.0;
}

/// Move the tank along its facing direction for one tick.
/// `drive` is true while the player/AI holds the current direction.
/// Returns true if the tank actually moved (used for AI blocked detection).
#[allow(clippy::too_many_arguments)]
pub fn advance_tank(
    tank: &mut Tank,
    dt: f32,
    drive: bool,
    on_ice: bool,
    grid: &Grid,
    others: &[(f32, f32)],
) -> bool {
    let target = if drive { tank.speed } else { 0.0 };
    if on_ice {
        let rate = if target > tank.vel {
            tank.speed / 0.28
        } else {
            tank.speed / 0.50
        };
        let diff = target - tank.vel;
        let step = rate * dt;
        tank.vel = if diff.abs() <= step {
            target
        } else {
            tank.vel + diff.signum() * step
        };
    } else {
        tank.vel = target;
    }
    if tank.vel.abs() <= 1e-4 {
        return false;
    }
    let dist = tank.vel * dt;
    let steps = (dist.abs() / 0.2).ceil().max(1.0) as usize;
    let step = dist / steps as f32;
    let (dx, dy) = (tank.dir.dx() * step, tank.dir.dy() * step);
    let mut moved = 0.0f32;
    for _ in 0..steps {
        let nx = tank.x + dx;
        let ny = tank.y + dy;
        if tank_fits(nx, ny, grid, others) {
            tank.x = nx;
            tank.y = ny;
            moved += step.abs();
        } else {
            break;
        }
    }
    if moved > 0.0 {
        tank.anim += moved;
        true
    } else {
        tank.vel = 0.0;
        false
    }
}

/// The single player tank with its upgrade level, shield and respawn state.
#[derive(Clone, Debug)]
pub struct Player {
    pub tank: Tank,
    /// 0..=MAX_STAR stars: 1 = faster shell, 2 = two shells, 3 = shells break
    /// steel, 4 = three shells, 5 = ultra-fast shells.
    pub star: u8,
    /// Remaining seconds of shield (helmet pickup or respawn shield).
    pub shield_t: f32,
    /// Countdown until respawn, `Some` while dead but still has lives.
    pub respawn_t: Option<f32>,
    /// Cooldown for held-fire auto repeat.
    pub fire_hold_t: f32,
}

impl Player {
    pub fn new(id: u32) -> Self {
        let mut tank = Tank::new(
            id,
            PLAYER_START.0,
            PLAYER_START.1,
            Dir::Up,
            TankKind::Player,
        );
        tank.alive = true;
        Self {
            tank,
            star: 0,
            shield_t: SPAWN_SHIELD,
            respawn_t: None,
            fire_hold_t: 0.0,
        }
    }

    pub fn active(&self) -> bool {
        self.tank.alive && self.respawn_t.is_none()
    }

    pub fn max_bullets(&self) -> usize {
        if self.star >= 4 {
            3
        } else if self.star >= 2 {
            2
        } else {
            1
        }
    }

    pub fn bullet_speed(&self) -> f32 {
        if self.star >= MAX_STAR {
            PLAYER_BULLET_ULTRA_SPEED
        } else if self.star >= 1 {
            PLAYER_BULLET_FAST_SPEED
        } else {
            PLAYER_BULLET_SPEED
        }
    }

    pub fn bullet_power(&self) -> u8 {
        self.star
    }

    /// Called on death: reset upgrades and shields.
    pub fn reset_on_death(&mut self) {
        self.tank.alive = false;
        self.tank.vel = 0.0;
        self.star = 0;
        self.shield_t = 0.0;
        self.fire_hold_t = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Cell;

    #[test]
    fn moves_and_stops_at_wall() {
        let mut g = Grid::new();
        g.set(5, 5, Cell::Brick); // cell (5,5) = px 40..48, 40..48
        let mut t = Tank::new(1, 0.0, 40.0, Dir::Right, TankKind::Player);
        let mut guard = 0;
        while advance_tank(&mut t, 1.0 / 60.0, true, false, &g, &[]) {
            guard += 1;
            assert!(guard < 500);
        }
        assert!(
            (t.x - 24.0).abs() < 0.25,
            "tank should stop flush before x=40, got {}",
            t.x
        );
    }

    #[test]
    fn turning_snaps_the_new_lane_axis_to_the_cell_grid() {
        let g = Grid::new();
        // Driving right at y=48: turning Up makes x the lane axis, snapped to 32.
        let mut t = Tank::new(1, 33.3, 48.0, Dir::Right, TankKind::Player);
        turn_tank(&mut t, Dir::Up, &g, &[]);
        assert_eq!(t.dir, Dir::Up);
        assert_eq!(t.x, 32.0);
        assert_eq!(t.y, 48.0);
        // Opposite direction on the same axis needs no snapping.
        let mut t = Tank::new(1, 33.3, 48.0, Dir::Right, TankKind::Player);
        turn_tank(&mut t, Dir::Left, &g, &[]);
        assert_eq!(t.dir, Dir::Left);
        assert_eq!(t.x, 33.3);
    }

    #[test]
    fn snapping_picks_a_fitting_grid_line() {
        // Horizontal corridor: y 32..48 (rows 4 and 5); walls at rows 3 and 6.
        let mut g = Grid::new();
        for x in 0..26 {
            g.set(x, 3, Cell::Steel);
            g.set(x, 6, Cell::Steel);
        }
        // y=30 -> nearest multiple of 8 is 32 (fits).
        let mut t = Tank::new(1, 16.0, 30.0, Dir::Down, TankKind::Player);
        turn_tank(&mut t, Dir::Right, &g, &[]);
        assert_eq!(t.y, 32.0);

        // y=27 -> nearest is 24 (hits the wall), floor 24 also fails, ceil 32 fits.
        let mut t = Tank::new(1, 16.0, 27.0, Dir::Down, TankKind::Player);
        turn_tank(&mut t, Dir::Down, &g, &[]);
        turn_tank(&mut t, Dir::Right, &g, &[]);
        assert_eq!(t.y, 32.0);
    }

    #[test]
    fn tanks_block_each_other() {
        let g = Grid::new();
        let mut t = Tank::new(1, 0.0, 0.0, Dir::Right, TankKind::Player);
        for _ in 0..120 {
            advance_tank(&mut t, 1.0 / 60.0, true, false, &g, &[(40.0, 0.0)]);
        }
        assert!(t.x <= 24.0 + 0.25, "got {}", t.x);
    }

    #[test]
    fn ice_slides_when_input_released() {
        let g = Grid::new();
        let mut t = Tank::new(1, 0.0, 0.0, Dir::Right, TankKind::Player);
        // spin up on ice
        for _ in 0..60 {
            advance_tank(&mut t, 1.0 / 60.0, true, true, &g, &[]);
        }
        assert!(t.vel > 10.0);
        // release: should still travel a little
        let x0 = t.x;
        advance_tank(&mut t, 1.0 / 60.0, false, true, &g, &[]);
        assert!(t.x > x0);
    }
}
