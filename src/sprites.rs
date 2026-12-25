//! Code-defined pixel art. Every sprite is a tiny palette-indexed bitmap:
//! index 0 is transparent, 1..=15 are colours supplied by the renderer.

// Pixel grids are naturally addressed as `grid[y][x]`; iterator rewrites make
// the artwork harder to read, so index loops are allowed in this module.
#![allow(clippy::needless_range_loop)]

use crate::grid::Dir;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    /// Row-major palette indices (0 = transparent).
    pub px: Vec<u8>,
}

impl Sprite {
    /// Build from ASCII rows: `.`/space = 0, `1`..`9` = 1..9, `a`..`f` = 10..15.
    pub fn from_rows(rows: &[&str]) -> Sprite {
        let h = rows.len();
        let w = rows.first().map(|r| r.chars().count()).unwrap_or(0);
        let mut px = Vec::with_capacity(w * h);
        for (y, row) in rows.iter().enumerate() {
            let chars: Vec<char> = row.chars().collect();
            assert_eq!(
                chars.len(),
                w,
                "sprite row {y} has {} cells, expected {w}",
                chars.len()
            );
            for ch in chars {
                let v = match ch {
                    '.' | ' ' => 0,
                    '1'..='9' => ch as u8 - b'0',
                    'a'..='f' => ch as u8 - b'a' + 10,
                    other => panic!("invalid sprite character '{other}'"),
                };
                px.push(v);
            }
        }
        Sprite { w, h, px }
    }

    pub fn from_pixels(w: usize, h: usize, px: Vec<u8>) -> Sprite {
        assert_eq!(px.len(), w * h);
        Sprite { w, h, px }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> u8 {
        if x < self.w && y < self.h {
            self.px[y * self.w + x]
        } else {
            0
        }
    }

    /// Rotate the bitmap 90 degrees clockwise.
    pub fn rotated_cw(&self) -> Sprite {
        let mut px = vec![0u8; self.w * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                // old(x, y) -> new(h-1-y, x)
                px[x * self.h + (self.h - 1 - y)] = self.get(x, y);
            }
        }
        Sprite {
            w: self.h,
            h: self.w,
            px,
        }
    }

    /// Rotate clockwise `times` times (direction index: 0=Up,1=Right,2=Down,3=Left).
    pub fn rotated_cw_n(&self, times: usize) -> Sprite {
        let mut s = self.clone();
        for _ in 0..(times % 4) {
            s = s.rotated_cw();
        }
        s
    }
}

/// Palette indices for tank sprites.
pub const TANK_TRACK_DARK: u8 = 1;
pub const TANK_TRACK_LIGHT: u8 = 2;
pub const TANK_BODY: u8 = 3;
pub const TANK_BODY_DARK: u8 = 4;
pub const TANK_HIGHLIGHT: u8 = 5;
pub const TANK_CANNON: u8 = 6;

/// 16x16 tank facing up. `frame` (0/1) shifts the tread pattern.
fn tank_pixels(frame: u8) -> [[u8; 16]; 16] {
    let mut g = [[0u8; 16]; 16];

    // Tracks: columns 0-2 and 13-15, rows 3-15.
    for r in 3..16 {
        for &c in &[0usize, 1, 2, 13, 14, 15] {
            let inner = c == 1 || c == 14;
            let phase = (r + frame as usize * 2) % 4;
            let light = phase < 2;
            g[r][c] = if inner {
                if light {
                    TANK_TRACK_LIGHT
                } else {
                    TANK_TRACK_DARK
                }
            } else {
                TANK_BODY_DARK
            };
        }
    }

    // Hull: columns 4-11, rows 5-14.
    for y in 5..15 {
        for x in 4..12 {
            g[y][x] = if y == 5 || x == 4 {
                TANK_HIGHLIGHT
            } else if y == 14 || x == 11 {
                TANK_BODY_DARK
            } else {
                TANK_BODY
            };
        }
    }

    // Turret block: columns 5-10, rows 6-11.
    for y in 6..12 {
        for x in 5..11 {
            let border = y == 6 || y == 11 || x == 5 || x == 10;
            g[y][x] = if border {
                TANK_BODY
            } else if y == 7 && (6..=9).contains(&x) {
                TANK_HIGHLIGHT
            } else {
                TANK_BODY
            };
        }
    }
    // Turret top highlight and bottom-right shade.
    g[7][6] = TANK_HIGHLIGHT;
    g[10][10] = TANK_BODY_DARK;
    g[11][6] = TANK_BODY_DARK;

    // Cannon: columns 7-8, rows 0-7, brightest colour.
    for y in 0..8 {
        g[y][7] = TANK_CANNON;
        g[y][8] = if y < 2 { TANK_CANNON } else { TANK_HIGHLIGHT };
    }
    g
}

