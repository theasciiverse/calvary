//! Sprites for everything that is not terrain: vehicles, structures and
//! scenery, drawn into one layer of pixels in the chosen picture mode
//! (`picture.rs`: half blocks, two freely coloured pixels per terminal cell,
//! or quadrants, sextants and octants, finer but two colours a cell). Braille
//! cannot do this: one foreground colour per cell swallows small parts like
//! tracks.
//!
//! Every sprite is a function from a map position to a colour, sampled 3x3 per
//! pixel: the most common colour wins if it covers most of the pixel, and thin
//! parts (barrels) win if they touch it at all. Later sprites paint over earlier
//! ones; pixels nobody painted show the terrain.

use crate::terrain::{Rgb, Terrain};
use crate::world::{Class, Entity, Team};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use crate::picture::{self, Picture};

type Paint = Option<(Rgb, bool)>;

pub struct PixelLayer {
    area: Rect,
    origin: (f32, f32),
    px_w: f32,
    px_h: f32,
    /// The picture mode and its pixels per cell (`picture.rs`).
    pic: Picture,
    nx: usize,
    ny: usize,
    px: Vec<Option<Rgb>>,
    /// Thin parts (barrels): they weigh more when a cell has to choose two
    /// colours, so they are not lost.
    thin: Vec<bool>,
}

impl PixelLayer {
    /// `cols` is columns per map cell; a cell holds the picture mode's grid
    /// of pixels (1x2 half blocks, up to 2x4 octants).
    pub fn new(area: Rect, origin: (f32, f32), cols: f32) -> PixelLayer {
        let pic = picture::current();
        let (nx, ny) = pic.grid();
        let n = area.width as usize * nx * area.height as usize * ny;
        PixelLayer { area, origin, px_w: 1.0 / (cols * nx as f32), px_h: 2.0 / (cols * ny as f32), pic, nx, ny, px: vec![None; n], thin: vec![false; n] }
    }

    pub fn pixel_size(&self) -> f32 {
        self.px_w.min(self.px_h)
    }

    /// Paint the shape `f` within `reach` map cells of (cx, cy).
    pub fn paint(&mut self, cx: f32, cy: f32, reach: f32, f: impl Fn(f32, f32) -> Paint) {
        let (w, h) = ((self.area.width as usize * self.nx) as i32, (self.area.height as usize * self.ny) as i32);
        let c0 = (((cx - reach - self.origin.0) / self.px_w).floor() as i32).max(0);
        let r0 = (((cy - reach - self.origin.1) / self.px_h).floor() as i32).max(0);
        let c1 = (((cx + reach - self.origin.0) / self.px_w).ceil() as i32).min(w - 1);
        let r1 = (((cy + reach - self.origin.1) / self.px_h).ceil() as i32).min(h - 1);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let (x0, y0) = (self.origin.0 + c as f32 * self.px_w, self.origin.1 + r as f32 * self.px_h);
                let mut samples: [Option<Rgb>; 9] = [None; 9];
                let mut thin = None;
                for (k, s) in samples.iter_mut().enumerate() {
                    let (sx, sy) = ((k % 3) as f32 + 0.5, (k / 3) as f32 + 0.5);
                    if let Some((rgb, is_thin)) = f(x0 + sx * self.px_w / 3.0, y0 + sy * self.px_h / 3.0) {
                        *s = Some(rgb);
                        if is_thin {
                            thin = Some(rgb);
                        }
                    }
                }
                let i = (r * w + c) as usize;
                if thin.is_some() {
                    self.px[i] = thin;
                    self.thin[i] = true;
                    continue;
                }
                let covered: Vec<Rgb> = samples.iter().flatten().copied().collect();
                if covered.len() < 5 {
                    continue;
                }
                self.px[i] = covered.iter().max_by_key(|c| covered.iter().filter(|d| d == c).count()).copied();
                self.thin[i] = false;
            }
        }
    }

    /// Every cell with something painted in it, with the cell's pixels: what
    /// was painted (and whether it is thin), None where nothing was.
    fn cells(&self, mut each: impl FnMut(usize, usize, &[(Option<Rgb>, bool)])) {
        let (nx, ny) = (self.nx, self.ny);
        let w = self.area.width as usize * nx;
        let mut sub = [(None, false); picture::MOST];
        for row in 0..self.area.height as usize {
            for col in 0..self.area.width as usize {
                let mut any = false;
                for j in 0..ny {
                    for i in 0..nx {
                        let k = (row * ny + j) * w + col * nx + i;
                        sub[j * nx + i] = (self.px[k], self.thin[k]);
                        any |= self.px[k].is_some();
                    }
                }
                if any {
                    each(col, row, &sub[..nx * ny]);
                }
            }
        }
    }

    /// Draw the painted pixels on black, leaving cells with no pixel untouched
    /// (the credits draw sprites over their own background).
    pub fn flush_black(&self, buf: &mut Buffer) {
        self.flush_with(buf, |_, _| (0, 0, 0));
    }

    /// Draw the painted pixels over the terrain, leaving cells with no pixel
    /// untouched (the terrain's own dots show there).
    pub fn flush(&self, buf: &mut Buffer, terrain: &Terrain) {
        self.flush_with(buf, |x, y| terrain.shaded(x, y));
    }

    fn flush_with(&self, buf: &mut Buffer, ground: impl Fn(f32, f32) -> Rgb) {
        let (nx, ny) = (self.nx, self.ny);
        let (mut colours, mut weights) = ([(0u8, 0u8, 0u8); picture::MOST], [0u32; picture::MOST]);
        self.cells(|col, row, sub| {
            for (k, &(p, thin)) in sub.iter().enumerate() {
                let (i, j) = (k % nx, k / nx);
                let (x, y) = (self.origin.0 + ((col * nx + i) as f32 + 0.5) * self.px_w, self.origin.1 + ((row * ny + j) as f32 + 0.5) * self.px_h);
                colours[k] = p.unwrap_or_else(|| ground(x, y));
                // a sprite outweighs the ground behind it, a barrel more so
                weights[k] = if thin { 6 } else if p.is_some() { 2 } else { 1 };
            }
            let cell = picture::encode_as(self.pic, &colours[..sub.len()], &weights[..sub.len()], true);
            picture::put(buf, self.area.x + col as u16, self.area.y + row as u16, cell);
        });
    }
}

fn mix(c: Rgb, to: Rgb, k: f32) -> Rgb {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k.clamp(0.0, 1.0)) as u8;
    (m(c.0, to.0), m(c.1, to.1), m(c.2, to.2))
}

fn shade(c: Rgb, f: f32) -> Rgb {
    let s = |v: u8| (v as f32 * f).clamp(0.0, 255.0) as u8;
    (s(c.0), s(c.1), s(c.2))
}

