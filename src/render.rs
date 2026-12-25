//! Rendering on a 480x270 virtual canvas that integer-scales to the window
//! (4x = exactly 1920x1080 on a Full HD display). Everything is drawn with
//! crisp axis-aligned rectangles and a built-in 5x7 bitmap font, so there are
//! no texture or font assets to load.

use std::collections::HashMap;
use std::sync::OnceLock;

use macroquad::prelude::*;

use crate::game::{Game, PauseItem, Screen, GAME_OVER_MIN_TIME, STAGE_CLEAR_MIN_TIME};
use crate::grid::{Cell, Dir, BASE_RING, BASE_X, BASE_Y, SPAWN_POINTS};
use crate::powerup::PowerUpKind;
use crate::sprites::{Sprite, Sprites};
use crate::stage::BONUS_INDICES;
use crate::tank::{TankKind, MAX_STAR};
use crate::world::{
    Effect, EffectKind, Outcome, World, CLOCK_TIME, DESTROY_TIME, DOUBLE_TIME, HELMET_TIME,
    SHOVEL_TIME, SHOVEL_WARN_TIME, SPEED_TIME, SPLIT_TIME,
};
use crate::{CELL, ENEMIES_PER_STAGE, FIELD_H, FIELD_W, STAGE_COUNT, VIRTUAL_H, VIRTUAL_W};

// ---------------------------------------------------------------------------
// Layout (virtual pixels)
// ---------------------------------------------------------------------------

pub const FIELD_X: f32 = 28.0;
pub const FIELD_Y: f32 = 31.0;
pub const PANEL_X: f32 = 252.0;
pub const PANEL_Y: f32 = 31.0;
pub const PANEL_W: f32 = 204.0;
pub const PANEL_H: f32 = 208.0;

/// Integer-scaled viewport `(x, y, w, h)` in framebuffer pixels.
pub fn viewport_for(screen_w: f32, screen_h: f32) -> (i32, i32, i32, i32) {
    let s = (screen_w / VIRTUAL_W)
        .floor()
        .min((screen_h / VIRTUAL_H).floor())
        .max(1.0);
    let w = (VIRTUAL_W * s) as i32;
    let h = (VIRTUAL_H * s) as i32;
    (
        (screen_w.round() as i32 - w) / 2,
        (screen_h.round() as i32 - h) / 2,
        w,
        h,
    )
}

/// Camera mapping the 480x270 virtual canvas (y down, origin top-left) into
/// the scaled viewport given in framebuffer pixels (origin top-left).
///
/// Note: `Camera2D::matrix()` negates `zoom.y` for on-screen cameras (those
/// without a render target), so the zoom here must be **positive** on both
/// axes. `Camera2D::from_display_rect` returns a negative `zoom.y` (it assumes
/// render-target orientation) and renders the whole canvas upside down when
/// used directly on screen — which is why this camera is built by hand.
pub fn camera_for(viewport: (i32, i32, i32, i32)) -> Camera2D {
    Camera2D {
        zoom: vec2(2.0 / VIRTUAL_W, 2.0 / VIRTUAL_H),
        target: vec2(VIRTUAL_W * 0.5, VIRTUAL_H * 0.5),
        offset: vec2(0.0, 0.0),
        rotation: 0.0,
        render_target: None,
        viewport: Some(viewport),
    }
}