fn mini_tank_pixels() -> [[u8; 8]; 8] {
    let mut g = [[0u8; 8]; 8];
    for y in 0..8 {
        g[y][0] = TANK_TRACK_DARK;
        g[y][1] = if y % 4 < 2 {
            TANK_TRACK_LIGHT
        } else {
            TANK_TRACK_DARK
        };
        g[y][6] = if y % 4 < 2 {
            TANK_TRACK_LIGHT
        } else {
            TANK_TRACK_DARK
        };
        g[y][7] = TANK_TRACK_DARK;
    }
    for y in 1..7 {
        for x in 2..6 {
            g[y][x] = if y == 1 || x == 2 {
                TANK_HIGHLIGHT
            } else if y == 6 || x == 5 {
                TANK_BODY_DARK
            } else {
                TANK_BODY
            };
        }
    }
    g[0][3] = TANK_CANNON;
    g[0][4] = TANK_CANNON;
    g[1][3] = TANK_CANNON;
    g[1][4] = TANK_HIGHLIGHT;
    g[2][3] = TANK_HIGHLIGHT;
    g[2][4] = TANK_HIGHLIGHT;
    g[3][3] = TANK_BODY_DARK;
    g[3][4] = TANK_BODY_DARK;
    g[4][3] = TANK_BODY_DARK;
    g[4][4] = TANK_BODY_DARK;
    g
}

fn grid_to_sprite(g: &[[u8; 16]; 16]) -> Sprite {
    let mut px = Vec::with_capacity(256);
    for row in g {
        px.extend_from_slice(row);
    }
    Sprite::from_pixels(16, 16, px)
}

/// A 16x16 bitmap built by mirroring an 8-column left half (palette indices).
fn mirrored_16(left: [&str; 16]) -> Sprite {
    let mut px = Vec::with_capacity(256);
    for row in left {
        let chars: Vec<char> = row.chars().collect();
        debug_assert_eq!(chars.len(), 8);
        let mut vals = Vec::with_capacity(16);
        for &ch in &chars {
            vals.push(match ch {
                '.' => 0u8,
                '1'..='9' => ch as u8 - b'0',
                _ => 0,
            });
        }
        for &ch in chars.iter().rev() {
            vals.push(match ch {
                '.' => 0u8,
                '1'..='9' => ch as u8 - b'0',
                _ => 0,
            });
        }
        px.extend_from_slice(&vals);
    }
    Sprite::from_pixels(16, 16, px)
}

/// Procedural explosion puff: overlapping blobs that grow then cool down.
fn explosion_sprite(frame: usize) -> Sprite {
    let blobs: [&[(f32, f32, f32)]; 4] = [
        &[(8.0, 8.0, 3.0)],
        &[(5.6, 6.8, 3.6), (10.4, 9.2, 3.8)],
        &[
            (5.2, 9.4, 3.9),
            (10.6, 6.2, 3.8),
            (8.0, 9.6, 3.4),
            (8.0, 5.2, 3.0),
        ],
        &[
            (4.4, 6.2, 3.2),
            (11.2, 8.4, 3.4),
            (8.0, 4.4, 2.9),
            (7.0, 11.4, 2.9),
            (11.6, 4.6, 2.2),
        ],
    ];
    let mut px = vec![0u8; 256];
    for y in 0..16 {
        for x in 0..16 {
            let mut best = 0.0f32;
            for &(cx, cy, r) in blobs[frame] {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                best = best.max(1.0 - d / (r + 0.6));
            }
            let v = if frame == 3 {
                if best > 0.62 {
                    2
                } else if best > 0.3 {
                    1
                } else {
                    0
                }
            } else if best > 0.74 {
                4
            } else if best > 0.52 {
                3
            } else if best > 0.26 {
                2
            } else if best > 0.0 {
                1
            } else {
                0
            };
            px[y * 16 + x] = v;
        }
    }
    Sprite::from_pixels(16, 16, px)
}

// Static 16x16 sprites (palette index digits).

const BASE_EAGLE_LEFT: [&str; 16] = [
    ".......4", "......11", "......13", "..1...11", ".111..11", ".1111111", "11122211", "11222221",
    ".1222221", "..122221", "...12221", "....1111", ".....122", ".....142", "....1114", "...11.11",
];

const BASE_DEAD: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "......2..2......",
    "....2.1221.2....",
    "...12211111221..",
    "..1121122112111.",
    ".121122112211121",
    "..111211112111..",
    ".2.1123311122.2.",
    "..11213131121...",
    ".1211231121121..",
    "..11122111221...",
    "....11111111....",
];

