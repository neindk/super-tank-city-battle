//! Top-level game flow: title, stage intro, play, pause, tally, game over, victory.

use std::path::PathBuf;

use crate::audio::Sfx;
use crate::score;
use crate::world::{CarriedPowers, Outcome, PlayerInput, Tally, World};
use crate::{STAGE_COUNT, START_LIVES};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    StageIntro,
    Playing,
    Paused,
    StageClear,
    GameOver,
    Victory,
}

pub const STAGE_INTRO_TIME: f32 = 1.5;
pub const STAGE_CLEAR_MIN_TIME: f32 = 0.7;
pub const STAGE_CLEAR_AUTO_TIME: f32 = 10.0;
pub const GAME_OVER_MIN_TIME: f32 = 0.9;
pub const GAME_OVER_AUTO_TIME: f32 = 4.5;

/// One frame of input: held player controls plus edge-triggered menu buttons.
#[derive(Clone, Copy, Default, Debug)]
pub struct FrameInput {
    pub player: PlayerInput,
    /// Edge: Enter / Space.
    pub confirm: bool,
    /// Edge: P / Escape during play.
    pub pause: bool,
    /// Edge: Up / W (pause menu navigation).
    pub menu_up: bool,
    /// Edge: Down / S (pause menu navigation).
    pub menu_down: bool,
}

/// Items on the pause menu, in display order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PauseItem {
    #[default]
    Resume,
    /// Abandon the current run and return to the title screen.
    EndGame,
    /// Close the game.
    QuitGame,
}

impl PauseItem {
    pub const ALL: [PauseItem; 3] = [PauseItem::Resume, PauseItem::EndGame, PauseItem::QuitGame];

    pub fn label(self) -> &'static str {
        match self {
            PauseItem::Resume => "RESUME",
            PauseItem::EndGame => "END GAME",
            PauseItem::QuitGame => "QUIT GAME",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            PauseItem::Resume => "BACK TO THE BATTLE",
            PauseItem::EndGame => "RETURN TO TITLE",
            PauseItem::QuitGame => "EXIT TO DESKTOP",
        }
    }

    pub fn prev(self) -> Self {
        match self {
            PauseItem::Resume => PauseItem::QuitGame,
            PauseItem::EndGame => PauseItem::Resume,
            PauseItem::QuitGame => PauseItem::EndGame,
        }
    }

    pub fn next(self) -> Self {
        match self {
            PauseItem::Resume => PauseItem::EndGame,
            PauseItem::EndGame => PauseItem::QuitGame,
            PauseItem::QuitGame => PauseItem::Resume,
        }
    }
}

pub struct Game {
    pub screen: Screen,
    /// Seconds spent on the current screen.
    pub timer: f32,
    /// Current stage, 0-based.
    pub stage: usize,
    pub score: u32,
    pub lives: u32,
    pub extra_life_given: bool,
    pub hi_score: u32,
    pub hi_score_path: PathBuf,
    /// True once the current score beat the stored high score.
    pub new_hi_score: bool,
    pub world: Option<World>,
    /// Kill tally of the stage that was just cleared.
    pub tally: Tally,
    /// Score at the start of the current stage.
    pub stage_start_score: u32,
    /// All active power-up state kept from the last cleared stage.
    pub carried: CarriedPowers,
    /// Currently highlighted item on the pause menu.
    pub pause_item: PauseItem,
    /// Set when the player picks "QUIT GAME"; the main loop then exits.
    pub quit_requested: bool,
    pub events: Vec<Sfx>,
    pub frame: u64,
}

impl Game {
    pub fn new(hi_score: u32, hi_score_path: PathBuf) -> Self {
        Self {
            screen: Screen::Title,
            timer: 0.0,
            stage: 0,
            score: 0,
            lives: START_LIVES,
            extra_life_given: false,
            hi_score,
            hi_score_path,
            new_hi_score: false,
            world: None,
            tally: Tally::default(),
            stage_start_score: 0,
            carried: CarriedPowers::default(),
            pause_item: PauseItem::Resume,
            quit_requested: false,
            events: Vec::new(),
            frame: 0,
        }
    }

