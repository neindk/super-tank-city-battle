// On Windows release builds, hide the extra console window: the game is a GUI app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Super Tank City Battle — native entry point for macOS, Windows and Linux (Macroquad).
//!
//! Runs the simulation at a fixed 60 Hz and renders on a 480x270 virtual
//! canvas integer-scaled to the window (4x = 1920x1080 on a Full HD display,
//! 8x on a 4K/Retina backing store).
//!
//! Optional CLI flags (mostly for development / screenshots):
//!   --windowed           start in a window instead of borderless fullscreen
//!   --fullscreen         force borderless fullscreen (also with --shot)
//!   --mute               disable sound effects
//!   --scene <name>       title | intro | play | paused | clear | gameover | victory | sprites
//!   --stage <1-35>       stage for intro/play/paused/clear/gameover scenes
//!   --warmup <ticks>     pre-simulate gameplay (for `play`-like scenes)
//!   --demo               feed scripted input during warmup
//!   --shot <file.png>    save a screenshot after --frames frames and exit
//!   --frames <n>         frames to render before the screenshot (default 3)

use std::collections::HashMap;

use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};
use macroquad::prelude::*;
use macroquad::window::{request_new_screen_size, set_fullscreen};

use super_tank::audio::{self, Sfx, ALL_SFX};
use super_tank::game::{FrameInput, Game, Screen};
use super_tank::grid::Dir;
use super_tank::render;
use super_tank::score;
use super_tank::sprites::Sprites;
use super_tank::world::{PlayerInput, Tally};
use super_tank::TICK;

/// Logical size of the windowed mode (960x540 -> exactly 4x on a Retina screen).
const WINDOWED_W: f32 = 960.0;
const WINDOWED_H: f32 = 540.0;

#[derive(Clone, Debug)]
struct Args {
    windowed: bool,
    fullscreen: bool,
    mute: bool,
    shot: Option<String>,
    frames: u32,
    scene: String,
    stage: usize,
    warmup: u32,
    demo: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            windowed: false,
            fullscreen: false,
            mute: false,
            shot: None,
            frames: 3,
            scene: "title".to_owned(),
            stage: 1,
            warmup: 0,
            demo: false,
        }
    }
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--windowed" => a.windowed = true,
            "--fullscreen" => a.fullscreen = true,
            "--mute" => a.mute = true,
            "--demo" => a.demo = true,
            "--shot" => a.shot = it.next(),
            "--frames" => a.frames = it.next().and_then(|v| v.parse().ok()).unwrap_or(3),
            "--scene" => a.scene = it.next().unwrap_or_else(|| "title".into()),
            "--stage" => {
                a.stage = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1)
                    .clamp(1, 35)
            }
            "--warmup" => a.warmup = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            other => eprintln!("ignoring unknown argument: {other}"),
        }
    }
    a
}

fn window_conf() -> Conf {
    let args = parse_args();
    let windowed = windowed_mode(&args);
    Conf {
        window_title: "Super Tank City Battle".to_owned(),
        window_width: if windowed { WINDOWED_W as i32 } else { 1920 },
        window_height: if windowed { WINDOWED_H as i32 } else { 1080 },
        high_dpi: true,
        fullscreen: !windowed,
        window_resizable: true,
        sample_count: 0,
        ..Default::default()
    }
}

/// Scripted attract-mode input for deterministic warmup screenshots.
fn demo_input(tick: u32) -> FrameInput {
    // Attract-mode loop: weave around the middle of the field while firing.
    // Never drives down into the base row, so the fort stays out of the line of fire.
    let dirs = [
        Dir::Up,
        Dir::Up,
        Dir::Right,
        Dir::Up,
        Dir::Left,
        Dir::Down,
        Dir::Left,
        Dir::Up,
        Dir::Right,
        Dir::Right,
    ];
    let dir = dirs[((tick / 42) % dirs.len() as u32) as usize];
    FrameInput {
        player: PlayerInput {
            dir: Some(dir),
            fire: true,
        },
        ..Default::default()
    }
}

/// True when the window should start windowed rather than borderless fullscreen.
fn windowed_mode(args: &Args) -> bool {
    args.windowed || (args.shot.is_some() && !args.fullscreen)
}

fn setup_scene(game: &mut Game, args: &Args) {
    let stage = args.stage.saturating_sub(1);
    match args.scene.as_str() {
        "title" => {}
        "intro" => game.debug_start_stage(stage),
        "play" | "paused" | "gameover" => {
            game.debug_start_stage(stage);
            game.debug_skip_intro();
            for tick in 0..args.warmup {
                let input = if args.demo {
                    demo_input(tick)
                } else {
                    FrameInput::default()
                };
                game.update(TICK, &input);
                game.events.clear();
            }
            match args.scene.as_str() {
                "paused" => {
                    game.screen = Screen::Paused;
                    game.timer = 0.0;
                }
                "gameover" => game.debug_force_game_over(),
                _ => {}
            }
        }
        "clear" => {
            let tally = Tally {
                basic: 11,
                fast: 4,
                power: 3,
                armor: 2,
            };
            game.debug_force_stage_clear(tally, stage);
        }
        "victory" => game.debug_force_victory(),
        "sprites" => {}
        other => eprintln!("unknown scene '{other}', showing title"),
    }
}