fn hash2(x: f32, y: f32) -> u32 {
    let (a, b) = ((x * 8.0).floor() as i32 as u32, (y * 8.0).floor() as i32 as u32);
    let mut h = a.wrapping_mul(0x8da6_b343) ^ b.wrapping_mul(0xd816_3841);
    h ^= h >> 13;
    h.wrapping_mul(0x2c1b_3c6d) >> 16
}

/// Team colours: the player amber (the Asciiverse accent), the computer red,
/// neutral grey.
#[derive(Clone, Copy)]
pub struct Palette {
    pub body: Rgb,
    pub front: Rgb,
    pub turret: Rgb,
    pub rim: Rgb,
    pub barrel: Rgb,
}

pub const PLAYER: Palette = Palette { body: (176, 138, 58), front: (236, 196, 108), turret: (226, 190, 104), rim: (120, 92, 40), barrel: (245, 225, 170) };
pub const ENEMY: Palette = Palette { body: (150, 50, 42), front: (214, 96, 76), turret: (196, 72, 58), rim: (90, 28, 22), barrel: (240, 176, 160) };
/// The second hostile army: steel blue.
pub const RIVAL: Palette = Palette { body: (52, 84, 140), front: (104, 146, 214), turret: (76, 112, 180), rim: (28, 44, 80), barrel: (176, 204, 240) };
/// The Watchers' Order: black hulls with a bone-white band.
pub const WATCHERS: Palette = Palette { body: (34, 32, 34), front: (210, 198, 168), turret: (52, 48, 50), rim: (210, 198, 168), barrel: (120, 112, 100) };
/// Our allies, the Finns: snow-white hulls with a blue band.
pub const ALLIES: Palette = Palette { body: (222, 226, 230), front: (40, 84, 170), turret: (200, 206, 212), rim: (40, 84, 170), barrel: (150, 160, 172) };
pub const NEUTRAL: Palette = Palette { body: (150, 150, 144), front: (196, 196, 188), turret: (178, 178, 170), rim: (90, 90, 86), barrel: (220, 220, 212) };

pub fn palette(team: Team) -> Palette {
    match team {
        Team::Player => PLAYER,
        Team::Enemy => ENEMY,
        Team::Rival => RIVAL,
        Team::Watchers => WATCHERS,
        Team::Allies => ALLIES,
        _ => NEUTRAL,
    }
}

const TRACK: Rgb = (30, 28, 24);
const TREAD: Rgb = (112, 106, 92);
const HATCH: Rgb = (60, 48, 30);
const MUZZLE: Rgb = (255, 250, 225);
const TREAD_BAND: f32 = 0.16;

/// Hull size and turret layout per vehicle, in map cells.
#[derive(Clone, Copy)]
pub struct Look {
    pub half_len: f32,
    pub half_wid: f32,
    pub track_wid: f32,
    pub turret_r: f32,
    pub turret_offset: f32,
    pub barrel_len: f32,
}

pub const SUPERTANK: Look = Look { half_len: 0.85, half_wid: 0.6, track_wid: 0.26, turret_r: 0.36, turret_offset: -0.08, barrel_len: 1.45 };

pub fn look(kind: &str) -> Look {
    let l = |half_len, half_wid, track_wid, turret_r, barrel_len| Look { half_len, half_wid, track_wid, turret_r, turret_offset: -0.05, barrel_len };
    match kind {
        "stank" => SUPERTANK,
        "cobra_tank" => l(0.7, 0.48, 0.18, 0.3, 1.1),
        "tank_buster" => l(0.5, 0.34, 0.12, 0.2, 0.9),
        "rocket_tank" => l(0.5, 0.34, 0.12, 0.22, 0.45),
        "electric_car" => l(0.42, 0.28, 0.08, 0.16, 0.35),
        "trike" => l(0.3, 0.17, 0.06, 0.0, 0.0),
        "engineer" => l(0.38, 0.26, 0.1, 0.0, 0.0),
        "bomb_truck" => l(0.5, 0.3, 0.08, 0.0, 0.0),
        "bridger" => l(0.55, 0.3, 0.08, 0.0, 0.0),
        "car" => l(0.55, 0.28, 0.06, 0.0, 0.0),
        _ => l(0.45, 0.32, 0.12, 0.2, 0.7),
    }
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub aim: f32,
    pub odometer: f32,
    /// Seconds of muzzle flash left.
    pub muzzle: f32,
    /// Seconds of hit flash left.
    pub hit: f32,
}

/// Paint a tracked vehicle: tracks with rolling treads, hull with a lighter
/// front plate, turret with rim and hatch, barrel and muzzle flash.
pub fn paint_vehicle(layer: &mut PixelLayer, look: Look, pal: Palette, pose: Pose) {
    let barrel_half = (layer.pixel_size() * 0.35).max(0.05);
    let reach = look.half_len.hypot(look.half_wid).max(look.barrel_len - look.turret_offset + 0.2 + pose.muzzle * 1.5);
    let (hx, hy) = (pose.heading.cos(), pose.heading.sin());
    let (ax, ay) = (pose.aim.cos(), pose.aim.sin());
    let (tcx, tcy) = (pose.x + hx * look.turret_offset, pose.y + hy * look.turret_offset);
    let hit = |c: Rgb| if pose.hit > 0.0 { mix(c, (255, 255, 255), 0.7) } else { c };
    layer.paint(pose.x, pose.y, reach, |x, y| {
        let (dx, dy) = (x - tcx, y - tcy);
        let (tl, tw) = (dx * ax + dy * ay, -dx * ay + dy * ax);
        if pose.muzzle > 0.0 && (tl - look.barrel_len - 0.15).hypot(tw) <= 0.15 + pose.muzzle * 1.5 {
            return Some((MUZZLE, true));
        }
        if look.barrel_len > 0.0 && (0.0..=look.barrel_len).contains(&tl) && tw.abs() <= barrel_half {
            return Some((hit(if tl > look.barrel_len - 0.16 { MUZZLE } else { pal.barrel }), true));
        }
        let r = tl.hypot(tw);
        if look.turret_r > 0.0 && r <= look.turret_r {
            let c = if r <= look.turret_r * 0.3 { HATCH } else if r >= look.turret_r - 0.07 { pal.rim } else { pal.turret };
            return Some((hit(c), false));
        }
        let (dx, dy) = (x - pose.x, y - pose.y);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if l.abs() > look.half_len || w.abs() > look.half_wid {
            return None;
        }
        if w.abs() >= look.half_wid - look.track_wid {
            // tread bands are fixed to the ground, so they roll back as the vehicle drives
            let tread = ((l + pose.odometer) / TREAD_BAND).floor().rem_euclid(2.0) == 0.0;
            return Some((hit(if tread { TREAD } else { TRACK }), false));
        }
        Some((hit(if l > look.half_len - look.half_len * 0.24 { pal.front } else { pal.body }), false))
    });
}

