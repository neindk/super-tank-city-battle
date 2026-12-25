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
    /// Steel-breaking shells for 10 s, independent of star level.
    Destroy,
    /// Shells split into two perpendicular shells when they hit a wall.
    Split,
    /// +50% tank movement speed for 10 s.
    Speed,
    /// Restores the eagle's brick ring (including destroyed cells).
    Repair,
    /// Player shells deal double damage (armored tanks fall in two hits).
    Double,
}

impl PowerUpKind {
    pub const ALL: [PowerUpKind; 11] = [
        PowerUpKind::Star,
        PowerUpKind::Grenade,
        PowerUpKind::Helmet,
        PowerUpKind::Shovel,
        PowerUpKind::LifeUp,
        PowerUpKind::Clock,
        PowerUpKind::Destroy,
        PowerUpKind::Split,
        PowerUpKind::Speed,
        PowerUpKind::Repair,
        PowerUpKind::Double,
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
            PowerUpKind::Destroy => "DESTROY",
            PowerUpKind::Split => "SPLIT",
            PowerUpKind::Speed => "SPEED",
            PowerUpKind::Repair => "REPAIR",
            PowerUpKind::Double => "DOUBLE",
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
