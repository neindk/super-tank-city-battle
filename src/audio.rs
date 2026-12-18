//! Chiptune-style sound effects synthesised into WAV bytes at startup.
//!
//! No audio files ship with the game: every sound is a short pulse/noise
//! waveform built here. `main.rs` uploads the buffers to Macroquad's mixer.

pub const SAMPLE_RATE: u32 = 22_050;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sfx {
    Shoot,
    EnemyShoot,
    BrickHit,
    SteelHit,
    ArmorHit,
    EnemyBoom,
    PlayerBoom,
    BaseBoom,
    PowerSpawn,
    PowerPickup,
    LifeUp,
    StageStart,
    StageClear,
    GameOver,
    Victory,
    Pause,
    MenuSelect,
}

pub const ALL_SFX: [Sfx; 17] = [
    Sfx::Shoot,
    Sfx::EnemyShoot,
    Sfx::BrickHit,
    Sfx::SteelHit,
    Sfx::ArmorHit,
    Sfx::EnemyBoom,
    Sfx::PlayerBoom,
    Sfx::BaseBoom,
    Sfx::PowerSpawn,
    Sfx::PowerPickup,
    Sfx::LifeUp,
    Sfx::StageStart,
    Sfx::StageClear,
    Sfx::GameOver,
    Sfx::Victory,
    Sfx::Pause,
    Sfx::MenuSelect,
];

#[derive(Clone, Copy)]
enum Wave {
    Pulse25,
    Square,
    Triangle,
    Noise,
}

struct Synth {
    samples: Vec<f32>,
}

impl Synth {
    fn new() -> Self {
        Self { samples: Vec::new() }
    }