pub fn paint_entity(layer: &mut PixelLayer, e: &Entity, time: f32) {
    let mut pal = palette(e.team);
    if e.shut_down() {
        // dark, with only a trace of whose it was
        (pal.body, pal.front, pal.turret) = (mix(pal.body, (38, 36, 34), 0.75), mix(pal.front, (38, 36, 34), 0.75), mix(pal.turret, (38, 36, 34), 0.75));
    }
    match e.class {
        Class::Vehicle if crate::world::flies(&e.kind) => paint_aircraft(layer, e, pal, time),
        Class::Vehicle if e.kind == "nephilim" => paint_nephilim(layer, e),
        Class::Vehicle | Class::EnemyTank => {
            let pose = Pose { x: e.x, y: e.y, heading: e.heading, aim: e.heading + e.turret, odometer: e.odometer, muzzle: 0.0, hit: e.flash };
            paint_vehicle(layer, look(&e.kind), pal, pose);
            if e.kind == "bridger" {
                // the folded deck it carries
                paint_deck(layer, e.x, e.y, e.heading, 0.42, 0.22, e.flash > 0.0);
            }
            if e.kind == "car" {
                paint_cargo(layer, e.x, e.y, e.heading, e.flash > 0.0);
            }
        }
        Class::Bridge => paint_deck(layer, e.x, e.y, e.heading, BRIDGE_HALF_LEN, BRIDGE_HALF_WID, e.flash > 0.0),
        Class::PlayerTank => {}
        Class::Plane => paint_plane(layer, e, pal),
        Class::Prop => paint_prop(layer, e, time),
        Class::Relic => paint_relic(layer, e, time),
        _ if !e.alive => paint_rubble(layer, e),
        _ if matches!(e.kind.as_str(), "aircraftcarrier" | "battleship") => paint_warship(layer, e, pal),
        _ if e.kind == "keyhole" => paint_keyhole(layer, e, time),
        _ => paint_structure(layer, e, pal, time),
    }
}

fn paint_structure(layer: &mut PixelLayer, e: &Entity, pal: Palette, time: f32) {
    let (cx, cy) = (e.x, e.y);
    let hit = e.flash > 0.0;
    let lit = move |c: Rgb| if hit { mix(c, (255, 255, 255), 0.6) } else { c };
    match e.class {
        Class::Hq => layer.paint(cx, cy, 1.6, |x, y| {
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            if dx > 1.5 || dy > 1.5 {
                return None;
            }
            let c = if dx > 1.22 || dy > 1.22 {
                pal.body
            } else if dx < 0.14 || dy < 0.14 {
                (214, 210, 196)
            } else if (dx - 0.75).abs() < 0.08 || (dy - 0.75).abs() < 0.08 {
                pal.front
            } else {
                (64, 64, 62)
            };
            Some((lit(c), false))
        }),
        Class::Garage => layer.paint(cx, cy, 1.2, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            if dx.abs() > 1.1 || dy.abs() > 1.1 {
                return None;
            }
            let c = if dy > 0.55 && dx.abs() < 0.55 {
                (36, 34, 30)
            } else if ((dx + 1.1) / 0.3).floor() as i32 % 2 == 0 {
                pal.body
            } else {
                shade(pal.body, 0.82)
            };
            Some((lit(c), false))
        }),
        Class::Airbase => layer.paint(cx, cy, 1.2, |x, y| {
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            if dx > 1.1 || dy > 1.1 {
                return None;
            }
            let c = if dx > 0.95 || dy > 0.95 {
                pal.body
            } else if dx < 0.16 || dy < 0.16 {
                (206, 206, 196)
            } else {
                (84, 88, 84)
            };
            Some((lit(c), false))
        }),
        Class::Bank => layer.paint(cx, cy, 1.1, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            if dx.abs() > 1.0 || dy.abs() > 1.0 {
                return None;
            }
            let r = dx.hypot(dy);
            // the coin glints now and then
            let glint = ((time * 2.0 + cx).sin() > 0.9) as u8 as f32;
            let c = if r < 0.48 {
                mix((236, 194, 58), (255, 250, 210), glint * 0.6)
            } else if dx.abs() > 0.8 || dy.abs() > 0.8 {
                pal.body
            } else {
                (226, 220, 204)
            };
            Some((lit(c), false))
        }),
        Class::Pad => layer.paint(cx, cy, 1.0, |x, y| {
            // a pale pad with a dark rim and a ring in its side's colour
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            if dx > 0.95 || dy > 0.95 {
                return None;
            }
            let r = (x - cx).hypot(y - cy);
            let c = if dx > 0.8 || dy > 0.8 {
                (54, 52, 48)
            } else if (0.38..=0.62).contains(&r) {
                pal.body
            } else {
                (196, 192, 180)
            };
            Some((lit(c), false))
        }),
        Class::Tower if e.kind == "supergun" => {
            // the supergun (`supergun_base`, `supergun_barrel`): an armoured
            // block, a heavy turret and a long, thick barrel
            let aim = e.heading + e.turret;
            let (ax, ay) = (aim.cos(), aim.sin());
            let barrel_half = (layer.pixel_size() * 0.6).max(0.12);
            layer.paint(cx, cy, 2.0, |x, y| {
                let (dx, dy) = (x - cx, y - cy);
                let (l, w) = (dx * ax + dy * ay, -dx * ay + dy * ax);
                if (0.0..=1.9).contains(&l) && w.abs() <= barrel_half {
                    return Some((lit(if l > 1.7 { HATCH } else { pal.barrel }), true));
                }
                if dx.abs() > 0.95 || dy.abs() > 0.95 {
                    return None;
                }
                let r = dx.hypot(dy);
                let c = if r < 0.24 {
                    HATCH
                } else if r < 0.62 {
                    pal.turret
                } else if dx.abs() > 0.8 || dy.abs() > 0.8 {
                    pal.rim
                } else {
                    pal.body
                };
                Some((lit(c), false))
            });
        }
        _ => {
            // towers and other gun emplacements
            let aim = e.heading + e.turret;
            let (ax, ay) = (aim.cos(), aim.sin());
            let barrel_half = (layer.pixel_size() * 0.35).max(0.06);
            layer.paint(cx, cy, 1.0, |x, y| {
                let (dx, dy) = (x - cx, y - cy);
                let (l, w) = (dx * ax + dy * ay, -dx * ay + dy * ax);
                if (0.0..=0.95).contains(&l) && w.abs() <= barrel_half {
                    return Some((lit(pal.barrel), true));
                }
                let r = dx.hypot(dy);
                if r > 0.62 {
                    return None;
                }
                let c = if r < 0.2 { HATCH } else if r > 0.5 { pal.rim } else { pal.turret };
                Some((lit(c), false))
            });
        }
    }
}

