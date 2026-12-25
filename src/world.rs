//! The gameplay simulation of one stage: player, enemies, bullets, terrain
//! effects, power-ups and scoring. Completely independent of rendering.

use crate::audio::Sfx;
use crate::bullet::{update_bullets, Bullet};
use crate::enemy::{update_enemies, update_spawner, Enemy, Spawner};
use crate::grid::{Cell, Dir, Grid, BASE_CENTER_X, BASE_CENTER_Y, PLAYER_START, SPAWN_POINTS};
use crate::powerup::{PowerUp, PowerUpKind};
use crate::rng::Rng;
use crate::stage::BONUS_INDICES;
use crate::stages;
use crate::tank::{
    advance_tank, rects_overlap, turn_tank, Player, Tank, TankKind, MAX_STAR, PLAYER_FIRE_CD,
    PLAYER_SPEED, RESPAWN_DELAY, SPAWN_SHIELD,
};
use crate::{
    CELL, ENEMIES_PER_STAGE, EXTRA_LIFE_SCORE, FIELD_H, FIELD_W, MAX_ACTIVE_ENEMIES, TANK_SIZE,
};

/// Timers for temporary power-ups.
pub const HELMET_TIME: f32 = 10.0;
/// Brief mercy shield granted when an enemy shell knocks the fire power down
/// one level instead of costing a life.
pub const POWER_HIT_SHIELD: f32 = 1.2;
pub const SHOVEL_TIME: f32 = 15.0;
pub const CLOCK_TIME: f32 = 8.0;
/// Timed 10 s buffs from the newer power-ups.
pub const DESTROY_TIME: f32 = 10.0;
pub const SPLIT_TIME: f32 = 10.0;
pub const SPEED_TIME: f32 = 10.0;
pub const DOUBLE_TIME: f32 = 10.0;
/// Movement multiplier while the Speed buff is active.
pub const SPEED_BOOST: f32 = 1.5;
/// How long the shovel steel walls keep flickering before reverting.
pub const SHOVEL_WARN_TIME: f32 = 3.0;
/// How long the HUD lives counter flashes after gaining a tank.
pub const LIVES_FLASH_TIME: f32 = 1.8;

/// Player action for one simulation tick.
#[derive(Clone, Copy, Default, Debug)]
pub struct PlayerInput {
    pub dir: Option<Dir>,
    pub fire: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    StageCleared,
    BaseDestroyed,
    OutOfLives,
}

/// Per-stage kill counts, shown on the stage-clear tally screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tally {
    pub basic: u32,
    pub fast: u32,
    pub power: u32,
    pub armor: u32,
}

impl Tally {
    pub fn add(&mut self, kind: TankKind) {
        match kind {
            TankKind::Basic => self.basic += 1,
            TankKind::Fast => self.fast += 1,
            TankKind::Power => self.power += 1,
            TankKind::Armor => self.armor += 1,
            TankKind::Player => {}
        }
    }

    pub fn count(&self, kind: TankKind) -> u32 {
        match kind {
            TankKind::Basic => self.basic,
            TankKind::Fast => self.fast,
            TankKind::Power => self.power,
            TankKind::Armor => self.armor,
            TankKind::Player => 0,
        }
    }

    pub fn points(&self, kind: TankKind) -> u32 {
        self.count(kind) * kind.score()
    }

    pub fn total_points(&self) -> u32 {
        self.points(TankKind::Basic)
            + self.points(TankKind::Fast)
            + self.points(TankKind::Power)
            + self.points(TankKind::Armor)
    }

    pub fn total_count(&self) -> u32 {
        self.basic + self.fast + self.power + self.armor
    }
}

#[derive(Clone, Copy, Debug)]
pub enum EffectKind {
    /// 16x16 three-frame explosion at `(x, y)` (top-left).
    Explosion,
    /// 48x48 multi-puff base explosion centred at `(x, y)`.
    BigExplosion,
    /// Small 8x8 spark at `(x, y)` (top-left).
    Spark,
    /// Floating score text centred at `x`, starting at `y`.
    Popup(u32),
    /// Floating "+1 LIFE" text centred at `x`, starting at `y`.
    LifePopup,
    /// Floating "-1 POWER" text centred at `x`, starting at `y`.
    PowerDownPopup,
}

#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub kind: EffectKind,
    pub x: f32,
    pub y: f32,
    pub t: f32,
    pub dur: f32,
}

impl Effect {
    pub fn explosion(cx: f32, cy: f32) -> Self {
        Self {
            kind: EffectKind::Explosion,
            x: cx - 8.0,
            y: cy - 8.0,
            t: 0.0,
            dur: 0.45,
        }
    }

    pub fn big_explosion(cx: f32, cy: f32) -> Self {
        Self {
            kind: EffectKind::BigExplosion,
            x: cx,
            y: cy,
            t: 0.0,
            dur: 1.15,
        }
    }

    pub fn spark(cx: f32, cy: f32) -> Self {
        Self {
            kind: EffectKind::Spark,
            x: cx - 4.0,
            y: cy - 4.0,
            t: 0.0,
            dur: 0.16,
        }
    }

    pub fn popup(cx: f32, top_y: f32, pts: u32) -> Self {
        Self {
            kind: EffectKind::Popup(pts),
            x: cx,
            y: top_y,
            t: 0.0,
            dur: 0.75,
        }
    }

    pub fn life_popup(cx: f32, top_y: f32) -> Self {
        Self {
            kind: EffectKind::LifePopup,
            x: cx,
            y: top_y,
            t: 0.0,
            dur: 0.9,
        }
    }

    pub fn power_down_popup(cx: f32, top_y: f32) -> Self {
        Self {
            kind: EffectKind::PowerDownPopup,
            x: cx,
            y: top_y,
            t: 0.0,
            dur: 0.9,
        }
    }

    pub fn progress(&self) -> f32 {
        (self.t / self.dur).clamp(0.0, 1.0)
    }
}

/// Power-up state kept when a stage is cleared and applied to the next stage.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct CarriedPowers {
    pub star: u8,
    pub shield_t: f32,
    pub freeze_t: f32,
    pub shovel_t: f32,
    pub destroy_t: f32,
    pub split_t: f32,
    pub speed_t: f32,
    pub double_t: f32,
}

impl CarriedPowers {
    /// Snapshot the player's power-ups at the moment a stage is cleared.
    pub fn capture(w: &World) -> Self {
        Self {
            star: w.player.star,
            shield_t: w.player.shield_t,
            freeze_t: w.freeze_t,
            shovel_t: w.shovel_t,
            destroy_t: w.destroy_t,
            split_t: w.split_t,
            speed_t: w.speed_t,
            double_t: w.double_t,
        }
    }

    /// Apply carried power-ups to a freshly created world. The normal
    /// start-of-stage shield is kept if it is longer than the carried one.
    pub fn apply(&self, w: &mut World) {
        w.player.star = self.star.min(MAX_STAR);
        w.player.shield_t = w.player.shield_t.max(self.shield_t.max(0.0));
        w.freeze_t = self.freeze_t.max(0.0);
        w.shovel_t = self.shovel_t.max(0.0);
        if w.shovel_t > 0.0 {
            w.set_ring_avoiding_tanks(Cell::Steel);
        }
        w.destroy_t = self.destroy_t.max(0.0);
        w.split_t = self.split_t.max(0.0);
        w.speed_t = self.speed_t.max(0.0);
        w.double_t = self.double_t.max(0.0);
    }
}

