//! Shells: movement, terrain destruction, tank hits and shell-vs-shell cancels.

use crate::audio::Sfx;
use crate::grid::{Cell, Dir};
use crate::tank::rects_overlap;
use crate::world::{Effect, World};
use crate::{CELL, FIELD_H, FIELD_W, GRID_N};

/// Half of the 8x8 shell hitbox.
pub const BULLET_HALF: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Bullet {
    /// Centre position in logical pixels.
    pub x: f32,
    pub y: f32,
    pub dir: Dir,
    pub speed: f32,
    pub owner_id: u32,
    pub from_player: bool,
    /// Player star level at fire time (or at least 3 while Destroy is active);
    /// `3` breaks steel and cuts brush.
    pub power: u8,
    /// Set on player shells fired while the Split buff is active: they split
    /// into two perpendicular shells when they hit a wall.
    pub split: bool,
    /// Set on player shells fired while the Double buff is active.
    pub double: bool,
}

impl Bullet {
    pub fn new(
        x: f32,
        y: f32,
        dir: Dir,
        speed: f32,
        owner_id: u32,
        from_player: bool,
        power: u8,
    ) -> Self {
        Self {
            x,
            y,
            dir,
            speed,
            owner_id,
            from_player,
            power,
            split: false,
            double: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TerrainHit {
    None,
    /// Brick/steel wall was hit (and possibly damaged) — the shell is consumed.
    Wall,
    /// The base was hit.
    Base,
}

/// 3+ star player shells cut away brush cells they pass over without being
/// consumed (brush never blocks shells otherwise).
fn clear_brush(w: &mut World, b: &Bullet) {
    if !b.from_player || b.power < 3 {
        return;
    }
    let span = |v: f32| -> (usize, usize) {
        let max = (GRID_N - 1) as f32;
        let a = ((v - BULLET_HALF + 0.01) / CELL).floor().clamp(0.0, max) as usize;
        let c = ((v + BULLET_HALF - 0.01) / CELL).floor().clamp(0.0, max) as usize;
        (a, c)
    };
    let (x0, x1) = span(b.x);
    let (y0, y1) = span(b.y);
    let mut cut = false;
    for row in w.grid.cells.iter_mut().take(y1 + 1).skip(y0) {
        for cell in row.iter_mut().take(x1 + 1).skip(x0) {
            if *cell == Cell::Brush {
                *cell = Cell::Empty;
                cut = true;
            }
        }
    }
    if cut {
        w.events.push(Sfx::BrickHit);
    }
}

/// Resolve a shell hitting the terrain.
fn terrain_hit(w: &mut World, b: &Bullet) -> TerrainHit {
    // Cells covered along the perpendicular axis (bullet is 8 px wide).
    let (a0, a1) = if b.dir.is_horizontal() {
        let r0 = (((b.y - BULLET_HALF + 0.01) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let r1 = (((b.y + BULLET_HALF - 0.01) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        (r0 as usize, r1 as usize)
    } else {
        let c0 = (((b.x - BULLET_HALF + 0.01) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let c1 = (((b.x + BULLET_HALF - 0.01) / CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        (c0 as usize, c1 as usize)
    };

    // Leading-edge cell along the direction of travel.
    let lead: i32 = match b.dir {
        Dir::Right => ((b.x + BULLET_HALF - 0.01) / CELL).floor() as i32,
        Dir::Left => ((b.x - BULLET_HALF + 0.01) / CELL).floor() as i32,
        Dir::Down => ((b.y + BULLET_HALF - 0.01) / CELL).floor() as i32,
        Dir::Up => ((b.y - BULLET_HALF + 0.01) / CELL).floor() as i32,
    };
    if lead < 0 || lead >= GRID_N as i32 {
        return TerrainHit::None;
    }
    let lead = lead as usize;

    let mut bricks: Vec<(usize, usize)> = Vec::new();
    let mut steels: Vec<(usize, usize)> = Vec::new();
    let mut hit_base = false;
    for a in a0..=a1 {
        let (cx, cy) = if b.dir.is_horizontal() {
            (lead, a)
        } else {
            (a, lead)
        };
        match w.grid.cells[cy][cx] {
            Cell::Brick => bricks.push((cx, cy)),
            Cell::Steel => steels.push((cx, cy)),
            Cell::Base => hit_base = true,
            _ => {}
        }
    }
    if bricks.is_empty() && steels.is_empty() && !hit_base {
        return TerrainHit::None;
    }

    if hit_base {
        w.destroy_base();
        return TerrainHit::Base;
    }
    let mut broke_something = false;
    for (cx, cy) in bricks {
        w.grid.cells[cy][cx] = Cell::Empty;
        broke_something = true;
    }
    let mut steel_clink = false;
    for (cx, cy) in steels {
        if b.power >= 3 {
            w.grid.cells[cy][cx] = Cell::Empty;
            broke_something = true;
        } else {
            steel_clink = true;
        }
    }
    if steel_clink {
        w.events.push(Sfx::SteelHit);
    } else if broke_something {
        w.events.push(Sfx::BrickHit);
    }
    TerrainHit::Wall
}

/// Move all shells in sub-steps no larger than 3 px and resolve collisions,
/// then cancel player shells against enemy shells.
pub fn update_bullets(w: &mut World, dt: f32) {
    let n = w.bullets.len();
    let mut dead = vec![false; n];
    let mut spawned: Vec<Bullet> = Vec::new();

    for bi in 0..n {
        if dead[bi] {
            continue;
        }
        let mut b = w.bullets[bi];
        let mut remaining = b.speed * dt;
        while remaining > 0.0 {
            let step = remaining.min(3.0);
            remaining -= step;
            b.x += b.dir.dx() * step;
            b.y += b.dir.dy() * step;

            if b.x < -BULLET_HALF
                || b.x > FIELD_W + BULLET_HALF
                || b.y < -BULLET_HALF
                || b.y > FIELD_H + BULLET_HALF
            {
                dead[bi] = true;
                break;
            }
            clear_brush(w, &b);
            match terrain_hit(w, &b) {
                TerrainHit::None => {}
                TerrainHit::Base => {
                    dead[bi] = true;
                    break;
                }
                TerrainHit::Wall => {
                    dead[bi] = true;
                    // Split Fire: a player shell that hits a wall forks into two
                    // shells travelling perpendicular to its old direction.
                    if b.from_player && b.split {
                        let perp = if b.dir.is_horizontal() {
                            [Dir::Up, Dir::Down]
                        } else {
                            [Dir::Left, Dir::Right]
                        };
                        let ox = b.x - b.dir.dx() * (BULLET_HALF + 1.0);
                        let oy = b.y - b.dir.dy() * (BULLET_HALF + 1.0);
                        w.effects.push(Effect::spark(b.x, b.y));
                        for dir in perp {
                            let mut child =
                                Bullet::new(ox, oy, dir, b.speed, b.owner_id, true, b.power);
                            child.double = b.double;
                            spawned.push(child);
                        }
                    }
                    break;
                }
            }
            let (bx, by) = (b.x - BULLET_HALF, b.y - BULLET_HALF);
            if b.from_player {
                let mut hit_idx = None;
                for (ei, e) in w.enemies.iter().enumerate() {
                    if e.tank.alive
                        && rects_overlap(bx, by, 8.0, 8.0, e.tank.x, e.tank.y, 16.0, 16.0)
                    {
                        hit_idx = Some(ei);
                        break;
                    }
                }
                if let Some(ei) = hit_idx {
                    dead[bi] = true;
                    w.hit_enemy(ei, b.double);
                    break;
                }
            } else if w.player.active() {
                let t = &w.player.tank;
                if rects_overlap(bx, by, 8.0, 8.0, t.x, t.y, 16.0, 16.0) {
                    dead[bi] = true;
                    // Shield / fire-power downgrade / life loss are resolved there.
                    w.hit_player(b.x, b.y);
                    break;
                }
            }
        }
        w.bullets[bi] = b;
    }

    // Player shells cancel enemy shells on contact.
    for i in 0..n {
        if dead[i] || !w.bullets[i].from_player {
            continue;
        }
        for j in 0..n {
            if dead[j] || w.bullets[j].from_player || i == j {
                continue;
            }
            let dx = (w.bullets[i].x - w.bullets[j].x).abs();
            let dy = (w.bullets[i].y - w.bullets[j].y).abs();
            if dx < 8.0 && dy < 8.0 {
                let sx = (w.bullets[i].x + w.bullets[j].x) * 0.5;
                let sy = (w.bullets[i].y + w.bullets[j].y) * 0.5;
                dead[i] = true;
                dead[j] = true;
                w.effects.push(Effect::spark(sx, sy));
                break;
            }
        }
    }

    // Compact: keep live shells in order, then add any Split Fire children
    // spawned this tick (they start moving next tick).
    let mut idx = 0;
    w.bullets.retain(|_| {
        let keep = !dead[idx];
        idx += 1;
        keep
    });
    w.bullets.extend(spawned);
}