fn save_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let p = std::path::Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let file = std::fs::File::create(p).expect("failed to create screenshot file");
    let writer = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(writer, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wtr = enc.write_header().expect("failed to write png header");
    wtr.write_image_data(rgba)
        .expect("failed to write png data");
}

#[macroquad::main(window_conf)]
async fn main() {
    let args = parse_args();
    let sprites = Sprites::new();
    let hi_path = score::default_highscore_path();
    let hi = score::load_highscore(&hi_path);
    let mut game = Game::new(hi, hi_path);
    setup_scene(&mut game, &args);
    game.events.clear();

    // Synthesize and upload all sound effects (skipped when muted or capturing).
    let mut sounds: HashMap<Sfx, Sound> = HashMap::new();
    let mut muted = args.mute || args.shot.is_some();
    let mut audio_ready = false;
    if !muted {
        let mut ok = true;
        for sfx in ALL_SFX {
            let wav = audio::synth(sfx);
            match load_sound_from_bytes(&wav).await {
                Ok(s) => {
                    sounds.insert(sfx, s);
                }
                Err(err) => {
                    eprintln!("audio unavailable ({err}); running muted");
                    ok = false;
                    break;
                }
            }
        }
        audio_ready = ok;
        if !ok {
            muted = true;
        }
    }

    let mut fullscreen = !windowed_mode(&args);
    let mut held_dir: Option<Dir> = None;
    let mut accumulator = 0.0f32;
    let mut last_time = get_time() as f32;
    let mut anim_time = 0.62f32;
    let mut frame_count: u32 = 0;

    loop {
        let now = get_time() as f32;
        let dt = (now - last_time).clamp(0.0, 0.1);
        last_time = now;
        anim_time += dt;

        // Global keys: fullscreen toggle and mute.
        if args.shot.is_none() {
            if is_key_pressed(KeyCode::F11) {
                fullscreen = !fullscreen;
                set_fullscreen(fullscreen);
                if !fullscreen {
                    // Returning from fullscreen: shrink back to the compact
                    // 960x540 logical window (4x pixel-perfect on Retina).
                    request_new_screen_size(WINDOWED_W, WINDOWED_H);
                }
            }
            if is_key_pressed(KeyCode::M) && audio_ready {
                muted = !muted;
            }
            if game.screen == Screen::Title && is_key_pressed(KeyCode::Escape) {
                break;
            }
        }

        // Build this frame's input.
        let mut frame = FrameInput::default();
        if args.shot.is_none() {
            let up = is_key_down(KeyCode::Up) || is_key_down(KeyCode::W);
            let down = is_key_down(KeyCode::Down) || is_key_down(KeyCode::S);
            let left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
            let right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
            if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                held_dir = Some(Dir::Up);
            }
            if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                held_dir = Some(Dir::Down);
            }
            if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                held_dir = Some(Dir::Left);
            }
            if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                held_dir = Some(Dir::Right);
            }
            let still_held = match held_dir {
                Some(Dir::Up) => up,
                Some(Dir::Down) => down,
                Some(Dir::Left) => left,
                Some(Dir::Right) => right,
                None => false,
            };
            if !still_held {
                held_dir = if up {
                    Some(Dir::Up)
                } else if down {
                    Some(Dir::Down)
                } else if left {
                    Some(Dir::Left)
                } else if right {
                    Some(Dir::Right)
                } else {
                    None
                };
            }
            let fire =
                is_key_down(KeyCode::Space) || is_key_down(KeyCode::J) || is_key_down(KeyCode::Z);
            frame.player = PlayerInput {
                dir: held_dir,
                fire,
            };
            frame.confirm = is_key_pressed(KeyCode::Enter)
                || is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::J);
            frame.pause = is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape);
        }

        // Fixed 60 Hz simulation, decoupled from rendering.
        accumulator += dt;
        let mut steps = 0;
        while accumulator >= TICK && steps < 5 {
            game.update(TICK, &frame);
            frame.confirm = false;
            frame.pause = false;
            accumulator -= TICK;
            steps += 1;
        }
        if steps == 5 {
            accumulator = 0.0;
        }

        // Play queued sound effects.
        for ev in game.events.drain(..) {
            if muted {
                continue;
            }
            if let Some(s) = sounds.get(&ev) {
                play_sound(
                    s,
                    PlaySoundParams {
                        looped: false,
                        volume: 0.5,
                    },
                );
            }
        }

        // Render the virtual canvas, integer-scaled and centred.
        let (sw, sh) = (screen_width(), screen_height());
        let vp = render::viewport_for(sw, sh);
        let camera = render::camera_for(vp);
        clear_background(render::C_BG);
        set_camera(&camera);
        if args.scene == "sprites" {
            render::draw_sprite_sheet(&sprites, anim_time);
        } else {
            render::draw(&game, &sprites, anim_time);
        }
        set_default_camera();

        // Screenshot capture mode.
        frame_count += 1;
        if let Some(path) = &args.shot {
            if frame_count >= args.frames.max(1) {
                let img = get_screen_data();
                let (w, h) = (img.width as usize, img.height as usize);
                // get_screen_data() reads the GL framebuffer bottom-up; flip it
                // so the PNG matches what is presented on screen.
                let mut rgba = img.bytes;
                render::flip_rows_vertical(&mut rgba, w, h);
                save_png(path, w as u32, h as u32, &rgba);
                println!(
                    "saved {path} ({}x{}, viewport {:?})",
                    img.width, img.height, vp
                );
                break;
            }
        }

        next_frame().await;
    }
}