pub struct World {
    pub stage_index: usize,
    pub grid: Grid,
    pub base_alive: bool,
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub bullets: Vec<Bullet>,
    pub powerup: Option<PowerUp>,
    pub spawner: Spawner,
    pub effects: Vec<Effect>,
    pub freeze_t: f32,
    pub shovel_t: f32,
    /// Timed buffs: steel-breaking shells, wall-splitting shells, speed boost,
    /// and double damage.
    pub destroy_t: f32,
    pub split_t: f32,
    pub speed_t: f32,
    pub double_t: f32,
    pub score: u32,
    pub lives: u32,
    pub extra_life_given: bool,
    pub tally: Tally,
    pub outcome: Option<Outcome>,
    pub outcome_t: f32,
    pub time: f32,
    pub rng: Rng,
    pub events: Vec<Sfx>,
    pub bonus_positions: Vec<(f32, f32)>,
    /// Last collected power-up and remaining seconds to show its banner.
    pub pickup_msg: Option<(PowerUpKind, f32)>,
    /// Seconds left on the "gained a tank" flash of the HUD lives counter.
    pub lives_flash_t: f32,
    next_id: u32,
}

impl World {
    /// Create the world for `stage_index` (0-based), carrying over campaign stats.
    /// `star` is the player's fire-power level kept from the previous cleared stage.
    pub fn new(
        stage_index: usize,
        score: u32,
        lives: u32,
        extra_life_given: bool,
        star: u8,
    ) -> Self {
        let stage = stages::load_stage(stage_index);
        let grid = stage.grid;
        let bonus_positions = compute_bonus_positions(&grid);
        let seed = 0xC0FF_EE00_0000_0000_u64
            ^ ((stage_index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut player = Player::new(1);
        player.star = star.min(MAX_STAR);
        Self {
            stage_index,
            grid,
            base_alive: true,
            player,
            enemies: Vec::new(),
            bullets: Vec::new(),
            powerup: None,
            spawner: Spawner::new(stage.roster),
            effects: Vec::new(),
            freeze_t: 0.0,
            shovel_t: 0.0,
            destroy_t: 0.0,
            split_t: 0.0,
            speed_t: 0.0,
            double_t: 0.0,
            score,
            lives,
            extra_life_given,
            tally: Tally::default(),
            outcome: None,
            outcome_t: 0.0,
            time: 0.0,
            rng: Rng::new(seed),
            events: Vec::new(),
            bonus_positions,
            pickup_msg: None,
            lives_flash_t: 0.0,
            next_id: 1,
        }
    }

    pub(crate) fn alloc_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// Advance the simulation by one fixed timestep.
    pub fn step(&mut self, dt: f32, input: &PlayerInput) {
        self.time += dt;
        if self.lives_flash_t > 0.0 {
            self.lives_flash_t = (self.lives_flash_t - dt).max(0.0);
        }
        if self.outcome.is_some() {
            self.outcome_t += dt;
            self.update_effects(dt);
            if let Some(p) = &mut self.powerup {
                p.t += dt;
            }
            return;
        }

        if self.freeze_t > 0.0 {
            self.freeze_t = (self.freeze_t - dt).max(0.0);
        }
        if self.shovel_t > 0.0 {
            self.shovel_t -= dt;
            if self.shovel_t <= 0.0 {
                self.shovel_t = 0.0;
                self.set_ring_avoiding_tanks(Cell::Brick);
            }
        }
        self.destroy_t = (self.destroy_t - dt).max(0.0);
        self.split_t = (self.split_t - dt).max(0.0);
        self.speed_t = (self.speed_t - dt).max(0.0);
        self.double_t = (self.double_t - dt).max(0.0);
        if let Some(p) = &mut self.powerup {
            p.t += dt;
        }
        if let Some((_, left)) = &mut self.pickup_msg {
            *left -= dt;
            if *left <= 0.0 {
                self.pickup_msg = None;
            }
        }

        self.update_player(dt, input);
        update_enemies(self, dt);
        update_bullets(self, dt);
        if self.outcome.is_some() {
            self.update_effects(dt);
            return;
        }
        self.update_powerup_pickup();
        update_spawner(self, dt);
        self.update_effects(dt);

        if self.base_alive
            && self.spawner.done()
            && self.enemies.is_empty()
            && self.player.respawn_t.is_none()
            && self.powerup.is_none()
        {
            // All enemies destroyed and no bonus left to collect.
            self.outcome = Some(Outcome::StageCleared);
            self.outcome_t = 0.0;
            self.events.push(Sfx::StageClear);
        }
    }

    fn update_player(&mut self, dt: f32, input: &PlayerInput) {
        // Respawn countdown while dead.
        if let Some(t) = self.player.respawn_t {
            let t = t - dt;
            if t > 0.0 {
                self.player.respawn_t = Some(t);
                return;
            }
            // Wait for the start square to clear if an enemy is parked on it.
            let occupied = self.enemies.iter().any(|e| {
                e.tank.alive
                    && rects_overlap(
                        PLAYER_START.0,
                        PLAYER_START.1,
                        TANK_SIZE,
                        TANK_SIZE,
                        e.tank.x,
                        e.tank.y,
                        TANK_SIZE,
                        TANK_SIZE,
                    )
            });
            if occupied {
                self.player.respawn_t = Some(0.1);
                return;
            }
            self.player.respawn_t = None;
            let id = self.player.tank.id;
            self.player.tank = Tank::new(
                id,
                PLAYER_START.0,
                PLAYER_START.1,
                Dir::Up,
                TankKind::Player,
            );
            self.player.shield_t = SPAWN_SHIELD;
        }
        if !self.player.tank.alive {
            return;
        }

        if self.player.shield_t > 0.0 {
            self.player.shield_t = (self.player.shield_t - dt).max(0.0);
        }
        if self.player.fire_hold_t > 0.0 {
            self.player.fire_hold_t -= dt;
        }
        // Speed power-up: boost movement while its timer is running.
        self.player.tank.speed = PLAYER_SPEED * if self.speed_t > 0.0 { SPEED_BOOST } else { 1.0 };

        let others: Vec<(f32, f32)> = self
            .enemies
            .iter()
            .filter(|e| e.tank.alive)
            .map(|e| (e.tank.x, e.tank.y))
            .collect();
        let on_ice = {
            let t = &self.player.tank;
            self.grid.is_ice_at(t.cx(), t.cy())
        };
        match input.dir {
            Some(d) => {
                let tank = &mut self.player.tank;
                turn_tank(tank, d, &self.grid, &others);
                advance_tank(tank, dt, true, on_ice, &self.grid, &others);
            }
            None => {
                advance_tank(
                    &mut self.player.tank,
                    dt,
                    false,
                    on_ice,
                    &self.grid,
                    &others,
                );
            }
        }

        if input.fire && self.player.fire_hold_t <= 0.0 && self.player_fire() {
            self.player.fire_hold_t = PLAYER_FIRE_CD;
        }
    }

    fn player_fire(&mut self) -> bool {
        let id = self.player.tank.id;
        let in_flight = self.bullets.iter().filter(|b| b.owner_id == id).count();
        if in_flight >= self.player.max_bullets() {
            return false;
        }
        let dir = self.player.tank.dir;
        let speed = self.player.bullet_speed();
        let mut power = self.player.bullet_power();
        if self.destroy_t > 0.0 {
            // Destroy power-up: shells break steel like a 3+ star tank.
            power = power.max(3);
        }
        let bx = self.player.tank.cx() + dir.dx() * 8.0;
        let by = self.player.tank.cy() + dir.dy() * 8.0;
        let mut bullet = Bullet::new(bx, by, dir, speed, id, true, power);
        bullet.split = self.split_t > 0.0;
        bullet.double = self.double_t > 0.0;
        self.bullets.push(bullet);
        self.events.push(Sfx::Shoot);
        true
    }

    fn update_powerup_pickup(&mut self) {
        let Some(p) = self.powerup.as_ref() else {
            return;
        };
        if !self.player.active() {
            return;
        }
        let (px, py, kind) = (p.x, p.y, p.kind);
        let t = &self.player.tank;
        if rects_overlap(t.x, t.y, TANK_SIZE, TANK_SIZE, px, py, TANK_SIZE, TANK_SIZE) {
            self.powerup = None;
            self.pickup_msg = Some((kind, 2.6));
            self.apply_powerup(kind);
        }
    }

    /// Apply a collected power-up immediately.
    pub fn apply_powerup(&mut self, kind: PowerUpKind) {
        match kind {
            PowerUpKind::Star => {
                self.player.star = (self.player.star + 1).min(MAX_STAR);
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Grenade => {
                self.events.push(Sfx::PowerPickup);
                let mut i = self.enemies.len();
                while i > 0 {
                    i -= 1;
                    self.destroy_enemy(i, false);
                }
            }
            PowerUpKind::Helmet => {
                self.player.shield_t = self.player.shield_t.max(HELMET_TIME);
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Shovel => {
                self.shovel_t = SHOVEL_TIME;
                self.set_ring_avoiding_tanks(Cell::Steel);
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::LifeUp => self.gain_life(),
            PowerUpKind::Clock => {
                self.freeze_t = CLOCK_TIME;
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Destroy => {
                self.destroy_t = DESTROY_TIME;
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Split => {
                self.split_t = SPLIT_TIME;
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Speed => {
                self.speed_t = SPEED_TIME;
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Repair => {
                // Restore any broken ring cells; while a Shovel is active the
                // ring is steel, otherwise it is repaired to brick.
                let wall = if self.shovel_t > 0.0 {
                    Cell::Steel
                } else {
                    Cell::Brick
                };
                self.set_ring_avoiding_tanks(wall);
                self.events.push(Sfx::PowerPickup);
            }
            PowerUpKind::Double => {
                self.double_t = DOUBLE_TIME;
                self.events.push(Sfx::PowerPickup);
            }
        }
    }

    /// Change every ring cell to `cell`, except cells currently overlapped by
    /// a tank (so the shovel power-up never walls a tank in, or traps it in
    /// steel when the wall later reverts to brick).
    fn set_ring_avoiding_tanks(&mut self, cell: Cell) {
        let mut tanks: Vec<(f32, f32)> = self
            .enemies
            .iter()
            .filter(|e| e.tank.alive)
            .map(|e| (e.tank.x, e.tank.y))
            .collect();
        if self.player.active() {
            tanks.push((self.player.tank.x, self.player.tank.y));
        }
        for (cx, cy) in crate::grid::BASE_RING {
            let (rx, ry) = (cx as f32 * CELL, cy as f32 * CELL);
            let covered = tanks
                .iter()
                .any(|&(tx, ty)| rects_overlap(rx, ry, CELL, CELL, tx, ty, TANK_SIZE, TANK_SIZE));
            if !covered {
                self.grid.set(cx, cy, cell);
            }
        }
    }

    fn update_effects(&mut self, dt: f32) {
        for e in &mut self.effects {
            e.t += dt;
        }
        self.effects.retain(|e| e.t < e.dur);
    }

    /// Grant one tank, with HUD flash, "+1 LIFE" popup and jingle. Shared by
    /// the Life Up power-up and the one-time 20,000-point bonus.
    fn gain_life(&mut self) {
        self.lives += 1;
        self.lives_flash_t = LIVES_FLASH_TIME;
        let (cx, top) = (self.player.tank.cx(), self.player.tank.y);
        self.effects.push(Effect::life_popup(cx, top));
        self.events.push(Sfx::LifeUp);
    }

    /// Add points and grant the one-time extra life at `EXTRA_LIFE_SCORE`.
    pub(crate) fn add_score(&mut self, pts: u32) {
        self.score += pts;
        if !self.extra_life_given && self.score >= EXTRA_LIFE_SCORE {
            self.extra_life_given = true;
            self.gain_life();
        }
    }

    /// Kill an enemy at `idx`: score, tally, explosion, optional power-up drop.
    pub(crate) fn destroy_enemy(&mut self, idx: usize, allow_drop: bool) {
        if idx >= self.enemies.len() {
            return;
        }
        let e = self.enemies.remove(idx);
        let kind = e.tank.kind;
        let (cx, cy) = (e.tank.cx(), e.tank.cy());
        self.tally.add(kind);
        self.add_score(kind.score());
        self.effects.push(Effect::explosion(cx, cy));
        self.effects.push(Effect::popup(cx, e.tank.y, kind.score()));
        self.events.push(Sfx::EnemyBoom);
        if allow_drop && e.flashing {
            self.spawn_powerup_random();
        }
    }

    /// A player shell hit enemy `idx`. `double_damage` shells (Double buff) deal
    /// two hit points per hit.
    pub(crate) fn hit_enemy(&mut self, idx: usize, double_damage: bool) {
        if idx >= self.enemies.len() {
            return;
        }
        let dmg: u8 = if double_damage { 2 } else { 1 };
        let e = &self.enemies[idx];
        if e.tank.hp > dmg {
            let (cx, cy) = (e.tank.cx(), e.tank.cy());
            self.enemies[idx].tank.hp -= dmg;
            self.effects.push(Effect::spark(cx, cy));
            self.events.push(Sfx::ArmorHit);
        } else {
            self.destroy_enemy(idx, true);
        }
    }

    /// An enemy shell reached an unshielded player.
    ///
    /// While the tank has increased fire power (at least one star), a hit does
    /// not cost a life: it knocks the fire power down one level instead and
    /// grants a brief mercy shield. Only at base fire power does a hit destroy
    /// the tank and cost a life.
    pub(crate) fn hit_player(&mut self, bx: f32, by: f32) {
        if !self.player.active() || self.outcome.is_some() {
            return;
        }
        if self.player.shield_t > 0.0 {
            // Shield (helmet, respawn or post-downgrade) absorbs the shell.
            self.effects.push(Effect::spark(bx, by));
            self.events.push(Sfx::SteelHit);
            return;
        }
        if self.player.star > 0 {
            self.player.star -= 1;
            self.player.shield_t = POWER_HIT_SHIELD;
            let (cx, top) = (self.player.tank.cx(), self.player.tank.y);
            self.effects.push(Effect::spark(bx, by));
            self.effects.push(Effect::power_down_popup(cx, top));
            self.events.push(Sfx::PowerDown);
            return;
        }
        self.kill_player();
    }

    /// Destroy the player's tank and consume one life (no shield, no stars).
    pub(crate) fn kill_player(&mut self) {
        if !self.player.active() || self.outcome.is_some() {
            return;
        }
        let (cx, cy) = (self.player.tank.cx(), self.player.tank.cy());
        self.effects.push(Effect::explosion(cx, cy));
        self.events.push(Sfx::PlayerBoom);
        self.player.reset_on_death();
        // Temporary fire-power/movement buffs end with the tank, like stars do.
        self.destroy_t = 0.0;
        self.split_t = 0.0;
        self.speed_t = 0.0;
        self.double_t = 0.0;
        self.lives = self.lives.saturating_sub(1);
        if self.lives == 0 {
            self.outcome = Some(Outcome::OutOfLives);
            self.outcome_t = 0.0;
        } else {
            self.player.respawn_t = Some(RESPAWN_DELAY);
        }
    }

    /// A shell reached the base: immediate game over.
    pub(crate) fn destroy_base(&mut self) {
        if !self.base_alive {
            return;
        }
        self.base_alive = false;
        self.grid.destroy_base();
        self.effects
            .push(Effect::big_explosion(BASE_CENTER_X, BASE_CENTER_Y));
        self.events.push(Sfx::BaseBoom);
        self.outcome = Some(Outcome::BaseDestroyed);
        self.outcome_t = 0.0;
    }

    fn spawn_powerup_random(&mut self) {
        let kind = PowerUpKind::from_index(self.rng.below(PowerUpKind::ALL.len()));
        let (x, y) = if self.bonus_positions.is_empty() {
            (88.0, 152.0)
        } else {
            let i = self.rng.below(self.bonus_positions.len());
            self.bonus_positions[i]
        };
        self.powerup = Some(PowerUp { kind, x, y, t: 0.0 });
        self.events.push(Sfx::PowerSpawn);
    }

    /// Debug helper (used by the screenshot CLI): blow up the base now.
    pub fn debug_destroy_base(&mut self) {
        self.destroy_base();
    }

    /// Debug/test helper: spawn an enemy directly.
    #[cfg(test)]
    pub(crate) fn force_spawn_enemy(
        &mut self,
        kind: TankKind,
        x: f32,
        y: f32,
        flashing: bool,
    ) -> usize {
        let id = self.alloc_id();
        let mut e = Enemy::new(id, x, y, kind, flashing, &mut self.rng);
        e.tank.dir = Dir::Down;
        self.enemies.push(e);
        self.enemies.len() - 1
    }
}

/// Pre-compute all 16x16 positions where a power-up may appear: free of solid
/// terrain (brick/steel/water/base), away from the base fort, player start
/// and enemy spawn points.
fn compute_bonus_positions(grid: &Grid) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut y = 8.0f32;
    while y <= 176.0 {
        let mut x = 8.0f32;
        while x <= 184.0 {
            let free = !grid.rect_hits_blocking_tank(x, y, TANK_SIZE, TANK_SIZE);
            let near_base = x + 16.0 > 80.0 && y + 16.0 > 176.0;
            let near_start =
                rects_overlap(x, y, 16.0, 16.0, PLAYER_START.0, PLAYER_START.1, 16.0, 16.0);
            let near_spawn = SPAWN_POINTS
                .iter()
                .any(|&(sx, sy)| rects_overlap(x, y, 16.0, 16.0, sx, sy, 16.0, 16.0));
            if free && !near_base && !near_start && !near_spawn {
                out.push((x, y));
            }
            x += 8.0;
        }
        y += 8.0;
    }
    out
}

/// Helper shared by enemy AI, bullets and tests: the cell probed `ahead` px in
/// front of a tank along `dir` on its centre line (clamped to the field).
pub fn probe_cell(grid: &Grid, tank_x: f32, tank_y: f32, dir: Dir, ahead: f32) -> Cell {
    let px = (tank_x + 8.0 + dir.dx() * ahead).clamp(0.0, FIELD_W - 0.01);
    let py = (tank_y + 8.0 + dir.dy() * ahead).clamp(0.0, FIELD_H - 0.01);
    grid.cell_at_px(px, py)
}

/// BONUS indices in the roster are fixed; re-exported for the renderer.
pub fn is_bonus_index(idx: usize) -> bool {
    BONUS_INDICES.contains(&idx)
}

// Keep unused-import warnings away for constants used only in docs/tests.
#[allow(dead_code)]
const _CELL_SIZE: f32 = CELL;
#[allow(dead_code)]
const _MAX_ACTIVE: usize = MAX_ACTIVE_ENEMIES;
#[allow(dead_code)]
const _ENEMIES_PER_STAGE: usize = ENEMIES_PER_STAGE;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Cell;

    fn open_world() -> World {
        // Empty field with just the base fort. A "parked" spawn flash with a
        // huge timer keeps the spawner busy so the world never auto-clears.
        let mut w = World::new(0, 0, 3, false, 0);
        w.grid = Grid::new();
        w.grid.place_base();
        w.bonus_positions = compute_bonus_positions(&w.grid);
        w.enemies.clear();
        w.spawner.next = ENEMIES_PER_STAGE - 1;
        w.spawner.pending = Some(crate::enemy::Pending {
            kind: TankKind::Basic,
            flashing: false,
            point: 0,
            t: 1.0e9,
        });
        w
    }

    #[test]
    fn world_builds_from_embedded_stage() {
        let w = World::new(0, 0, 3, false, 0);
        assert_eq!(w.spawner.roster.len(), ENEMIES_PER_STAGE);
        assert!(w.base_alive);
        assert!(w.player.active());
        assert_eq!(w.player.star, 0);
        assert!(!w.bonus_positions.is_empty());
    }

    #[test]
    fn world_keeps_carried_star_level_and_clamps_it() {
        let w = World::new(1, 0, 3, false, 3);
        assert_eq!(w.player.star, 3);
        assert_eq!(w.player.bullet_power(), 3);
        let w = World::new(1, 0, 3, false, 99);
        assert_eq!(w.player.star, MAX_STAR);
    }

    #[test]
    fn carried_powers_apply_to_a_fresh_world() {
        let powers = CarriedPowers {
            star: 99,
            shield_t: 8.0,
            freeze_t: 1.5,
            shovel_t: 5.0,
            destroy_t: 2.0,
            split_t: 3.0,
            speed_t: 4.0,
            double_t: 0.5,
        };
        let mut w = World::new(1, 0, 3, false, 0);
        powers.apply(&mut w);
        assert_eq!(w.player.star, MAX_STAR);
        assert_eq!(w.player.shield_t, 8.0);
        assert_eq!(w.freeze_t, 1.5);
        assert_eq!(w.shovel_t, 5.0);
        assert_eq!(w.destroy_t, 2.0);
        assert_eq!(w.split_t, 3.0);
        assert_eq!(w.speed_t, 4.0);
        assert_eq!(w.double_t, 0.5);
        for &(cx, cy) in &crate::grid::BASE_RING {
            assert_eq!(w.grid.get(cx, cy), Cell::Steel);
        }

        // A shorter carried shield never reduces the normal spawn shield.
        let mut w = World::new(1, 0, 3, false, 0);
        CarriedPowers {
            shield_t: 0.5,
            ..Default::default()
        }
        .apply(&mut w);
        assert_eq!(w.player.shield_t, SPAWN_SHIELD);
        assert_eq!(w.grid.get(12, 23), Cell::Brick);
    }

    #[test]
    fn player_moves_and_fires() {
        let mut w = open_world();
        let x0 = w.player.tank.x;
        let y0 = w.player.tank.y;
        for _ in 0..30 {
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: Some(Dir::Left),
                    fire: false,
                },
            );
        }
        assert!(
            w.player.tank.x < x0 - 10.0,
            "player should move left: {} -> {}",
            x0,
            w.player.tank.x
        );
        assert!((w.player.tank.y - y0).abs() < 0.01);

        w.step(
            1.0 / 60.0,
            &PlayerInput {
                dir: None,
                fire: true,
            },
        );
        assert_eq!(w.bullets.len(), 1);
        assert!(w.bullets[0].from_player);
        // second shot while first is in flight must be refused (star 0 => 1 bullet)
        w.player.fire_hold_t = 0.0;
        w.step(
            1.0 / 60.0,
            &PlayerInput {
                dir: None,
                fire: true,
            },
        );
        assert_eq!(w.bullets.len(), 1);
    }

    #[test]
    fn bullet_destroys_bricks_in_lane_and_dies() {
        let mut w = open_world();
        // Tank at (24, 192) drives right: its shell lane covers cell rows 24-25.
        // Wall column 6 (px 48..56): bricks in the lane plus a control brick above it.
        w.grid.set(6, 23, Cell::Brick); // above the lane -> must survive
        w.grid.set(6, 24, Cell::Brick);
        w.grid.set(6, 25, Cell::Brick);
        w.player.tank.x = 24.0;
        w.player.tank.dir = Dir::Right;
        w.player_fire();
        assert_eq!(w.bullets.len(), 1);
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert!(
            w.bullets.is_empty(),
            "bullet should be consumed by the wall"
        );
        assert_eq!(w.grid.get(6, 24), Cell::Empty);
        assert_eq!(w.grid.get(6, 25), Cell::Empty);
        assert_eq!(
            w.grid.get(6, 23),
            Cell::Brick,
            "other lanes must stay intact"
        );
        assert!(w.player.active());
    }

    #[test]
    fn steel_only_breaks_at_star_three() {
        for (star, expect_break) in [(0u8, false), (2, false), (3, true)] {
            let mut w = open_world();
            w.player.star = star;
            w.grid.set(6, 23, Cell::Steel); // above the lane -> always survives
            w.grid.set(6, 24, Cell::Steel);
            w.grid.set(6, 25, Cell::Steel);
            w.player.tank.x = 24.0;
            w.player.tank.dir = Dir::Right;
            w.player_fire();
            for _ in 0..60 {
                w.step(1.0 / 60.0, &PlayerInput::default());
                if w.bullets.is_empty() {
                    break;
                }
            }
            assert!(w.bullets.is_empty());
            let lane = w.grid.get(6, 24);
            if expect_break {
                assert_eq!(lane, Cell::Empty, "star 3 breaks steel");
                assert_eq!(w.grid.get(6, 25), Cell::Empty);
            } else {
                assert_eq!(lane, Cell::Steel, "star {star} must not break steel");
                assert_eq!(w.grid.get(6, 25), Cell::Steel);
            }
            assert_eq!(
                w.grid.get(6, 23),
                Cell::Steel,
                "lane above must stay intact"
            );
        }
    }

    #[test]
    fn water_and_trees_do_not_stop_bullets() {
        let mut w = open_world();
        for r in 20..=25 {
            w.grid.set(6, r, Cell::Water);
            w.grid.set(7, r, Cell::Trees);
        }
        w.player.tank.x = 24.0;
        w.player.tank.y = 160.0 - 16.0; // rows 20,21
        w.player.tank.dir = Dir::Right;
        w.player_fire();
        for _ in 0..20 {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert!(
            !w.bullets.is_empty(),
            "shell should pass over water and trees"
        );
        assert!(w.bullets[0].x > 80.0);
        assert_eq!(w.grid.get(6, 20), Cell::Water);
        assert_eq!(w.grid.get(7, 20), Cell::Trees);
    }

    #[test]
    fn enemy_kill_awards_score_and_flashing_drops_powerup() {
        let mut w = open_world();
        let idx = w.force_spawn_enemy(TankKind::Fast, 64.0, 64.0, true);
        w.player.tank.x = 64.0;
        w.player.tank.y = 120.0;
        w.player.tank.dir = Dir::Up;
        w.player.shield_t = 0.0;
        w.player_fire();
        for _ in 0..90 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.enemies.is_empty() {
                break;
            }
        }
        assert!(w.enemies.is_empty(), "enemy at {idx} should die");
        assert_eq!(w.score, 200);
        assert_eq!(w.tally.fast, 1);
        assert!(w.powerup.is_some(), "flashing enemy drops a bonus");
        assert!(w
            .effects
            .iter()
            .any(|e| matches!(e.kind, EffectKind::Explosion)));
    }

    #[test]
    fn armored_enemy_takes_four_hits() {
        let mut w = open_world();
        w.player.star = 3; // two bullets, fast shells
        w.force_spawn_enemy(TankKind::Armor, 64.0, 64.0, false);
        w.player.tank.x = 64.0;
        w.player.tank.y = 120.0;
        w.player.tank.dir = Dir::Up;
        w.player.shield_t = 0.0;
        let mut shots = 0;
        for _ in 0..600 {
            if w.enemies.is_empty() {
                break;
            }
            w.player.fire_hold_t = 0.0;
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: None,
                    fire: true,
                },
            );
            let cur = w.bullets.iter().filter(|b| b.from_player).count();
            let _ = cur;
            shots += 1;
            if w.enemies.first().map(|e| e.tank.hp) == Some(1) && w.bullets.is_empty() {
                // one more shot to finish it
            }
        }
        assert!(w.enemies.is_empty(), "armored enemy should eventually die");
        assert_eq!(w.score, 400);
        let _ = shots;
    }

    #[test]
    fn enemy_bullet_destroys_base_and_ends_game() {
        let mut w = open_world();
        // An enemy above the base that stays focused on digging straight down.
        w.force_spawn_enemy(TankKind::Basic, 96.0, 160.0, false);
        {
            let e = &mut w.enemies[0];
            e.tank.dir = Dir::Down;
            e.ai.target = crate::enemy::AiTarget::Base;
            e.ai.think_t = 1.0e9;
            e.ai.move_t = 1.0e9;
            e.ai.fire_cd = 0.0;
            e.ai.shoot_t = 0.0;
        }
        w.player.tank.x = 0.0;
        w.player.tank.y = 64.0;
        let mut shots = 0;
        for _ in 0..300 {
            let before = w.bullets.iter().filter(|b| !b.from_player).count();
            w.step(1.0 / 60.0, &PlayerInput::default());
            let after = w.bullets.iter().filter(|b| !b.from_player).count();
            if after > before || w.outcome.is_some() {
                shots += 1;
            }
            if w.outcome.is_some() {
                break;
            }
        }
        assert_eq!(w.outcome, Some(Outcome::BaseDestroyed));
        assert!(!w.base_alive);
        assert!(!w.grid.base_cells_alive());
        assert!(
            shots >= 2,
            "first shell opens the brick ring, a later one reaches the base"
        );
    }

    #[test]
    fn player_death_consumes_life_and_respawns() {
        let mut w = open_world();
        w.player.shield_t = 0.0;
        w.kill_player();
        assert!(!w.player.active());
        assert_eq!(w.lives, 2);
        assert!(w.player.respawn_t.is_some());
        for _ in 0..200 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.player.active() {
                break;
            }
        }
        assert!(w.player.active(), "player should respawn after the delay");
        assert!((w.player.tank.x - PLAYER_START.0).abs() < 0.01);
        assert!((w.player.tank.y - PLAYER_START.1).abs() < 0.01);
        assert!(w.player.shield_t > 0.0);
        assert_eq!(w.player.star, 0);
    }

    #[test]
    fn losing_last_life_ends_game() {
        let mut w = open_world();
        w.lives = 1;
        w.player.shield_t = 0.0;
        w.kill_player();
        assert_eq!(w.outcome, Some(Outcome::OutOfLives));
        assert_eq!(w.lives, 0);
    }

    #[test]
    fn upgraded_player_loses_fire_power_instead_of_a_life() {
        let mut w = open_world();
        w.player.star = 2;
        w.player.shield_t = 0.0;

        // Helper: fire an enemy shell straight into the player's tank.
        let fire_at_player = |w: &mut World| {
            let (cx, cy) = (w.player.tank.cx(), w.player.tank.cy());
            w.bullets
                .push(Bullet::new(cx, cy, Dir::Up, 100.0, 9001, false, 0));
            w.step(1.0 / 60.0, &PlayerInput::default());
        };

        // First hit: 2 stars -> 1 star, no life lost.
        fire_at_player(&mut w);
        assert_eq!(w.player.star, 1, "fire power drops by one level");
        assert_eq!(
            w.lives, 3,
            "life is not decreased while fire power is upgraded"
        );
        assert!(w.player.active());
        assert!(
            (w.player.shield_t - POWER_HIT_SHIELD).abs() < 1e-3,
            "brief mercy shield"
        );
        assert!(w.events.contains(&Sfx::PowerDown));
        assert!(w
            .effects
            .iter()
            .any(|e| matches!(e.kind, EffectKind::PowerDownPopup)));

        // A follow-up shell during the mercy shield is absorbed for free.
        fire_at_player(&mut w);
        assert_eq!(w.player.star, 1);
        assert_eq!(w.lives, 3);

        // Wait out the shield, then the next hit takes the last star (1 -> 0).
        for _ in 0..(POWER_HIT_SHIELD * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.player.shield_t, 0.0);
        fire_at_player(&mut w);
        assert_eq!(w.player.star, 0);
        assert_eq!(w.lives, 3);
        assert!(w.player.active());

        // At base fire power (0 stars) a hit now costs a life as usual.
        for _ in 0..(POWER_HIT_SHIELD * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        fire_at_player(&mut w);
        assert!(
            !w.player.active(),
            "no stars left: the hit destroys the tank"
        );
        assert_eq!(w.lives, 2);
        assert!(w.player.respawn_t.is_some());
    }

    #[test]
    fn shield_blocks_enemy_shell() {
        let mut w = open_world();
        w.player.shield_t = 5.0;
        w.force_spawn_enemy(TankKind::Basic, 64.0, 64.0, false);
        w.enemies[0].tank.dir = Dir::Down;
        w.enemies[0].ai.fire_cd = 0.0;
        w.enemies[0].ai.shoot_t = 0.0;
        // Freeze enemy movement by placing player straight below.
        w.player.tank.x = 64.0;
        w.player.tank.y = 120.0;
        for _ in 0..120 {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert!(w.player.active(), "shield must protect from enemy shells");
        assert_eq!(w.lives, 3);
    }

    #[test]
    fn star_powerups_upgrade_to_five_and_cap() {
        use crate::tank::{
            PLAYER_BULLET_FAST_SPEED, PLAYER_BULLET_SPEED, PLAYER_BULLET_ULTRA_SPEED,
        };
        let mut w = open_world();
        assert_eq!(
            w.player.bullet_speed(),
            PLAYER_BULLET_SPEED,
            "base speed at 0 stars"
        );
        let mut levels = Vec::new();
        for _ in 0..MAX_STAR {
            w.apply_powerup(PowerUpKind::Star);
            levels.push((
                w.player.star,
                w.player.max_bullets(),
                w.player.bullet_speed(),
                w.player.bullet_power(),
            ));
        }
        assert_eq!(
            levels,
            vec![
                (1, 1, PLAYER_BULLET_FAST_SPEED, 1),
                (2, 2, PLAYER_BULLET_FAST_SPEED, 2),
                (3, 2, PLAYER_BULLET_FAST_SPEED, 3),
                (4, 3, PLAYER_BULLET_FAST_SPEED, 4),
                (5, 3, PLAYER_BULLET_ULTRA_SPEED, 5),
            ]
        );
        // Further Stars are wasted once the cap is reached.
        w.apply_powerup(PowerUpKind::Star);
        assert_eq!(w.player.star, MAX_STAR, "capped at 5 stars");
        assert_eq!(w.player.max_bullets(), 3);
    }

    #[test]
    fn five_star_tank_fires_three_shells_and_absorbs_five_hits() {
        let mut w = open_world();
        for _ in 0..6 {
            w.apply_powerup(PowerUpKind::Star);
        }
        assert_eq!(w.player.star, 5);
        // Three shells can be in flight at once (hold-fire cooldown reset).
        assert!(w.player_fire());
        w.player.fire_hold_t = 0.0;
        assert!(w.player_fire());
        w.player.fire_hold_t = 0.0;
        assert!(w.player_fire());
        w.player.fire_hold_t = 0.0;
        assert!(!w.player_fire(), "a fourth shell is refused at 3 max");
        assert_eq!(w.bullets.len(), 3);
        w.bullets.clear();

        // Each enemy hit takes one star, never a life, until the tank is at 0.
        for expected_star in (0..5).rev() {
            w.player.shield_t = 0.0;
            let (cx, cy) = (w.player.tank.cx(), w.player.tank.cy());
            w.bullets
                .push(Bullet::new(cx, cy, Dir::Up, 100.0, 9100, false, 0));
            w.step(1.0 / 60.0, &PlayerInput::default());
            assert_eq!(w.player.star, expected_star);
            assert_eq!(w.lives, 3, "lives untouched while stars remain");
            assert!(w.player.active());
        }
        assert_eq!(w.player.star, 0);
        // The sixth hit at base power destroys the tank and costs a life.
        w.player.shield_t = 0.0;
        let (cx, cy) = (w.player.tank.cx(), w.player.tank.cy());
        w.bullets
            .push(Bullet::new(cx, cy, Dir::Up, 100.0, 9100, false, 0));
        w.step(1.0 / 60.0, &PlayerInput::default());
        assert!(!w.player.active());
        assert_eq!(w.lives, 2);
    }

    #[test]
    fn helmet_and_clock_set_timers() {
        let mut w = open_world();
        w.apply_powerup(PowerUpKind::Helmet);
        assert!((w.player.shield_t - HELMET_TIME).abs() < 1e-4);
        w.apply_powerup(PowerUpKind::Clock);
        assert!((w.freeze_t - CLOCK_TIME).abs() < 1e-4);
        w.force_spawn_enemy(TankKind::Basic, 150.0, 150.0, false);
        let (x0, y0) = (w.enemies[0].tank.x, w.enemies[0].tank.y);
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(
            (w.enemies[0].tank.x, w.enemies[0].tank.y),
            (x0, y0),
            "frozen enemies stay still"
        );
    }

    #[test]
    fn shovel_turns_ring_to_steel_then_back_to_brick() {
        let mut w = open_world();
        w.apply_powerup(PowerUpKind::Shovel);
        assert_eq!(w.grid.get(12, 23), Cell::Steel);
        assert_eq!(w.grid.get(11, 24), Cell::Steel);
        assert!((w.shovel_t - SHOVEL_TIME).abs() < 1e-4);
        // Destroyed ring cells are repaired when the timer expires.
        w.grid.set(12, 23, Cell::Empty);
        for _ in 0..(SHOVEL_TIME * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.grid.get(12, 23), Cell::Brick);
        assert_eq!(w.grid.get(11, 24), Cell::Brick);
    }

    #[test]
    fn grenade_destroys_all_active_enemies_with_score() {
        let mut w = open_world();
        w.force_spawn_enemy(TankKind::Basic, 16.0, 16.0, false);
        w.force_spawn_enemy(TankKind::Basic, 96.0, 16.0, false);
        w.force_spawn_enemy(TankKind::Armor, 160.0, 16.0, true);
        w.apply_powerup(PowerUpKind::Grenade);
        assert!(w.enemies.is_empty());
        assert!(w.powerup.is_none(), "bomb kills do not drop power-ups");
        assert_eq!(w.score, 100 + 100 + 400);
        assert_eq!(w.tally.total_count(), 3);
    }

    #[test]
    fn extra_tank_powerup_and_extra_life_threshold() {
        let mut w = open_world();
        w.apply_powerup(PowerUpKind::LifeUp);
        assert_eq!(w.lives, 4);
        w.score = EXTRA_LIFE_SCORE - 50;
        w.add_score(100);
        assert_eq!(w.lives, 5);
        w.add_score(100_000);
        assert_eq!(w.lives, 5, "extra life at 20k is granted only once");
    }

    #[test]
    fn clearing_all_enemies_clears_stage() {
        let mut w = open_world();
        w.spawner.next = ENEMIES_PER_STAGE;
        w.spawner.pending = None; // spawner exhausted, no enemies left
        w.step(1.0 / 60.0, &PlayerInput::default());
        assert_eq!(w.outcome, Some(Outcome::StageCleared));
    }

    #[test]
    fn stage_clear_waits_for_remaining_powerup_to_be_collected() {
        let mut w = open_world();
        w.spawner.next = ENEMIES_PER_STAGE;
        w.spawner.pending = None;
        w.powerup = Some(PowerUp {
            kind: PowerUpKind::Clock,
            x: 32.0,
            y: 176.0,
            t: 0.0,
        });
        w.player.tank.x = 32.0;
        w.player.tank.y = 192.0;
        w.player.tank.dir = Dir::Up;

        // All enemies are down, but the drop is still on the field.
        w.step(1.0 / 60.0, &PlayerInput::default());
        assert_eq!(w.outcome, None, "must not clear while a power-up remains");
        assert!(w.powerup.is_some());

        for _ in 0..60 {
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: Some(Dir::Up),
                    fire: false,
                },
            );
            if w.powerup.is_none() {
                break;
            }
        }
        assert!(w.powerup.is_none(), "power-up should be collected");
        assert_eq!(w.outcome, Some(Outcome::StageCleared));
    }

    #[test]
    fn player_can_collect_powerup_by_driving_over_it() {
        let mut w = open_world();
        w.powerup = Some(PowerUp {
            kind: PowerUpKind::Clock,
            x: 32.0,
            y: 176.0,
            t: 0.0,
        });
        w.player.tank.x = 32.0;
        w.player.tank.y = 190.0;
        w.player.tank.dir = Dir::Up;
        for _ in 0..40 {
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: Some(Dir::Up),
                    fire: false,
                },
            );
            if w.powerup.is_none() {
                break;
            }
        }
        assert!(w.powerup.is_none(), "driving over the power-up collects it");
        assert!(w.freeze_t > 0.0);
    }