/// Money plane: swept wings, fuselage, tail, and the gold crate slung under
/// it while it carries money. A soft shadow below sells the height.
fn paint_plane(layer: &mut PixelLayer, e: &Entity, pal: Palette) {
    let (cx, cy) = (e.x, e.y);
    let (hx, hy) = (e.heading.cos(), e.heading.sin());
    let shadow = (cx + 0.5, cy + 0.6);
    let hit = e.flash > 0.0;
    let loaded = e.crates > 0;
    let shape = move |l: f32, w: f32| {
        let fuselage = l.abs() <= 0.55 && w.abs() <= 0.08;
        let wing = l.abs() <= 0.14 + (0.5 - w.abs()) * 0.25 && w.abs() <= 0.5 && l > -0.2 && l < 0.25;
        let tail = (-0.55..=-0.38).contains(&l) && w.abs() <= 0.2;
        fuselage || wing || tail
    };
    let local = move |x: f32, y: f32, ox: f32, oy: f32| {
        let (dx, dy) = (x - ox, y - oy);
        (dx * hx + dy * hy, -dx * hy + dy * hx)
    };
    layer.paint(shadow.0, shadow.1, 0.6, |x, y| {
        let (l, w) = local(x, y, shadow.0, shadow.1);
        shape(l, w).then_some(((40, 44, 40), false))
    });
    layer.paint(cx, cy, 0.6, |x, y| {
        let (l, w) = local(x, y, cx, cy);
        if loaded && l.abs() <= 0.12 && w.abs() <= 0.12 {
            return Some(((236, 194, 58), false));
        }
        if !shape(l, w) {
            return None;
        }
        let c = if l > 0.4 { pal.front } else if w.abs() > 0.1 { pal.turret } else { pal.body };
        Some((if hit { mix(c, (255, 255, 255), 0.6) } else { c }, false))
    });
}

/// Helicopter (body, tail boom, spinning rotor), jet (delta) or bomber (long
/// straight wings), each with a shadow on the ground below.
fn paint_aircraft(layer: &mut PixelLayer, e: &Entity, pal: Palette, time: f32) {
    paint_aircraft_at(layer, &e.kind, e.x, e.y, e.heading, pal, e.flash > 0.0, time);
}

/// An aircraft sprite anywhere, without a world entity (used by the credits).
#[allow(clippy::too_many_arguments)]
pub fn paint_aircraft_at(layer: &mut PixelLayer, kind: &str, cx: f32, cy: f32, heading: f32, pal: Palette, hit: bool, time: f32) {
    let (hx, hy) = (heading.cos(), heading.sin());
    let kind = kind.to_string();
    let rotor = time * 14.0;
    let shape = move |l: f32, w: f32| -> Option<u8> {
        match kind.as_str() {
            "helicopter" => {
                let r = l.hypot(w);
                if r <= 0.62 && ((l * rotor.cos() + w * rotor.sin()).abs() < 0.05 || (-l * rotor.sin() + w * rotor.cos()).abs() < 0.05) {
                    return Some(3);
                }
                if (l - 0.05).hypot(w * 1.3) <= 0.22 {
                    return Some(1);
                }
                ((-0.6..=0.0).contains(&l) && w.abs() <= 0.05).then_some(0)
            }
            "jet" => {
                let delta = (-0.45..=0.55).contains(&l) && w.abs() <= (0.55 - l) * 0.45;
                delta.then_some(if l > 0.35 { 2 } else { 0 })
            }
            _ => {
                let body = l.abs() <= 0.5 && w.abs() <= 0.09;
                let wing = (-0.1..=0.12).contains(&l) && w.abs() <= 0.7;
                let tail = (-0.5..=-0.36).contains(&l) && w.abs() <= 0.25;
                (body || wing || tail).then_some(if l > 0.38 { 2 } else { 0 })
            }
        }
    };
    let local = move |x: f32, y: f32, ox: f32, oy: f32| {
        let (dx, dy) = (x - ox, y - oy);
        (dx * hx + dy * hy, -dx * hy + dy * hx)
    };
    let shadow = (cx + 0.6, cy + 0.7);
    layer.paint(shadow.0, shadow.1, 0.75, |x, y| {
        let (l, w) = local(x, y, shadow.0, shadow.1);
        shape(l, w).filter(|&p| p != 3).map(|_| ((40, 44, 40), false))
    });
    layer.paint(cx, cy, 0.75, |x, y| {
        let (l, w) = local(x, y, cx, cy);
        let c = match shape(l, w)? {
            1 => pal.turret,
            2 => pal.front,
            3 => (210, 210, 200),
            _ => pal.body,
        };
        Some((if hit { mix(c, (255, 255, 255), 0.6) } else { c }, false))
    });
}

/// The bridger's road, coloured from the original's own `bridger_road_top`
/// and `bridger_road_sides` textures.
pub const BRIDGE_TOP: Rgb = (132, 113, 106);
pub const BRIDGE_SIDE: Rgb = (140, 101, 21);
/// Half the deck: the `bridger_road` model is 10 by 5.8 units at the
/// original's 0.1 model scale, one cell across the gap; drawn as wide as the
/// lane the supertank can use on it (`World::on_bridge`), so it reads at
/// terminal zoom.
const BRIDGE_HALF_LEN: f32 = 0.55;
const BRIDGE_HALF_WID: f32 = 0.5;

/// A bridge deck along `dir`: road surface, yellow side rails, plank seams.
fn paint_deck(layer: &mut PixelLayer, cx: f32, cy: f32, dir: f32, hl: f32, hw: f32, hit: bool) {
    let (hx, hy) = (dir.cos(), dir.sin());
    layer.paint(cx, cy, hl.hypot(hw), |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if l.abs() > hl || w.abs() > hw {
            return None;
        }
        let c = if w.abs() > hw * 0.7 {
            BRIDGE_SIDE
        } else if ((l + hl) / 0.25).fract() < 0.18 {
            shade(BRIDGE_TOP, 0.75)
        } else {
            BRIDGE_TOP
        };
        Some((if hit { mix(c, (255, 255, 255), 0.6) } else { c }, false))
    });
}

