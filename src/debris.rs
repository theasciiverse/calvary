//! What is left of things that are destroyed, for the views only: no rule
//! reads any of it, and films show it too.
//!
//! The original throws the pieces of a unit into the air (`chunk_explosion`,
//! with models of the pieces for some), leaves the supertank's burnt hull
//! smoking where it died (`carcass`) and a charred ruin for good where any
//! building stood (`structure_death`). Its pieces burst in the air within a
//! second; ours fall, lie smoking for a while and sink into the ground.

use crate::game::{DT, Particle};
use crate::terrain::Terrain;
use crate::world::{Class, Entity};

/// Cells a second, each second.
const GRAVITY: f32 = 7.0;
/// Most pieces lying about at once; the oldest go first.
const MOST: usize = 90;

/// A piece of something, flying or lying.
#[derive(Clone, Debug)]
pub struct Piece {
    pub model: &'static str,
    pub x: f32,
    pub y: f32,
    /// Over the ground.
    pub z: f32,
    pub heading: f32,
    pub pitch: f32,
    pub scale: f32,
    v: [f32; 3],
    spin: [f32; 2],
    pub lies: bool,
    /// Seconds left; it sinks during the last two.
    pub left: f32,
}

/// Something smoking (and burning to begin with).
#[derive(Clone, Debug)]
struct Fire {
    x: f32,
    y: f32,
    spread: f32,
    left: f32,
    flames: f32,
}

#[derive(Default)]
pub struct Debris {
    pub pieces: Vec<Piece>,
    fires: Vec<Fire>,
    /// Which entities were alive last time.
    alive: Vec<bool>,
    seed: u32,
}

/// The pieces a unit flies into, the largest (which stays about where it
/// was) first, and their scale: the original's own where it has them, else
/// the burnt whole.
fn pieces(kind: &str) -> (&'static [&'static str], f32) {
    match kind {
        "stank" => (&["chunk_supertankbase", "chunk_supertanktop"], 0.316),
        "peon_tank" => (&["chunk_peon_body", "chunk_peon_turret", "chunk_peon_barrel"], 0.342),
        "rocket_tank" => (&["chunk_missiletruck_body", "chunk_missiletruck_launcher", "chunk_missiletruck_tread"], 0.3),
        "helicopter" => (&["chunk_chopper_body", "chunk_chopper_tail", "chunk_chopper_blade"], 0.3),
        "trike" => (&["chunk_trike_body", "chunk_trike_wheels", "chunk_trike_tread"], 0.2),
        "engineer" => (&["chunk_engineer_front", "chunk_engineer_rear", "chunk_engineer_tire"], 0.18),
        "car" => (&["chunk_engineer_front", "chunk_engineer_rear", "chunk_engineer_tire"], 0.24),
        "tank_buster" => (&["buster_body", "buster_rocket"], 0.3),
        "cobra_tank" => (&["super_cobra_body", "super_cobra_turret"], 0.245),
        "electric_car" => (&["elec_body", "elec_wheel"], 0.27),
        "bomb_truck" => (&["bomb_truck"], 0.21),
        "bridger" => (&["bridger_wheels"], 0.12),
        "jet" => (&["jet_body", "jet_engines"], 0.27),
        "bomber" => (&["bomber"], 0.17),
        "moneyplane" => (&["moneyplane", "moneycrate"], 0.17),
        _ => (&[], 1.0),
    }
}

impl Debris {
    /// From 0 to 1; its own sequence, so the battle's is left alone.
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Whatever has been destroyed since the last call flies apart, and all
    /// that is already in the air or alight goes on for a tick.
    pub fn step(&mut self, entities: &[Entity], terrain: &Terrain, particles: &mut Vec<Particle>) {
        for (i, e) in entities.iter().enumerate() {
            let was = self.alive.get(i).copied().unwrap_or(false);
            if was && !e.alive {
                self.destroyed(e);
            }
            if i < self.alive.len() {
                self.alive[i] = e.alive;
            } else {
                self.alive.push(e.alive);
            }
        }
        self.alive.truncate(entities.len());
        for p in &mut self.pieces {
            p.left -= DT;
            if p.lies {
                // the ice may break under it
                if terrain.cell_at(p.x, p.y).is_none_or(|c| c.water) {
                    p.left = p.left.min(1.0);
                }
                continue;
            }
            p.v[2] -= GRAVITY * DT;
            (p.x, p.y, p.z) = (p.x + p.v[0] * DT, p.y + p.v[1] * DT, p.z + p.v[2] * DT);
            (p.heading, p.pitch) = (p.heading + p.spin[0] * DT, p.pitch + p.spin[1] * DT);
            if p.z <= 0.0 && p.v[2] < 0.0 {
                p.z = 0.0;
                if p.v[2] < -2.5 {
                    // off the ground again, lower and slower
                    p.v = [p.v[0] * 0.5, p.v[1] * 0.5, -p.v[2] * 0.3];
                    p.spin = [p.spin[0] * 0.5, p.spin[1] * 0.5];
                } else {
                    // it comes to rest on its feet or on its back
                    p.lies = true;
                    p.pitch = (p.pitch / std::f32::consts::PI).round() * std::f32::consts::PI;
                }
            }
        }
        self.pieces.retain(|p| p.left > 0.0);
        let over = self.pieces.len().saturating_sub(MOST);
        self.pieces.drain(..over);

        let mut fires = std::mem::take(&mut self.fires);
        for f in &mut fires {
            f.left -= DT;
            f.flames -= DT;
            if self.rand() < 0.3 {
                let hot = f.flames > 0.0 && self.rand() < 0.5;
                let (a, r) = (self.rand() * std::f32::consts::TAU, self.rand() * f.spread);
                let life = if hot { 0.5 + self.rand() * 0.5 } else { 1.6 + self.rand() * 1.4 };
                // smoke drifts off with the wind
                let v = if hot { 0.1 } else { 0.5 };
                particles.push(Particle { x: f.x + a.cos() * r, y: f.y + a.sin() * r, vx: v, vy: v * 0.4, life, max_life: life, hot, snow: false, rise: if hot { 0.7 } else { 2.6 } });
            }
        }
        fires.retain(|f| f.left > 0.0);
        self.fires = fires;
    }