    #[test]
    fn shovel_never_walls_a_tank_in() {
        let mut w = open_world();
        w.freeze_t = 1.0e9; // keep the enemy parked where it is
                            // A hole in the left ring wall with an enemy standing in it.
        w.grid.set(11, 24, Cell::Empty);
        w.grid.set(11, 25, Cell::Empty);
        w.force_spawn_enemy(TankKind::Basic, 80.0, 192.0, false);

        w.apply_powerup(PowerUpKind::Shovel);
        assert_eq!(
            w.grid.get(11, 24),
            Cell::Empty,
            "cell under the tank stays open"
        );
        assert_eq!(w.grid.get(11, 25), Cell::Empty);
        assert_eq!(
            w.grid.get(12, 23),
            Cell::Steel,
            "uncovered ring cells become steel"
        );
        assert_eq!(w.grid.get(14, 24), Cell::Steel);

        // When the shovel expires the covered cells must stay open so the
        // enemy is not entombed in brick.
        for _ in 0..(SHOVEL_TIME * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.grid.get(11, 24), Cell::Empty);
        assert_eq!(w.grid.get(12, 23), Cell::Brick);
        assert_eq!(w.grid.get(14, 24), Cell::Brick);
    }

    #[test]
    fn respawn_waits_for_a_free_start_square() {
        let mut w = open_world();
        w.player.shield_t = 0.0;
        w.kill_player();
        w.freeze_t = 1.0e9;
        w.force_spawn_enemy(TankKind::Basic, PLAYER_START.0, PLAYER_START.1, false);
        for _ in 0..240 {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert!(!w.player.active(), "must not respawn on top of an enemy");
        assert!(w.player.respawn_t.is_some());

        w.enemies.clear();
        for _ in 0..20 {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert!(w.player.active(), "respawns once the square is clear");
        assert!(w.player.shield_t > 0.0);
    }

    #[test]
    fn life_up_powerup_adds_a_life_with_visible_feedback() {
        let mut w = open_world();
        w.powerup = Some(PowerUp {
            kind: PowerUpKind::LifeUp,
            x: 32.0,
            y: 176.0,
            t: 0.0,
        });
        w.player.tank.x = 32.0;
        w.player.tank.y = 190.0;
        w.player.tank.dir = Dir::Up;
        for _ in 0..40 {
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: Some(Dir::Up),
                    fire: false,
                },
            );
            if w.powerup.is_none() {
                break;
            }
        }
        assert!(w.powerup.is_none(), "driving over Life Up collects it");
        assert_eq!(w.lives, 4, "Life Up grants one extra tank");
        assert_eq!(w.pickup_msg.map(|(k, _)| k), Some(PowerUpKind::LifeUp));
        assert_eq!(PowerUpKind::LifeUp.name(), "LIFE UP");
        assert!(w.lives_flash_t > 0.0, "HUD lives counter flashes");
        assert!(w.events.contains(&Sfx::LifeUp), "life-up jingle plays");
        assert!(
            w.effects
                .iter()
                .any(|e| matches!(e.kind, EffectKind::LifePopup)),
            "the +1 LIFE popup appears above the player"
        );
        // The flash timer runs out again.
        for _ in 0..(LIVES_FLASH_TIME * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.lives_flash_t, 0.0);
        assert!(!w
            .effects
            .iter()
            .any(|e| matches!(e.kind, EffectKind::LifePopup)));
    }