const STAR: [&str; 16] = [
    ".......22.......",
    "......1221......",
    "......1221......",
    ".....122221.....",
    ".....122221.....",
    "1122222222222211",
    ".11222222222211.",
    "..112222222211..",
    "...1122222211...",
    "....12222221....",
    "....12222221....",
    "...1222222221...",
    "...1222222221...",
    ".122221..122221.",
    ".12221....12221.",
    ".11111....11111.",
];

const GRENADE: [&str; 16] = [
    "..........45....",
    "..........4.....",
    ".........4......",
    "........4.......",
    "......2231......",
    "....22211122....",
    "...2231111122...",
    "..223111111122..",
    "..221111111112..",
    "..211111111112..",
    "..211111111112..",
    "..221111111122..",
    "...2211111122...",
    "....22211222....",
    "......2222......",
    "................",
];

/// Left half (8 columns) of the helmet; mirrored to 16 columns like the eagle.
/// 1 = rim, 2 = light-blue shell, 3 = white highlight, 4 = dark visor slit.
const HELMET_LEFT: [&str; 16] = [
    "........", "......11", "....1133", "...13333", "..133333", "..133332", "..133222", "..122222",
    ".1111111", "14444444", ".1111111", "...12222", ".....122", "......11", "........", "........",
];

const SHOVEL: [&str; 16] = [
    "............122.",
    "...........1221.",
    "..........1221..",
    ".........1221...",
    "........1221....",
    ".......1221.....",
    "......1221......",
    ".....1221.......",
    "....1241........",
    "...124411.......",
    "..1244311.......",
    ".123343311......",
    "1233343311......",
    "122333311.......",
    ".1222211........",
    "..11111.........",
];

const CLOCK: [&str; 16] = [
    "................",
    ".....111111.....",
    "...1122222211...",
    "..112233332211..",
    ".11223333333211.",
    ".12233343333321.",
    ".12233343333321.",
    ".12233343333321.",
    ".12233344443321.",
    ".12233333333321.",
    ".12233333333321.",
    ".11223333333211.",
    "..112233332211..",
    "...1122222211...",
    ".....111111.....",
    "................",
];

/// Orange-white blast: Destroy (steel-breaking shells).
const DESTROY: [&str; 16] = [
    ".......44.......",
    ".......44.......",
    "..4....44....4..",
    "...4..3333..4...",
    "....43333334....",
    "....33322333....",
    "..443221122344..",
    "4433221111223344",
    "4433221111223344",
    "..443221122344..",
    "....33322333....",
    "....43333334....",
    "...4..3333..4...",
    "..4....44....4..",
    ".......44.......",
    ".......44.......",
];

/// Branched shell: Split Fire.
const SPLIT: [&str; 16] = [
    "................",
    "..4..........4..",
    ".434........434.",
    ".4334......4334.",
    "..4334....4334..",
    "...4334..4334...",
    "....43344334....",
    ".....433334.....",
    "......4334......",
    ".......33.......",
    ".......33.......",
    "......3223......",
    "......3223......",
    ".......22.......",
    ".......22.......",
    "................",
];

/// Lightning bolt: Speed boost.
const SPEED: [&str; 16] = [
    "................",
    "........2222....",
    ".......23332....",
    "......23332.....",
    ".....23332......",
    "....23332.......",
    "...2333222222...",
    "..23333333332...",
    "..22222223332...",
    ".......23332....",
    "......23332.....",
    ".....23332......",
    "....23332.......",
    "...23332........",
    "..2222..........",
    "................",
];

/// Brick wall with a green repair cross: Repair.
const REPAIR: [&str; 16] = [
    "................",
    ".33333333333333.",
    ".32222222222223.",
    ".32222222222223.",
    ".32222244222223.",
    ".32222244222223.",
    ".32222444422223.",
    ".32244444444223.",
    ".32244444444223.",
    ".32222444422223.",
    ".32222244222223.",
    ".32222244222223.",
    ".32222222222223.",
    ".33333333333333.",
    "................",
    "................",
];

/// Twin shells: Double damage.
const DOUBLE: [&str; 16] = [
    "................",
    "...4........4...",
    "..434......434..",
    "..434......434..",
    "..3334....4333..",
    "..3334....4333..",
    "..3334....4333..",
    "..3334....4333..",
    "...34......43...",
    "...34......43...",
    "...22......22...",
    "..2222....2222..",
    "..2222....2222..",
    "...22......22...",
    "................",
    "................",
];

const SPAWN_FLASH: [&str; 16] = [
    ".......11.......",
    ".......11.......",
    ".......11.......",
    "..1....11....1..",
    "...11..11..11...",
    "....11.11.11....",
    ".....111111.....",
    "1111111111111111",
    "1111111111111111",
    ".....111111.....",
    "....11.11.11....",
    "...11..11..11...",
    "..1....11....1..",
    ".......11.......",
    ".......11.......",
    ".......11.......",
];