    fn destroyed(&mut self, e: &Entity) {
        // an engineer goes into what it takes, whole; rams go up with theirs
        if e.hp > 0.0 && !matches!(e.kind.as_str(), "trike" | "bomb_truck") {
            return;
        }
        match e.class {
            Class::Vehicle | Class::EnemyTank | Class::PlayerTank | Class::Plane => {
                self.scatter(&e.kind, (e.x, e.y), if e.airborne() { 2.0 } else { 0.0 }, e.heading, e.crates > 0);
            }
            Class::Tower | Class::Garage | Class::Airbase | Class::Bank | Class::Hq if e.kind != "keyhole" => {
                self.fires.push(Fire { x: e.x, y: e.y, spread: e.radius() * 0.6, left: 25.0, flames: 6.0 });
            }
            _ => {}
        }
    }

    /// A unit's pieces, from where it was, `up` over the ground.
    pub fn scatter(&mut self, kind: &str, at: (f32, f32), up: f32, heading: f32, loaded: bool) {
        let (models, scale) = pieces(kind);
        for (k, &model) in models.iter().enumerate() {
            if model == "moneycrate" && !loaded {
                continue;
            }
            let body = k == 0;
            let (a, out) = (self.rand() * std::f32::consts::TAU, if body { 0.3 } else { 1.0 + self.rand() * 1.4 });
            let v = [a.cos() * out, a.sin() * out, if body { 1.6 } else { 3.6 + self.rand() * 1.8 }];
            let spin = if body && up == 0.0 { [self.rand() - 0.5, 0.0] } else { [(self.rand() - 0.5) * 9.0, (self.rand() - 0.5) * 14.0] };
            let left = if body { 14.0 } else { 7.0 + self.rand() * 3.0 };
            self.pieces.push(Piece { model, x: at.0, y: at.1, z: up, heading, pitch: 0.0, scale, v, spin, lies: false, left });
        }
        if !models.is_empty() && up == 0.0 {
            self.fires.push(Fire { x: at.0, y: at.1, spread: 0.3, left: 11.0, flames: 3.0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Team;

    #[test]
    fn a_tank_flies_apart_comes_to_rest_and_sinks() {
        let g = crate::game::Game::new(0).unwrap();
        let mut d = Debris::default();
        let mut e = Entity::shown("peon_tank", Class::Vehicle, Team::Enemy, 300.0);
        (e.x, e.y) = (g.tank.x, g.tank.y);
        let mut smoke = Vec::new();
        let mut all = vec![e];
        d.step(&all, &g.terrain, &mut smoke);
        assert!(d.pieces.is_empty());
        (all[0].alive, all[0].hp) = (false, 0.0);
        let mut highest = 0.0f32;
        for tick in 0..30 * 16 {
            d.step(&all, &g.terrain, &mut smoke);
            highest = d.pieces.iter().map(|p| p.z).fold(highest, f32::max);
            if tick == 0 {
                assert_eq!(d.pieces.len(), 3);
            }
            if tick == 30 * 5 {
                assert!(d.pieces.iter().all(|p| p.lies && p.z == 0.0), "{:?}", d.pieces);
                assert!((d.pieces[0].x - g.tank.x).hypot(d.pieces[0].y - g.tank.y) < 1.0, "the hull stays about where it was");
            }
        }
        assert!((0.5..3.0).contains(&highest) && smoke.len() > 20, "{highest} {}", smoke.len());
        assert!(d.pieces.is_empty() && d.fires.is_empty(), "all gone again");
        // an engineer that takes a building is spent, not blown up
        let mut man = Entity::shown("engineer", Class::Vehicle, Team::Player, 100.0);
        d.step(std::slice::from_ref(&man), &g.terrain, &mut smoke);
        man.alive = false;
        d.step(&[man], &g.terrain, &mut smoke);
        assert!(d.pieces.is_empty());
    }

    #[test]
    fn every_unit_has_pieces_and_every_piece_a_model() {
        for k in crate::world::BUILDABLE.iter().chain(crate::world::AIR_UNITS.iter()).chain(["stank", "car", "moneyplane"].iter()) {
            let (models, scale) = pieces(k);
            assert!(!models.is_empty() && scale < 1.0, "{k}");
            for m in models {
                assert!(crate::models::get(m).hi[0] > 0.0, "{m}");
            }
        }
    }
}
