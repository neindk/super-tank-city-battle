//! Power-up drops.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PowerUpKind {
    Star,
    Grenade,
    Helmet,
    Shovel,
    /// Tank icon: grants one extra tank ("+1 LIFE").
    LifeUp,
    Clock,
}

impl PowerUpKind {
    pub const ALL: [PowerUpKind; 6] = [
        PowerUpKind::Star,
        PowerUpKind::Grenade,
        PowerUpKind::Helmet,
        PowerUpKind::Shovel,
        PowerUpKind::LifeUp,
        PowerUpKind::Clock,
    ];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            PowerUpKind::Star => "STAR",
            PowerUpKind::Grenade => "GRENADE",
            PowerUpKind::Helmet => "HELMET",
            PowerUpKind::Shovel => "SHOVEL",
            PowerUpKind::LifeUp => "LIFE UP",
            PowerUpKind::Clock => "CLOCK",
        }
    }
}

/// A 16x16 bonus sitting on the field (one at a time).
#[derive(Clone, Debug)]
pub struct PowerUp {
    pub kind: PowerUpKind,
    pub x: f32,
    pub y: f32,
    /// Age in seconds, drives the blinking animation.
    pub t: f32,
}
