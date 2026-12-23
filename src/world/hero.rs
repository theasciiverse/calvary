//! The computer's supertank, after `guide_hero` in `objs/ai_jim.cpp`: it
//! roams the map from one place picked at random to the next, and what it
//! meets it circles, firing rockets at another supertank, else its main
//! gun, else its machine gun. Out of everything, it goes home to rearm (the
//! original's note says it should; its code for that was never finished).

use super::*;
use crate::tank;

pub(super) struct Hero {
    entity: usize,
    shells: u32,
    bullets: u32,
    rockets: u32,
    /// Seconds before each may fire again: rocket, main gun, machine gun.
    cool: [f32; 3],
    /// Where it is going, cell by cell.
    way: Vec<(f32, f32)>,
    /// Seconds before it gives up on getting there.
    patience: f32,
    /// Which way round it circles.
    side: f32,
    refit: f32,
}

/// The original's `lastnewpos` of 300 ticks.
const PATIENCE: f32 = 30.0;
/// Strafing, a cell a second at most twice (`strafe`, `golg__human.cpp`).
const STRAFE: f32 = 2.0;
const ROCKET_RANGE: f32 = 30.0;
const GUN_RELOAD: f32 = 0.1;

impl Hero {
    fn new(entity: usize) -> Hero {
        Hero {
            entity,
            shells: tank::ammo_max("b120mm"),
            bullets: tank::ammo_max("chain_gun"),
            rockets: tank::ammo_max("heavy_rocket"),
            cool: [0.0; 3],
            way: Vec::new(),
            patience: 0.0,
            side: 1.0,
            refit: 0.0,
        }
    }
}

fn turned(from: f32, to: f32, most: f32) -> (f32, f32) {
    let off = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    (from + off.clamp(-most, most), off)
}

impl World {
    /// Forget what entity `i` had left: a new supertank comes fully armed.
    pub(super) fn rearm_hero(&mut self, i: usize) {
        self.heroes.retain(|h| h.entity != i);
    }

    pub(super) fn hero(&mut self, i: usize, target: Option<usize>, dt: f32) {
        let k = self.heroes.iter().position(|h| h.entity == i).unwrap_or(self.heroes.len());
        let mut h = if k < self.heroes.len() { self.heroes.swap_remove(k) } else { Hero::new(i) };
        for c in &mut h.cool {
            *c = (*c - dt).max(0.0);
        }
        self.refit(i, &mut h, dt);
        match target {
            Some(t) => {
                h.way.clear();
                self.circle(i, t, &mut h, dt);
            }
            None => self.roam(i, &mut h, dt),
        }
        let (x, y, team) = (self.entities[i].x, self.entities[i].y, self.entities[i].team);
        let whole = self.entities[i].hp >= self.entities[i].max_hp;
        let full = |n: u32, w: &str| n >= tank::ammo_max(w);
        let (shells, bullets, rockets) = (full(h.shells, "b120mm"), full(h.bullets, "chain_gun"), full(h.rockets, "heavy_rocket"));
        let got = self.take_crate(x, y, |c| match c {
            Cargo::Armor => !whole,
            Cargo::Rocket => !rockets,
            Cargo::Shells => !shells,
            Cargo::Bullets => !bullets,
            Cargo::Money => true,
        });
        if let Some(c) = got {
            let n = c.amount();
            match c {
                Cargo::Armor => {
                    let e = &mut self.entities[i];
                    e.hp = (e.hp + n as f32).min(e.max_hp);
                }
                Cargo::Rocket => h.rockets += n,
                Cargo::Shells => h.shells = (h.shells + n).min(tank::ammo_max("b120mm")),
                Cargo::Bullets => h.bullets = (h.bullets + n).min(tank::ammo_max("chain_gun")),
                Cargo::Money => self.money[team.index()] += n as i32,
            }
        }
        self.heroes.push(h);
    }