    /// Advance the game by one fixed timestep.
    pub fn update(&mut self, dt: f32, input: &FrameInput) {
        self.frame += 1;
        self.timer += dt;
        match self.screen {
            Screen::Title => {
                if input.confirm {
                    self.events.push(Sfx::MenuSelect);
                    self.start_new_game();
                }
            }
            Screen::StageIntro => {
                if self.timer >= STAGE_INTRO_TIME {
                    self.screen = Screen::Playing;
                    self.timer = 0.0;
                }
            }
            Screen::Playing => {
                if input.pause {
                    self.screen = Screen::Paused;
                    self.pause_item = PauseItem::Resume;
                    self.timer = 0.0;
                    self.events.push(Sfx::Pause);
                    return;
                }
                let (outcome, powers) = {
                    let Some(w) = self.world.as_mut() else { return };
                    w.step(dt, &input.player);
                    self.score = w.score;
                    self.lives = w.lives;
                    self.extra_life_given = w.extra_life_given;
                    self.events.append(&mut w.events);
                    self.tally = w.tally;
                    (w.outcome, CarriedPowers::capture(w))
                };
                match outcome {
                    Some(Outcome::StageCleared) => {
                        self.world = None;
                        // Clearing a stage restores the full set of tanks:
                        // remaining lives reset for the next stage (and its
                        // HUD lives display). All power-up state is kept.
                        self.lives = START_LIVES;
                        self.carried = powers;
                        self.screen = Screen::StageClear;
                        self.timer = 0.0;
                        self.refresh_hi_score();
                    }
                    Some(Outcome::BaseDestroyed) | Some(Outcome::OutOfLives) => {
                        self.screen = Screen::GameOver;
                        self.timer = 0.0;
                        self.refresh_hi_score();
                        self.save_hi_score();
                        self.events.push(Sfx::GameOver);
                    }
                    None => {}
                }
            }
            Screen::Paused => {
                if input.menu_up {
                    self.pause_item = self.pause_item.prev();
                    self.events.push(Sfx::MenuSelect);
                } else if input.menu_down {
                    self.pause_item = self.pause_item.next();
                    self.events.push(Sfx::MenuSelect);
                }
                if input.pause {
                    // P / Esc always backs out of the pause menu.
                    self.resume_from_pause();
                } else if input.confirm {
                    match self.pause_item {
                        PauseItem::Resume => self.resume_from_pause(),
                        PauseItem::EndGame => {
                            self.refresh_hi_score();
                            self.save_hi_score();
                            self.events.push(Sfx::MenuSelect);
                            self.to_title();
                        }
                        PauseItem::QuitGame => {
                            self.refresh_hi_score();
                            self.save_hi_score();
                            self.events.push(Sfx::MenuSelect);
                            self.quit_requested = true;
                        }
                    }
                }
            }
            Screen::StageClear => {
                let ready = self.timer > STAGE_CLEAR_MIN_TIME;
                if ready && (input.confirm || self.timer > STAGE_CLEAR_AUTO_TIME) {
                    if self.stage + 1 < STAGE_COUNT {
                        self.stage += 1;
                        self.begin_stage();
                    } else {
                        self.screen = Screen::Victory;
                        self.timer = 0.0;
                        self.world = None;
                        self.refresh_hi_score();
                        self.save_hi_score();
                        self.events.push(Sfx::Victory);
                    }
                }
            }
            Screen::GameOver => {
                // Keep explosions animating behind the banner.
                if let Some(w) = self.world.as_mut() {
                    w.step(dt, &PlayerInput::default());
                    self.events.append(&mut w.events);
                }
                if self.timer > GAME_OVER_AUTO_TIME
                    || (self.timer > GAME_OVER_MIN_TIME && input.confirm)
                {
                    self.to_title();
                }
            }
            Screen::Victory => {
                if (self.timer > 1.0 && input.confirm) || self.timer > 14.0 {
                    self.to_title();
                }
            }
        }
    }