    /// Append a tone sweeping from `f0` to `f1` Hz. `vol` is peak amplitude,
    /// `decay` > 0 fades the tone exponentially over its length.
    fn tone(&mut self, dur: f32, f0: f32, f1: f32, wave: Wave, vol: f32, decay: f32) {
        let n = (dur * SAMPLE_RATE as f32) as usize;
        let mut phase = 0.0f32;
        let mut noise_reg: u32 = 0x7FFF;
        for i in 0..n {
            let t = i as f32 / n.max(1) as f32;
            let env = if decay > 0.0 {
                (-decay * t).exp() * (1.0 - t).max(0.0).powf(0.25)
            } else {
                (1.0 - t).max(0.0).min(t * 30.0).max(0.0)
            };
            let s = match wave {
                Wave::Pulse25 | Wave::Square | Wave::Triangle => {
                    let freq = f0 + (f1 - f0) * t;
                    phase = (phase + freq / SAMPLE_RATE as f32) % 1.0;
                    match wave {
                        Wave::Pulse25 => {
                            if phase < 0.25 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        Wave::Square => {
                            if phase < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        Wave::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
                        Wave::Noise => 0.0,
                    }
                }
                Wave::Noise => {
                    // LFSR pseudo-random noise, optionally pitched via phase
                    let freq = f0.max(400.0);
                    phase += freq / SAMPLE_RATE as f32;
                    if phase >= 1.0 {
                        phase -= 1.0;
                        let bit = (noise_reg ^ (noise_reg >> 1)) & 1;
                        noise_reg = (noise_reg >> 1) | (bit << 14);
                    }
                    if noise_reg & 1 == 0 {
                        1.0
                    } else {
                        -1.0
                    }
                }
            };
            self.samples.push(s * vol * env);
        }
    }

    fn silence(&mut self, dur: f32) {
        let n = (dur * SAMPLE_RATE as f32) as usize;
        self.samples.extend(std::iter::repeat_n(0.0f32, n));
    }

    fn note(&mut self, freq: f32, dur: f32, vol: f32) {
        self.tone(dur, freq, freq, Wave::Pulse25, vol, 1.1);
    }

    fn seq(&mut self, notes: &[(f32, f32)], vol: f32) {
        for &(f, d) in notes {
            self.note(f, d, vol);
        }
    }

    fn into_wav(self) -> Vec<u8> {
        // Normalise gently so nothing clips when several sounds overlap.
        let peak = self.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let gain = if peak > 0.98 { 0.98 / peak } else { 1.0 };
        wav_mono16(&self.samples, gain)
    }
}

/// Encode mono f32 samples as a 16-bit PCM WAV file.
pub fn wav_mono16(samples: &[f32], gain: f32) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * gain * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Synthesise one sound effect into WAV bytes.
pub fn synth(sfx: Sfx) -> Vec<u8> {
    let mut s = Synth::new();
    match sfx {
        Sfx::Shoot => {
            s.tone(0.10, 900.0, 300.0, Wave::Pulse25, 0.55, 1.5);
        }
        Sfx::EnemyShoot => {
            s.tone(0.10, 420.0, 170.0, Wave::Pulse25, 0.4, 1.5);
        }
        Sfx::BrickHit => {
            s.tone(0.08, 1800.0, 900.0, Wave::Noise, 0.4, 2.5);
            s.tone(0.06, 160.0, 90.0, Wave::Square, 0.28, 2.0);
        }
        Sfx::SteelHit => {
            s.tone(0.05, 1500.0, 1300.0, Wave::Pulse25, 0.4, 2.0);
            s.tone(0.05, 2100.0, 1800.0, Wave::Pulse25, 0.35, 3.0);
        }
        Sfx::ArmorHit => {
            s.tone(0.05, 1100.0, 900.0, Wave::Square, 0.35, 2.0);
        }
        Sfx::EnemyBoom => {
            s.tone(0.32, 2400.0, 500.0, Wave::Noise, 0.55, 1.7);
            s.tone(0.26, 200.0, 50.0, Wave::Square, 0.35, 1.4);
        }
        Sfx::PlayerBoom => {
            s.tone(0.55, 3000.0, 300.0, Wave::Noise, 0.6, 1.4);
            s.tone(0.50, 260.0, 40.0, Wave::Square, 0.4, 1.2);
        }
        Sfx::BaseBoom => {
            s.tone(0.95, 2600.0, 120.0, Wave::Noise, 0.65, 1.1);
            s.tone(0.85, 150.0, 30.0, Wave::Square, 0.45, 1.0);
        }
        Sfx::PowerSpawn => {
            s.seq(&[(660.0, 0.05), (880.0, 0.05), (1100.0, 0.05), (1320.0, 0.09)], 0.35);
        }
        Sfx::PowerPickup => {
            s.seq(
                &[(523.0, 0.05), (659.0, 0.05), (784.0, 0.05), (1047.0, 0.05), (1319.0, 0.11)],
                0.42,
            );
        }
        Sfx::LifeUp => {
            s.seq(
                &[
                    (523.0, 0.07),
                    (659.0, 0.07),
                    (784.0, 0.07),
                    (1047.0, 0.07),
                    (1319.0, 0.07),
                    (1568.0, 0.16),
                ],
                0.42,
            );
        }
        Sfx::StageStart => {
            s.seq(&[(392.0, 0.08), (392.0, 0.08), (523.0, 0.08), (659.0, 0.16)], 0.4);
        }
        Sfx::StageClear => {
            s.seq(
                &[
                    (523.0, 0.10),
                    (659.0, 0.10),
                    (784.0, 0.10),
                    (1047.0, 0.16),
                    (784.0, 0.10),
                    (1047.0, 0.30),
                ],
                0.42,
            );
        }
        Sfx::GameOver => {
            s.seq(
                &[
                    (440.0, 0.16),
                    (392.0, 0.16),
                    (330.0, 0.16),
                    (262.0, 0.18),
                    (196.0, 0.20),
                    (131.0, 0.40),
                ],
                0.42,
            );
        }
        Sfx::Victory => {
            s.seq(
                &[
                    (523.0, 0.11),
                    (659.0, 0.11),
                    (784.0, 0.11),
                    (1047.0, 0.16),
                    (784.0, 0.11),
                    (1047.0, 0.11),
                    (1319.0, 0.16),
                    (1568.0, 0.26),
                    (1047.0, 0.12),
                    (1568.0, 0.45),
                ],
                0.42,
            );
        }
        Sfx::Pause => {
            s.seq(&[(660.0, 0.06), (440.0, 0.08)], 0.35);
        }
        Sfx::MenuSelect => {
            s.seq(&[(880.0, 0.05), (1320.0, 0.10)], 0.4);
        }
    }
    s.into_wav()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_produces_valid_wav() {
        for sfx in ALL_SFX {
            let wav = synth(sfx);
            assert!(wav.len() > 44 + 200, "{sfx:?} too short");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
            assert_eq!(data_len, wav.len() - 44);
            assert_eq!(data_len % 2, 0);
        }
    }
}
