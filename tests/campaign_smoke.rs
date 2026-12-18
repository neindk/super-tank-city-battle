//! Integration smoke test: run every campaign stage for 20 simulated seconds
//! with scripted input and check the core invariants of the simulation.

use super_tank::grid::Dir;
use super_tank::tank::rects_overlap;
use super_tank::world::{PlayerInput, World};
use super_tank::{FIELD_H, FIELD_W, STAGE_COUNT, TANK_SIZE, TICK};

#[test]
fn every_stage_simulates_cleanly() {
    let max = FIELD_W - TANK_SIZE;
    for stage in 0..STAGE_COUNT {
        let mut w = World::new(stage, 0, 3, false, 0);
        let mut ticks = 0u32;
        let mut saw_enemy = false;
        let mut saw_bullet = false;
        while ticks < 1200 && w.outcome.is_none() {
            let dir = match (ticks / 50) % 4 {
                0 => Some(Dir::Up),
                1 => Some(Dir::Left),
                2 => Some(Dir::Down),
                _ => Some(Dir::Right),
            };
            w.step(
                TICK,
                &PlayerInput {
                    dir,
                    fire: ticks.is_multiple_of(2),
                },
            );
            ticks += 1;
            saw_enemy |= !w.enemies.is_empty();
            saw_bullet |= !w.bullets.is_empty();

            // Player stays in bounds and never inside solid terrain.
            if w.player.active() {
                let p = &w.player.tank;
                assert!(
                    (-0.01..=max + 0.01).contains(&p.x) && (-0.01..=max + 0.01).contains(&p.y),
                    "stage {}: player out of bounds at ({}, {})",
                    stage + 1,
                    p.x,
                    p.y
                );
                assert!(
                    !w.grid
                        .rect_hits_blocking_tank(p.x, p.y, TANK_SIZE, TANK_SIZE),
                    "stage {}: player embedded in terrain at ({}, {}) on tick {ticks}",
                    stage + 1,
                    p.x,
                    p.y
                );
            }

            let mut rects: Vec<(f32, f32)> = Vec::new();
            for e in &w.enemies {
                let (x, y) = (e.tank.x, e.tank.y);
                assert!(
                    x.is_finite() && y.is_finite(),
                    "stage {}: non-finite enemy position",
                    stage + 1
                );
                assert!(
                    (-0.01..=max + 0.01).contains(&x) && (-0.01..=max + 0.01).contains(&y),
                    "stage {}: enemy out of bounds at ({x}, {y})",
                    stage + 1
                );
                assert!(
                    !w.grid.rect_hits_blocking_tank(x, y, TANK_SIZE, TANK_SIZE),
                    "stage {}: enemy embedded in terrain at ({x}, {y}) on tick {ticks}",
                    stage + 1
                );
                rects.push((x, y));
            }
            if w.player.active() {
                rects.push((w.player.tank.x, w.player.tank.y));
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let (ax, ay) = rects[i];
                    let (bx, by) = rects[j];
                    assert!(
                        !rects_overlap(ax, ay, TANK_SIZE, TANK_SIZE, bx, by, TANK_SIZE, TANK_SIZE),
                        "stage {}: tanks overlap at {rects:?} on tick {ticks}",
                        stage + 1
                    );
                }
            }
            for b in &w.bullets {
                assert!(b.x.is_finite() && b.y.is_finite());
                assert!(
                    (-8.0..=FIELD_W + 8.0).contains(&b.x) && (-8.0..=FIELD_H + 8.0).contains(&b.y),
                    "stage {}: bullet escaped field at ({}, {})",
                    stage + 1,
                    b.x,
                    b.y
                );
            }
        }
        assert!(
            saw_enemy,
            "stage {} never spawned an enemy in 20 s",
            stage + 1
        );
        assert!(
            saw_bullet,
            "stage {} never had a shell in flight",
            stage + 1
        );
    }
}
