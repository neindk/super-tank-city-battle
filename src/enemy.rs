//! Enemy tanks, their simple target-seeking AI, and the spawn director.

use crate::audio::Sfx;
use crate::bullet::Bullet;
use crate::grid::{Cell, Dir, Grid, BASE_CENTER_X, BASE_CENTER_Y, SPAWN_POINTS};
use crate::rng::Rng;
use crate::stage::BONUS_INDICES;
use crate::tank::{advance_tank, rects_overlap, turn_tank, Tank, TankKind};
use crate::world::World;
use crate::{CELL, ENEMIES_PER_STAGE, GRID_N, MAX_ACTIVE_ENEMIES};

/// Seconds the spawn star flashes before the tank appears.
pub const SPAWN_FLASH_TIME: f32 = 1.0;
/// Probe distance (from tank centre) used to inspect the lane ahead.
const AHEAD_PROBE: f32 = 11.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiTarget {
    Base,
    Player,
    Wander,
}

#[derive(Clone, Debug)]
pub struct Ai {
    pub target: AiTarget,
    /// Time until the enemy re-picks what to chase.
    pub think_t: f32,
    /// Time until the enemy re-picks a direction.
    pub move_t: f32,
    /// Timer for opportunistic random shots.
    pub shoot_t: f32,
    /// Minimum delay between shots.
    pub fire_cd: f32,
    /// Set when the last move attempt made no progress.
    pub was_blocked: bool,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub tank: Tank,
    /// Flashing bonus carrier: drops a power-up when destroyed.
    pub flashing: bool,
    pub flash_t: f32,
    pub ai: Ai,
}

impl Enemy {
    pub fn new(id: u32, sx: f32, sy: f32, kind: TankKind, flashing: bool, rng: &mut Rng) -> Self {
        Self {
            tank: Tank::new(id, sx, sy, Dir::Down, kind),
            flashing,
            flash_t: 0.0,
            ai: Ai {
                target: AiTarget::Base,
                think_t: rng.range_f32(0.4, 1.2),
                move_t: rng.range_f32(0.25, 0.6),
                shoot_t: rng.range_f32(0.5, 1.5),
                fire_cd: rng.range_f32(0.2, 0.6),
                was_blocked: false,
            },
        }
    }

    /// Render colour index for armored tanks (hp 4..1) and simple kinds.
    pub fn display_hp(&self) -> u8 {
        self.tank.hp
    }

    /// True on the "red" phase of the bonus-carrier blink.
    pub fn flash_on(&self) -> bool {
        ((self.flash_t * 7.0) as u32) % 2 == 1
    }
}

#[derive(Clone, Debug)]
pub struct Pending {
    pub kind: TankKind,
    pub flashing: bool,
    pub point: usize,
    pub t: f32,
}

#[derive(Clone, Debug)]
pub struct Spawner {
    pub roster: [TankKind; ENEMIES_PER_STAGE],
    /// Number of enemies that have begun spawning (including a pending one).
    pub next: usize,
    pub pending: Option<Pending>,
    pub last_point: usize,
}

impl Spawner {
    pub fn new(roster: [TankKind; ENEMIES_PER_STAGE]) -> Self {
        Self {
            roster,
            next: 0,
            pending: None,
            last_point: 0,
        }
    }

    pub fn done(&self) -> bool {
        self.next >= ENEMIES_PER_STAGE && self.pending.is_none()
    }
}

/// All tank bounding boxes except enemy `skip_index` (and the player if dead).
fn other_tank_rects(w: &World, skip_index: usize) -> Vec<(f32, f32)> {
    let mut others: Vec<(f32, f32)> = w
        .enemies
        .iter()
        .enumerate()
        .filter(|(j, e)| *j != skip_index && e.tank.alive)
        .map(|(_, e)| (e.tank.x, e.tank.y))
        .collect();
    if w.player.active() {
        others.push((w.player.tank.x, w.player.tank.y));
    }
    others
}

fn spawn_area_blocked(w: &World, point: usize) -> bool {
    let (sx, sy) = SPAWN_POINTS[point];
    let hits_enemy = w
        .enemies
        .iter()
        .any(|e| rects_overlap(sx, sy, 16.0, 16.0, e.tank.x, e.tank.y, 16.0, 16.0));
    let hits_player = w.player.active()
        && rects_overlap(sx, sy, 16.0, 16.0, w.player.tank.x, w.player.tank.y, 16.0, 16.0);
    hits_enemy || hits_player
}