/// A site to hold: a ring of marker posts round it, the share held so far
/// (clockwise from north) in the holder's colour, the rest dim.
pub fn paint_site(layer: &mut PixelLayer, cx: f32, cy: f32, r: f32, held: f32, team: Team) {
    let lit = palette(team).body;
    let posts = (r * 6.0).round().max(8.0);
    let size = (layer.pixel_size() * 1.2).max(0.14);
    layer.paint(cx, cy, r + size, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        if (dx.hypot(dy) - r).abs() > size {
            return None;
        }
        // angle clockwise from north, 0..1
        let a = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
        if ((a * posts).fract() - 0.5).abs() > 0.3 {
            return None;
        }
        Some((if a < held { lit } else { (70, 66, 58) }, false))
    });
}

/// A supply truck's canvas-covered load, behind its cab.
fn paint_cargo(layer: &mut PixelLayer, cx: f32, cy: f32, dir: f32, hit: bool) {
    let (hx, hy) = (dir.cos(), dir.sin());
    layer.paint(cx, cy, 0.6, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if !(-0.5..=0.15).contains(&l) || w.abs() > 0.24 {
            return None;
        }
        let c = if ((l + 0.5) / 0.16).fract() < 0.2 { (88, 92, 60) } else { (118, 124, 82) };
        Some((if hit { mix(c, (255, 255, 255), 0.6) } else { c }, false))
    });
}

/// A gap waiting for a bridger: a blinking dashed outline of the deck.
pub fn paint_gap(layer: &mut PixelLayer, cx: f32, cy: f32, dir: f32, time: f32) {
    if (time * 2.0).fract() > 0.7 {
        return;
    }
    let (hx, hy) = (dir.cos(), dir.sin());
    let (hl, hw) = (BRIDGE_HALF_LEN, BRIDGE_HALF_WID);
    let edge = (layer.pixel_size() * 1.1).max(0.1);
    layer.paint(cx, cy, hl.hypot(hw), |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if l.abs() > hl || w.abs() > hw || (hl - l.abs() > edge && hw - w.abs() > edge) {
            return None;
        }
        (((l + w) / 0.2).floor().rem_euclid(2.0) == 0.0).then_some(((236, 180, 60), false))
    });
}

fn paint_rubble(layer: &mut PixelLayer, e: &Entity) {
    let (cx, cy, r) = (e.x, e.y, e.radius() * 0.8);
    layer.paint(cx, cy, r, |x, y| {
        let h = hash2(x, y);
        ((x - cx).abs() <= r && (y - cy).abs() <= r && !h.is_multiple_of(3)).then_some((if h.is_multiple_of(2) { (58, 54, 50) } else { (92, 86, 78) }, false))
    });
}

/// Scenery from the level, by the model name.
fn paint_prop(layer: &mut PixelLayer, e: &Entity, time: f32) {
    let k = e.kind.as_str();
    let (cx, cy, th) = (e.x, e.y, e.heading);
    let has = |s: &str| k.contains(s);
    if k.starts_with("giant_") {
        paint_bones(layer, k, cx, cy, th);
        return;
    }
    if k == "reindeer" {
        paint_reindeer(layer, e);
        return;
    }
    if k == "jerustemple1" || k == "templebigfull3x4" || k == "rubble" {
        paint_jerusalem(layer, e, time);
        return;
    }
    if k == "francecastle" {
        // the original's `francecastle` (2.9 by 2.85 cells at its 0.1 model
        // scale): a Loire chateau in white stone under blue-grey slate, a
        // round tower with a conical roof at each corner
        let (hx, hy) = (th.cos(), th.sin());
        layer.paint(cx, cy, 2.0, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            for (tx, ty) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let r = (a - tx).hypot(c - ty);
                if r < 0.45 {
                    return Some((if r < 0.12 { (150, 160, 178) } else if r < 0.32 { (84, 94, 112) } else { (226, 222, 208) }, true));
                }
            }
            if a.abs() > 1.05 || c.abs() > 0.85 {
                return None;
            }
            let roof = a.abs() < 0.85 && c.abs() < 0.6;
            Some((if !roof { (226, 222, 208) } else if c.abs() < 0.08 { (120, 130, 148) } else { (92, 102, 120) }, false))
        });
        return;
    }
    if k == "cathedral" {
        // a cathedral seen from above (Calvary's own, after Chartres): the
        // nave west to east along its heading, the transept across, the
        // apse rounded at the east end, the two spires at the west front;
        // the roof the green of old copper
        let (hx, hy) = (th.cos(), th.sin());
        layer.paint(cx, cy, 5.5, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            let spire = (a + 4.3).hypot(c - 1.1).min((a + 4.3).hypot(c + 1.1));
            if spire < 0.75 {
                return Some((if spire < 0.3 { (70, 96, 84) } else { (190, 182, 162) }, true));
            }
            let nave = (-4.5..=3.0).contains(&a) && c.abs() <= 1.2;
            let transept = (0.2..=1.9).contains(&a) && c.abs() <= 3.0;
            let apse = (a - 3.0).hypot(c) <= 1.4;
            if !(nave || transept || apse) {
                return None;
            }
            let ridge = if transept && !nave { (a - 1.05).abs() < 0.2 } else { c.abs() < 0.18 };
            let edge = (nave && c.abs() > 0.95) || (transept && !nave && c.abs() > 2.75);
            Some((if ridge { (150, 182, 160) } else if edge { (172, 164, 146) } else { (104, 146, 126) }, false))
        });
        return;
    }
    if k == "cornice" {
        // a snow cornice (Calvary's own): a heavy white lip of snow across
        // the slope, its shadowed underside on the downhill side
        let (hx, hy) = (th.cos(), th.sin());
        layer.paint(cx, cy, 1.8, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (along, across) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            let half = 1.6 * (1.0 - (across / 1.7).powi(2)).max(0.0).sqrt();
            if across.abs() > 1.7 || !(-0.45..=0.35 * half / 1.6 + 0.1).contains(&along) {
                return None;
            }
            Some((if along > 0.05 { (176, 190, 206) } else { (246, 249, 252) }, false))
        });
        return;
    }
    if has("palm") || has("tree") {
        layer.paint(cx, cy, 0.45, |x, y| {
            let r = (x - cx).hypot(y - cy);
            if r > 0.42 {
                return None;
            }
            let c = if r < 0.08 {
                (96, 70, 40)
            } else if hash2(x * 2.0, y * 2.0).is_multiple_of(3) {
                (78, 150, 70)
            } else {
                (40, 104, 48)
            };
            Some((c, false))
        });
        return;
    }
    // (half length, half width, colour, oriented)
    let (hl, hw, color, oriented): (f32, f32, Rgb, bool) = if has("greeceship") {
        // the original's model is 6 cells long and 0.9 wide
        (3.0, 0.45, (92, 98, 110), true)
    } else if has("ship") || has("tug") {
        (1.1, 0.38, (92, 98, 110), true)
    } else if has("greecehouses") {
        (0.5, 0.42, (204, 98, 72), false)
    } else if k.starts_with("jeruswall") {
        // the original's Jerusalem wall pieces, 2 cells long at its 0.1 scale
        (1.0, 0.33, (188, 162, 120), true)
    } else if has("wall") {
        (0.9, 0.22, (172, 124, 98), true)
    } else if has("tent") {
        (0.7, 0.5, (224, 220, 206), true)
    } else if has("cabin") {
        (0.45, 0.35, (186, 160, 110), true)
    } else if has("house") || has("build") || has("warehouse") || has("silo") || has("lighthouse") || has("pump") || has("toilet") {
        (0.45, 0.45, (222, 212, 192), false)
    } else if has("ruins") {
        (0.35, 0.35, (196, 186, 162), false)
    } else if has("crate") {
        (0.3, 0.3, (146, 104, 60), false)
    } else if has("dock") || has("bridge") || has("barrer") {
        (0.5, 0.5, (120, 112, 98), false)
    } else {
        (0.3, 0.3, (150, 150, 140), false)
    };
    let (hx, hy) = if oriented { (th.cos(), th.sin()) } else { (1.0, 0.0) };
    let ruined = has("ruins");
    layer.paint(cx, cy, hl.hypot(hw), |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if l.abs() > hl || w.abs() > hw {
            return None;
        }
        if ruined && hash2(x, y).is_multiple_of(3) {
            return None;
        }
        // roof ridge / deck line
        let c = if w.abs() < hw * 0.18 { shade(color, 0.78) } else if w > 0.0 { shade(color, 0.9) } else { color };
        Some((c, false))
    });
}