/// Flip an RGBA image vertically in place. `get_screen_data()` returns rows in
/// bottom-up order (the raw GL framebuffer orientation), so screenshots have
/// to be flipped to match what is actually shown on screen.
pub fn flip_rows_vertical(rgba: &mut [u8], width: usize, height: usize) {
    let stride = width * 4;
    if stride == 0 || rgba.len() < stride * height {
        return;
    }
    let mut tmp = vec![0u8; stride];
    for y in 0..height / 2 {
        let a = y * stride;
        let b = (height - 1 - y) * stride;
        tmp.copy_from_slice(&rgba[a..a + stride]);
        rgba.copy_within(b..b + stride, a);
        rgba[b..b + stride].copy_from_slice(&tmp);
    }
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

pub const C_BG: Color = rgb(8, 10, 20);
const C_FIELD_BG: Color = rgb(2, 4, 10);
const C_FRAME_OUTER: Color = rgb(74, 92, 160);
const C_FRAME_INNER: Color = rgb(10, 14, 30);
const C_PANEL_BG: Color = rgb(14, 18, 38);
const C_PANEL_BORDER: Color = rgb(64, 80, 136);
const C_PANEL_LINE: Color = rgb(40, 50, 88);
const C_TEXT: Color = rgb(236, 240, 248);
const C_TEXT_DIM: Color = rgb(120, 134, 172);
const C_TEXT_LABEL: Color = rgb(130, 176, 240);
const C_YELLOW: Color = rgb(248, 200, 64);
const C_RED: Color = rgb(240, 80, 60);
const C_CYAN: Color = rgb(104, 208, 240);
const C_ORANGE: Color = rgb(248, 136, 56);
const C_SILVER: Color = rgb(176, 186, 208);
const C_GREEN: Color = rgb(104, 208, 112);
const C_WHITE: Color = rgb(255, 255, 255);
const C_BLACK: Color = rgb(0, 0, 0);

// Terrain colours
const C_BRICK: Color = rgb(190, 82, 34);
const C_BRICK_HI: Color = rgb(246, 156, 90);
const C_BRICK_DARK: Color = rgb(88, 34, 14);
const C_STEEL_MID: Color = rgb(140, 150, 186);
const C_STEEL_LIGHT: Color = rgb(214, 222, 244);
const C_STEEL_HI: Color = rgb(250, 252, 255);
const C_STEEL_DARK: Color = rgb(62, 72, 106);
const C_WATER: Color = rgb(20, 52, 148);
const C_WATER_HI: Color = rgb(108, 168, 250);
const C_WATER_MID: Color = rgb(48, 96, 204);
const C_TREE_BASE: Color = rgb(14, 78, 34);
const C_TREE_DARK: Color = rgb(8, 52, 20);
const C_TREE_MID: Color = rgb(36, 124, 50);
const C_TREE_LIGHT: Color = rgb(92, 180, 80);
const C_BRUSH_BASE: Color = rgb(16, 58, 26);
const C_BRUSH_DARK: Color = rgb(30, 88, 36);
const C_BRUSH_MID: Color = rgb(96, 168, 68);
const C_BRUSH_LIGHT: Color = rgb(176, 224, 112);
const C_ICE: Color = rgb(192, 222, 248);
const C_ICE_HI: Color = rgb(250, 253, 255);
const C_ICE_MID: Color = rgb(132, 176, 228);

// ---------------------------------------------------------------------------
// 5x7 bitmap font
// ---------------------------------------------------------------------------

const FONT_DATA: &[(char, [&str; 7])] = &[
    (
        'A',
        [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'B',
        [
            "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.",
        ],
    ),
    (
        'C',
        [
            ".####", "#....", "#....", "#....", "#....", "#....", ".####",
        ],
    ),
    (
        'D',
        [
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'F',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'G',
        [
            ".####", "#....", "#....", "#.###", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'H',
        [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'I',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####",
        ],
    ),
    (
        'J',
        [
            "..###", "....#", "....#", "....#", "....#", "#...#", ".###.",
        ],
    ),
    (
        'K',
        [
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
    ),
    (
        'M',
        [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'N',
        [
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'P',
        [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'Q',
        [
            ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'S',
        [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
        ],
    ),
    (
        'T',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
    ),
    (
        'U',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'V',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..",
        ],
    ),
    (
        'W',
        [
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#",
        ],
    ),
    (
        'X',
        [
            "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#",
        ],
    ),
    (
        'Y',
        [
            "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..",
        ],
    ),
    (
        'Z',
        [
            "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####",
        ],
    ),
    (
        '0',
        [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
        ],
    ),
    (
        '1',
        [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        '2',
        [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
        ],
    ),
    (
        '3',
        [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.",
        ],
    ),
    (
        '4',
        [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
        ],
    ),
    (
        '5',
        [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
        ],
    ),
    (
        '6',
        [
            ".###.", "#....", "#....", "####.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '7',
        [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
        ],
    ),
    (
        '8',
        [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '9',
        [
            ".###.", "#...#", "#...#", ".####", "....#", "....#", ".###.",
        ],
    ),
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '.',
        [
            ".....", ".....", ".....", ".....", ".....", ".##..", ".##..",
        ],
    ),
    (
        ',',
        [
            ".....", ".....", ".....", ".....", ".##..", ".##..", ".#...",
        ],
    ),
    (
        ':',
        [
            ".....", "..#..", "..#..", ".....", "..#..", "..#..", ".....",
        ],
    ),
    (
        '-',
        [
            ".....", ".....", ".....", ".###.", ".....", ".....", ".....",
        ],
    ),
    (
        '!',
        [
            "..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#..",
        ],
    ),
    (
        '?',
        [
            ".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#..",
        ],
    ),
    (
        '/',
        [
            "....#", "...#.", "...#.", "..#..", ".#...", ".#...", "#....",
        ],
    ),
    (
        '+',
        [
            ".....", "..#..", "..#..", "#####", "..#..", "..#..", ".....",
        ],
    ),
    (
        '=',
        [
            ".....", ".....", "#####", ".....", "#####", ".....", ".....",
        ],
    ),
    (
        '(',
        [
            "...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#.",
        ],
    ),
    (
        ')',
        [
            ".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#...",
        ],
    ),
    (
        '>',
        [
            "#....", ".#...", "..#..", "...#.", "..#..", ".#...", "#....",
        ],
    ),
    (
        '<',
        [
            "....#", "...#.", "..#..", ".#...", "..#..", "...#.", "....#",
        ],
    ),
    (
        '\'',
        [
            "..#..", "..#..", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '*',
        [
            ".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", ".....",
        ],
    ),
];

fn glyph_rows(c: char) -> Option<[u8; 7]> {
    static CACHE: OnceLock<HashMap<char, [u8; 7]>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut m = HashMap::new();
        for (ch, rows) in FONT_DATA {
            let mut bits = [0u8; 7];
            for (r, row) in rows.iter().enumerate() {
                let mut v = 0u8;
                for (i, pc) in row.chars().enumerate() {
                    if pc == '#' {
                        v |= 1 << (4 - i);
                    }
                }
                bits[r] = v;
            }
            m.insert(*ch, bits);
        }
        m
    });
    map.get(&c).copied()
}

/// Width of `text` in virtual pixels at `scale`.
pub fn text_width(text: &str, scale: f32) -> f32 {
    let n = text.chars().count();
    if n == 0 {
        0.0
    } else {
        n as f32 * 6.0 * scale - scale
    }
}

/// Draw bitmap text with `(x, y)` as the top-left corner.
pub fn draw_text(x: f32, y: f32, text: &str, scale: f32, color: Color) {
    let mut pen = x.round();
    let y0 = y.round();
    for ch in text.chars() {
        let up = ch.to_ascii_uppercase();
        if let Some(rows) = glyph_rows(up) {
            for (r, bits) in rows.iter().enumerate() {
                let mut c = 0usize;
                while c < 5 {
                    if bits & (1 << (4 - c)) != 0 {
                        let mut end = c + 1;
                        while end < 5 && (bits & (1 << (4 - end))) != 0 {
                            end += 1;
                        }
                        draw_rectangle(
                            pen + c as f32 * scale,
                            y0 + r as f32 * scale,
                            (end - c) as f32 * scale,
                            scale,
                            color,
                        );
                        c = end;
                    } else {
                        c += 1;
                    }
                }
            }
        }
        pen += 6.0 * scale;
    }
}

pub fn draw_text_centered(cx: f32, y: f32, text: &str, scale: f32, color: Color) {
    draw_text(
        (cx - text_width(text, scale) * 0.5).round(),
        y,
        text,
        scale,
        color,
    );
}

pub fn draw_text_right(right_x: f32, y: f32, text: &str, scale: f32, color: Color) {
    draw_text(
        (right_x - text_width(text, scale)).round(),
        y,
        text,
        scale,
        color,
    );
}

pub fn draw_text_shadow(
    x: f32,
    y: f32,
    text: &str,
    scale: f32,
    color: Color,
    shadow: Color,
    offset: f32,
) {
    draw_text(x + offset, y + offset, text, scale, shadow);
    draw_text(x, y, text, scale, color);
}

pub fn draw_text_centered_shadow(
    cx: f32,
    y: f32,
    text: &str,
    scale: f32,
    color: Color,
    shadow: Color,
    offset: f32,
) {
    let x = (cx - text_width(text, scale) * 0.5).round();
    draw_text_shadow(x, y, text, scale, color, shadow, offset);
}

// ---------------------------------------------------------------------------
// Primitive helpers
// ---------------------------------------------------------------------------

#[inline]
fn rect(x: f32, y: f32, w: f32, h: f32, color: Color) {
    draw_rectangle(x, y, w, h, color);
}

/// 1-thick (or `t`-thick) rectangular outline.
fn frame_rect(x: f32, y: f32, w: f32, h: f32, t: f32, color: Color) {
    rect(x, y, w, t, color);
    rect(x, y + h - t, w, t, color);
    rect(x, y + t, t, h - 2.0 * t, color);
    rect(x + w - t, y + t, t, h - 2.0 * t, color);
}

type Pal = [Color; 8];

const fn const_pal(
    track_dark: Color,
    track_light: Color,
    body: Color,
    body_dark: Color,
    highlight: Color,
    cannon: Color,
) -> Pal {
    [
        Color::new(0.0, 0.0, 0.0, 0.0),
        track_dark,
        track_light,
        body,
        body_dark,
        highlight,
        cannon,
        Color::new(1.0, 1.0, 1.0, 1.0),
    ]
}

const PAL_PLAYER: Pal = const_pal(
    rgb(104, 64, 12),
    rgb(196, 140, 40),
    rgb(236, 176, 36),
    rgb(160, 100, 8),
    rgb(255, 236, 148),
    rgb(255, 250, 224),
);
const PAL_PLAYER_MAX: Pal = const_pal(
    rgb(112, 72, 16),
    rgb(216, 164, 56),
    rgb(248, 204, 64),
    rgb(176, 116, 20),
    rgb(255, 248, 190),
    rgb(255, 255, 240),
);
const PAL_BASIC: Pal = const_pal(
    rgb(52, 58, 84),
    rgb(120, 130, 160),
    rgb(156, 166, 190),
    rgb(82, 90, 120),
    rgb(232, 238, 252),
    rgb(255, 255, 255),
);
const PAL_FAST: Pal = const_pal(
    rgb(44, 88, 116),
    rgb(140, 200, 228),
    rgb(196, 234, 248),
    rgb(96, 152, 184),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
);
const PAL_POWER: Pal = const_pal(
    rgb(104, 52, 20),
    rgb(196, 112, 56),
    rgb(232, 128, 56),
    rgb(140, 72, 24),
    rgb(255, 216, 160),
    rgb(255, 244, 216),
);
const PAL_ARMOR_4: Pal = const_pal(
    rgb(28, 76, 28),
    rgb(88, 148, 72),
    rgb(92, 176, 72),
    rgb(40, 104, 40),
    rgb(184, 240, 152),
    rgb(240, 255, 224),
);
const PAL_ARMOR_3: Pal = const_pal(
    rgb(96, 84, 16),
    rgb(200, 176, 56),
    rgb(216, 196, 56),
    rgb(128, 112, 24),
    rgb(255, 240, 160),
    rgb(255, 252, 224),
);
const PAL_ARMOR_2: Pal = const_pal(
    rgb(108, 56, 16),
    rgb(216, 136, 48),
    rgb(232, 148, 48),
    rgb(144, 76, 24),
    rgb(255, 216, 152),
    rgb(255, 244, 216),
);
const PAL_ARMOR_1: Pal = const_pal(
    rgb(96, 28, 20),
    rgb(208, 88, 64),
    rgb(228, 88, 64),
    rgb(136, 36, 24),
    rgb(255, 176, 160),
    rgb(255, 232, 224),
);
const PAL_FLASH_RED: Pal = const_pal(
    rgb(72, 12, 12),
    rgb(196, 48, 40),
    rgb(244, 68, 52),
    rgb(144, 28, 22),
    rgb(255, 196, 180),
    rgb(255, 240, 230),
);
const PAL_FLASH_WHITE: Pal = const_pal(
    rgb(44, 50, 74),
    rgb(150, 162, 196),
    rgb(242, 244, 252),
    rgb(120, 130, 164),
    rgb(255, 255, 255),
    rgb(255, 140, 120),
);
const PAL_DEAD_ICON: Pal = const_pal(
    rgb(26, 30, 48),
    rgb(34, 40, 62),
    rgb(38, 44, 68),
    rgb(28, 32, 52),
    rgb(48, 56, 84),
    rgb(40, 46, 70),
);

fn tank_palette(kind: TankKind, hp: u8, player_star: u8) -> Pal {
    match kind {
        TankKind::Player => {
            if player_star >= 3 {
                PAL_PLAYER_MAX
            } else {
                PAL_PLAYER
            }
        }
        TankKind::Basic => PAL_BASIC,
        TankKind::Fast => PAL_FAST,
        TankKind::Power => PAL_POWER,
        TankKind::Armor => match hp {
            4 => PAL_ARMOR_4,
            3 => PAL_ARMOR_3,
            2 => PAL_ARMOR_2,
            _ => PAL_ARMOR_1,
        },
    }
}

fn powerup_palette(kind: PowerUpKind) -> Pal {
    match kind {
        PowerUpKind::Star => [
            C_BLACK,
            rgb(176, 80, 0),
            rgb(248, 208, 48),
            rgb(255, 248, 200),
            C_WHITE,
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Grenade => [
            C_BLACK,
            rgb(44, 52, 86),
            rgb(110, 126, 168),
            rgb(234, 242, 255),
            rgb(248, 128, 48),
            rgb(248, 224, 80),
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Helmet => [
            C_BLACK,
            rgb(44, 92, 168),
            rgb(168, 216, 248),
            rgb(255, 255, 255),
            rgb(28, 44, 84),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Shovel => [
            C_BLACK,
            rgb(92, 52, 16),
            rgb(208, 144, 72),
            rgb(223, 230, 245),
            rgb(140, 152, 184),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::LifeUp => PAL_PLAYER,
        PowerUpKind::Clock => [
            C_BLACK,
            rgb(44, 76, 156),
            rgb(168, 192, 236),
            rgb(255, 255, 255),
            rgb(16, 24, 48),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Destroy => [
            C_BLACK,
            rgb(176, 56, 20),
            rgb(248, 128, 40),
            rgb(255, 208, 80),
            rgb(255, 248, 224),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Split => [
            C_BLACK,
            rgb(120, 60, 16),
            rgb(248, 136, 48),
            rgb(255, 208, 72),
            rgb(255, 248, 224),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Speed => [
            C_BLACK,
            rgb(28, 84, 116),
            rgb(72, 176, 216),
            rgb(176, 236, 252),
            rgb(255, 240, 140),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Repair => [
            C_BLACK,
            rgb(88, 34, 14),
            rgb(190, 82, 34),
            rgb(246, 156, 90),
            rgb(104, 208, 112),
            rgb(210, 255, 210),
            C_WHITE,
            C_WHITE,
        ],
        PowerUpKind::Double => [
            C_BLACK,
            rgb(120, 48, 20),
            rgb(240, 120, 48),
            rgb(255, 208, 72),
            rgb(255, 250, 220),
            C_WHITE,
            C_WHITE,
            C_WHITE,
        ],
    }
}

const PAL_EXPLOSION: Pal = [
    C_BLACK,
    rgb(192, 48, 24),
    rgb(248, 128, 32),
    rgb(248, 216, 72),
    rgb(255, 248, 224),
    C_WHITE,
    C_WHITE,
    C_WHITE,
];
const PAL_BASE: Pal = [
    C_BLACK,
    rgb(240, 240, 248),
    rgb(160, 168, 196),
    rgb(74, 82, 112),
    rgb(248, 200, 56),
    C_WHITE,
    C_WHITE,
    C_WHITE,
];
const PAL_BASE_DEAD: Pal = [
    C_BLACK,
    rgb(74, 78, 96),
    rgb(138, 143, 168),
    rgb(240, 128, 48),
    C_WHITE,
    C_WHITE,
    C_WHITE,
    C_WHITE,
];
const PAL_SPARK: Pal = [
    C_BLACK,
    rgb(248, 128, 32),
    rgb(248, 216, 72),
    rgb(255, 248, 224),
    rgb(255, 255, 255),
    C_WHITE,
    C_WHITE,
    C_WHITE,
];
const PAL_FLASH_WHITE_SOLID: Pal = [
    C_BLACK,
    rgb(255, 255, 255),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
    rgb(255, 255, 255),
];
const PAL_FLASH_RED_SOLID: Pal = [
    C_BLACK,
    rgb(248, 72, 56),
    rgb(248, 72, 56),
    rgb(248, 72, 56),
    rgb(248, 72, 56),
    rgb(248, 72, 56),
    rgb(248, 72, 56),
    rgb(248, 72, 56),
];

/// Draw a palette-indexed sprite, merging horizontal runs of equal colour.
fn draw_sprite(s: &Sprite, x: f32, y: f32, pal: &[Color], scale: f32) {
    let x = x.round();
    let y = y.round();
    for row in 0..s.h {
        let mut col = 0usize;
        while col < s.w {
            let v = s.px[row * s.w + col];
            if v == 0 {
                col += 1;
                continue;
            }
            let mut len = 1usize;
            while col + len < s.w && s.px[row * s.w + col + len] == v {
                len += 1;
            }
            if let Some(&color) = pal.get(v as usize) {
                draw_rectangle(
                    x + col as f32 * scale,
                    y + row as f32 * scale,
                    len as f32 * scale,
                    scale,
                    color,
                );
            }
            col += len;
        }
    }
}

// ---------------------------------------------------------------------------
// Terrain cells (8x8 logical pixels each)
// ---------------------------------------------------------------------------

fn draw_brick_cell(x: f32, y: f32) {
    rect(x, y, 8.0, 8.0, C_BRICK_DARK);
    // top course (two half bricks)
    rect(x, y, 3.0, 2.0, C_BRICK);
    rect(x + 4.0, y, 4.0, 2.0, C_BRICK);
    rect(x, y, 3.0, 1.0, C_BRICK_HI);
    rect(x + 4.0, y, 4.0, 1.0, C_BRICK_HI);
    // middle course (offset joint)
    rect(x, y + 3.0, 7.0, 2.0, C_BRICK);
    rect(x, y + 3.0, 7.0, 1.0, C_BRICK_HI);
    // bottom course
    rect(x, y + 6.0, 3.0, 2.0, C_BRICK);
    rect(x + 4.0, y + 6.0, 4.0, 2.0, C_BRICK);
    rect(x, y + 6.0, 3.0, 1.0, C_BRICK_HI);
    rect(x + 4.0, y + 6.0, 4.0, 1.0, C_BRICK_HI);
}

fn draw_steel_cell(x: f32, y: f32) {
    rect(x, y, 8.0, 8.0, C_STEEL_MID);
    rect(x, y, 8.0, 1.0, C_STEEL_HI);
    rect(x, y, 1.0, 8.0, C_STEEL_HI);
    rect(x, y + 7.0, 8.0, 1.0, C_STEEL_DARK);
    rect(x + 7.0, y, 1.0, 8.0, C_STEEL_DARK);
    rect(x + 2.0, y + 2.0, 4.0, 4.0, C_STEEL_LIGHT);
    rect(x + 5.0, y + 3.0, 1.0, 3.0, C_STEEL_MID);
    rect(x + 3.0, y + 5.0, 2.0, 1.0, C_STEEL_MID);
}

fn draw_water_cell(x: f32, y: f32, cx: usize, cy: usize, time: f32) {
    rect(x, y, 8.0, 8.0, C_WATER);
    let phase = ((time * 2.5).floor() as i64 + cx as i64 + cy as i64 * 2).rem_euclid(4) as usize;
    let dx = [0.0f32, 1.0, 2.0, 1.0][phase];
    rect(x + dx, y + 1.0, 3.0, 1.0, C_WATER_HI);
    rect(x + 4.0 - dx, y + 4.0, 3.0, 1.0, C_WATER_MID);
    rect(x + dx, y + 6.0, 2.0, 1.0, C_WATER_MID);
}

fn draw_trees_cell(x: f32, y: f32, cx: usize, cy: usize) {
    rect(x, y, 8.0, 8.0, C_TREE_BASE);
    let clusters: [[(f32, f32); 3]; 4] = [
        [(0.0, 1.0), (4.0, 0.0), (3.0, 4.0)],
        [(1.0, 0.0), (5.0, 2.0), (0.0, 5.0)],
        [(3.0, 1.0), (0.0, 4.0), (5.0, 5.0)],
        [(1.0, 2.0), (4.0, 0.0), (2.0, 5.0)],
    ];
    let h = (cx * 7 + cy * 13 + cx * cy * 3) % 4;
    for (i, &(ox, oy)) in clusters[h].iter().enumerate() {
        let c = if i == 0 {
            C_TREE_LIGHT
        } else if i == 1 {
            C_TREE_MID
        } else {
            C_TREE_DARK
        };
        rect(x + ox, y + oy, 3.0, 2.0, c);
        rect(x + ox + 1.0, y + oy + 2.0, 2.0, 1.0, c);
    }
}

/// Tall grass/brush tufts: opaque cover like trees, but cut away by 3+ star
/// shells, so its strokes are wispy blades instead of a round canopy.
fn draw_brush_cell(x: f32, y: f32, cx: usize, cy: usize) {
    rect(x, y, 8.0, 8.0, C_BRUSH_DARK);
    let sets: [[(f32, f32, f32); 4]; 4] = [
        [
            (0.0, 1.0, 4.0),
            (2.0, 3.0, 3.0),
            (4.0, 0.0, 5.0),
            (6.0, 2.0, 4.0),
        ],
        [
            (1.0, 0.0, 4.0),
            (3.0, 2.0, 5.0),
            (5.0, 1.0, 4.0),
            (7.0, 4.0, 3.0),
        ],
        [
            (0.0, 3.0, 4.0),
            (2.0, 1.0, 5.0),
            (4.0, 4.0, 3.0),
            (6.0, 0.0, 4.0),
        ],
        [
            (1.0, 2.0, 5.0),
            (3.0, 0.0, 4.0),
            (5.0, 3.0, 4.0),
            (7.0, 1.0, 3.0),
        ],
    ];
    let h = (cx * 7 + cy * 13 + cx * cy * 3) % 4;
    for &(ox, oy, hgt) in &sets[h] {
        let len = hgt.min(8.0 - oy);
        let bx = x + ox;
        rect(bx, y + oy, 1.0, len, C_BRUSH_MID);
        rect(bx, y + oy, 1.0, 1.0, C_BRUSH_LIGHT);
    }
    rect(
        x + ((cx * 3 + cy * 5) % 6) as f32 + 1.0,
        y + 6.0,
        2.0,
        1.0,
        C_BRUSH_BASE,
    );
}

fn draw_ice_cell(x: f32, y: f32, cx: usize, cy: usize) {
    rect(x, y, 8.0, 8.0, C_ICE);
    match (cx * 5 + cy * 11 + cx * cy) % 3 {
        0 => {
            rect(x + 1.0, y + 1.0, 3.0, 1.0, C_ICE_HI);
            rect(x + 4.0, y + 4.0, 1.0, 1.0, C_ICE_HI);
            rect(x + 2.0, y + 5.0, 3.0, 1.0, C_ICE_MID);
        }
        1 => {
            rect(x + 4.0, y + 1.0, 2.0, 1.0, C_ICE_HI);
            rect(x + 1.0, y + 3.0, 1.0, 1.0, C_ICE_HI);
            rect(x + 2.0, y + 5.0, 4.0, 1.0, C_ICE_MID);
        }
        _ => {
            rect(x + 2.0, y + 2.0, 2.0, 1.0, C_ICE_HI);
            rect(x + 5.0, y + 4.0, 2.0, 1.0, C_ICE_HI);
            rect(x + 1.0, y + 6.0, 2.0, 1.0, C_ICE_MID);
        }
    }
}

// ---------------------------------------------------------------------------
// World rendering
// ---------------------------------------------------------------------------

fn draw_shield(x: f32, y: f32, time: f32) {
    let on = ((time * 12.0).floor() as u32).is_multiple_of(2);
    let c = if on {
        rgb(120, 224, 255)
    } else {
        rgb(255, 255, 255)
    };
    let x0 = (x - 2.0).round();
    let y0 = (y - 2.0).round();
    rect(x0 + 2.0, y0, 16.0, 1.0, c);
    rect(x0 + 2.0, y0 + 19.0, 16.0, 1.0, c);
    rect(x0, y0 + 2.0, 1.0, 16.0, c);
    rect(x0 + 19.0, y0 + 2.0, 1.0, 16.0, c);
    rect(x0 + 1.0, y0 + 1.0, 1.0, 1.0, c);
    rect(x0 + 18.0, y0 + 1.0, 1.0, 1.0, c);
    rect(x0 + 1.0, y0 + 18.0, 1.0, 1.0, c);
    rect(x0 + 18.0, y0 + 18.0, 1.0, 1.0, c);
}

fn draw_bullet(x: f32, y: f32, dir: Dir, from_player: bool) {
    let (outer, core) = if from_player {
        (rgb(248, 208, 64), rgb(255, 252, 230))
    } else {
        (rgb(216, 222, 238), rgb(255, 255, 255))
    };
    let (x, y) = (x.round(), y.round());
    if dir.is_horizontal() {
        rect(x - 3.0, y - 2.0, 6.0, 4.0, outer);
        rect(x - 1.0, y - 1.0, 3.0, 2.0, core);
    } else {
        rect(x - 2.0, y - 3.0, 4.0, 6.0, outer);
        rect(x - 1.0, y - 1.0, 2.0, 3.0, core);
    }
}

fn draw_effect(e: &Effect, sprites: &Sprites, fx: f32, fy: f32) {
    let p = e.progress();
    match e.kind {
        EffectKind::Explosion => {
            let frame = ((p * 4.0).floor() as usize).min(3);
            draw_sprite(
                &sprites.explosion[frame],
                fx + e.x,
                fy + e.y,
                &PAL_EXPLOSION,
                1.0,
            );
        }
        EffectKind::BigExplosion => {
            // Seven staggered puffs spread over the 48x48 area around the base.
            let puffs: [(f32, f32, f32); 7] = [
                (0.0, 0.0, 0.0),
                (-14.0, -8.0, 0.10),
                (12.0, -10.0, 0.16),
                (-10.0, 9.0, 0.24),
                (11.0, 10.0, 0.30),
                (0.0, -14.0, 0.36),
                (2.0, 12.0, 0.42),
            ];
            for &(ox, oy, delay) in &puffs {
                let lt = e.t - delay;
                if lt < 0.0 {
                    continue;
                }
                let local = (lt / 0.60).clamp(0.0, 1.0);
                if local >= 1.0 {
                    continue;
                }
                let frame = ((local * 4.0).floor() as usize).min(3);
                draw_sprite(
                    &sprites.explosion[frame],
                    fx + e.x + ox - 8.0,
                    fy + e.y + oy - 8.0,
                    &PAL_EXPLOSION,
                    1.0,
                );
            }
        }
        EffectKind::Spark => {
            draw_sprite(&sprites.spark, fx + e.x, fy + e.y, &PAL_SPARK, 1.0);
        }
        EffectKind::Popup(pts) => {
            let text = pts.to_string();
            let cx = (fx + e.x).round();
            let y = (fy + e.y - p * 10.0).max(fy + 1.0).round();
            draw_text_centered(cx + 1.0, y + 1.0, &text, 1.0, C_BLACK);
            draw_text_centered(cx, y, &text, 1.0, rgb(255, 248, 214));
        }
        EffectKind::LifePopup => {
            let cx = (fx + e.x).round();
            let y = (fy + e.y - 8.0 - p * 10.0).max(fy + 1.0).round();
            draw_text_centered(cx + 1.0, y + 1.0, "+1 LIFE", 1.0, C_BLACK);
            draw_text_centered(cx, y, "+1 LIFE", 1.0, rgb(150, 255, 160));
        }
        EffectKind::PowerDownPopup => {
            let cx = (fx + e.x).round();
            let y = (fy + e.y - 8.0 - p * 10.0).max(fy + 1.0).round();
            draw_text_centered(cx + 1.0, y + 1.0, "-1 POWER", 1.0, C_BLACK);
            draw_text_centered(cx, y, "-1 POWER", 1.0, rgb(255, 176, 96));
        }
    }
}

/// Draw the complete battlefield (terrain, tanks, shells, effects) at `(fx, fy)`.
pub fn draw_world(w: &World, sprites: &Sprites, fx: f32, fy: f32, time: f32) {
    // Pass 1: everything except foliage (trees/brush are drawn over tanks).
    let warn = w.shovel_t > 0.0 && w.shovel_t <= SHOVEL_WARN_TIME;
    let steel_phase = ((time * 8.0).floor() as u32).is_multiple_of(2);
    for (cy, row) in w.grid.cells.iter().enumerate() {
        for (cx, &cell) in row.iter().enumerate() {
            let x = fx + cx as f32 * CELL;
            let y = fy + cy as f32 * CELL;
            match cell {
                Cell::Empty | Cell::Base | Cell::Trees | Cell::Brush => {}
                Cell::Brick => draw_brick_cell(x, y),
                Cell::Steel => {
                    if warn && steel_phase && BASE_RING.contains(&(cx, cy)) {
                        draw_brick_cell(x, y);
                    } else {
                        draw_steel_cell(x, y);
                    }
                }
                Cell::Water => draw_water_cell(x, y, cx, cy, time),
                Cell::Ice => draw_ice_cell(x, y, cx, cy),
            }
        }
    }

    // Base eagle.
    if w.base_alive {
        draw_sprite(&sprites.base, fx + BASE_X, fy + BASE_Y, &PAL_BASE, 1.0);
    } else {
        draw_sprite(
            &sprites.base_dead,
            fx + BASE_X,
            fy + BASE_Y,
            &PAL_BASE_DEAD,
            1.0,
        );
    }

    // Enemy spawn flash.
    if let Some(p) = &w.spawner.pending {
        let (sx, sy) = SPAWN_POINTS[p.point];
        let white = ((p.t * 14.0).floor() as u32).is_multiple_of(2);
        let pal = if white {
            &PAL_FLASH_WHITE_SOLID
        } else {
            &PAL_FLASH_RED_SOLID
        };
        draw_sprite(&sprites.spawn_flash, fx + sx, fy + sy, pal, 1.0);
    }

    // Power-up.
    if let Some(p) = &w.powerup {
        let visible = p.t > 2.2 || ((p.t * 9.0).floor() as u32).is_multiple_of(2);
        if visible {
            draw_sprite(
                &sprites.powerups[p.kind as usize],
                fx + p.x,
                fy + p.y,
                &powerup_palette(p.kind),
                1.0,
            );
        }
    }

    // Player tank.
    if w.player.active() {
        let t = &w.player.tank;
        if w.player.shield_t > 0.0 {
            draw_shield(fx + t.x, fy + t.y, time);
        }
        let frame = if t.vel.abs() > 1.0 {
            ((t.anim / 5.0).floor() as usize) % 2
        } else {
            0
        };
        draw_sprite(
            &sprites.tank[frame][t.dir.index()],
            fx + t.x,
            fy + t.y,
            &tank_palette(TankKind::Player, 1, w.player.star),
            1.0,
        );
    }

    // Enemy tanks.
    for e in &w.enemies {
        let t = &e.tank;
        let frame = if t.vel.abs() > 1.0 {
            ((t.anim / 5.0).floor() as usize) % 2
        } else {
            0
        };
        let pal = if e.flashing {
            if e.flash_on() {
                PAL_FLASH_RED
            } else {
                PAL_FLASH_WHITE
            }
        } else {
            tank_palette(t.kind, t.hp, 0)
        };
        draw_sprite(
            &sprites.tank[frame][t.dir.index()],
            fx + t.x,
            fy + t.y,
            &pal,
            1.0,
        );
    }

    // Shells.
    for b in &w.bullets {
        draw_bullet(fx + b.x, fy + b.y, b.dir, b.from_player);
    }

    // Explosions, sparks, score popups.
    for e in &w.effects {
        draw_effect(e, sprites, fx, fy);
    }

    // Pass 2: foliage drawn over tanks (tanks hide under trees and brush).
    for (cy, row) in w.grid.cells.iter().enumerate() {
        for (cx, &cell) in row.iter().enumerate() {
            let (x, y) = (fx + cx as f32 * CELL, fy + cy as f32 * CELL);
            match cell {
                Cell::Trees => draw_trees_cell(x, y, cx, cy),
                Cell::Brush => draw_brush_cell(x, y, cx, cy),
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Frame, HUD, bottom strip
// ---------------------------------------------------------------------------

fn draw_frame() {
    rect(22.0, 25.0, 220.0, 220.0, C_FRAME_OUTER);
    rect(24.0, 27.0, 216.0, 216.0, C_FRAME_INNER);
    rect(FIELD_X, FIELD_Y, FIELD_W, FIELD_H, C_FIELD_BG);
}

fn draw_header() {
    draw_text_centered(
        240.0,
        9.0,
        "SUPER TANK CITY BATTLE",
        1.0,
        rgb(150, 170, 220),
    );
    rect(150.0, 12.0, 16.0, 1.0, rgb(64, 80, 136));
    rect(314.0, 12.0, 16.0, 1.0, rgb(64, 80, 136));
    rect(144.0, 12.0, 3.0, 1.0, rgb(64, 80, 136));
    rect(333.0, 12.0, 3.0, 1.0, rgb(64, 80, 136));
}

/// Compact effect chip for the two-column HUD timer grid (fits up to 8).
fn effect_bar(x: f32, y: f32, label: &str, frac: f32, color: Color) {
    draw_text(x, y, label, 1.0, C_TEXT_LABEL);
    let bx = x + 45.0;
    let bw = 42.0;
    rect(bx, y, bw, 7.0, rgb(26, 32, 58));
    let fill = (bw * frac.clamp(0.0, 1.0)).round();
    if fill > 0.0 {
        rect(bx, y, fill, 7.0, color);
    }
    frame_rect(bx, y, bw, 7.0, 1.0, C_PANEL_BORDER);
}

fn draw_hud(game: &Game, w: Option<&World>, sprites: &Sprites) {
    let (px, py) = (PANEL_X, PANEL_Y);
    rect(px, py, PANEL_W, PANEL_H, C_PANEL_BG);
    frame_rect(px, py, PANEL_W, PANEL_H, 1.0, C_PANEL_BORDER);

    // Stage number.
    draw_text(px + 10.0, py + 9.0, "STAGE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        px + PANEL_W - 10.0,
        py + 5.0,
        &format!("{:02}", game.stage + 1),
        2.0,
        C_TEXT,
    );
    rect(px + 10.0, py + 22.0, PANEL_W - 20.0, 1.0, C_PANEL_LINE);

    // Enemy roster icons: 20 mini tanks (5 x 4) at 2x scale.
    let roster = w.map(|w| w.spawner.roster);
    let killed = w
        .map(|w| (w.tally.total_count() as usize).min(ENEMIES_PER_STAGE))
        .unwrap_or(0);
    let remaining = ENEMIES_PER_STAGE - killed;
    draw_text(px + 10.0, py + 28.0, "ENEMY", 1.0, C_TEXT_LABEL);
    draw_text_right(
        px + PANEL_W - 10.0,
        py + 26.0,
        &format!("{remaining:02}"),
        2.0,
        C_TEXT,
    );
    if let Some(roster) = roster {
        for (i, &kind) in roster.iter().enumerate() {
            let col = i % 5;
            let row = i / 5;
            let x = px + 12.0 + col as f32 * 36.0;
            let y = py + 39.0 + row as f32 * 16.0;
            let pal = if i < killed {
                PAL_DEAD_ICON
            } else {
                tank_palette(kind, kind.max_hp(), 0)
            };
            draw_sprite(&sprites.mini_tank, x, y, &pal, 2.0);
        }
    }
    rect(px + 10.0, py + 107.0, PANEL_W - 20.0, 1.0, C_PANEL_LINE);

    // Lives. The counter flashes green for a moment after gaining a tank.
    draw_text(px + 10.0, py + 114.0, "LIVES", 1.0, C_TEXT_LABEL);
    let lives_color = match w {
        Some(w) if w.lives_flash_t > 0.0 => {
            if ((w.lives_flash_t * 10.0).floor() as u32).is_multiple_of(2) {
                rgb(140, 255, 150)
            } else {
                C_YELLOW
            }
        }
        _ => C_YELLOW,
    };
    draw_text_right(
        px + PANEL_W - 10.0,
        py + 110.0,
        &format!("x{}", game.lives),
        2.0,
        lives_color,
    );

    // Scores.
    draw_text(px + 10.0, py + 129.0, "SCORE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        px + PANEL_W - 10.0,
        py + 129.0,
        &format!("{:06}", game.score),
        1.0,
        C_TEXT,
    );
    draw_text(px + 10.0, py + 140.0, "HI-SCORE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        px + PANEL_W - 10.0,
        py + 140.0,
        &format!("{:06}", game.hi_score.max(game.score)),
        1.0,
        C_YELLOW,
    );
    rect(px + 10.0, py + 151.0, PANEL_W - 20.0, 1.0, C_PANEL_LINE);

    // Star pips (0..=MAX_STAR, i.e. six boxes for levels 0-5).
    draw_text(px + 10.0, py + 159.0, "STAR", 1.0, C_TEXT_LABEL);
    let star = w.map(|w| w.player.star as usize).unwrap_or(0);
    for i in 0..=MAX_STAR as usize {
        let bx = px + 52.0 + i as f32 * 16.0;
        let by = py + 156.0;
        if i < star {
            rect(bx, by, 11.0, 9.0, C_YELLOW);
            rect(bx + 2.0, by + 2.0, 7.0, 5.0, rgb(255, 240, 170));
        } else {
            frame_rect(bx, by, 11.0, 9.0, 1.0, C_PANEL_LINE);
        }
    }

    // Active temporary effects: compact two-column timer grid.
    if let Some(w) = w {
        let mut active: Vec<(&str, f32, Color)> = Vec::new();
        if w.freeze_t > 0.0 {
            active.push(("FREEZE", w.freeze_t / CLOCK_TIME, rgb(120, 208, 255)));
        }
        if w.shovel_t > 0.0 {
            active.push(("SHOVEL", w.shovel_t / SHOVEL_TIME, C_YELLOW));
        }
        if w.player.shield_t > 0.0 && w.player.active() {
            active.push((
                "SHIELD",
                (w.player.shield_t / HELMET_TIME).min(1.0),
                rgb(120, 232, 160),
            ));
        }
        if w.destroy_t > 0.0 {
            active.push(("DESTROY", w.destroy_t / DESTROY_TIME, C_ORANGE));
        }
        if w.split_t > 0.0 {
            active.push(("SPLIT", w.split_t / SPLIT_TIME, C_YELLOW));
        }
        if w.speed_t > 0.0 {
            active.push(("SPEED", w.speed_t / SPEED_TIME, C_CYAN));
        }
        if w.double_t > 0.0 {
            active.push(("DOUBLE", w.double_t / DOUBLE_TIME, rgb(232, 120, 248)));
        }
        for (i, &(label, frac, color)) in active.iter().take(8).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            effect_bar(
                px + 8.0 + col * 97.0,
                py + 169.0 + row * 10.0,
                label,
                frac,
                color,
            );
        }
    }
}

fn draw_bottom_strip(game: &Game) {
    let y = 252.0;
    if let Some(w) = &game.world {
        if let Some((kind, _)) = w.pickup_msg {
            draw_text_centered(
                240.0,
                y,
                &format!("POWER-UP: {}!", kind.name()),
                1.0,
                C_YELLOW,
            );
            return;
        }
    }
    draw_text_centered(
        240.0,
        y,
        "ARROWS/WASD: MOVE   SPACE/J: FIRE   P: PAUSE   F11: FULLSCREEN",
        1.0,
        C_TEXT_DIM,
    );
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

fn draw_pause_overlay(game: &Game, time: f32) {
    draw_rectangle(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, rgba(0, 0, 6, 0.6));
    let (bx, by, bw, bh) = (130.0, 58.0, 220.0, 146.0);
    rect(bx, by, bw, bh, rgb(12, 16, 34));
    frame_rect(bx, by, bw, bh, 2.0, C_FRAME_OUTER);
    draw_text_centered_shadow(240.0, 68.0, "PAUSED", 3.0, C_YELLOW, rgb(96, 32, 12), 3.0);
    rect(150.0, 95.0, 180.0, 1.0, C_PANEL_LINE);

    let blink = ((time * 2.4).floor() as u32).is_multiple_of(2);
    for (i, item) in PauseItem::ALL.iter().enumerate() {
        let y = 104.0 + i as f32 * 21.0;
        let selected = *item == game.pause_item;
        let color = if selected { C_YELLOW } else { C_TEXT };
        draw_text_centered(240.0, y, item.label(), 2.0, color);
        if selected && blink {
            let w = text_width(item.label(), 2.0);
            draw_text((240.0 - w * 0.5 - 16.0).round(), y, ">", 2.0, C_YELLOW);
        }
    }

    draw_text_centered(240.0, 168.0, game.pause_item.hint(), 1.0, C_TEXT_LABEL);
    draw_text_centered(240.0, 181.0, "UP/DOWN: SELECT   ENTER: OK", 1.0, C_TEXT_DIM);
    draw_text_centered(240.0, 191.0, "P / ESC: RESUME", 1.0, C_TEXT_DIM);
}

fn draw_gameover_overlay(game: &Game, time: f32) {
    draw_rectangle(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, rgba(0, 0, 6, 0.55));
    let (bx, by, bw, bh) = (110.0, 86.0, 260.0, 98.0);
    rect(bx, by, bw, bh, rgb(12, 16, 34));
    frame_rect(bx, by, bw, bh, 2.0, C_FRAME_OUTER);
    draw_text_centered_shadow(
        240.0,
        98.0,
        "GAME OVER",
        3.0,
        rgb(248, 88, 64),
        rgb(60, 12, 8),
        3.0,
    );
    let reason = match game.world.as_ref().and_then(|w| w.outcome) {
        Some(Outcome::BaseDestroyed) => "BASE DESTROYED",
        Some(Outcome::OutOfLives) => "OUT OF LIVES",
        _ => "",
    };
    draw_text_centered(240.0, 130.0, reason, 1.0, C_TEXT);
    draw_text_centered(
        240.0,
        144.0,
        &format!("SCORE {:06}   HI-SCORE {:06}", game.score, game.hi_score),
        1.0,
        C_YELLOW,
    );
    if game.timer > GAME_OVER_MIN_TIME && ((time * 2.2).floor() as u32).is_multiple_of(2) {
        draw_text_centered(240.0, 164.0, "PRESS ENTER", 1.0, C_WHITE);
    }
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

fn draw_title(game: &Game, sprites: &Sprites, time: f32) {
    // Subtle starfield.
    for i in 0..70usize {
        let x = ((i * 97 + 13) % 460 + 10) as f32;
        let y = ((i * 53 + 7) % 250 + 8) as f32;
        if i % 5 == 0 {
            rect(x, y, 2.0, 2.0, rgb(28, 36, 70));
        } else {
            rect(x, y, 1.0, 1.0, rgb(22, 28, 56));
        }
    }

    // Logo.
    draw_text_centered_shadow(
        240.0,
        28.0,
        "SUPER TANK",
        4.0,
        C_YELLOW,
        rgb(120, 40, 16),
        4.0,
    );
    draw_text_centered_shadow(
        240.0,
        64.0,
        "CITY BATTLE",
        4.0,
        rgb(240, 244, 252),
        rgb(40, 60, 120),
        4.0,
    );
    rect(140.0, 95.0, 200.0, 2.0, rgb(70, 86, 140));

    // Tank line-up.
    let kinds = [
        TankKind::Player,
        TankKind::Basic,
        TankKind::Fast,
        TankKind::Power,
        TankKind::Armor,
    ];
    let frame = ((time * 5.0).floor() as usize) % 2;
    for (i, &kind) in kinds.iter().enumerate() {
        let x = 144.0 + i as f32 * 40.0;
        let pal = tank_palette(kind, kind.max_hp(), 3);
        draw_sprite(&sprites.tank[frame][Dir::Up.index()], x, 106.0, &pal, 2.0);
    }

    // Menu.
    let blink = ((time * 2.4).floor() as u32).is_multiple_of(2);
    let menu = "1 PLAYER";
    let mw = text_width(menu, 2.0);
    draw_text_centered(240.0, 156.0, menu, 2.0, C_TEXT);
    if blink {
        draw_text((240.0 - mw * 0.5 - 18.0).round(), 156.0, ">", 2.0, C_YELLOW);
    }
    draw_text_centered(
        240.0,
        180.0,
        &format!("HI-SCORE  {:06}", game.hi_score),
        1.0,
        C_YELLOW,
    );

    // Controls box.
    rect(120.0, 196.0, 240.0, 52.0, rgb(12, 16, 34));
    frame_rect(120.0, 196.0, 240.0, 52.0, 1.0, C_PANEL_BORDER);
    draw_text_centered(240.0, 202.0, "ARROWS / WASD - MOVE", 1.0, C_TEXT_DIM);
    draw_text_centered(240.0, 211.0, "SPACE / J - FIRE", 1.0, C_TEXT_DIM);
    draw_text_centered(240.0, 220.0, "P / ESC - PAUSE", 1.0, C_TEXT_DIM);
    draw_text_centered(
        240.0,
        229.0,
        "F11 - FULLSCREEN    ENTER - START",
        1.0,
        C_TEXT_DIM,
    );

    draw_text_centered(
        240.0,
        256.0,
        "35 STAGES - DEFEND THE BASE - ORIGINAL REMAKE",
        1.0,
        rgb(92, 106, 150),
    );
}

fn draw_stage_intro(game: &Game, sprites: &Sprites, time: f32) {
    frame_rect(24.0, 27.0, 432.0, 216.0, 1.0, rgb(40, 52, 96));
    let label = format!("STAGE {:02}", game.stage + 1);
    draw_text_centered_shadow(240.0, 86.0, &label, 4.0, C_TEXT, rgb(40, 60, 120), 4.0);
    draw_text_centered(
        240.0,
        134.0,
        &format!("STAGE {} OF {}", game.stage + 1, STAGE_COUNT),
        1.0,
        C_TEXT_DIM,
    );

    if let Some(w) = &game.world {
        // Roster preview: two rows of ten mini tanks, bonus carriers blinking red.
        let x0 = 240.0 - (9.0 * 22.0 + 16.0) * 0.5;
        for (i, &kind) in w.spawner.roster.iter().enumerate() {
            let col = i % 10;
            let row = i / 10;
            let x = x0 + col as f32 * 22.0;
            let y = 158.0 + row as f32 * 20.0;
            let pal = if BONUS_INDICES.contains(&i) {
                if ((time * 7.0).floor() as u32 + i as u32).is_multiple_of(2) {
                    PAL_FLASH_RED
                } else {
                    PAL_FLASH_WHITE
                }
            } else {
                tank_palette(kind, kind.max_hp(), 0)
            };
            draw_sprite(&sprites.mini_tank, x, y, &pal, 2.0);
        }
    }
    let blink = ((time * 2.5).floor() as u32).is_multiple_of(2);
    if blink {
        draw_text_centered(240.0, 210.0, "GET READY!", 2.0, C_YELLOW);
    }
}

fn draw_stage_clear(game: &Game, time: f32) {
    let (bx, by, bw, bh) = (104.0, 24.0, 272.0, 222.0);
    rect(bx, by, bw, bh, rgb(12, 16, 34));
    frame_rect(bx, by, bw, bh, 2.0, C_FRAME_OUTER);
    let title = format!("STAGE {:02} CLEAR", game.stage + 1);
    draw_text_centered_shadow(240.0, 38.0, &title, 2.0, C_YELLOW, rgb(120, 40, 16), 2.0);
    rect(bx + 16.0, 60.0, bw - 32.0, 1.0, C_PANEL_LINE);

    draw_text(bx + 24.0, 68.0, "ENEMY", 1.0, C_TEXT_DIM);
    draw_text_right(244.0, 68.0, "HIT", 1.0, C_TEXT_DIM);
    draw_text_right(bx + bw - 24.0, 68.0, "POINTS", 1.0, C_TEXT_DIM);

    let rows = [
        (TankKind::Basic, "BASIC", C_SILVER),
        (TankKind::Fast, "FAST", C_CYAN),
        (TankKind::Power, "POWER", C_ORANGE),
        (TankKind::Armor, "ARMOR", C_GREEN),
    ];
    for (i, (kind, name, color)) in rows.iter().enumerate() {
        let y = 83.0 + i as f32 * 13.0;
        draw_text(bx + 24.0, y, name, 1.0, *color);
        draw_text_right(
            244.0,
            y,
            &format!("x{}", game.tally.count(*kind)),
            1.0,
            C_TEXT,
        );
        draw_text_right(
            bx + bw - 24.0,
            y,
            &format!("{}", game.tally.points(*kind)),
            1.0,
            C_TEXT,
        );
    }
    rect(bx + 16.0, 138.0, bw - 32.0, 1.0, C_PANEL_LINE);

    draw_text(bx + 24.0, 148.0, "STAGE SCORE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        bx + bw - 24.0,
        148.0,
        &format!("{}", game.tally.total_points()),
        1.0,
        C_TEXT,
    );
    draw_text(bx + 24.0, 163.0, "TOTAL SCORE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        bx + bw - 24.0,
        159.0,
        &format!("{:06}", game.score),
        2.0,
        C_YELLOW,
    );
    draw_text(bx + 24.0, 179.0, "HI-SCORE", 1.0, C_TEXT_LABEL);
    draw_text_right(
        bx + bw - 24.0,
        179.0,
        &format!("{:06}", game.hi_score),
        1.0,
        C_TEXT,
    );

    if game.new_hi_score && ((time * 3.0).floor() as u32).is_multiple_of(2) {
        draw_text_centered(240.0, 194.0, "NEW HI-SCORE!", 1.0, C_RED);
    }
    if game.timer > STAGE_CLEAR_MIN_TIME && ((time * 2.2).floor() as u32).is_multiple_of(2) {
        draw_text_centered(240.0, 216.0, "PRESS ENTER", 1.0, C_WHITE);
    }
}

fn draw_victory(game: &Game, sprites: &Sprites, time: f32) {
    frame_rect(20.0, 20.0, 440.0, 230.0, 1.0, rgb(52, 66, 116));
    draw_text_centered_shadow(
        240.0,
        40.0,
        "CONGRATULATIONS!",
        3.0,
        C_YELLOW,
        rgb(120, 40, 16),
        3.0,
    );
    draw_text_centered(240.0, 82.0, "ALL 35 STAGES CLEARED", 1.0, C_TEXT);
    draw_text_centered(240.0, 100.0, "THE CITY IS SAFE!", 2.0, C_CYAN);
    draw_text_centered(
        240.0,
        134.0,
        &format!("FINAL SCORE {:06}", game.score),
        2.0,
        C_TEXT,
    );
    draw_text_centered(
        240.0,
        158.0,
        &format!("HI-SCORE {:06}", game.hi_score),
        1.0,
        C_YELLOW,
    );

    let kinds = [
        TankKind::Player,
        TankKind::Basic,
        TankKind::Fast,
        TankKind::Power,
        TankKind::Armor,
    ];
    let dirs = [Dir::Up, Dir::Up, Dir::Up, Dir::Up, Dir::Up];
    let frame = ((time * 6.0).floor() as usize) % 2;
    for (i, &kind) in kinds.iter().enumerate() {
        let x = 144.0 + i as f32 * 40.0;
        let pal = tank_palette(kind, kind.max_hp(), 3);
        draw_sprite(&sprites.tank[frame][dirs[i].index()], x, 178.0, &pal, 2.0);
    }
    if ((time * 2.2).floor() as u32).is_multiple_of(2) {
        draw_text_centered(240.0, 226.0, "PRESS ENTER", 1.0, C_WHITE);
    }
}

/// Entry point: draw the current screen in virtual-canvas coordinates.
pub fn draw(game: &Game, sprites: &Sprites, time: f32) {
    match game.screen {
        Screen::Title => draw_title(game, sprites, time),
        Screen::StageIntro => draw_stage_intro(game, sprites, time),
        Screen::StageClear => draw_stage_clear(game, time),
        Screen::Victory => draw_victory(game, sprites, time),
        Screen::Playing | Screen::Paused | Screen::GameOver => {
            draw_header();
            draw_frame();
            if let Some(w) = &game.world {
                draw_world(w, sprites, FIELD_X, FIELD_Y, time);
            }
            draw_hud(game, game.world.as_ref(), sprites);
            draw_bottom_strip(game);
            match game.screen {
                Screen::Paused => draw_pause_overlay(game, time),
                Screen::GameOver => draw_gameover_overlay(game, time),
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sprite sheet inspector (`--scene sprites`)
// ---------------------------------------------------------------------------

pub fn draw_sprite_sheet(sprites: &Sprites, time: f32) {
    rect(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, rgb(22, 26, 46));
    let pals = [
        PAL_PLAYER,
        PAL_BASIC,
        PAL_FAST,
        PAL_POWER,
        PAL_ARMOR_4,
        PAL_ARMOR_1,
        PAL_FLASH_RED,
        PAL_FLASH_WHITE,
    ];
    for (p, pal) in pals.iter().enumerate() {
        let col = p / 4;
        let row = p % 4;
        let x0 = 8.0 + col as f32 * 158.0;
        let y0 = 8.0 + row as f32 * 42.0;
        for (d, spr) in sprites.tank[0].iter().enumerate() {
            draw_sprite(spr, x0 + d as f32 * 37.0, y0, pal, 2.0);
        }
        draw_text(x0 + 150.0, y0, &format!("{}", p + 1), 1.0, C_TEXT_DIM);
    }
    // Right column: base, dead base, spawn flash, explosion frames, power-ups, spark, mini tanks.
    draw_sprite(&sprites.base, 326.0, 8.0, &PAL_BASE, 2.0);
    draw_sprite(&sprites.base_dead, 366.0, 8.0, &PAL_BASE_DEAD, 2.0);
    let flash_on = ((time * 7.0).floor() as u32).is_multiple_of(2);
    draw_sprite(
        &sprites.spawn_flash,
        406.0,
        8.0,
        if flash_on {
            &PAL_FLASH_WHITE_SOLID
        } else {
            &PAL_FLASH_RED_SOLID
        },
        2.0,
    );
    for (i, ex) in sprites.explosion.iter().enumerate() {
        draw_sprite(ex, 326.0 + i as f32 * 36.0, 46.0, &PAL_EXPLOSION, 2.0);
    }
    for (i, kind) in PowerUpKind::ALL.iter().enumerate() {
        let x = 326.0 + (i % 4) as f32 * 32.0;
        let y = 84.0 + (i / 4) as f32 * 32.0;
        draw_sprite(
            &sprites.powerups[*kind as usize],
            x,
            y,
            &powerup_palette(*kind),
            2.0,
        );
    }
    draw_sprite(&sprites.spark, 424.0, 150.0, &PAL_SPARK, 2.0);
    let kinds = [
        TankKind::Basic,
        TankKind::Fast,
        TankKind::Power,
        TankKind::Armor,
    ];
    for (i, &kind) in kinds.iter().enumerate() {
        draw_sprite(
            &sprites.mini_tank,
            326.0 + i as f32 * 26.0,
            214.0,
            &tank_palette(kind, kind.max_hp(), 0),
            2.0,
        );
    }
    draw_sprite(&sprites.mini_tank, 440.0, 214.0, &PAL_DEAD_ICON, 2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_is_well_formed() {
        for (ch, rows) in FONT_DATA {
            assert_eq!(rows.len(), 7, "glyph {ch} must have 7 rows");
            for row in rows {
                assert_eq!(row.len(), 5, "glyph {ch} row must be 5 wide");
            }
        }
        for ch in "ABCXYZ0123456789 .,:-!?/+=()<>".chars() {
            assert!(glyph_rows(ch).is_some(), "missing glyph for {ch}");
        }
    }

    #[test]
    fn text_width_matches_advance() {
        assert_eq!(text_width("", 1.0), 0.0);
        assert_eq!(text_width("A", 1.0), 5.0);
        assert_eq!(text_width("AB", 1.0), 11.0);
        assert_eq!(text_width("AB", 2.0), 22.0);
    }

    #[test]
    fn camera_maps_canvas_top_left_to_ndc_top_left() {
        use macroquad::camera::Camera;
        let cam = camera_for((100, 50, 1920, 1080));
        assert_eq!(cam.viewport, Some((100, 50, 1920, 1080)));
        assert!(
            cam.zoom.x > 0.0 && cam.zoom.y > 0.0,
            "zoom must be positive; Camera2D flips y for on-screen cameras"
        );
        let m = cam.matrix();
        // Virtual top-left (0,0) must land on NDC (-1, +1) = top-left of the screen.
        let tl = m * Vec4::new(0.0, 0.0, 0.0, 1.0);
        assert!((tl.x + 1.0).abs() < 1e-5, "left edge: {tl:?}");
        assert!(
            (tl.y - 1.0).abs() < 1e-5,
            "top edge (y-down on screen): {tl:?}"
        );
        // Virtual bottom-right (480,270) must land on NDC (+1, -1).
        let br = m * Vec4::new(VIRTUAL_W, VIRTUAL_H, 0.0, 1.0);
        assert!(
            (br.x - 1.0).abs() < 1e-5 && (br.y + 1.0).abs() < 1e-5,
            "bottom-right: {br:?}"
        );
        // A lower-on-screen point (larger virtual y) must map to a smaller NDC y.
        let low = m * Vec4::new(0.0, 100.0, 0.0, 1.0);
        let high = m * Vec4::new(0.0, 10.0, 0.0, 1.0);
        assert!(
            low.y < high.y,
            "virtual y must increase downwards: low={low:?} high={high:?}"
        );
    }

    #[test]
    fn flip_rows_vertical_reverses_row_order() {
        // 2x3 image (width 2, height 3), one byte per pixel for brevity in a 4-byte RGBA layout
        let mut img = vec![
            1, 1, 1, 1, 1, 1, 1, 1, // row 0
            2, 2, 2, 2, 2, 2, 2, 2, // row 1
            3, 3, 3, 3, 3, 3, 3, 3, // row 2
        ];
        flip_rows_vertical(&mut img, 2, 3);
        assert_eq!(&img[0..8], &[3u8; 8]);
        assert_eq!(&img[8..16], &[2u8; 8]);
        assert_eq!(&img[16..24], &[1u8; 8]);
    }

    #[test]
    fn viewport_scales_in_integer_steps_to_1080p() {
        assert_eq!(viewport_for(1920.0, 1080.0), (0, 0, 1920, 1080));
        assert_eq!(viewport_for(3840.0, 2160.0), (0, 0, 3840, 2160));
        assert_eq!(viewport_for(1440.0, 900.0), (0, 45, 1440, 810)); // 16:10 -> 3x with bars
        assert_eq!(viewport_for(960.0, 540.0), (0, 0, 960, 540));
        assert_eq!(viewport_for(800.0, 600.0), (160, 165, 480, 270));
        // 2560x1440 -> 5x = 2400x1350 centred
        let (x, y, w, h) = viewport_for(2560.0, 1440.0);
        assert_eq!((w, h), (2400, 1350));
        assert_eq!((x, y), (80, 45));
    }
}