const SPARK: [&str; 8] = [
    "...44...", "...43...", "..4332..", "44333212", "44333212", "..2332..", "...32...", "...22...",
];

/// All sprites, built once at startup.
pub struct Sprites {
    /// `tank[frame][dir.index()]` — two tread frames, four rotations.
    pub tank: [[Sprite; 4]; 2],
    pub mini_tank: Sprite,
    pub base: Sprite,
    pub base_dead: Sprite,
    /// Indexed by `PowerUpKind as usize`: Star, Grenade, Helmet, Shovel,
    /// Life Up (tank), Clock, Destroy, Split, Speed, Repair, Double.
    pub powerups: [Sprite; 11],
    pub explosion: [Sprite; 4],
    pub spawn_flash: Sprite,
    pub spark: Sprite,
}

impl Default for Sprites {
    fn default() -> Self {
        Self::new()
    }
}

impl Sprites {
    pub fn new() -> Self {
        let up_a = grid_to_sprite(&tank_pixels(0));
        let up_b = grid_to_sprite(&tank_pixels(1));
        let frames = [up_a, up_b];
        let tank = frames.map(|up| {
            let right = up.rotated_cw();
            let down = right.rotated_cw();
            let left = down.rotated_cw();
            [up, right, down, left]
        });

        let mini = {
            let g = mini_tank_pixels();
            let mut px = Vec::with_capacity(64);
            for row in g {
                px.extend_from_slice(&row);
            }
            Sprite::from_pixels(8, 8, px)
        };

        let powerups = [
            Sprite::from_rows(&STAR),
            Sprite::from_rows(&GRENADE),
            mirrored_16(HELMET_LEFT),
            Sprite::from_rows(&SHOVEL),
            tank[0][Dir::Up.index()].clone(),
            Sprite::from_rows(&CLOCK),
            Sprite::from_rows(&DESTROY),
            Sprite::from_rows(&SPLIT),
            Sprite::from_rows(&SPEED),
            Sprite::from_rows(&REPAIR),
            Sprite::from_rows(&DOUBLE),
        ];

        Self {
            tank,
            mini_tank: mini,
            base: mirrored_16(BASE_EAGLE_LEFT),
            base_dead: Sprite::from_rows(&BASE_DEAD),
            powerups,
            explosion: [
                explosion_sprite(0),
                explosion_sprite(1),
                explosion_sprite(2),
                explosion_sprite(3),
            ],
            spawn_flash: Sprite::from_rows(&SPAWN_FLASH),
            spark: Sprite::from_rows(&SPARK),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_have_expected_sizes() {
        let s = Sprites::new();
        assert_eq!((s.base.w, s.base.h), (16, 16));
        assert_eq!((s.base_dead.w, s.base_dead.h), (16, 16));
        assert_eq!((s.mini_tank.w, s.mini_tank.h), (8, 8));
        assert_eq!((s.spawn_flash.w, s.spawn_flash.h), (16, 16));
        assert_eq!((s.spark.w, s.spark.h), (8, 8));
        for (i, p) in s.powerups.iter().enumerate() {
            assert_eq!((p.w, p.h), (16, 16), "powerup {i}");
        }
        for frame in &s.tank {
            for spr in frame {
                assert_eq!((spr.w, spr.h), (16, 16));
            }
        }
        for e in &s.explosion {
            assert_eq!((e.w, e.h), (16, 16));
        }
    }

    #[test]
    fn rotation_cycles_back() {
        let s = Sprites::new();
        let up = &s.tank[0][0];
        let mut cur = up.clone();
        for _ in 0..4 {
            cur = cur.rotated_cw();
        }
        assert_eq!(&cur, up);
        // Barrel of the Up sprite is at the top centre; after one clockwise
        // rotation it must sit on the right edge, and the top edge is tracks.
        let right = &s.tank[0][1];
        assert_eq!(up.get(7, 0), TANK_CANNON);
        assert_eq!(right.get(15, 7), TANK_CANNON);
        assert_eq!(right.get(14, 7), TANK_CANNON);
        assert_eq!(right.get(7, 0), TANK_BODY_DARK);
        let down = &s.tank[0][2];
        assert_eq!(down.get(7, 15), TANK_CANNON);
        let left = &s.tank[0][3];
        assert_eq!(left.get(0, 8), TANK_CANNON);
    }

    #[test]
    fn eagle_is_left_right_symmetric() {
        let s = Sprites::new();
        for y in 0..16 {
            for x in 0..8 {
                assert_eq!(
                    s.base.get(x, y),
                    s.base.get(15 - x, y),
                    "asymmetry at ({x},{y})"
                );
            }
        }
    }
}
