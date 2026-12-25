# Super Tank City Battle

A Battle City–inspired top-down tank arcade game for **macOS and Windows**, written in pure Rust
with [Macroquad](https://macroquad.rs). Defend the eagle at the bottom of the field from 20 enemy
tanks per stage across 35 original stages — solo, with a keyboard, in crisp pixel-perfect Full HD.

**Vibe coded** · original *Battle City* by [Namco / Bandai Namco Entertainment](https://www.bandainamcoent.com/)

![Title screen](docs/screenshots/title.png)
![Gameplay](docs/screenshots/gameplay.png)

| Forest (tanks hide under trees) | Water & steel | Stage clear tally |
|---|---|---|
| ![Forest stage](docs/screenshots/forest.png) | ![Water stage](docs/screenshots/water.png) | ![Stage clear](docs/screenshots/stage_clear.png) |

## Highlights

- **35 original stages** — brick, steel, water, trees, brush and ice on a 13×13 tile battlefield
  (26×26 destructible 8 px sub-cells, so brick walls crumble piece by piece).
- **Four enemy classes** — Basic, Fast, Power and Armor (4 hits, changes colour as it wears down),
  with spawn-flash warnings and flashing bonus carriers.
- **Eleven power-ups** from flashing carriers: Star (up to 5★: faster shells at 1★ → twin shells at
  2★ → steel-breaking shells at 3★ → triple shells at 4★ → ultra-fast shells at 5★; each star
  level also absorbs one enemy hit), Grenade (clears the field), Helmet (shield), Shovel (turns
  the base wall to steel), **Life Up** (tank icon: +1 tank for the stage, with a `+1 LIFE` popup
  and HUD counter flash), Clock (freezes enemies), **Destroy** (10 s steel-breaking shells),
  **Split** (10 s shells split left/right or up/down on wall impact), **Speed** (+50% tank speed
  for 10 s), **Repair** (restores the eagle's brick wall) and **Double** (10 s double shell damage).
- **Full game flow** — title, stage intro with enemy roster preview, play, pause, stage-clear
  tally, game over and a victory screen, plus a persistent high score.
- **Pixel-perfect FHD** — everything renders on a 480×270 virtual canvas that integer-scales to
  exactly **1920×1080 (4×)**. The game opens by default in a 1920×1080 window (F11 toggles
  borderless fullscreen; 8× on 4K/HiDPI displays) and letterboxes cleanly on 16:10 displays.
  No blur, no shimmer, no assets to download.
- **Zero binary assets** — sprites are palette-indexed bitmaps defined in code, the 5×7 bitmap
  font is built in, and every sound effect is synthesised to WAV bytes at startup.
- **Deterministic 60 Hz simulation** — fixed timestep, seeded RNG and rendering-free game logic
  covered by unit tests and a 35-stage smoke test.

## Requirements

- **macOS** 11+ (Apple Silicon or Intel) or **Windows** 10/11 (64-bit)
- Rust toolchain via [rustup](https://rustup.rs) (developed with `rustc 1.100`; any recent stable
  should work). On Windows, rustup's installer offers to set up the Visual Studio C++ Build Tools
  when they are missing.

No system libraries, Xcode project or asset pipeline are needed — Macroquad uses native graphics
(Metal on macOS, OpenGL on Windows).

## Run

```sh
# Play (opens in a 1920x1080 window: 4x pixel-perfect FHD)
cargo run --release

# Start in borderless fullscreen instead
cargo run --release -- --fullscreen
```

> When launching through Cargo, note the `--` separator: flags after it go to the game.
> With a prebuilt binary you can pass the flag directly:
> `./dist/SuperTankCityBattle-macos-universal --fullscreen`

Prebuilt binaries are produced by `./scripts/build-all.sh` (and by CI) into `dist/`:

- `dist/SuperTankCityBattle-macos-universal` (+ `.zip`) — runs on Apple Silicon and Intel Macs
- `dist/SuperTankCityBattle-windows-x86_64.exe` (+ `.zip`) — Windows 10/11 64-bit

To build just for the current machine: `cargo build --release`, then run
`./target/release/super-tank-city-battle` (macOS/Linux) or
`target\release\super-tank-city-battle.exe` (Windows).

## Controls

| Action | Keys |
|---|---|
| Move (4 directions) | Arrow keys or `W` `A` `S` `D` |
| Fire | `Space`, `J` or `Z` (hold to auto-repeat when a shell slot is free) |
| Start / confirm / continue | `Enter`, `Space` or `J` |
| Pause menu (Resume / End Game / Quit Game) | `P` or `Esc`; navigate with `Up`/`Down`, confirm with `Enter`/`Space`, or `P`/`Esc` to resume |
| Toggle fullscreen ↔ 1920×1080 window | `F11` |
| Mute / unmute | `M` |
| Quit from title screen | `Esc` |

## How to play

- **Goal:** destroy all 20 enemies in a stage; if a power-up is still on the field when the last
  enemy falls, collect it to finish the stage. You lose immediately if the eagle at the bottom
  centre is hit (by enemy *or* your own shell!) or when your last tank is destroyed.
- **Pause menu:** pressing `P` or `Esc` during play opens the pause menu with **Resume**,
  **End Game** (abandon the run and return to the title screen) and **Quit Game** (close the
  game). Your high score is saved when you end or quit a run.
- You start each stage with **3 tanks** — remaining lives reset to 3 whenever you clear a stage
  (the HUD lives counter shows the current stage's tanks), while **all power-up state** is kept
  and carries over to the next stage: star level plus the remaining timers of every active
  effect (shield, Clock freeze, Shovel, Destroy, Split, Speed and Double). An active Shovel
  starts the next stage with a steel ring and an active Clock keeps enemies frozen. You also get
  one extra tank once at 20,000 points, plus one for each Life Up power-up collected that stage.
  Dying resets your star level and temporary buffs; respawning grants a short shield.
- **Terrain:** bricks break in 8 px pieces; steel only yields to a 3★+ player shell (or Destroy
  shells); tanks cannot cross water but shells fly over it; trees hide anything beneath them;
  **brush** also hides tanks and shells pass over it, but 3★+ shells cut it away; ice makes tanks
  slide.
- **Enemies:** Basic (100 pts), Fast (200), Power (300, rapid heavy shells) and Armor (400, four
  hits). The 4th, 11th and 18th enemy of each stage flash red/white and drop a power-up when
  destroyed. At most 4 enemies are active at once; they enter from three spawn points on the top
  edge after a short star flash.
- **Fire power shields you from a hit:** while your tank has increased fire power (1+ stars), an
  enemy shell does **not** decrease your lives. Instead it knocks your fire power down one level
  (`-1 POWER` popup, descending jingle) and gives a brief 1.2 s shield. Only at base fire power
  (0 stars) does a hit destroy your tank and cost a life. On death the star level resets to 0;
  clearing a stage keeps it (and every active power-up timer) for the next stage.
- **Power-ups:** Star (fire-power upgrade, max **5★**; also absorbs hits as above — the HUD STAR
  row shows six boxes for levels 0-5), Grenade (destroys every active enemy), Helmet (10 s
  shield), Shovel (base wall becomes steel for 15 s, flashing before it reverts), **Life Up**
  (tank icon: +1 tank — a `+1 LIFE` popup appears and the LIVES counter flashes), Clock
  (freezes enemies for 8 s), **Destroy** (10 s steel-breaking shells, independent of star
  level), **Split** (10 s: shells that hit a wall split into two perpendicular shells), **Speed**
  (+50% movement speed for 10 s), **Repair** (instantly restores the eagle's ring wall to full
  brick, or steel while a Shovel is active) and **Double** (10 s: shells deal double damage, so
  armored tanks fall in two hits). Timed effects show as compact bars in the HUD panel. New
  drops replace any power-up already on the field. Pick them up by driving over them. Clearing
  a stage carries all active power-up effects into the next stage with their timers intact.
- **Star levels:** 0★ = 1 shell @ 200 px/s · 1★ = 1 shell @ 290 px/s · 2★ = 2 shells @ 290 px/s ·
  3★ = 2 shells @ 290 px/s that also break steel · 4★ = **3 shells** @ 290 px/s, steel-breaking ·
  5★ = 3 shells @ **380 px/s**, steel-breaking. Each enemy hit knocks the level down by one
  instead of costing a life while you are above 0★.
- **Scoring:** points for every kill, a per-stage tally screen with the breakdown, and a high
  score saved in the per-user data directory: `~/Library/Application Support/SuperTankCityBattle/`
  on macOS, `%APPDATA%\SuperTankCityBattle\` on Windows, `~/.local/share/super-tank-city-battle/`
  on Linux.

## Build for macOS and Windows

| Method | Pros | Cons |
|---|---|---|
| **`./scripts/build-all.sh` on a Mac (Recommended)** | One command produces a universal macOS binary (arm64 + x86_64) and cross-compiles a Windows x86_64 `.exe`, packaged as zips in `dist/`; fully local and reproducible | The Windows cross-build needs `zig` and `cargo-zigbuild` (`brew install zig`, `cargo install cargo-zigbuild --locked`); the cross-built `.exe` is verified as a PE32+ GUI binary but was not launched on real Windows hardware here |
| **GitHub Actions workflow** (`.github/workflows/build.yml`) | Builds natively on macOS runners and a real `windows-latest` MSVC runner; also runs fmt, clippy and tests; uploads zip artifacts and attaches them to tag releases | Requires pushing the repository to GitHub; binaries come from the Actions run or Releases page |
| **Native build on a Windows PC** | The standard supported Windows toolchain (MSVC); best for debugging Windows-specific issues | Needs rustup plus the Visual Studio C++ Build Tools (C++ workload) installed on the Windows machine |

### On macOS

```sh
cargo build --release            # native build for the current Mac (arm64 or x86_64)
./scripts/build-all.sh           # universal macOS + Windows x86_64, zipped into dist/
```

### On Windows

Install Rust from <https://rustup.rs> (accept the prompt to install the Visual Studio C++ Build
Tools if asked), then in PowerShell or a terminal:

```powershell
cargo build --release --target x86_64-pc-windows-msvc
# binary: target\x86_64-pc-windows-msvc\release\super-tank-city-battle.exe
```

Release builds use the Windows GUI subsystem, so no console window opens behind the game.

### Cross-compiling the Windows .exe from macOS

```sh
brew install zig
cargo install cargo-zigbuild --locked
rustup target add x86_64-pc-windows-gnu
cargo zigbuild --release --target x86_64-pc-windows-gnu
# binary: target/x86_64-pc-windows-gnu/release/super-tank-city-battle.exe
```

### CI (GitHub Actions)

`.github/workflows/build.yml` runs on every push to `main`, pull requests, tags and manual runs:

- `checks` — `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- `macos` — builds arm64 and x86_64, merges them with `lipo` into
  `SuperTankCityBattle-macos-universal.zip`.
- `windows` — builds with MSVC on `windows-latest` into `SuperTankCityBattle-windows-x86_64.zip`.
- `release` — on any version tag, both zips are attached to a GitHub release
  (for example `git tag alpha && git push origin alpha`, or `v0.1.0`).

Artifacts appear on the workflow run page (Actions → Build → Artifacts) or on the Releases page
for tags.

## Development

### Project layout

```
src/
  main.rs      Macroquad entry point, window/scaling, fixed-step loop, input, audio playback, CLI
  lib.rs       Crate root and shared constants
  game.rs      Screen state machine (Title, StageIntro, Playing, Paused, StageClear, GameOver, Victory)
  world.rs     One stage's simulation: player, scoring, power-ups, effects, respawn, outcomes
  enemy.rs     Enemy AI and spawn director
  bullet.rs    Shell movement, terrain destruction, tank hits, shell-vs-shell cancels
  tank.rs      Tank data, grid-snapping turns, ice inertia, player state
  grid.rs      Terrain cells, directions, collision helpers, base geometry
  stage.rs     Stage text parser and validation
  stages.rs    Embedded campaign (`stages/stage_01.txt` … `stage_35.txt`)
  powerup.rs   Power-up kinds
  score.rs     High-score file I/O
  rng.rs       Deterministic xorshift RNG
  sprites.rs   Palette-indexed pixel art (tanks, eagle, power-ups, explosions, …)
  render.rs    Virtual-canvas renderer: bitmap font, terrain, HUD, overlays, screens
  audio.rs     Chiptune-style WAV synthesis for all 18 sound effects
stages/        Stage data (26×26 maps + 20-enemy roster header)
tools/
  gen_stages.py  Generator for the 35 campaign stages (validates tank connectivity)
scripts/
  build-all.sh   Packages a universal macOS binary and a Windows x86_64 .exe into dist/
.github/workflows/
  build.yml      CI: checks plus macOS universal and Windows MSVC builds, tagged releases
tests/
  campaign_smoke.rs  Runs all 35 stages headlessly and checks simulation invariants
```

### Tests and checks

```sh
cargo test                                   # 76 unit tests + all-stage smoke test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

### Stages

Each stage is a plain-text file: a `# roster:` header with 20 letters (`B`asic, `F`ast, `P`ower,
`A`rmor) followed by 26 rows of 26 characters (`.` empty, `B` brick, `S` steel, `W` water,
`T` trees, `I` ice, `G` brush). The base eagle and its brick ring are inserted automatically in the reserved
bottom-centre area, and the parser rejects maps that block a spawn point or the player start.

The 35 shipped stages were produced with `python3 tools/gen_stages.py`, which combines several
layout families (pillars, blocks, bands, lakes, forest, ice, fort, maze, rings, rivers, zigzag,
checker) and flood-fills the tank grid to guarantee every spawn point, the player start and the
base approach stay connected.

### Screenshots and developer CLI flags

The binary can render headlessly-ish screenshots (it opens a window briefly) for visual checks:

```sh
./target/debug/super-tank-city-battle --scene title  --shot shots/title.png
./target/debug/super-tank-city-battle --scene play --stage 4 --demo --warmup 480 --shot shots/play.png
./target/debug/super-tank-city-battle --scene sprites --shot shots/sprites.png
```

| Flag | Meaning |
|---|---|
| `--windowed` | Start in a window (the default; accepted for old shortcuts) |
| `--fullscreen` | Start in borderless fullscreen instead of the default 1920×1080 window (also with `--shot`, e.g. to capture at full resolution) |
| `--mute` | Disable sound effects |
| `--scene <name>` | `title`, `intro`, `play`, `paused`, `clear`, `gameover`, `victory`, `sprites` |
| `--stage <1-35>` | Stage used by `intro`, `play`, `paused`, `clear`, `gameover` |
| `--warmup <ticks>` | Pre-simulate gameplay before showing a `play`-like scene |
| `--demo` | Feed the scripted attract-mode input during warmup |
| `--shot <file.png>` | Save a screenshot after `--frames` frames and exit (rows are flipped so the PNG matches the real display) |
| `--frames <n>` | Frames to render before the screenshot (default 3) |

### Notes

This is a fan-made original remake inspired by the 1985 Namco classic *Battle City*. It is
**vibe coded**: built end-to-end by prompting an AI coding agent, with human direction, playtesting
and review.

The real maker of the original game is **Namco** (now Bandai Namco Entertainment) — official site:
<https://www.bandainamcoent.com/>.

This project contains no code, graphics, audio or level data from the original game: all pixel
art, stage layouts, sounds and code were created for this remake. The simulation is
platform-independent; only the high-score directory and the hidden console window on Windows
differ between macOS and Windows.