    fn resume_from_pause(&mut self) {
        self.screen = Screen::Playing;
        self.timer = 0.0;
        self.events.push(Sfx::Pause);
    }

    pub fn start_new_game(&mut self) {
        self.score = 0;
        self.lives = START_LIVES;
        self.extra_life_given = false;
        self.stage = 0;
        self.new_hi_score = false;
        self.tally = Tally::default();
        self.carried = CarriedPowers::default();
        self.begin_stage();
    }

    pub fn begin_stage(&mut self) {
        self.stage_start_score = self.score;
        // Every stage starts with the full set of tanks.
        self.lives = START_LIVES;
        let mut world = World::new(
            self.stage,
            self.score,
            self.lives,
            self.extra_life_given,
            self.carried.star,
        );
        self.carried.apply(&mut world);
        self.world = Some(world);
        self.screen = Screen::StageIntro;
        self.timer = 0.0;
        self.events.push(Sfx::StageStart);
    }

    fn refresh_hi_score(&mut self) {
        if self.score > self.hi_score {
            self.hi_score = self.score;
            self.new_hi_score = true;
        }
    }

    fn save_hi_score(&self) {
        let _ = score::save_highscore(&self.hi_score_path, self.hi_score);
    }

    pub fn to_title(&mut self) {
        self.screen = Screen::Title;
        self.timer = 0.0;
        self.world = None;
    }

    // ----- Debug / screenshot helpers (used by the `--scene` CLI switch) -----

    /// Jump straight into a stage's intro (score/hi-score are reset).
    pub fn debug_start_stage(&mut self, stage: usize) {
        self.score = 0;
        self.lives = START_LIVES;
        self.extra_life_given = false;
        self.new_hi_score = false;
        self.stage = stage.min(STAGE_COUNT - 1);
        self.tally = Tally::default();
        self.carried = CarriedPowers::default();
        self.begin_stage();
    }

    /// Skip the intro card and enter gameplay.
    pub fn debug_skip_intro(&mut self) {
        if self.world.is_some() {
            self.screen = Screen::Playing;
            self.timer = 0.0;
        }
    }

    /// Force the game-over screen with a frozen world behind it.
    pub fn debug_force_game_over(&mut self) {
        if let Some(w) = self.world.as_mut() {
            w.debug_destroy_base();
            self.score = w.score.max(12300);
            self.lives = w.lives;
        }
        self.refresh_hi_score();
        self.screen = Screen::GameOver;
        self.timer = 0.0;
    }

    /// Force the stage-clear tally screen with sample numbers.
    pub fn debug_force_stage_clear(&mut self, tally: Tally, stage: usize) {
        self.stage = stage.min(STAGE_COUNT - 1);
        self.tally = tally;
        self.score = 18300;
        self.world = None;
        self.screen = Screen::StageClear;
        self.timer = 1.0;
        self.refresh_hi_score();
    }