pub const RELIC_GOLD: Rgb = (214, 168, 58);
pub const RELIC_GLOW: Rgb = (255, 238, 170);

/// A relic (Calvary's own): a small gilded casket. Lying on the ground it
/// glows in a slow pulse so it can be found; carried, it rides on its
/// carrier.
/// The original's two warship models, unused in its levels, at its 0.1
/// model scale: the carrier 3.7 cells by 1.4, a flat deck with the island
/// to starboard, the battleship 2.3 by 1.15 with a turret fore and aft.
/// Grey hulls; the side's colour on the deck markings.
fn paint_warship(layer: &mut PixelLayer, e: &Entity, pal: Palette) {
    let (cx, cy, th) = (e.x, e.y, e.heading);
    let (hx, hy) = (th.cos(), th.sin());
    let hit = e.flash > 0.0;
    let lit = move |c: Rgb| if hit { mix(c, (255, 255, 255), 0.6) } else { c };
    let carrier = e.kind == "aircraftcarrier";
    let (hl, hw) = if carrier { (1.85, 0.7) } else { (1.15, 0.5) };
    layer.paint(cx, cy, hl + 0.1, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        // a pointed bow ahead, a square stern
        let beam = if l > hl * 0.55 { hw * (1.0 - (l - hl * 0.55) / (hl * 0.45)) } else { hw };
        if l.abs() > hl || w.abs() > beam {
            return None;
        }
        let c = if carrier {
            if (0.15..0.5).contains(&w) && (-0.3..0.35).contains(&l) {
                (120, 124, 132) // the island
            } else if w.abs() < 0.05 && l > -1.5 {
                pal.front // the centre line
            } else if (l + 1.2).abs() < 0.06 && w.abs() < 0.35 {
                (226, 226, 220)
            } else {
                (88, 92, 100)
            }
        } else {
            let turret = (l - 0.55).hypot(w).min((l + 0.6).hypot(w));
            if turret < 0.24 {
                if turret < 0.08 { pal.front } else { (128, 132, 140) }
            } else if (-0.2..0.25).contains(&l) && w.abs() < 0.28 {
                (150, 154, 160) // the bridge
            } else {
                (98, 102, 110)
            }
        };
        Some((lit(c), false))
    });
}

/// A Nephilim from above (Calvary's own): a giant three times a man, its
/// pale skull ahead, broad shoulders, arms swinging as it walks. Asleep, a
/// shadow under the ground.
fn paint_nephilim(layer: &mut PixelLayer, e: &Entity) {
    let (cx, cy, th) = (e.x, e.y, e.heading);
    let (hx, hy) = (th.cos(), th.sin());
    let asleep = e.asleep;
    let hit = e.flash > 0.0;
    if !e.alive && e.pose.down > 0.7 {
        // on its face: shins, thighs, back, skull, one arm flung out ahead
        let reach = 3.1;
        layer.paint(cx, cy, reach, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            let strip = |from: f32, to: f32, mid: f32, half: f32| (from..to).contains(&a) && (c - mid).abs() < half;
            let back = (0.6..1.85).contains(&a) && c.abs() < 0.3 + 0.42 * ((a - 0.6) / 1.0).min(1.0);
            let col = if (a - 2.15).hypot(c) < 0.3 {
                shade(BONE, 0.9)
            } else if back {
                if c.abs() < 0.07 { shade(BONE, 0.75) } else { (134, 126, 118) }
            } else if strip(-0.85, 0.72, 0.25, 0.15) || strip(-0.85, 0.72, -0.25, 0.15) || strip(1.5, 2.95, 0.74, 0.13) || strip(0.3, 1.6, -0.76, 0.13) {
                (112, 105, 98)
            } else {
                return None;
            };
            Some((col, false))
        });
        return;
    }
    let swing = (e.odometer * 3.0).sin() * 0.35;
    layer.paint(cx, cy, 1.4, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        let head = (a - 0.35).hypot(c);
        let shoulders = (a / 0.42).powi(2) + (c / 0.95).powi(2);
        let arm = |side: f32| {
            let k = side * swing;
            let (ax, ay) = (a - k, c - side * 0.95);
            ax.abs() < 0.55 && ay.abs() < 0.18
        };
        if asleep {
            // lying under the ice: a dark shape, head and shoulders
            return (head < 0.36 || shoulders < 1.0 || arm(1.0) || arm(-1.0)).then_some(((70, 80, 90), false));
        }
        let col = if head < 0.32 {
            if (head - 0.16).abs() < 0.04 { (176, 166, 144) } else { BONE }
        } else if shoulders < 1.0 {
            if c.abs() < 0.12 { (120, 112, 104) } else { (154, 146, 136) }
        } else if arm(1.0) || arm(-1.0) {
            (134, 126, 118)
        } else {
            return None;
        };
        Some((if hit { mix(col, (255, 255, 255), 0.6) } else { col }, false))
    });
}