/// Advance the spawn flash and start new spawns while keeping at most
/// `MAX_ACTIVE_ENEMIES` enemies on the field.
pub fn update_spawner(w: &mut World, dt: f32) {
    // Tick the pending spawn's flash; materialise the tank when it finishes.
    let mut finished = false;
    if let Some(p) = &mut w.spawner.pending {
        p.t -= dt;
        if p.t <= 0.0 {
            finished = true;
        }
    }
    if finished {
        let point = w.spawner.pending.as_ref().map(|p| p.point).unwrap_or(0);
        if spawn_area_blocked(w, point) {
            if let Some(p) = &mut w.spawner.pending {
                p.t = 0.2;
            }
        } else if let Some(p) = w.spawner.pending.take() {
            let (sx, sy) = SPAWN_POINTS[point];
            let id = w.alloc_id();
            let e = Enemy::new(id, sx, sy, p.kind, p.flashing, &mut w.rng);
            w.enemies.push(e);
        }
    }

    // Start the next spawn if there is room.
    if w.spawner.pending.is_none()
        && w.spawner.next < ENEMIES_PER_STAGE
        && w.enemies.len() < MAX_ACTIVE_ENEMIES
    {
        let free: Vec<usize> = (0..SPAWN_POINTS.len())
            .filter(|&pt| !spawn_area_blocked(w, pt))
            .collect();
        if !free.is_empty() {
            let fresh: Vec<usize> = free
                .iter()
                .copied()
                .filter(|&p| p != w.spawner.last_point)
                .collect();
            let pool = if fresh.is_empty() { free } else { fresh };
            let point = pool[w.rng.below(pool.len())];
            let idx = w.spawner.next;
            let kind = w.spawner.roster[idx];
            let flashing = BONUS_INDICES.contains(&idx);
            w.spawner.pending = Some(Pending {
                kind,
                flashing,
                point,
                t: SPAWN_FLASH_TIME,
            });
            w.spawner.next += 1;
            w.spawner.last_point = point;
        }
    }
}