    /// Force the victory screen.
    pub fn debug_force_victory(&mut self) {
        self.score = 245_600;
        self.world = None;
        self.refresh_hi_score();
        self.screen = Screen::Victory;
        self.timer = 1.5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::PlayerInput;

    fn tmp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "super_tank_game_test_{}_{}.txt",
            tag,
            std::process::id()
        ))
    }

    #[test]
    fn title_confirm_starts_stage_intro_then_playing() {
        let mut g = Game::new(0, tmp_path("a"));
        assert_eq!(g.screen, Screen::Title);
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::StageIntro);
        assert_eq!(g.stage, 0);
        assert!(g.world.is_some());
        // Intro lasts STAGE_INTRO_TIME.
        let mut t = 0.0;
        while t < STAGE_INTRO_TIME + 0.1 {
            g.update(1.0 / 60.0, &FrameInput::default());
            t += 1.0 / 60.0;
        }
        assert_eq!(g.screen, Screen::Playing);
    }

    #[test]
    fn pause_toggles_between_playing_and_paused() {
        let mut g = Game::new(0, tmp_path("b"));
        g.start_new_game();
        g.debug_skip_intro();
        g.update(
            1.0 / 60.0,
            &FrameInput {
                pause: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Paused);
        let before = g.world.as_ref().unwrap().time;
        for _ in 0..30 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        assert_eq!(
            g.world.as_ref().unwrap().time,
            before,
            "world is frozen while paused"
        );
        g.update(
            1.0 / 60.0,
            &FrameInput {
                pause: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Playing);
    }

    #[test]
    fn pause_menu_navigates_and_confirm_resumes_on_resume() {
        let mut g = Game::new(0, tmp_path("pause_nav"));
        g.start_new_game();
        g.debug_skip_intro();
        g.update(
            1.0 / 60.0,
            &FrameInput {
                pause: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Paused);
        assert_eq!(g.pause_item, PauseItem::Resume, "menu opens on RESUME");

        // Up wraps backwards; down advances forwards.
        for (input, expected) in [
            (
                FrameInput {
                    menu_up: true,
                    ..Default::default()
                },
                PauseItem::QuitGame,
            ),
            (
                FrameInput {
                    menu_up: true,
                    ..Default::default()
                },
                PauseItem::EndGame,
            ),
            (
                FrameInput {
                    menu_down: true,
                    ..Default::default()
                },
                PauseItem::QuitGame,
            ),
            (
                FrameInput {
                    menu_down: true,
                    ..Default::default()
                },
                PauseItem::Resume,
            ),
        ] {
            g.update(1.0 / 60.0, &input);
            assert_eq!(g.screen, Screen::Paused);
            assert_eq!(g.pause_item, expected);
        }

        // Confirm on RESUME goes back to play.
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Playing);
    }

    #[test]
    fn pause_menu_end_game_returns_to_title_and_saves_hi_score() {
        let path = tmp_path("pause_end");
        let _ = std::fs::remove_file(&path);
        let mut g = Game::new(0, path.clone());
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.score = 4200;
        }
        g.update(1.0 / 60.0, &FrameInput::default());
        g.update(
            1.0 / 60.0,
            &FrameInput {
                pause: true,
                ..Default::default()
            },
        );
        g.update(
            1.0 / 60.0,
            &FrameInput {
                menu_down: true,
                ..Default::default()
            },
        );
        assert_eq!(g.pause_item, PauseItem::EndGame);
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Title);
        assert!(g.world.is_none());
        assert_eq!(g.hi_score, 4200);
        assert_eq!(score::load_highscore(&path), 4200);

        // Starting again from the title is a fresh run.
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::StageIntro);
        assert_eq!(g.stage, 0);
        assert_eq!(g.score, 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pause_menu_quit_game_requests_exit_and_saves_hi_score() {
        let path = tmp_path("pause_quit");
        let _ = std::fs::remove_file(&path);
        let mut g = Game::new(0, path.clone());
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.score = 3300;
        }
        g.update(1.0 / 60.0, &FrameInput::default());
        g.update(
            1.0 / 60.0,
            &FrameInput {
                pause: true,
                ..Default::default()
            },
        );
        for _ in 0..2 {
            g.update(
                1.0 / 60.0,
                &FrameInput {
                    menu_down: true,
                    ..Default::default()
                },
            );
        }
        assert_eq!(g.pause_item, PauseItem::QuitGame);
        assert!(!g.quit_requested);
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert!(g.quit_requested);
        assert_eq!(g.hi_score, 3300);
        assert_eq!(score::load_highscore(&path), 3300);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn stage_clear_advances_to_next_stage_or_victory() {
        let mut g = Game::new(0, tmp_path("c"));
        g.start_new_game();
        g.debug_skip_intro();
        g.stage = 34;
        g.world = Some(World::new(34, 1000, 3, false, 0));
        // Mark the stage as cleared by exhausting the spawner and removing enemies.
        {
            let w = g.world.as_mut().unwrap();
            w.spawner.next = 20;
            w.spawner.pending = None;
            w.enemies.clear();
            w.bullets.clear();
        }
        // One tick to detect the clear.
        for _ in 0..5 {
            g.update(1.0 / 60.0, &FrameInput::default());
            if g.screen != Screen::Playing {
                break;
            }
        }
        assert_eq!(g.screen, Screen::StageClear);
        assert!(g.timer < 0.2);
        // Not skippable before the minimum display time.
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::StageClear);
        for _ in 0..60 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.screen, Screen::Victory);
        assert!(g.hi_score >= 1000);
    }

    #[test]
    fn stage_clear_moves_to_next_stage() {
        let mut g = Game::new(0, tmp_path("d"));
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.spawner.next = 20;
            w.spawner.pending = None;
            w.enemies.clear();
        }
        for _ in 0..5 {
            g.update(1.0 / 60.0, &FrameInput::default());
            if g.screen == Screen::StageClear {
                break;
            }
        }
        assert_eq!(g.screen, Screen::StageClear);
        for _ in 0..60 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.stage, 1);
        assert_eq!(g.screen, Screen::StageIntro);
    }

    #[test]
    fn remaining_lives_reset_when_a_stage_is_cleared() {
        let mut g = Game::new(0, tmp_path("lives"));
        g.start_new_game();
        g.debug_skip_intro();
        // The player has already lost two tanks this stage.
        {
            let w = g.world.as_mut().unwrap();
            w.lives = 1;
            w.spawner.next = 20;
            w.spawner.pending = None;
            w.enemies.clear();
        }
        for _ in 0..5 {
            g.update(1.0 / 60.0, &FrameInput::default());
            if g.screen == Screen::StageClear {
                break;
            }
        }
        assert_eq!(g.screen, Screen::StageClear);
        assert_eq!(
            g.lives, START_LIVES,
            "lives reset as soon as the stage is cleared"
        );

        // Advance to the next stage: the new world and its HUD start with 3 tanks.
        for _ in 0..60 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.stage, 1);
        assert_eq!(g.screen, Screen::StageIntro);
        assert_eq!(g.lives, START_LIVES);
        assert_eq!(g.world.as_ref().unwrap().lives, START_LIVES);

        // Playing the next stage keeps the reset lives (HUD shows x3).
        g.debug_skip_intro();
        g.update(1.0 / 60.0, &FrameInput::default());
        assert_eq!(g.screen, Screen::Playing);
        assert_eq!(g.lives, START_LIVES);
        assert_eq!(g.world.as_ref().unwrap().lives, START_LIVES);
    }

    #[test]
    fn star_power_carries_over_when_a_stage_is_cleared() {
        let mut g = Game::new(0, tmp_path("star"));
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.player.star = 3;
            w.spawner.next = 20;
            w.spawner.pending = None;
            w.enemies.clear();
            w.bullets.clear();
        }
        for _ in 0..5 {
            g.update(1.0 / 60.0, &FrameInput::default());
            if g.screen == Screen::StageClear {
                break;
            }
        }
        assert_eq!(g.screen, Screen::StageClear);
        assert_eq!(g.carried.star, 3, "star level kept on the clear screen");

        for _ in 0..60 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.stage, 1);
        assert_eq!(g.screen, Screen::StageIntro);
        assert_eq!(
            g.world.as_ref().unwrap().player.star,
            3,
            "next stage starts with the carried star level"
        );

        // The carried level stays active once gameplay begins.
        g.debug_skip_intro();
        g.update(1.0 / 60.0, &FrameInput::default());
        assert_eq!(g.screen, Screen::Playing);
        assert_eq!(g.world.as_ref().unwrap().player.star, 3);

        // A fresh game starts back at 0 stars.
        g.start_new_game();
        assert_eq!(g.carried.star, 0);
        assert_eq!(g.world.as_ref().unwrap().player.star, 0);
    }

    #[test]
    fn all_powers_carry_over_when_a_stage_is_cleared() {
        let mut g = Game::new(0, tmp_path("all_powers"));
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.player.star = 2;
            w.player.shield_t = 4.7;
            w.freeze_t = 5.0;
            w.shovel_t = 9.0;
            w.destroy_t = 4.0;
            w.split_t = 7.0;
            w.speed_t = 3.0;
            w.double_t = 2.0;
            // Mark cleared without advancing timers, so values transfer exactly.
            w.outcome = Some(Outcome::StageCleared);
        }
        g.update(1.0 / 60.0, &FrameInput::default());
        assert_eq!(g.screen, Screen::StageClear);
        let expected = CarriedPowers {
            star: 2,
            shield_t: 4.7,
            freeze_t: 5.0,
            shovel_t: 9.0,
            destroy_t: 4.0,
            split_t: 7.0,
            speed_t: 3.0,
            double_t: 2.0,
        };
        assert_eq!(g.carried, expected);

        for _ in 0..60 {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        g.update(
            1.0 / 60.0,
            &FrameInput {
                confirm: true,
                ..Default::default()
            },
        );
        assert_eq!(g.stage, 1);
        assert_eq!(g.screen, Screen::StageIntro);
        let w = g.world.as_ref().unwrap();
        assert_eq!(w.player.star, 2);
        assert!((w.player.shield_t - 4.7).abs() < 1e-5);
        assert!((w.freeze_t - 5.0).abs() < 1e-5);
        assert!((w.shovel_t - 9.0).abs() < 1e-5);
        assert!((w.destroy_t - 4.0).abs() < 1e-5);
        assert!((w.split_t - 7.0).abs() < 1e-5);
        assert!((w.speed_t - 3.0).abs() < 1e-5);
        assert!((w.double_t - 2.0).abs() < 1e-5);
        assert_eq!(
            w.grid.get(12, 23),
            crate::grid::Cell::Steel,
            "carried Shovel turns the new stage's ring to steel"
        );

        // The carried timers keep running once play starts.
        g.debug_skip_intro();
        g.update(1.0 / 60.0, &FrameInput::default());
        let w = g.world.as_ref().unwrap();
        assert!(w.destroy_t < 4.0 && w.split_t < 7.0 && w.speed_t < 3.0 && w.double_t < 2.0);

        // A fresh game clears carried powers again.
        g.start_new_game();
        assert_eq!(g.carried, CarriedPowers::default());
        let w = g.world.as_ref().unwrap();
        assert_eq!(w.player.star, 0);
        assert_eq!(w.player.shield_t, crate::tank::SPAWN_SHIELD);
        assert_eq!((w.freeze_t, w.shovel_t, w.destroy_t), (0.0, 0.0, 0.0));
        assert_eq!((w.split_t, w.speed_t, w.double_t), (0.0, 0.0, 0.0));
        assert_eq!(w.grid.get(12, 23), crate::grid::Cell::Brick);
    }

    #[test]
    fn game_over_saves_hi_score_and_returns_to_title() {
        let path = tmp_path("e");
        let _ = std::fs::remove_file(&path);
        let mut g = Game::new(500, path.clone());
        g.start_new_game();
        g.debug_skip_intro();
        {
            let w = g.world.as_mut().unwrap();
            w.lives = 0;
            w.outcome = Some(Outcome::OutOfLives);
        }
        for _ in 0..5 {
            g.update(1.0 / 60.0, &FrameInput::default());
            if g.screen == Screen::GameOver {
                break;
            }
        }
        assert_eq!(g.screen, Screen::GameOver);
        assert_eq!(g.hi_score, 500, "score below 500 must not replace hi-score");
        for _ in 0..(GAME_OVER_AUTO_TIME * 60.0 + 20.0) as usize {
            g.update(1.0 / 60.0, &FrameInput::default());
        }
        assert_eq!(g.screen, Screen::Title);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn player_input_moves_the_tank_through_game() {
        let mut g = Game::new(0, tmp_path("f"));
        g.start_new_game();
        g.debug_skip_intro();
        let x0 = g.world.as_ref().unwrap().player.tank.x;
        let input = FrameInput {
            player: PlayerInput {
                dir: Some(crate::grid::Dir::Left),
                fire: false,
            },
            ..Default::default()
        };
        for _ in 0..20 {
            g.update(1.0 / 60.0, &input);
        }
        assert!(g.world.as_ref().unwrap().player.tank.x < x0);
    }
}