/// A reindeer from above (Calvary's own, for Lapland): a brown body, a pale
/// rump, the antlers spread ahead.
fn paint_reindeer(layer: &mut PixelLayer, e: &Entity) {
    let (cx, cy, th) = (e.x, e.y, e.heading);
    let (hx, hy) = (th.cos(), th.sin());
    layer.paint(cx, cy, 0.4, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if (a / 0.26).powi(2) + (c / 0.11).powi(2) <= 1.0 {
            return Some((if a < -0.15 { (214, 204, 186) } else { (112, 84, 58) }, false));
        }
        // antlers, a thin fork either side of the head
        let antler = (0.24..0.38).contains(&a) && (c.abs() - (a - 0.24) * 1.4).abs() < 0.04;
        antler.then_some(((196, 180, 150), true))
    });
}

/// Jerusalem's holy places and the dig's rubble. The original's
/// `jerustemple1` (one cell at its 0.1 scale): a stone house of prayer under
/// a grey dome. Its `templebigfull3x4` (3 by 4 cells) drawn as the Temple
/// Mount: a pale stone esplanade, the octagon in blue tile, the golden
/// dome. Holy sites flash when a shot lands on them. Rubble (Calvary's
/// own): a pile of broken stone.
fn paint_jerusalem(layer: &mut PixelLayer, e: &Entity, time: f32) {
    let (cx, cy, th) = (e.x, e.y, e.heading);
    let (hx, hy) = (th.cos(), th.sin());
    let hit = e.flash > 0.0 && (time * 12.0).sin() > 0.0;
    let lit = move |c: Rgb| if hit { mix(c, (255, 80, 60), 0.6) } else { c };
    match e.kind.as_str() {
        "jerustemple1" => layer.paint(cx, cy, 0.75, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            if a.abs() > 0.5 || c.abs() > 0.5 {
                return None;
            }
            let r = a.hypot(c);
            let col = if r < 0.06 {
                (226, 222, 210)
            } else if r < 0.3 {
                if dx + dy < 0.0 { (150, 150, 146) } else { (112, 112, 110) }
            } else if a.abs() > 0.42 || c.abs() > 0.42 {
                (150, 128, 96)
            } else {
                (198, 176, 136)
            };
            Some((lit(col), false))
        }),
        "templebigfull3x4" => layer.paint(cx, cy, 2.6, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let (a, c) = (dx * hx + dy * hy, -dx * hy + dy * hx);
            if a.abs() > 2.0 || c.abs() > 1.5 {
                return None;
            }
            let r = a.hypot(c);
            // an octagon: the larger of the box and its diagonal box
            let oct = a.abs().max(c.abs()).max((a.abs() + c.abs()) / std::f32::consts::SQRT_2);
            let col = if r < 0.42 {
                if (dx - dy) < -0.1 { (255, 226, 120) } else { (214, 168, 58) }
            } else if oct < 0.72 {
                (70, 110, 168)
            } else if oct < 0.8 {
                (226, 220, 200)
            } else if a.abs() > 1.85 || c.abs() > 1.35 {
                (160, 140, 108)
            } else {
                (212, 200, 172)
            };
            Some((lit(col), false))
        }),
        _ => layer.paint(cx, cy, 2.0, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let r = dx.hypot(dy) + (hash2(x * 3.0, y * 3.0) % 7) as f32 * 0.05;
            if r > 1.8 {
                return None;
            }
            let h = hash2(x * 2.0, y * 2.0) % 4;
            Some(([(150, 132, 108), (120, 104, 86), (186, 168, 140), (96, 84, 70)][h as usize], false))
        }),
    }
}

/// Whether a point, from the middle of the keyhole, is over its pit: a round
/// eye to the north and a slot widening to the south.
pub fn in_keyhole(dx: f32, dy: f32) -> bool {
    dx.hypot(dy + 0.5) < 0.88 || ((-0.2..1.35).contains(&dy) && dx.abs() < 0.3 + 0.16 * (dy + 0.2))
}

/// The keyhole (Calvary's own): a pit under Golgotha in broken paving, the
/// shape of what it is, and a glow in it that breathes.
fn paint_keyhole(layer: &mut PixelLayer, e: &Entity, time: f32) {
    let (cx, cy) = (e.x, e.y);
    let pulse = 0.5 + 0.5 * (time * 1.7).sin();
    let hit = e.flash > 0.0;
    layer.paint(cx, cy, 1.8, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let r = dx.hypot(dy);
        if r > 1.75 {
            return None;
        }
        let col = if in_keyhole(dx, dy) {
            // the wall towards the light is in the dark
            if in_keyhole(dx - 0.12, dy - 0.16) { mix((96, 26, 235), (165, 120, 255), pulse) } else { (22, 14, 34) }
        } else {
            let slab = (dy.atan2(dx) * 15.0 / std::f32::consts::TAU).floor().rem_euclid(3.0);
            shade((86, 72, 92), 0.75 + 0.15 * slab)
        };
        Some((if hit { mix(col, (255, 255, 255), 0.5) } else { col }, false))
    });
}

/// A crate somebody's end left behind: a wooden box with a lid in the color
/// of what is in it, in a ring that pulses, blinking before it goes.
pub fn paint_crate(layer: &mut PixelLayer, c: &crate::world::Crate, time: f32) {
    if c.left < 4.0 && (c.left * 4.0) as i32 % 2 == 0 {
        return;
    }
    let color = c.cargo.color();
    let pulse = 0.5 + 0.5 * (time * 5.0).sin();
    layer.paint(c.x, c.y, 1.0, |x, y| {
        let (dx, dy) = (x - c.x, y - c.y);
        if dx.abs() <= 0.34 && dy.abs() <= 0.34 {
            let edge = dx.abs().max(dy.abs()) > 0.22;
            return Some((if edge { (120, 74, 43) } else { color }, true));
        }
        let r = dx.hypot(dy);
        (0.6..=0.68 + 0.14 * pulse).contains(&r).then(|| (mix((40, 42, 46), color, 0.4 + 0.6 * pulse), false))
    });
}

fn paint_relic(layer: &mut PixelLayer, e: &Entity, time: f32) {
    let (cx, cy) = if e.carrier.is_some() { (e.x, e.y - 0.55) } else { (e.x, e.y) };
    let pulse = 0.5 + 0.5 * (time * 2.5).sin();
    let lying = e.carrier.is_none();
    layer.paint(cx, cy, 1.0, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        if dx.abs() <= 0.3 && dy.abs() <= 0.2 {
            let c = if dy < -0.08 { RELIC_GLOW } else if dx.abs() > 0.22 { shade(RELIC_GOLD, 0.75) } else { RELIC_GOLD };
            return Some((c, true));
        }
        let r = dx.hypot(dy);
        if lying && (0.62..=0.62 + 0.18 * pulse + 0.06).contains(&r) {
            return Some((mix(RELIC_GOLD, RELIC_GLOW, pulse), false));
        }
        None
    });
}

