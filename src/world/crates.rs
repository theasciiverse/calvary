//! Crates, after `objs/crate.cpp` and `golg__g1_object.cpp`: one in eight of
//! the things destroyed that were not ours leaves one, with something for a
//! supertank in it, gone again after 20 seconds. What is of no use (a full
//! magazine, whole armor) is left lying.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cargo {
    Armor,
    Rocket,
    Shells,
    Bullets,
    Money,
}

pub const CARGO: [Cargo; 5] = [Cargo::Armor, Cargo::Rocket, Cargo::Shells, Cargo::Bullets, Cargo::Money];

/// The small crate's worth of each (`resource/constants.res`); the large
/// ones only ever stood on a map, and none does.
impl Cargo {
    pub fn amount(self) -> u32 {
        match self {
            Cargo::Armor => 50,
            Cargo::Rocket => 1,
            Cargo::Shells | Cargo::Bullets => 20,
            Cargo::Money => 1000,
        }
    }

    pub fn text(self, got: u32) -> String {
        match self {
            Cargo::Armor => format!("+{got} armor"),
            Cargo::Rocket => format!("+{got} rocket"),
            Cargo::Shells => format!("+{got} main rounds"),
            Cargo::Bullets => format!("+{got} machine gun rounds"),
            Cargo::Money => format!("+${got}"),
        }
    }

    pub fn sound(self) -> &'static str {
        match self {
            Cargo::Armor => "misc/health_powerup_three_22khz.wav",
            Cargo::Rocket => "misc/missile_powerup_22khz.wav",
            Cargo::Shells => "misc/main_barrel_powerup_22khz.wav",
            Cargo::Bullets => "misc/supertank_chain_gun_refuel.wav",
            Cargo::Money => "misc/powerup_money_22khz.wav",
        }
    }

    /// The original's model of it.
    pub fn model(self) -> &'static str {
        match self {
            Cargo::Armor => "crate_health",
            Cargo::Rocket => "crate_missiles",
            Cargo::Shells => "crate_bullets",
            Cargo::Bullets => "crate_minigun",
            Cargo::Money => "crate_money",
        }
    }

    /// After the original's flares: blue armor, white rockets, red shells,
    /// yellow machine gun rounds, green money.
    pub fn color(self) -> (u8, u8, u8) {
        match self {
            Cargo::Armor => (90, 150, 255),
            Cargo::Rocket => (240, 240, 235),
            Cargo::Shells => (240, 80, 60),
            Cargo::Bullets => (250, 215, 70),
            Cargo::Money => (90, 220, 110),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Crate {
    pub x: f32,
    pub y: f32,
    pub cargo: Cargo,
    /// Seconds before it is gone.
    pub left: f32,
}

/// The original's 200 ticks.
const LASTS: f32 = 200.0 / ORIGINAL_HZ;
/// How near a supertank has to come. The original's is 0.5 cells; its tank
/// was steered with more than a terminal's keys.
const REACH: f32 = 0.9;

impl World {
    /// Something of another army's (or nobody's) was destroyed here.
    pub(super) fn maybe_crate(&mut self, x: f32, y: f32) {
        if self.rand() >= 0.125 || !self.ground_free(x, y) {
            return;
        }
        let cargo = CARGO[(self.rand() * CARGO.len() as f32) as usize % CARGO.len()];
        log::info!("a crate at ({x:.1},{y:.1}): {cargo:?}");
        self.crates.push(Crate { x, y, cargo, left: LASTS });
    }

    pub(super) fn step_crates(&mut self, dt: f32) {
        self.crates.retain_mut(|c| {
            c.left -= dt;
            c.left > 0.0
        });
    }

    /// The crate a supertank at (x, y) reaches, if `wants` what is in it.
    pub fn take_crate(&mut self, x: f32, y: f32, wants: impl Fn(Cargo) -> bool) -> Option<Cargo> {
        let k = self.crates.iter().position(|c| (c.x - x).hypot(c.y - y) <= REACH && wants(c.cargo))?;
        Some(self.crates.remove(k).cargo)
    }
}