    #[test]
    fn base_self_destruction_still_ends_game() {
        let mut w = open_world();
        w.player.tank.x = 96.0;
        w.player.tank.y = 168.0; // directly above the base fort, facing down
        w.player.tank.dir = Dir::Down;
        w.grid.set(12, 23, Cell::Empty);
        w.grid.set(13, 23, Cell::Empty);
        w.player_fire();
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.outcome.is_some() {
                break;
            }
        }
        assert_eq!(
            w.outcome,
            Some(Outcome::BaseDestroyed),
            "player shells can destroy the base too"
        );
    }

    #[test]
    fn destroy_powerup_breaks_steel_for_ten_seconds_without_stars() {
        let mut w = open_world();
        assert_eq!(w.player.star, 0);
        w.apply_powerup(PowerUpKind::Destroy);
        assert!((w.destroy_t - DESTROY_TIME).abs() < 1e-4);
        w.grid.set(8, 22, Cell::Steel);
        w.grid.set(9, 22, Cell::Steel);
        assert!(w.player_fire());
        assert!(w.bullets[0].power >= 3, "destroy shells break steel");
        assert_eq!(w.player.star, 0, "star level itself is unchanged");
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert_eq!(w.grid.get(8, 22), Cell::Empty);
        assert_eq!(w.grid.get(9, 22), Cell::Empty);

        for _ in 0..(DESTROY_TIME * 60.0 + 10.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.destroy_t, 0.0);
        w.grid.set(8, 22, Cell::Steel);
        w.grid.set(9, 22, Cell::Steel);
        w.bullets.clear();
        assert!(w.player_fire());
        assert!(w.bullets[0].power < 3, "expired destroy buff is gone");
    }

    #[test]
    fn split_powerup_forks_a_shell_into_perpendicular_shells_on_wall_impact() {
        let mut w = open_world();
        w.apply_powerup(PowerUpKind::Split);
        assert!((w.split_t - SPLIT_TIME).abs() < 1e-4);
        w.grid.set(8, 22, Cell::Brick);
        w.grid.set(9, 22, Cell::Brick);
        assert!(w.player_fire());
        assert!(w.bullets[0].split);
        let mut forked = false;
        for _ in 0..20 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.len() == 2 && w.bullets.iter().all(|b| !b.split) {
                assert!(w.bullets.iter().all(|b| b.from_player));
                let dirs: Vec<Dir> = w.bullets.iter().map(|b| b.dir).collect();
                assert!(dirs.contains(&Dir::Left) && dirs.contains(&Dir::Right));
                forked = true;
                break;
            }
        }
        assert!(forked, "split shell should fork into left+right children");

        // Without Split active, hitting the same wall forks nothing.
        let mut plain = open_world();
        plain.grid.set(8, 22, Cell::Brick);
        plain.grid.set(9, 22, Cell::Brick);
        assert!(plain.player_fire());
        for _ in 0..20 {
            plain.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert!(plain.bullets.is_empty());
    }

    #[test]
    fn speed_powerup_boosts_tank_movement_by_half_then_expires() {
        fn distance(boosted: bool) -> f32 {
            let mut w = open_world();
            if boosted {
                w.apply_powerup(PowerUpKind::Speed);
            }
            let y0 = w.player.tank.y;
            for _ in 0..30 {
                w.step(
                    1.0 / 60.0,
                    &PlayerInput {
                        dir: Some(Dir::Up),
                        fire: false,
                    },
                );
            }
            y0 - w.player.tank.y
        }
        let normal = distance(false);
        let fast = distance(true);
        assert!(normal > 10.0);
        assert!(
            (fast / normal - SPEED_BOOST).abs() < 0.05,
            "fast {fast} vs normal {normal}"
        );

        let mut w = open_world();
        w.apply_powerup(PowerUpKind::Speed);
        assert!((w.speed_t - SPEED_TIME).abs() < 1e-4);
        w.step(1.0 / 60.0, &PlayerInput::default());
        assert!((w.player.tank.speed - PLAYER_SPEED * SPEED_BOOST).abs() < 1e-4);
        for _ in 0..(SPEED_TIME * 60.0 + 5.0) as usize {
            w.step(1.0 / 60.0, &PlayerInput::default());
        }
        assert_eq!(w.speed_t, 0.0);
        assert!((w.player.tank.speed - PLAYER_SPEED).abs() < 1e-4);
    }

    #[test]
    fn repair_powerup_restores_broken_eagle_ring_to_brick() {
        let mut w = open_world();
        for &(cx, cy) in &crate::grid::BASE_RING {
            w.grid.set(cx, cy, Cell::Empty);
        }
        w.apply_powerup(PowerUpKind::Repair);
        for &(cx, cy) in &crate::grid::BASE_RING {
            assert_eq!(w.grid.get(cx, cy), Cell::Brick, "ring ({cx},{cy}) repaired");
        }
        assert_eq!(w.shovel_t, 0.0, "repair does not start a shovel timer");

        // A tank standing in a broken wall gap is not walled in.
        w.grid.set(11, 24, Cell::Empty);
        w.grid.set(11, 25, Cell::Empty);
        w.force_spawn_enemy(TankKind::Basic, 80.0, 192.0, false);
        w.apply_powerup(PowerUpKind::Repair);
        assert_eq!(w.grid.get(11, 24), Cell::Empty);
        assert_eq!(w.grid.get(11, 25), Cell::Empty);
        assert_eq!(w.grid.get(12, 23), Cell::Brick);

        // While a Shovel is active the ring is steel, so repair restores steel.
        w.enemies.clear();
        w.apply_powerup(PowerUpKind::Shovel);
        w.grid.set(12, 23, Cell::Empty);
        w.apply_powerup(PowerUpKind::Repair);
        assert_eq!(w.grid.get(12, 23), Cell::Steel);
    }

    #[test]
    fn double_powerup_makes_shells_deal_two_damage() {
        let mut w = open_world();
        w.freeze_t = 1.0e9;
        w.force_spawn_enemy(TankKind::Armor, 64.0, 120.0, false);
        assert_eq!(w.enemies[0].tank.hp, 4);
        w.apply_powerup(PowerUpKind::Double);
        assert!((w.double_t - DOUBLE_TIME).abs() < 1e-4);
        assert!(w.player_fire());
        assert!(w.bullets[0].double);
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert_eq!(
            w.enemies[0].tank.hp, 2,
            "double shell removes two hit points"
        );
        assert!(w.player_fire());
        for _ in 0..60 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert!(w.enemies.is_empty(), "second double hit destroys the armor");
    }

    #[test]
    fn brush_is_passable_and_only_cut_by_three_star_plus_shells() {
        let mut w = open_world();
        w.grid.set(8, 22, Cell::Brush);
        w.grid.set(9, 22, Cell::Brush);
        let y0 = w.player.tank.y;
        for _ in 0..20 {
            w.step(
                1.0 / 60.0,
                &PlayerInput {
                    dir: Some(Dir::Up),
                    fire: false,
                },
            );
        }
        assert!(w.player.tank.y < y0 - 5.0, "tanks drive through brush");

        // A 0-star shell passes over brush without cutting it.
        let mut w = open_world();
        w.grid.set(8, 22, Cell::Brush);
        w.grid.set(9, 22, Cell::Brush);
        assert!(w.player_fire());
        for _ in 0..80 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert_eq!(w.grid.get(8, 22), Cell::Brush);
        assert_eq!(w.grid.get(9, 22), Cell::Brush);

        // 3+ star shells cut brush away while continuing on.
        let mut w = open_world();
        w.player.star = 3;
        w.grid.set(8, 22, Cell::Brush);
        w.grid.set(9, 22, Cell::Brush);
        assert!(w.player_fire());
        for _ in 0..80 {
            w.step(1.0 / 60.0, &PlayerInput::default());
            if w.bullets.is_empty() {
                break;
            }
        }
        assert_eq!(w.grid.get(8, 22), Cell::Empty);
        assert_eq!(w.grid.get(9, 22), Cell::Empty);
    }

    #[test]
    fn death_clears_temporary_buffs() {
        let mut w = open_world();
        for kind in [
            PowerUpKind::Destroy,
            PowerUpKind::Split,
            PowerUpKind::Speed,
            PowerUpKind::Double,
        ] {
            w.apply_powerup(kind);
        }
        assert!(w.destroy_t > 0.0 && w.split_t > 0.0 && w.speed_t > 0.0 && w.double_t > 0.0);
        w.player.shield_t = 0.0;
        w.kill_player();
        assert_eq!(
            (w.destroy_t, w.split_t, w.speed_t, w.double_t),
            (0.0, 0.0, 0.0, 0.0)
        );
    }
}