/// Bone, as the original's own `youwin.jpg` skull is coloured.
pub const BONE: Rgb = (226, 216, 190);

/// The giants' bones (Calvary's own scenery: the original has no such
/// models): `giant_skull`, `giant_spine` (vertebrae in a row),
/// `giant_ribs` (a pair across the spine) and `giant_rib` (one alone),
/// several cells long, each along its heading, head first.
fn paint_bones(layer: &mut PixelLayer, kind: &str, cx: f32, cy: f32, th: f32) {
    let (hx, hy) = (th.cos(), th.sin());
    let shadow = shade(BONE, 0.72);
    let frame = |x: f32, y: f32| {
        let (dx, dy) = (x - cx, y - cy);
        (dx * hx + dy * hy, -dx * hy + dy * hx)
    };
    match kind {
        "giant_skull" => layer.paint(cx, cy, 1.6, |x, y| {
            let (l, w) = frame(x, y);
            // cranium in front, a narrower jaw behind it, two eye sockets
            let cranium = (l / 1.2).powi(2) + (w / 0.95).powi(2) <= 1.0;
            let jaw = (-1.5..=-0.4).contains(&l) && w.abs() <= 0.55 - (-l - 0.4) * 0.15;
            if !(cranium || jaw) {
                return None;
            }
            let eye = ((l + 0.2).hypot(w.abs() - 0.42)) <= 0.22;
            let nose = (-0.75..=-0.5).contains(&l) && w.abs() <= 0.08;
            let teeth = (-1.0..=-0.9).contains(&l) && (w * 8.0).fract().abs() < 0.5;
            Some((if eye || nose { (40, 34, 30) } else if teeth || w > 0.3 { shadow } else { BONE }, false))
        }),
        "giant_spine" => layer.paint(cx, cy, 2.6, |x, y| {
            let (l, w) = frame(x, y);
            if l.abs() > 2.5 || w.abs() > 0.32 {
                return None;
            }
            // one vertebra every half cell, with a gap between
            let k = ((l + 2.5) / 0.5).fract();
            (k < 0.75).then_some((if w.abs() > 0.2 { shadow } else { BONE }, false))
        }),
        _ => layer.paint(cx, cy, 2.2, |x, y| {
            // ribs sweep out from the spine and back toward the tail:
            // `giant_ribs` is a pair across the spine (the heading runs
            // along it, head first), `giant_rib` one of them alone
            let (l, w) = frame(x, y);
            let side = if kind == "giant_ribs" { w.abs() } else { w };
            if !(0.3..=2.0).contains(&side) {
                return None;
            }
            let curve = -0.9 * (side / 2.0).powi(2);
            let d = l - curve;
            (d.abs() <= 0.12).then_some((if d < -0.03 { shadow } else { BONE }, false))
        }),
    }
}

/// A piece of a destroyed unit from above, a little north of its place while
/// it is in the air; it goes as the ground takes it.
pub fn paint_piece(layer: &mut PixelLayer, p: &crate::debris::Piece) {
    let m = crate::models::get(p.model);
    let k = p.scale * (p.left / 2.0).min(1.0);
    let (hl, hw) = ((m.hi[0] - m.lo[0]) / 2.0 * k * p.pitch.cos().abs().max(0.3), (m.hi[1] - m.lo[1]) / 2.0 * k);
    let (cx, cy) = (p.x, p.y - p.z * 0.5);
    let (hx, hy) = (p.heading.cos(), p.heading.sin());
    layer.paint(cx, cy, hl.hypot(hw), |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let (l, w) = (dx * hx + dy * hy, -dx * hy + dy * hx);
        if l.abs() > hl || w.abs() > hw {
            return None;
        }
        Some((if w.abs() < hw * 0.4 { (72, 58, 52) } else { (46, 38, 35) }, false))
    });
}

/// A thin health bar above anything that has taken damage.
pub fn paint_health(layer: &mut PixelLayer, e: &Entity) {
    if !e.alive || e.class == Class::Prop || e.hp >= e.max_hp {
        return;
    }
    let k = (e.hp / e.max_hp).clamp(0.0, 1.0);
    let half = (e.radius() * 0.9).max(0.45);
    let thick = layer.pixel_size() * 0.6;
    let y = e.y - e.radius() - thick * 2.0;
    let color = if k > 0.5 { (90, 220, 110) } else if k > 0.25 { (255, 180, 40) } else { (235, 70, 55) };
    let (x0, x1) = (e.x - half, e.x - half + 2.0 * half * k);
    layer.paint(e.x, y, half + 0.2, |x, py| {
        if (py - y).abs() > thick || x < e.x - half || x > e.x + half {
            return None;
        }
        Some((if x >= x0 && x <= x1 { color } else { (40, 40, 38) }, true))
    });
}

/// Four white corner arcs around a selected unit.
pub fn paint_selection(layer: &mut PixelLayer, e: &Entity) {
    let (cx, cy) = (e.x, e.y);
    if layer.pixel_size() > 0.3 {
        // too coarse for arcs: a single white pip above the unit
        let (px, py, h) = (cx, cy - e.radius() - layer.pixel_size(), layer.pixel_size() * 0.5);
        layer.paint(px, py, h * 2.0, |x, y| ((x - px).abs() <= h && (y - py).abs() <= h).then_some(((240, 240, 230), true)));
        return;
    }
    let r = e.radius() + 0.25;
    let thick = (layer.pixel_size() * 0.35).max(0.04);
    layer.paint(cx, cy, r + thick, |x, y| {
        let d = (x - cx).hypot(y - cy);
        // four short arcs on the diagonals, so units in a group stay readable
        let a = (y - cy).atan2(x - cx);
        ((d - r).abs() <= thick && (a * 2.0).sin().abs() > 0.8).then_some(((240, 240, 230), true))
    });
}

/// A small cross where a selected unit was sent.
pub fn paint_waypoint(layer: &mut PixelLayer, x: f32, y: f32) {
    let t = (layer.pixel_size() * 0.5).max(0.05);
    layer.paint(x, y, 0.4, |px, py| {
        let (dx, dy) = ((px - x).abs(), (py - y).abs());
        ((dx <= t && dy <= 0.35) || (dy <= t && dx <= 0.35)).then_some(((240, 240, 230), true))
    });
}