/// Inspect the two cells a shell fired by a tank at `(x, y)` facing `dir`
/// would enter first (probed `ahead` px from the tank centre).
/// Returns the "hardest" blocking cell in the lane, if any.
pub fn front_lane_cell(grid: &Grid, x: f32, y: f32, dir: Dir, ahead: f32) -> Option<Cell> {
    let mut brick = false;
    let mut steel = false;
    let mut base = false;
    let mut probe = |cx: i32, cy: i32| {
        if cx < 0 || cy < 0 || cx >= GRID_N as i32 || cy >= GRID_N as i32 {
            return;
        }
        match grid.cells[cy as usize][cx as usize] {
            Cell::Brick => brick = true,
            Cell::Steel => steel = true,
            Cell::Base => base = true,
            _ => {}
        }
    };
    let eps = 0.01f32;
    if dir.is_horizontal() {
        let px = x + 8.0 + dir.dx() * ahead;
        let cx = (px / CELL).floor() as i32;
        let r0 = (((y + 4.0 + eps) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let r1 = (((y + 12.0 - eps) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        for r in r0..=r1 {
            probe(cx, r);
        }
    } else {
        let py = y + 8.0 + dir.dy() * ahead;
        let cy = (py / CELL).floor() as i32;
        let c0 = (((x + 4.0 + eps) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let c1 = (((x + 12.0 - eps) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        for c in c0..=c1 {
            probe(c, cy);
        }
    }
    if steel {
        Some(Cell::Steel)
    } else if base {
        Some(Cell::Base)
    } else if brick {
        Some(Cell::Brick)
    } else {
        None
    }
}

fn lane_has_wall(grid: &Grid, x: f32, y: f32, dir: Dir) -> bool {
    front_lane_cell(grid, x, y, dir, AHEAD_PROBE).is_some()
}

fn ahead_hard_blocked(grid: &Grid, x: f32, y: f32, d: Dir) -> bool {
    grid.rect_hits_blocking_tank(x + d.dx() * 3.0, y + d.dy() * 3.0, 16.0, 16.0)
}

fn aligned_to_shoot(tx: f32, ty: f32, dir: Dir, px: f32, py: f32) -> bool {
    let (cx, cy) = (tx + 8.0, ty + 8.0);
    if dir.is_horizontal() {
        (py - cy).abs() < 6.0 && (px - cx) * dir.dx() > 0.0
    } else {
        (px - cx).abs() < 6.0 && (py - cy) * dir.dy() > 0.0
    }
}

fn base_aligned(tx: f32, ty: f32, dir: Dir) -> bool {
    let (cx, cy) = (tx + 8.0, ty + 8.0);
    match dir {
        Dir::Down => (BASE_CENTER_X - cx).abs() < 9.0 && cy < BASE_CENTER_Y,
        Dir::Up => (BASE_CENTER_X - cx).abs() < 9.0 && cy > BASE_CENTER_Y,
        Dir::Right => (BASE_CENTER_Y - cy).abs() < 8.0 && cx < BASE_CENTER_X,
        Dir::Left => (BASE_CENTER_Y - cy).abs() < 8.0 && cx > BASE_CENTER_X,
    }
}

/// Choose a direction for an enemy based on its target, terrain and a little randomness.
#[allow(clippy::too_many_arguments)]
fn choose_dir(
    x: f32,
    y: f32,
    dir: Dir,
    target: AiTarget,
    grid: &Grid,
    player_pos: Option<(f32, f32)>,
    base_alive: bool,
    was_blocked: bool,
    rng: &mut Rng,
) -> Dir {
    let (cx, cy) = (x + 8.0, y + 8.0);
    let target_pos: Option<(f32, f32)> = match target {
        AiTarget::Base if base_alive => Some((BASE_CENTER_X, BASE_CENTER_Y)),
        AiTarget::Player => player_pos,
        _ => None,
    };

    // Commit to the current direction when it is productive: a brick wall in
    // front that can be shot through, or the target lined up in the gunsight
    // (so enemies keep hammering the base or the player instead of wandering
    // off between shots). If movement is blocked but the terrain ahead is
    // clear, another tank is in the way, so re-pick a direction instead.
    if let Some((tx, ty)) = target_pos {
        let front = front_lane_cell(grid, x, y, dir, AHEAD_PROBE);
        let brick_ahead = front == Some(Cell::Brick);
        let steel_ahead = front == Some(Cell::Steel);
        let aligned_base = matches!(target, AiTarget::Base) && base_aligned(x, y, dir);
        let aligned_player = matches!(target, AiTarget::Player)
            && player_pos.is_some_and(|(px, py)| aligned_to_shoot(x, y, dir, px, py));
        let dot = (tx - cx) * dir.dx() + (ty - cy) * dir.dy();
        let terrain_blocks = ahead_hard_blocked(grid, x, y, dir);
        if dot > 0.0
            && !steel_ahead
            && (brick_ahead || aligned_base || aligned_player)
            && (!was_blocked || terrain_blocks)
        {
            return dir;
        }
    }

    let mut weights = [1.0f32; 4];
    for (k, &d) in Dir::ALL.iter().enumerate() {
        let mut wgt = 1.0f32;
        if d == dir.opposite() {
            wgt *= 0.4;
        }
        if was_blocked && d == dir {
            wgt = 0.0;
        }
        if ahead_hard_blocked(grid, x, y, d) {
            wgt *= 0.03;
        }
        if let Some((tx, ty)) = target_pos {
            let dx = tx - cx;
            let dy = ty - cy;
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let align = (d.dx() * dx + d.dy() * dy) / len; // -1..=1
            wgt *= (1.0 + 2.4 * align).max(0.04);
            if matches!(target, AiTarget::Base) && d == Dir::Down && dx.abs() < 10.0 {
                wgt *= 3.0;
            }
        }
        weights[k] = wgt.max(0.0);
    }
    if weights.iter().all(|&w| w <= 0.0) {
        return dir.opposite();
    }
    Dir::ALL[rng.weighted(&weights)]
}

/// Move, aim and shoot every enemy. Frozen enemies (clock power-up) only
/// keep their blink timer running.
pub fn update_enemies(w: &mut World, dt: f32) {
    let frozen = w.freeze_t > 0.0;
    let n = w.enemies.len();
    for i in 0..n {
        w.enemies[i].flash_t += dt;
        if frozen {
            continue;
        }

        {
            let ai = &mut w.enemies[i].ai;
            ai.think_t -= dt;
            ai.move_t -= dt;
            ai.shoot_t -= dt;
            ai.fire_cd -= dt;
        }

        // Re-pick target periodically.
        if w.enemies[i].ai.think_t <= 0.0 {
            let r = w.rng.f32();
            let target = if r < 0.5 {
                AiTarget::Base
            } else if r < 0.8 {
                AiTarget::Player
            } else {
                AiTarget::Wander
            };
            w.enemies[i].ai.target = target;
            w.enemies[i].ai.think_t = w.rng.range_f32(1.1, 2.6);
            w.enemies[i].ai.move_t = w.enemies[i].ai.move_t.min(0.2);
        }

        let player_pos = if w.player.active() {
            Some((w.player.tank.cx(), w.player.tank.cy()))
        } else {
            None
        };
        let effective_target = match w.enemies[i].ai.target {
            AiTarget::Base if !w.base_alive => {
                if player_pos.is_some() {
                    AiTarget::Player
                } else {
                    AiTarget::Wander
                }
            }
            AiTarget::Player if player_pos.is_none() => {
                if w.base_alive {
                    AiTarget::Base
                } else {
                    AiTarget::Wander
                }
            }
            t => t,
        };

        // Pick a new direction when the timer elapsed or we were blocked.
        if w.enemies[i].ai.move_t <= 0.0 {
            let (ex, ey, edir, was_blocked) = {
                let e = &w.enemies[i];
                (e.tank.x, e.tank.y, e.tank.dir, e.ai.was_blocked)
            };
            let new_dir = choose_dir(
                ex,
                ey,
                edir,
                effective_target,
                &w.grid,
                player_pos,
                w.base_alive,
                was_blocked,
                &mut w.rng,
            );
            let others = other_tank_rects(w, i);
            turn_tank(&mut w.enemies[i].tank, new_dir, &w.grid, &others);
            w.enemies[i].ai.move_t = w.rng.range_f32(0.45, 1.25);
            w.enemies[i].ai.was_blocked = false;
        }

        // Move forward.
        let others = other_tank_rects(w, i);
        let on_ice = {
            let t = &w.enemies[i].tank;
            w.grid.is_ice_at(t.cx(), t.cy())
        };
        let moved = {
            let tank = &mut w.enemies[i].tank;
            advance_tank(tank, dt, true, on_ice, &w.grid, &others)
        };
        if !moved {
            w.enemies[i].ai.was_blocked = true;
            w.enemies[i].ai.move_t = 0.0;
        }

        // Shooting.
        let id = w.enemies[i].tank.id;
        let has_bullet = w.bullets.iter().any(|b| b.owner_id == id);
        if w.enemies[i].ai.fire_cd <= 0.0 && !has_bullet {
            let (tx, ty, tdir, kind) = {
                let e = &w.enemies[i];
                (e.tank.x, e.tank.y, e.tank.dir, e.tank.kind)
            };
            let wants = aligned_to_shoot(tx, ty, tdir, player_pos.unwrap_or((-999.0, -999.0)).0, player_pos.unwrap_or((-999.0, -999.0)).1)
                || (w.base_alive && base_aligned(tx, ty, tdir))
                || lane_has_wall(&w.grid, tx, ty, tdir)
                || w.enemies[i].ai.shoot_t <= 0.0;
            if wants {
                let bx = tx + 8.0 + tdir.dx() * 8.0;
                let by = ty + 8.0 + tdir.dy() * 8.0;
                w.bullets.push(Bullet::new(bx, by, tdir, kind.bullet_speed(), id, false, 0));
                w.events.push(Sfx::EnemyShoot);
                w.enemies[i].ai.fire_cd = kind.fire_cd() + w.rng.range_f32(0.0, 0.25);
                w.enemies[i].ai.shoot_t = w.rng.range_f32(0.5, 1.6);
            }
        }
    }
}