    /// By its own HQ it is mended and rearmed, at the player's own pace.
    fn refit(&mut self, i: usize, h: &mut Hero, dt: f32) {
        let team = self.entities[i].team;
        let Some(hq) = self.find(Class::Hq, team) else { return };
        if self.dist(i, hq) > 3.5 {
            return;
        }
        h.refit += dt;
        if h.refit < 0.25 {
            return;
        }
        h.refit -= 0.25;
        h.shells = (h.shells + 1).min(tank::ammo_max("b120mm"));
        h.bullets = (h.bullets + 5).min(tank::ammo_max("chain_gun"));
        if self.time as i32 % 5 == 0 {
            h.rockets = (h.rockets + 1).min(tank::ammo_max("heavy_rocket"));
        }
        let e = &mut self.entities[i];
        e.hp = (e.hp + e.max_hp * 0.02).min(e.max_hp);
    }

    fn circle(&mut self, i: usize, t: usize, h: &mut Hero, dt: f32) {
        let (tx, ty) = (self.entities[t].x, self.entities[t].y);
        let e = &mut self.entities[i];
        let (dx, dy) = (tx - e.x, ty - e.y);
        let want = dy.atan2(dx);
        // the turret first, the hull after it, slower
        let (aim, off) = turned(e.heading + e.turret, want, 2.0 * dt);
        let (heading, _) = turned(e.heading, want, 1.0 * dt);
        e.heading = heading;
        e.turret = aim - heading;
        let d = dx.hypot(dy) - self.entities[t].radius();
        let rival = matches!(self.entities[t].class, Class::PlayerTank | Class::EnemyTank);
        // an ally's supertank keeps the holy places too
        let holy = self.entities[i].team.friendly() && self.near_holy(tx, ty, 2.0);
        if off.abs() <= 0.2 && !holy {
            let range = |w: &str| balance::weapon(w).map_or(3.0, |s| s.range);
            if rival && d <= ROCKET_RANGE && h.rockets > 0 && h.cool[0] == 0.0 {
                h.rockets -= 1;
                h.cool[0] = tank::reload("heavy_rocket");
                self.fire(i, "heavy_rocket", t);
                if self.entities[t].class == Class::PlayerTank {
                    self.say("Enemy supertank: rocket on its way!");
                }
            } else if d <= range("b120mm") && h.shells > 0 && h.cool[1] == 0.0 {
                h.shells -= 1;
                h.cool[1] = tank::reload("b120mm");
                self.fire(i, "b120mm", t);
            } else if d <= range("chain_gun") && h.bullets > 0 && h.cool[2] == 0.0 {
                h.bullets -= 1;
                h.cool[2] = GUN_RELOAD;
                self.fire(i, "chain_gun", t);
            }
        }
        let (ahead, aside) = if d < 3.0 {
            (0.0, -0.7)
        } else if d < 8.0 {
            (0.1, 0.5)
        } else {
            (1.0, -0.1)
        };
        let (c, s) = (heading.cos(), heading.sin());
        let (ahead, aside) = (ahead * tank::TOP_SPEED * dt, aside * STRAFE * h.side * dt);
        if !self.shift(i, c * ahead - s * aside, s * ahead + c * aside) {
            // something in the way: the other way round
            h.side = -h.side;
            self.shift(i, c * ahead, s * ahead);
        }
    }

    /// Move entity `i` if the ground there is open and nothing stands on it.
    fn shift(&mut self, i: usize, dx: f32, dy: f32) -> bool {
        let (x, y) = (self.entities[i].x, self.entities[i].y);
        let (nx, ny) = (x + dx, y + dy);
        // (from inside something, a base it was built at, out is allowed)
        let solid = self.blocks(nx, ny, 0.6) && !self.blocks(x, y, 0.6);
        if solid || !self.ground_free(nx, ny) && self.ground_free(x, y) {
            return false;
        }
        let e = &mut self.entities[i];
        (e.x, e.y) = (nx, ny);
        e.odometer += dx.hypot(dy);
        true
    }

    fn roam(&mut self, i: usize, h: &mut Hero, dt: f32) {
        h.patience -= dt;
        if h.way.is_empty() || h.patience <= 0.0 {
            h.patience = PATIENCE;
            let dry = h.shells == 0 && h.bullets == 0 && h.rockets == 0;
            let hq = self.find(Class::Hq, self.entities[i].team).filter(|_| dry);
            h.way = match hq {
                Some(q) => {
                    let (x, y) = (self.entities[q].x, self.entities[q].y);
                    if self.dist(i, q) <= 3.4 {
                        return;
                    }
                    self.way_to(i, Some((x, y)))
                }
                None => self.way_to(i, None),
            };
        }
        let Some(&(tx, ty)) = h.way.first() else { return };
        let e = &mut self.entities[i];
        let (dx, dy) = (tx - e.x, ty - e.y);
        if dx.hypot(dy) < 0.5 {
            h.way.remove(0);
            return;
        }
        let (heading, off) = turned(e.heading, dy.atan2(dx), 2.0 * dt);
        e.heading = heading;
        e.turret = turned(e.turret, 0.0, 2.0 * dt).0;
        // (turns on the spot when it has far to turn)
        let step = tank::TOP_SPEED * dt * (1.0 - off.abs() / 0.9).max(0.0);
        if !self.shift(i, heading.cos() * step, heading.sin() * step) {
            h.way.clear();
        }
    }

    /// A way over open ground, cell by cell, to within 3 cells of `goal`, or
    /// to a place picked at random from all it can reach.
    fn way_to(&mut self, i: usize, goal: Option<(f32, f32)>) -> Vec<(f32, f32)> {
        let w = self.width;
        let rows = self.blocked.len() / w.max(1);
        let solids: Vec<(f32, f32, f32)> = self
            .entities
            .iter()
            .filter(|e| e.alive && matches!(e.class, Class::Hq | Class::Garage | Class::Airbase | Class::Bank | Class::Tower))
            .map(|e| (e.x, e.y, e.radius() + 0.7))
            .collect();
        let mut open: Vec<bool> = (0..w * rows).map(|c| self.ground_free((c % w) as f32 + 0.5, (c / w) as f32 + 0.5)).collect();
        for (x, y, r) in solids {
            for cy in (y - r).max(0.0) as usize..=((y + r) as usize).min(rows.saturating_sub(1)) {
                for cx in (x - r).max(0.0) as usize..=((x + r) as usize).min(w - 1) {
                    if (cx as f32 + 0.5 - x).hypot(cy as f32 + 0.5 - y) < r {
                        open[cy * w + cx] = false;
                    }
                }
            }
        }
        let (x, y) = (self.entities[i].x.max(0.0) as usize, self.entities[i].y.max(0.0) as usize);
        if x >= w || y >= rows {
            return Vec::new();
        }
        let start = y * w + x;
        let mut from = vec![usize::MAX; open.len()];
        from[start] = start;
        let mut order = vec![start];
        let mut n = 0;
        while n < order.len() {
            let c = order[n];
            n += 1;
            let (cx, cy) = ((c % w) as i32, (c / w) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let free = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < rows && open[y as usize * w + x as usize];
                // from inside its base, any way out; no cutting corners
                if !free(cx + dx, cy + dy) || open[c] && !(free(cx + dx, cy) && free(cx, cy + dy)) {
                    // still under its own building: go on looking from there
                    let (ax, ay) = (cx + dx, cy + dy);
                    let inside = !open[c] && ax >= 0 && ay >= 0 && (ax as usize) < w && (ay as usize) < rows && self.ground_free(ax as f32 + 0.5, ay as f32 + 0.5);
                    if !inside {
                        continue;
                    }
                }
                let a = (cy + dy) as usize * w + (cx + dx) as usize;
                if from[a] == usize::MAX {
                    from[a] = c;
                    order.push(a);
                }
            }
        }
        let end = match goal {
            Some((gx, gy)) => {
                let far = |c: usize| ((c % w) as f32 + 0.5 - gx).hypot((c / w) as f32 + 0.5 - gy);
                order.iter().copied().find(|&c| far(c) <= 3.0)
            }
            None => {
                let r = self.rand();
                Some(order[((r * order.len() as f32) as usize).min(order.len() - 1)])
            }
        };
        let Some(mut c) = end else { return Vec::new() };
        let mut way = Vec::new();
        while c != start {
            way.push(((c % w) as f32 + 0.5, (c / w) as f32 + 0.5));
            c = from[c];
        }
        way.reverse();
        way
    }
}
