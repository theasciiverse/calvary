//! Follow mode: the original's third-person view from behind the supertank
//! (its manual, section 3.3), drawn as a heightmap landscape the way
//! Comanche (1992) did: one ray per screen column, marched outward over the
//! heightmap, each terrain slice drawn only where it rises above what is
//! already there. Pixels (in the chosen picture mode, `picture.rs`) carry the real tile colours with hill
//! shading and distance fog into a sky gradient. What has a model
//! (`models.rs`: nearly everything) is drawn from it in flat polygons; the
//! rest (our own creatures, bones and relics, shots and blasts) is a
//! billboard. All of it is depth-tested, so
//! hills hide what is behind them.

use crate::game::Game;
use crate::models::{self, Place, V3};
use crate::sprites::{self, palette};
use crate::terrain::Rgb;
use crate::world::{flies, Class, Team};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

/// Horizontal field of view.
const FOV: f32 = 1.2;
/// How far the landscape is drawn, in map cells.
const FAR: f32 = 70.0;
/// Camera distance behind the tank.
const BACK: f32 = 7.0;
/// First person: the eye sits on the turret, this far ahead of the tank's
/// centre and this high over its ground (the original's camera is fixed to
/// the turret model, `calc_action_cam` in `objs/stank.cpp`), and the
/// horizon this far down the view.
const EYE_FWD: f32 = 0.15;
const EYE_UP: f32 = 0.85;
const HORIZON_FIRST: f32 = 0.40;
/// Where the tank should appear, as a fraction of the view's pixel height;
/// the camera height follows from it (and the screen's shape).
const TANK_AT: f32 = 0.76;
/// Where the horizon sits, as a fraction of the view's pixel height.
const HORIZON: f32 = 0.30;
/// Heights are stretched a little so hills read at terminal resolution.
const RELIEF: f32 = 1.25;

const SKY_TOP: (f32, f32, f32) = (14.0, 18.0, 40.0);
const SKY_LOW: (f32, f32, f32) = (96.0, 112.0, 140.0);

struct Frame {
    w: usize,
    h: usize,
    px: Vec<Rgb>,
    depth: Vec<f32>,
    /// The bare landscape's depth, for shadows, which fall on nothing else.
    land: Vec<f32>,
    /// Land already in shadow (shadows do not add up).
    shaded: Vec<bool>,
}

impl Frame {
    /// An n by n point (a shot, a bolt) round (x, y), so it keeps its size
    /// at any pixel scale.
    fn dot(&mut self, x: f32, y: f32, n: usize, c: Rgb, z: f32) {
        let (x0, y0) = ((x - n as f32 / 2.0 + 0.5).floor(), (y - n as f32 / 2.0 + 0.5).floor());
        for dy in 0..n {
            for dx in 0..n {
                let (px, py) = (x0 + dx as f32, y0 + dy as f32);
                if px >= 0.0 && py >= 0.0 {
                    self.set(px as usize, py as usize, c, z);
                }
            }
        }
    }

    fn set(&mut self, x: usize, y: usize, c: Rgb, z: f32) {
        if x < self.w && y < self.h {
            let i = y * self.w + x;
            if z < self.depth[i] {
                self.depth[i] = z;
                self.px[i] = c;
            }
        }
    }
}

/// Nearest a polygon is drawn; what comes closer is cut off there.
const NEAR: f32 = 0.35;

impl Frame {
    /// A flat convex polygon, its corners as (across, up, ahead) from the
    /// eye, drawn as if it were `nearer` by that much.
    fn polygon(&mut self, v: &View, pts: &[V3], colour: Rgb, nearer: f32) {
        // cut at the near plane
        let mut cut: Vec<V3> = Vec::with_capacity(pts.len() + 1);
        for (i, &a) in pts.iter().enumerate() {
            let b = pts[(i + 1) % pts.len()];
            if a[2] >= NEAR {
                cut.push(a);
            }
            if (a[2] >= NEAR) != (b[2] >= NEAR) {
                let k = (NEAR - a[2]) / (b[2] - a[2]);
                cut.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, NEAR]);
            }
        }
        if cut.len() < 3 {
            return;
        }
        // to the screen, with one over the depth, which is linear there
        let p: Vec<V3> = cut.iter().map(|q| [self.w as f32 / 2.0 + q[0] * v.focal / q[2], v.horizon - q[1] * v.focal / q[2], 1.0 / q[2]]).collect();
        for t in 1..p.len() - 1 {
            let (a, b, c) = (p[0], p[t], p[t + 1]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if area.abs() < 1e-6 {
                continue;
            }
            let span = |k: usize, n: usize| {
                let (lo, hi) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
                ((lo - 0.5).ceil().max(0.0) as usize, ((hi + 0.5).floor().max(0.0) as usize).min(n))
            };
            let ((x0, x1), (y0, y1)) = (span(0, self.w), span(1, self.h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                    let kb = (px * (c[1] - a[1]) - (c[0] - a[0]) * py) / area;
                    let kc = ((b[0] - a[0]) * py - px * (b[1] - a[1])) / area;
                    if kb < 0.0 || kc < 0.0 || kb + kc > 1.0 {
                        continue;
                    }
                    let z = 1.0 / (a[2] + (b[2] - a[2]) * kb + (c[2] - a[2]) * kc) - nearer;
                    self.set(x, y, colour, z);
                }
            }
        }
    }
}

impl View {
    /// A map point as (across, up, ahead) from the eye.
    fn from_eye(&self, p: V3) -> V3 {
        let (hx, hy) = (self.heading.cos(), self.heading.sin());
        let (dx, dy) = (p[0] - self.cam.0, p[1] - self.cam.1);
        [-dx * hy + dy * hx, p[2] - self.cam.2, dx * hx + dy * hy]
    }
}

/// The ground's rise under something `half` long either way, as drawn.
fn lie(g: &Game, x: f32, y: f32, half: f32) -> (f32, f32) {
    let h = |x, y| g.terrain.height(x, y) * RELIEF;
    let s = |a: f32, b: f32| ((a - b) / (2.0 * half)).clamp(-0.9, 0.9);
    (s(h(x + half, y), h(x - half, y)), s(h(x, y + half), h(x, y - half)))
}

/// Something to draw from its model.
struct Stand<'a> {
    kind: &'a str,
    x: f32,
    y: f32,
    heading: f32,
    turret: f32,
    lift: f32,
    /// It drives, or lies about, so it tilts with the ground.
    rolls: bool,
    /// A money plane with a crate.
    loaded: bool,
    pal: sprites::Palette,
    tint: Tint,
    /// Times its kit's scale.
    size: f32,
}

/// The outline round some points, anticlockwise.
fn outline(mut p: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let turn = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let half = |points: &mut dyn Iterator<Item = (f32, f32)>| {
        let mut out: Vec<(f32, f32)> = Vec::new();
        for c in points {
            while out.len() >= 2 && turn(out[out.len() - 2], out[out.len() - 1], c) <= 0.0 {
                out.pop();
            }
            out.push(c);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

/// Darken the bare land inside an outline on the map.
fn shadow(f: &mut Frame, g: &Game, v: &View, ring: &[(f32, f32)]) {
    spots(f, g, v, ring, |f, i, _, (mx, my)| {
        let inside = (0..ring.len()).all(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            (b.0 - a.0) * (my - a.1) - (b.1 - a.1) * (mx - a.0) >= 0.0
        });
        if inside && !f.shaded[i] {
            f.px[i] = shade(f.px[i], 0.58);
            f.shaded[i] = true;
        }
    });
}

/// Every pixel of bare land on screen near these points of the map, with its
/// depth and the spot on the map it shows.
fn spots(f: &mut Frame, g: &Game, v: &View, ring: &[(f32, f32)], mut each: impl FnMut(&mut Frame, usize, f32, (f32, f32))) {
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for &(x, y) in ring {
        // the ground may rise or fall between the corners
        for dz in [-0.6, 0.6] {
            let p = v.from_eye([x, y, g.terrain.height(x, y) * RELIEF + dz]);
            let z = p[2].max(NEAR);
            let (sx, sy) = (f.w as f32 / 2.0 + p[0] * v.focal / z, v.horizon - p[1] * v.focal / z);
            (x0, x1, y0, y1) = (x0.min(sx), x1.max(sx), y0.min(sy), y1.max(sy));
        }
    }
    let clip = |a: f32, n: usize| a.clamp(0.0, n as f32) as usize;
    let (hx, hy) = (v.heading.cos(), v.heading.sin());
    for y in clip(y0, f.h)..clip(y1.ceil(), f.h) {
        for x in clip(x0, f.w)..clip(x1.ceil(), f.w) {
            let i = y * f.w + x;
            let z = f.land[i];
            if f.depth[i] != z || z > FAR {
                continue;
            }
            let side = (x as f32 + 0.5 - f.w as f32 / 2.0) * z / v.focal;
            let (mx, my) = (v.cam.0 + hx * z - hy * side, v.cam.1 + hy * z + hx * side);
            each(f, i, z, (mx, my));
        }
    }
}

/// How deep the keyhole can be seen into, and how far its light falls round it.
const PIT: f32 = 3.4;
const PIT_LIGHT: f32 = 3.2;

/// The keyhole's pit, which the ground has no way to be: every pixel over its
/// mouth is followed on down to the wall or the bottom, and lit from below.
/// It gets the depth of what it shows, so a giant climbing out stands in it.
/// (The dig's shaft is one too, square and dark.)
fn pit(f: &mut Frame, g: &Game, v: &View, e: &crate::world::Entity) {
    let dig = e.kind == "digsite";
    let mouth = |dx: f32, dy: f32| if dig { dx.abs().max(dy.abs()) < 0.6 } else { sprites::in_keyhole(dx, dy) };
    let pulse = 0.5 + 0.5 * (g.time * 1.7).sin();
    let ground = g.terrain.height(e.x, e.y) * RELIEF;
    let r = PIT_LIGHT;
    let ring = [(e.x - r, e.y - r), (e.x + r, e.y - r), (e.x + r, e.y + r), (e.x - r, e.y + r)];
    let glow: Rgb = if e.flash > 0.0 { (220, 200, 255) } else { (126, 58, 255) };
    let far = |c: Rgb, z: f32| mix(c, SKY_LOW, (z.max(0.0) / FAR).powf(1.4));
    let light = |c: Rgb, k: f32| mix(c, (glow.0 as f32, glow.1 as f32, glow.2 as f32), k);
    spots(f, g, v, &ring, |f, i, z, (mx, my)| {
        let (dx, dy) = (mx - e.x, my - e.y);
        if !mouth(dx, dy) {
            if dig {
                return;
            }
            // its light on the ground round it
            let k = 1.0 - (dx.hypot(dy) - 1.2).max(0.0) / (PIT_LIGHT - 1.2);
            if k > 0.0 {
                f.px[i] = light(f.px[i], k * k * (0.35 + 0.25 * pulse));
            }
            return;
        }
        // on from the eye through that spot, down to a wall or the bottom
        let (ax, ay, az) = (mx - v.cam.0, my - v.cam.1, ground - v.cam.2);
        let down = (-az).max(0.05);
        let step = 0.04 / ax.hypot(ay).max(down).max(1e-3);
        let mut t = 0.0;
        while t * down < PIT && mouth(dx + ax * t, dy + ay * t) {
            t += step;
        }
        let deep = (t * down / PIT).min(1.0);
        let c = if dig {
            // sand and then stone, down into the dark
            shade(if t * down < 0.5 { (168, 142, 104) } else { (118, 100, 80) }, (1.0 - deep * 1.4).max(0.05))
        } else if deep >= 1.0 {
            mix((150, 84, 255), (178.0, 130.0, 255.0), pulse)
        } else {
            // courses of stone, darkest at the lip
            let course = (t * down / 0.42).floor();
            let k = 0.75 + 0.25 * (course * 2.3).sin();
            light(shade((62, 50, 70), k), ((0.2 + 2.6 * deep) * (0.75 + 0.3 * pulse)).min(1.0))
        };
        f.px[i] = far(c, z);
        f.depth[i] = z * (1.0 + t);
    });
    if dig {
        return;
    }
    // and a shaft of its light standing over it, behind what is in front
    let Some((sx, sy, z)) = project(v, e.x, e.y, ground) else { return };
    let (half, tall) = (1.0 * v.focal / z, 4.5 * v.focal / z);
    let far = 1.0 - (z / FAR).powf(1.4);
    for y in (sy - tall).max(0.0) as usize..(sy.max(0.0) as usize).min(f.h) {
        let up = (sy - y as f32) / tall;
        for x in (sx - half).max(0.0) as usize..((sx + half).max(0.0) as usize).min(f.w) {
            let i = y * f.w + x;
            let side = (x as f32 + 0.5 - sx) / half;
            if f.depth[i] > z {
                let k = (1.0 - side * side).max(0.0) * (1.0 - up).powf(1.5);
                f.px[i] = light(f.px[i], k * (0.3 + 0.2 * pulse) * far);
            }
        }
    }
}

/// How far a shadow falls for each cell of height, away from the light.
const SHADOW: (f32, f32) = (0.42, 0.47);

/// Draw a model and its shadow. Returns where it was put, or None when
/// there is no model for its kind.
fn draw_model(f: &mut Frame, g: &Game, v: &View, s: &Stand) -> Option<Place> {
    let mut kit = models::kit(s.kind)?;
    kit.scale *= s.size;
    let half = kit.half();
    // vehicles lie on the slope they are on; what is built stands upright
    let slope = if s.lift == 0.0 && s.rolls { lie(g, s.x, s.y, half.0 * 0.7) } else { (0.0, 0.0) };
    let ground = g.terrain.height(s.x, s.y) * RELIEF;
    let place = Place::new([s.x, s.y, ground + s.lift], s.heading, slope, kit.scale);
    // nothing of it in view
    let eye_at = v.from_eye(place.at);
    let reach = half.0.hypot(half.1) * 1.5 + 0.5;
    let edge = f.w as f32 / 2.0 / v.focal;
    if eye_at[2] < -reach || eye_at[2] > FAR || eye_at[0].abs() > eye_at[2].max(0.0) * edge + reach * 1.3 + s.lift {
        return Some(place);
    }
    let o = kit.origin();
    let hull = place.from([-o[0], -o[1], -o[2]]);
    let mut parts: Vec<(&str, Place, bool)> = kit.hull.iter().map(|&m| (m, hull, false)).collect();
    let ring = match s.kind {
        "stank" => place.from(models::STANK_RING),
        "rocket_tank" => place.from(models::RACK),
        _ => place,
    };
    parts.extend(kit.turret.iter().map(|&m| (m, ring.turned(s.turret), true)));
    match s.kind {
        "helicopter" => parts.push(("heli_blades", place.turned(g.time * 14.0), false)),
        "base_launcher" => parts[0].1 = place.turned(s.turret),
        "supergun" => parts.push(("supergun_barrel", place.turned(s.turret).from(models::MORTAR).raised(models::MORTAR_PITCH), true)),
        "moneyplane" if s.loaded => parts.push(("moneycrate", place.from(models::CRATE), false)),
        // the deck it carries is in map cells, unlike the rest of it
        "bridger" => {
            parts.retain(|p| p.0 != "deck");
            parts.push(("deck", Place::new(place.point([0.0, 0.0, 1.2]), s.heading, slope, 0.6), false));
        }
        _ => {}
    }
    put(f, g, v, &parts, ground, eye_at[2], &s.pal, s.tint);
    Some(place)
}

/// Draw a Nephilim, on its feet or climbing out of the ground.
fn draw_giant(f: &mut Frame, g: &Game, v: &View, e: &crate::world::Entity, pal: &sprites::Palette) {
    let ground = g.terrain.height(e.x, e.y) * RELIEF;
    // out of the keyhole: up first, then over its edge
    let edge = ((1.0 - e.pose.up) / 0.6).clamp(0.0, 1.0);
    let (x, y) = (e.x + e.pose.from.0 * edge, e.y + e.pose.from.1 * edge);
    // a dead one lies as the ground does
    let flat = e.pose.down.min(1.0);
    let slope = if flat > 0.0 { lie(g, e.x + e.heading.cos(), e.y + e.heading.sin(), 1.2) } else { (0.0, 0.0) };
    let slope = (slope.0 * flat, slope.1 * flat);
    let place = Place::new([x, y, ground], e.heading, slope, 1.0);
    let z = v.from_eye(place.at)[2];
    if (-2.0..FAR).contains(&z) {
        put(f, g, v, &models::giant(place, e.pose, e.odometer, e.cooldown), ground, z, pal, flash(e.flash > 0.0));
    }
}

/// How something's colors are changed.
#[derive(Clone, Copy, PartialEq)]
enum Tint {
    Plain,
    Hit,
    Burnt,
}

fn flash(hit: bool) -> Tint {
    if hit { Tint::Hit } else { Tint::Plain }
}

/// A piece of something destroyed: tumbling, or lying on the ground on
/// whichever side is down, and sinking at the end.
fn draw_piece(f: &mut Frame, g: &Game, v: &View, p: &crate::debris::Piece) {
    let ground = g.terrain.height(p.x, p.y) * RELIEF;
    let slope = if p.lies { lie(g, p.x, p.y, 0.5) } else { (0.0, 0.0) };
    let mut place = Place::new([p.x, p.y, ground + p.z], p.heading, slope, p.scale).raised(p.pitch);
    let z = v.from_eye(place.at)[2];
    if !(-1.0..FAR).contains(&z) {
        return;
    }
    let model = models::get(p.model);
    let low = model.corners(&place).map(|c| c[2]).fold(f32::MAX, f32::min) - ground;
    if p.lies || low < 0.0 {
        place.at[2] -= low.min(0.0);
    }
    let tall = (model.hi[2] - model.lo[2]) * p.scale;
    place.at[2] -= (1.0 - p.left / 2.0).max(0.0) * (tall + 0.1);
    let tint = if p.model.starts_with("chunk_") || p.model == "moneycrate" { Tint::Plain } else { Tint::Burnt };
    put(f, g, v, &[(p.model, place, false)], ground, z, &palette(Team::Scenery), tint);
}

/// Draw a model's parts and the shadow of them all on the ground, `z` ahead
/// of the eye.
#[allow(clippy::too_many_arguments)]
fn put(f: &mut Frame, g: &Game, v: &View, parts: &[(&str, Place, bool)], ground: f32, z: f32, pal: &sprites::Palette, tint: Tint) {
    // far off a shadow is less than a pixel
    if z < 40.0 {
        let mut fall = Vec::new();
        for (name, at, _) in parts.iter().filter(|p| p.0 != "heli_blades") {
            fall.extend(models::get(name).corners(at).map(|p| {
                let up = (p[2] - ground).max(0.0);
                (p[0] + up * SHADOW.0, p[1] + up * SHADOW.1)
            }));
        }
        shadow(f, g, v, &outline(fall));
    }
    let fog = (z.max(0.0) / FAR).powf(1.4);
    let eye = [v.cam.0, v.cam.1, v.cam.2];
    for (name, at, turret) in parts {
        models::get(name).faces(at, pal, *turret, eye, |pts, c| {
            let c = match tint {
                Tint::Plain => c,
                Tint::Hit => shade(c, 1.6),
                Tint::Burnt => mix(c, (54.0, 44.0, 40.0), 0.8),
            };
            let c = mix(c, SKY_LOW, fog);
            let mut seen = [[0.0; 3]; 4];
            for (p, &q) in seen.iter_mut().zip(pts) {
                *p = v.from_eye(q);
            }
            // a little nearer than it is, so uneven ground does not cut into it
            f.polygon(v, &seen[..pts.len().min(4)], c, 0.15);
        });
    }
}

fn mix(a: Rgb, b: (f32, f32, f32), k: f32) -> Rgb {
    let m = |x: u8, y: f32| (x as f32 + (y - x as f32) * k.clamp(0.0, 1.0)) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn shade(c: Rgb, f: f32) -> Rgb {
    let s = |v: u8| (v as f32 * f).clamp(0.0, 255.0) as u8;
    (s(c.0), s(c.1), s(c.2))
}

/// Where the follow camera is: behind the tank along `heading`, above the
/// ground (and never below the terrain under it).
pub fn camera(g: &Game, heading: f32, up: f32) -> (f32, f32, f32) {
    let (dx, dy) = (heading.cos(), heading.sin());
    let (x, y) = (g.tank.x - dx * BACK, g.tank.y - dy * BACK);
    // anchored to the tank's ground, so the tank keeps its place on screen;
    // raised only to stay clear of the terrain under the camera itself
    let tank_ground = g.terrain.height(g.tank.x, g.tank.y) * RELIEF;
    let own_ground = g.terrain.height(x, y) * RELIEF;
    (x, y, (tank_ground + up).max(own_ground + 1.0))
}

/// The projection for a view of `area`: horizon row and focal length (in
/// pixels) and the camera position.
struct View {
    /// Square pixels per column (`Picture::square`).
    s: usize,
    w: usize,
    h: usize,
    horizon: f32,
    focal: f32,
    cam: (f32, f32, f32),
    heading: f32,
    /// First person: from the turret, along the gun.
    first: bool,
}

fn view(g: &Game, area: Rect) -> View {
    let s = crate::picture::current().square();
    let (w, h) = (area.width as usize * s, area.height as usize * 2 * s);
    let focal = (w.max(1) as f32 / 2.0) / (FOV / 2.0).tan();
    if g.view == crate::game::View::First {
        let (t, heading) = (&g.tank, g.tank.aim());
        let cam = (t.x + heading.cos() * EYE_FWD, t.y + heading.sin() * EYE_FWD, g.terrain.height(t.x, t.y) * RELIEF + EYE_UP);
        return View { s, w, h, horizon: h as f32 * HORIZON_FIRST, focal, cam, heading, first: true };
    }
    let horizon = h as f32 * HORIZON;
    // high enough that the tank lands at TANK_AT of the view
    let up = ((TANK_AT * h as f32 - horizon) * BACK / focal).clamp(1.2, 6.0);
    View { s, w, h, horizon, focal, cam: camera(g, g.chase_heading, up), heading: g.chase_heading, first: false }
}

/// What the mouse points at in follow mode: the ground under screen cell
/// (col, row) of the view `area`, found by marching that column's ray as the
/// renderer does, or None when it points at the sky (then aim along the
/// column at full range). Also returns the column's map angle.
pub fn pick(g: &Game, area: Rect, col: u16, row: u16) -> (f32, Option<(f32, f32)>) {
    let v = view(g, area);
    let (cx, cy, cz) = v.cam;
    let a = (((col.saturating_sub(area.x) as f32 + 0.5) * v.s as f32 - v.w as f32 / 2.0) / v.focal).atan();
    let angle = v.heading + a;
    let (rx, ry) = (angle.cos(), angle.sin());
    let py = (row.saturating_sub(area.y) as f32 + 0.5) * 2.0 * v.s as f32;
    let mut dist = 0.6;
    while dist < FAR {
        let (x, y) = (cx + rx * dist, cy + ry * dist);
        if g.terrain.cell_at(x, y).is_some() {
            let sy = v.horizon + (cz - g.terrain.height(x, y) * RELIEF) * v.focal / (dist * a.cos());
            if sy <= py {
                return (angle, Some((x, y)));
            }
        }
        dist += 0.12 + dist * 0.012;
    }
    (angle, None)
}

/// A pixel of the view, for a point on the map at a height: across, down
/// and how far ahead, or None when it is out of range.
fn project(v: &View, x: f32, y: f32, zw: f32) -> Option<(f32, f32, f32)> {
    let [side, up, fwd] = v.from_eye([x, y, zw]);
    if !(0.5..=FAR).contains(&fwd) {
        return None;
    }
    Some((v.w as f32 / 2.0 + side * v.focal / fwd, v.horizon - up * v.focal / fwd, fwd))
}

pub fn draw(buf: &mut Buffer, area: Rect, g: &Game) {
    let v = view(g, area);
    if v.w == 0 || v.h == 0 {
        return;
    }
    let f = scene(g, &v);
    // out to the terminal in the chosen picture mode
    crate::picture::blit_square(buf, area, &f.px, v.s, crate::picture::current());

    // crosshair where the turret points, 12 cells out
    if !g.show_aim {
        return;
    }
    let (t, aim, sf) = (&g.tank, g.tank.aim(), v.s as f32);
    let aim_at = (t.x + aim.cos() * 12.0, t.y + aim.sin() * 12.0);
    let ground = g.terrain.height(aim_at.0, aim_at.1) * RELIEF + 0.5;
    if let Some((sx, sy, _)) = project(&v, aim_at.0, aim_at.1, ground) {
        let (cx, cy) = ((sx / sf) as i32, (sy / (2.0 * sf)) as i32);
        if cx >= 0 && cy >= 0 && (cx as u16) < area.width && (cy as u16) < area.height {
            if let Some(cell) = buf.cell_mut((area.x + cx as u16, area.y + cy as u16)) {
                cell.set_char('╋').set_fg(Color::Rgb(255, 180, 40));
            }
        }
    }
}

/// The whole picture in square pixels.
fn scene(g: &Game, v: &View) -> Frame {
    let (w, h) = (v.w, v.h);
    // pixel sizes below are for one square pixel a column; `sf` scales them
    let sf = v.s as f32;
    let heading = v.heading;
    let (horizon, focal) = (v.horizon, v.focal);
    let (cx, cy, cz) = v.cam;
    let mut f = Frame { w, h, px: vec![(0, 0, 0); w * h], depth: vec![f32::MAX; w * h], land: Vec::new(), shaded: vec![false; w * h] };

    // sky
    for y in 0..h {
        let k = (y as f32 / horizon.max(1.0)).min(1.0);
        let c = (
            (SKY_TOP.0 + (SKY_LOW.0 - SKY_TOP.0) * k) as u8,
            (SKY_TOP.1 + (SKY_LOW.1 - SKY_TOP.1) * k) as u8,
            (SKY_TOP.2 + (SKY_LOW.2 - SKY_TOP.2) * k) as u8,
        );
        for x in 0..w {
            f.px[y * w + x] = c;
        }
    }

    // terrain, one ray per column, front to back, over the cores in bands of
    // columns; each band is kept column by column, then laid into the frame
    let (hx, hy) = (heading.cos(), heading.sin());
    let march = |from: usize, band: &mut [Option<(Rgb, f32)>]| {
        for (k, column) in band.chunks_mut(h).enumerate() {
            // evenly spaced on the screen, not in angle, as everything standing
            // on the land is projected
            let a = (((from + k) as f32 + 0.5 - w as f32 / 2.0) / focal).atan();
            let (rx, ry) = ((heading + a).cos(), (heading + a).sin());
            // project along the view axis so the horizon stays straight
            let cos_a = a.cos();
            let mut lowest = h as f32;
            let mut dist = 0.6;
            while dist < FAR && lowest > 0.0 {
                let (x, y) = (cx + rx * dist, cy + ry * dist);
                let Some(cell) = g.terrain.cell_at(x, y) else {
                    dist += 0.25 + dist * 0.015;
                    continue;
                };
                let z = dist * cos_a;
                let ground = g.terrain.height(x, y) * RELIEF;
                let sy = horizon + (cz - ground) * focal / z;
                if sy < lowest {
                    let mut c = g.terrain.shaded(x, y);
                    if cell.water {
                        // a glint on the water, fixed to the ground
                        let hsh = ((x * 4.0) as i32).wrapping_mul(73856093) ^ ((y * 4.0) as i32).wrapping_mul(19349663) ^ ((g.time * 3.0) as i32);
                        if hsh.rem_euclid(29) == 0 {
                            c = shade(c, 1.5);
                        }
                    }
                    let c = mix(c, SKY_LOW, (dist / FAR).powf(1.4));
                    // nearer land is already there below `lowest`
                    let top = (sy.max(0.0) as usize).min(h);
                    for p in column[top..].iter_mut().take((lowest as usize).min(h).saturating_sub(top)) {
                        p.get_or_insert((c, z));
                    }
                    lowest = sy;
                }
                dist += 0.12 + dist * 0.012;
            }
        }
    };
    let mut land: Vec<Option<(Rgb, f32)>> = vec![None; w * h];
    let threads = if w * h < 20_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(8) };
    // more bands than threads would gain little: columns cost about the same
    let per = w.div_ceil(threads);
    std::thread::scope(|sc| {
        for (i, band) in land.chunks_mut(per * h).enumerate() {
            let march = &march;
            if threads == 1 {
                march(0, band);
            } else {
                sc.spawn(move || march(i * per, band));
            }
        }
    });
    for y in 0..h {
        for x in 0..w {
            if let Some((c, z)) = land[x * h + y] {
                f.px[y * w + x] = c;
                f.depth[y * w + x] = z;
            }
        }
    }

    f.land = f.depth.clone();

    // billboards: project a ground point and a height into the view
    let right = (-hy, hx);
    let project = |x: f32, y: f32, zw: f32| project(v, x, y, zw);
    let fog = |c: Rgb, z: f32| mix(c, SKY_LOW, (z / FAR).powf(1.4));
    // a box standing on the ground: half width, height, front and top colours
    let boxed = |f: &mut Frame, x: f32, y: f32, lift: f32, half: f32, tall: f32, front: Rgb, top: Rgb| {
        let ground = g.terrain.height(x, y) * RELIEF + lift;
        let Some((sx, sy, z)) = project(x, y, ground) else { return };
        let s = focal / z;
        let (hw, ht) = ((half * s).max(0.6), (tall * s).max(0.6));
        let (x0, x1) = ((sx - hw).round() as i32, (sx + hw).round() as i32);
        let (y0, y1) = ((sy - ht).round() as i32, sy.round() as i32);
        let cap = ((y1 - y0) as f32 * 0.25).max(1.0) as i32;
        for py in y0.max(0)..=y1.min(h as i32 - 1) {
            for px in x0.max(0)..=x1.min(w as i32 - 1) {
                let c = if py - y0 < cap { top } else { front };
                f.set(px as usize, py as usize, fog(c, z), z - 0.05);
            }
        }
    };

    for e in g.world.entities.iter().filter(|e| e.alive && matches!(e.kind.as_str(), "keyhole" | "digsite") && project(e.x, e.y, 0.0).is_some()) {
        pit(&mut f, g, v, e);
    }
    for (n, e) in g.world.entities.iter().enumerate() {
        if e.class == Class::PlayerTank || !g.world.seen(e) {
            continue;
        }
        if !e.alive && e.kind == "nephilim" {
            if e.pose.down < 2.0 {
                draw_giant(&mut f, g, v, e, &palette(e.team));
            }
            continue;
        }
        // nothing standing between the camera and the tank: it would hide it
        let (dx, dy) = (e.x - cx, e.y - cy);
        if !v.first && dx * hx + dy * hy < BACK - 0.6 && (dx * right.0 + dy * right.1).abs() < 1.6 + e.radius() {
            continue;
        }
        let alive = e.alive;
        // units leave their pieces (`debris`); what is cleared away, nothing
        if !alive && matches!(e.class, Class::Vehicle | Class::EnemyTank | Class::Plane | Class::Prop | Class::Relic | Class::Bridge | Class::Pad) {
            continue;
        }
        let pal = palette(e.team);
        let k = e.kind.as_str();
        let (half, tall, lift, front, top): (f32, f32, f32, Rgb, Rgb) = match e.class {
            Class::PlayerTank => continue,
            Class::Hq => (1.5, 0.7, 0.0, pal.body, pal.front),
            Class::Airbase if k == "aircraftcarrier" => (1.85, 0.6, 0.0, (88, 92, 100), (120, 124, 132)),
            Class::Tower if k == "battleship" => (1.15, 0.7, 0.0, (98, 102, 110), (150, 154, 160)),
            // under the ground, nothing to see
            Class::Vehicle if e.asleep => continue,
            Class::Vehicle if k == "nephilim" => (0.55, models::GIANT * e.pose.up, 0.0, (134, 126, 118), (154, 146, 136)),
            Class::Garage | Class::Airbase => (1.1, 1.0, 0.0, pal.body, pal.front),
            Class::Bank => (1.0, 1.2, 0.0, (226, 220, 204), (236, 194, 58)),
            Class::Tower if k == "keyhole" => (1.5, 0.15, 0.0, (20, 14, 22), (150, 40, 200)),
            Class::Tower if k == "supergun" => (0.8, 1.1, 0.0, pal.body, pal.turret),
            Class::Tower => (0.35, 1.8, 0.0, pal.body, pal.turret),
            Class::Plane => (0.5, 0.25, 3.0, pal.body, pal.front),
            Class::Bridge => (0.5, 0.1, 0.0, sprites::BRIDGE_SIDE, sprites::BRIDGE_TOP),
            Class::Pad => (0.9, 0.12, 0.0, (120, 118, 112), pal.body),
            Class::Relic => (0.3, 0.35, if e.carrier.is_some() { 0.7 } else { 0.0 }, sprites::RELIC_GOLD, sprites::RELIC_GLOW),
            Class::Vehicle if flies(k) => (0.5, 0.3, 3.0, pal.body, pal.front),
            Class::Vehicle | Class::EnemyTank => (e.radius() * 0.9, 0.55, 0.0, pal.body, pal.turret),
            Class::Prop if k == "jerustemple1" => (0.5, 1.0, 0.0, (176, 154, 116), (198, 176, 136)),
            Class::Prop if k == "templebigfull3x4" => (1.8, 0.45, 0.0, (176, 160, 128), (212, 200, 172)),
            Class::Prop if k.starts_with("jeruswall") => (1.0, 1.5, 0.0, (170, 146, 108), (196, 172, 130)),
            Class::Prop if k == "francecastle" => (1.45, 1.6, 0.0, (226, 222, 208), (92, 102, 120)),
            Class::Prop if k == "cathedral" => (3.5, 2.6, 0.0, (190, 182, 162), (104, 146, 126)),
            Class::Prop if k.contains("wall") => (0.6, 0.7, 0.0, (150, 106, 84), (172, 124, 98)),
            Class::Prop if k.contains("palm") || k.contains("tree") => (0.3, 1.6, 0.0, (52, 120, 56), (80, 160, 70)),
            Class::Prop if k.contains("house") || k.contains("build") => (0.5, 0.8, 0.0, (222, 212, 192), (204, 98, 72)),
            Class::Prop if k.contains("tent") => (0.6, 0.5, 0.0, (204, 200, 186), (234, 230, 216)),
            Class::Prop if k.contains("cabin") => (0.4, 0.45, 0.0, (160, 136, 90), (196, 170, 118)),
            Class::Prop if k.contains("ruins") => (0.35, 0.6, 0.0, (196, 186, 162), (210, 200, 176)),
            Class::Prop if k.contains("greeceship") => (2.0, 0.8, 0.0, (92, 98, 110), (120, 126, 138)),
            Class::Prop if k.contains("ship") || k.contains("tug") => (1.0, 0.6, 0.0, (92, 98, 110), (120, 126, 138)),
            Class::Prop => (0.3, 0.35, 0.0, (150, 150, 140), (176, 176, 166)),
        };
        // (a laid bridge is an entity of the kind that laid it)
        let shape = if e.class == Class::Bridge { "bridge" } else { k };
        let shape = match (alive, k) {
            (true, _) => shape,
            (false, "keyhole") => "keyhole_shut",
            (false, _) => "wreck",
        };
        let model = models::kit(shape);
        // a ruin is as big as what stood there
        let size = if shape == "wreck" { e.radius() * 0.8 } else { 1.0 };
        let (half, tall) = model.map_or((half, tall), |m| (m.half().0.min(1.5), m.tall()));
        let (front, top) = if e.flash > 0.0 { (shade(front, 1.6), shade(top, 1.6)) } else { (front, top) };
        if model.is_some() {
            draw_model(&mut f, g, v, &Stand { kind: shape, x: e.x, y: e.y, heading: e.heading, turret: e.turret, lift, rolls: matches!(e.class, Class::Vehicle | Class::EnemyTank) || k.starts_with("giant_"), loaded: e.crates > 0, pal, tint: if e.shut_down() { Tint::Burnt } else { flash(e.flash > 0.0) }, size });
        } else if k == "nephilim" && alive {
            draw_giant(&mut f, g, v, e, &pal);
        } else if k == "reindeer" && alive {
            let ground = g.terrain.height(e.x, e.y) * RELIEF;
            let place = Place::new([e.x, e.y, ground], e.heading, lie(g, e.x, e.y, 0.25), 1.1);
            let z = v.from_eye(place.at)[2];
            if (0.0..FAR).contains(&z) {
                put(&mut f, g, v, &models::reindeer(place, e.pose.stride, e.odometer, g.time, n as f32 * 2.4), ground, z, &pal, Tint::Plain);
            }
        } else {
            boxed(&mut f, e.x, e.y, lift, half, tall, front, top);
        }
        // a health bar over anything hurt
        if alive && e.class != Class::Prop && e.hp < e.max_hp && e.team != Team::Scenery {
            let ground = g.terrain.height(e.x, e.y) * RELIEF + lift + tall + 0.4;
            // (off the top of the view there is no bar)
            if let Some((sx, sy, z)) = project(e.x, e.y, ground).filter(|p| p.1 >= 0.0) {
                let hw = (half * focal / z).max(2.0 * sf);
                let kf = (e.hp / e.max_hp).clamp(0.0, 1.0);
                let c = if kf > 0.5 { (90, 220, 110) } else if kf > 0.25 { (255, 180, 40) } else { (235, 70, 55) };
                let (x0, x1) = ((sx - hw) as i32, (sx + hw) as i32);
                for px in x0.max(0)..=x1.min(w as i32 - 1) {
                    let on = (px - x0) as f32 <= (x1 - x0) as f32 * kf;
                    for dy in 0..v.s {
                        f.set(px as usize, sy as usize + dy, if on { c } else { (40, 40, 38) }, z - 0.2);
                    }
                }
            }
        }
    }

    for c in &g.world.crates {
        // turning where it lies, blinking before it goes
        if c.left < 4.0 && (c.left * 4.0) as i32 % 2 == 0 {
            continue;
        }
        draw_model(&mut f, g, v, &Stand { kind: c.cargo.model(), x: c.x, y: c.y, heading: c.left, turret: 0.0, lift: 0.45, rolls: false, loaded: false, pal: sprites::PLAYER, tint: Tint::Plain, size: 1.0 });
    }
    for p in &g.debris.pieces {
        draw_piece(&mut f, g, v, p);
    }

    // the supertank in front of the camera: hull, turret, barrel along the aim
    let t = &g.tank;
    let hit = g.world.player_tank.is_some_and(|i| g.world.entities[i].flash > 0.0);
    let base = g.terrain.height(t.x, t.y) * RELIEF;
    let aim = t.aim();
    // (in first person only the barrel, running out ahead of the eye)
    let gone = g.world.player_tank.is_some_and(|i| !g.world.entities[i].alive);
    let place = if v.first || gone { None } else { draw_model(&mut f, g, v, &Stand { kind: "stank", x: t.x, y: t.y, heading: t.heading, turret: t.turret, lift: 0.0, rolls: true, loaded: false, pal: sprites::PLAYER, tint: flash(hit), size: 1.0 }) };
    // a point on the gun, this far out from the turret's middle: it tilts
    // with the hull it sits on
    let gun = |d: f32| match &place {
        Some(p) => {
            let unit = models::kit("stank").map_or(1.0, |k| k.scale);
            p.turned(t.turret).point([d / unit, 0.0, 0.6 / unit])
        }
        None => [t.x + aim.cos() * d, t.y + aim.sin() * d, base + 0.62],
    };
    // the barrel: a solid tube from the turret to the muzzle, sampled densely
    // and rounded (not truncated), as thick as a 0.08-cell tube at its
    // distance, so it tapers into the scene instead of stepping
    let (from, to) = (0.05f32, 1.55f32);
    let steps = if v.first { 400 } else { 64 };
    for k in 0..if gone { 0 } else { steps + 1 } {
        let kk = k as f32 / steps as f32;
        let d = from + (to - from) * kk;
        let [x, y, zw] = gun(d);
        let Some((sx, sy, z)) = project(x, y, zw) else { continue };
        // thinner from the turret itself, where the near end is right under the eye
        let r = if v.first { (0.05 * focal / z).clamp(0.5 * sf, 1.5 * sf) } else { (0.08 * focal / z).clamp(0.5 * sf, 3.0 * sf) };
        let tip = kk > 0.88;
        let c = if tip && t.flash > 0.0 { (255, 250, 225) } else if tip { (255, 238, 196) } else { (232, 206, 140) };
        let (x0, x1) = ((sx - r).round() as i32, (sx + r).round() as i32 - 1);
        let (y0, y1) = ((sy - r * 0.6).round() as i32, (sy + r * 0.6).round() as i32 - 1);
        for py in y0..=y1.max(y0) {
            for px in x0..=x1.max(x0) {
                if px >= 0 && py >= 0 {
                    f.set(px as usize, py as usize, c, z - 0.3);
                }
            }
        }
    }
    // muzzle flash
    if t.flash > 0.0 {
        let [x, y, zw] = gun(to + 0.3);
        if let Some((sx, sy, z)) = project(x, y, zw) {
            let r = ((0.3 + t.flash * 2.0) * focal / z).clamp(sf, 6.0 * sf) as i32;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy <= r * r {
                        let (x, y) = (sx.round() as i32 + dx, sy.round() as i32 + dy);
                        if x >= 0 && y >= 0 {
                            f.set(x as usize, y as usize, (255, 245, 200), z - 0.4);
                        }
                    }
                }
            }
        }
    }

    // shots and blasts, as bright points
    for s in &g.shots {
        if let Some((sx, sy, z)) = project(s.x, s.y, s.z * RELIEF) {
            f.dot(sx, sy, v.s, (255, 250, 230), z - 0.1);
        }
    }
    for b in &g.world.bolts {
        // an electric beam or bolt hits at once: the whole way of it
        if b.speed == 0.0 && b.from != b.to {
            let steps = ((b.to.0 - b.from.0).hypot(b.to.1 - b.from.1) / 0.06).ceil().max(1.0) as usize;
            let (h0, h1) = (g.terrain.height(b.from.0, b.from.1) * RELIEF + 1.0, g.terrain.height(b.to.0, b.to.1) * RELIEF + 0.4);
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let at = (b.from.0 + (b.to.0 - b.from.0) * t, b.from.1 + (b.to.1 - b.from.1) * t);
                if let Some((sx, sy, z)) = project(at.0, at.1, h0 + (h1 - h0) * t) {
                    f.dot(sx, sy, v.s, (170, 215, 255), z - 0.1);
                }
            }
            continue;
        }
        let mut ground = g.terrain.height(b.x, b.y) * RELIEF + 0.6;
        if crate::render::lobbed(b.weapon).is_some() {
            // a supergun's shell or a volcanic bomb climbs and falls on its arc
            let total = (b.to.0 - b.from.0).hypot(b.to.1 - b.from.1).max(1e-3);
            let t = 1.0 - (b.to.0 - b.x).hypot(b.to.1 - b.y) / total;
            ground += 4.0 * total * 0.3 * t * (1.0 - t) * RELIEF;
        }
        if let Some((sx, sy, z)) = project(b.x, b.y, ground) {
            f.dot(sx, sy, v.s, (255, 200, 120), z - 0.1);
        }
    }
    for p in &g.particles {
        let kk = p.life / p.max_life;
        let ground = g.terrain.height(p.x, p.y) * RELIEF + (1.0 - kk) * p.rise;
        if let Some((sx, sy, z)) = project(p.x, p.y, ground) {
            let c = if p.hot {
                (255, (90.0 + 165.0 * kk) as u8, (40.0 * kk) as u8)
            } else if p.snow {
                shade((244, 248, 252), 0.75 + kk * 0.25)
            } else {
                shade((150, 150, 150), 0.5 + kk * 0.5)
            };
            let r = (0.12 * focal / z).clamp(0.0, 2.0 * sf) as i32;
            for dy in -r..=r {
                for dx in -r..=r {
                    let (x, y) = (sx as i32 + dx, sy as i32 + dy);
                    if x >= 0 && y >= 0 {
                        f.set(x as usize, y as usize, c, z - 0.1);
                    }
                }
            }
        }
    }

    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, View as GameView};

    /// The mouse picks the ground the renderer drew: the screen centre at the
    /// tank's row lands on the ground by the tank, the top row is sky.
    #[test]
    fn picking_matches_the_projection() {
        let mut g = Game::new(0).unwrap();
        g.view = crate::game::View::Chase;
        g.chase_heading = g.tank.heading;
        let area = Rect::new(0, 0, 160, 42);
        let tank_row = (TANK_AT * area.height as f32) as u16;
        let (angle, ground) = pick(&g, area, area.width / 2, tank_row);
        assert!((angle - g.tank.heading).abs() < 0.02);
        let (x, y) = ground.expect("ground under the tank");
        assert!((x - g.tank.x).hypot(y - g.tank.y) < 2.0, "picked ({x:.1},{y:.1}), tank at ({:.1},{:.1})", g.tank.x, g.tank.y);
        assert!(pick(&g, area, area.width / 2, 0).1.is_none(), "top row is sky");
    }

    /// `cargo test --release chase_pictures -- --ignored`: the follow and
    /// first person views as pictures, 8x16 pixels a cell, into the folder
    /// CHASE_OUT names.
    #[test]
    #[ignore]
    fn chase_pictures() {
        let out = std::path::PathBuf::from(std::env::var("CHASE_OUT").expect("CHASE_OUT=folder"));
        for (view, vname) in [(GameView::Chase, "follow"), (GameView::First, "first")] {
            for p in crate::picture::ALL {
                crate::picture::set(p);
                let mut g = Game::new(0).unwrap();
                g.view = view;
                let t = (g.tank.x, g.tank.y, g.tank.heading);
                g.tank.heading = t.2 + 0.35;
                g.tank.turret = -0.5;
                g.chase_heading = t.2;
                let (hx, hy) = (t.2.cos(), t.2.sin());
                for (kind, team, ahead, side, turn, turret) in [
                    ("peon_tank", Team::Player, 3.5, -2.5, 0.2, 0.3),
                    ("peon_tank", Team::Enemy, 5.0, 3.0, 2.6, 0.4),
                    ("peon_tank", Team::Rival, 9.0, 0.5, 1.6, 0.8),
                    ("helicopter", Team::Enemy, 5.0, -4.0, 2.2, 0.0),
                    ("garage", Team::Enemy, 11.0, 5.0, 2.5, 0.0),
                ] {
                    let class = if kind == "garage" { Class::Garage } else { Class::Vehicle };
                    let mut e = crate::world::Entity::shown(kind, class, team, 100.0);
                    (e.x, e.y) = (t.0 + hx * ahead - hy * side, t.1 + hy * ahead + hx * side);
                    (e.heading, e.turret) = (t.2 + turn, turret);
                    g.world.entities.push(e);
                }
                let (w, h) = (160u16, 45u16);
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(area);
                draw(&mut buf, area, &g);
                std::fs::write(out.join(format!("{vname}-{}.ppm", p.name())), pixels(&buf, area, p)).unwrap();
            }
        }
        crate::picture::set(crate::picture::Picture::Half);
    }

    /// `cargo test --release photo -- --ignored`: scenes for the project page
    /// (docs/shots.txt), staged on the game's maps and played for some
    /// seconds, as the follow or first person view shows them. SHOTS names
    /// the list, CHASE_OUT the folder; ONLY=name takes just one.
    #[test]
    #[ignore]
    fn photo() {
        let out = std::path::PathBuf::from(std::env::var("CHASE_OUT").expect("CHASE_OUT=folder"));
        let list = std::fs::read_to_string(std::env::var("SHOTS").unwrap_or("docs/shots.txt".into())).unwrap();
        let only = std::env::var("ONLY").ok();
        for block in list.split("\nshot ").skip(1) {
            let mut lines = block.lines();
            let head: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
            let name = head[0];
            if only.as_deref().is_some_and(|o| o != name) {
                continue;
            }
            let get = |k: &str, or: &'static str| head.iter().find_map(|w| w.strip_prefix(k)?.strip_prefix('=')).map_or(or.to_string(), str::to_string);
            let nums = |s: String| s.split(',').map(|n| n.parse::<f32>().unwrap()).collect::<Vec<_>>();
            let (level, title, _) = crate::cmap::parse(&std::fs::read_to_string(format!("maps/{}.cmap", get("map", ""))).unwrap()).unwrap();
            let mut g = Game::from_level(&title, &level);
            let (at, face) = (nums(get("at", "0,0")), nums(get("face", "0"))[0].to_radians());
            (g.tank.x, g.tank.y, g.tank.heading, g.chase_heading) = (at[0], at[1], face + nums(get("hull", "0"))[0].to_radians(), face);
            g.tank.turret = nums(get("aim", "0"))[0].to_radians();
            g.lock = false;
            g.view = match get("view", "follow").as_str() {
                "first" => GameView::First,
                "above" => GameView::Tactical,
                _ => GameView::Chase,
            };
            if g.view == GameView::Tactical {
                g.zoom_by(1);
            }
            let (hx, hy) = (face.cos(), face.sin());
            for l in lines.map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|l| l.len() >= 5) {
                let team = Team::from_player(l[1].parse().unwrap());
                let n = |i: usize| l[i].parse::<f32>().unwrap();
                let class = if matches!(l[0], "turret" | "tower_missile" | "tower_electric" | "supergun") { Class::Tower } else { Class::Vehicle };
                // `hp=N`: how much the enemy's take; ours are hard to kill
                let hp = if team == Team::Player { 3000.0 } else { nums(get("hp", "3000"))[0] };
                let mut e = crate::world::Entity::shown(l[0], class, team, hp);
                (e.x, e.y) = (at[0] + hx * n(2) - hy * n(3), at[1] + hy * n(2) + hx * n(3));
                (e.heading, e.order) = (face + n(4).to_radians(), crate::world::Order::Hold);
                // `go AHEAD RIGHT`: on its way to there
                if l.len() == 8 && l[5] == "go" {
                    e.order = crate::world::Order::Move(at[0] + hx * n(6) - hy * n(7), at[1] + hy * n(6) + hx * n(7));
                }
                if l[0] == "nephilim" {
                    e.pose = crate::world::Pose { stride: l.get(5).map_or(0.0, |s| s.parse().unwrap()), stamp: l.get(6).map_or(0.0, |s| s.parse().unwrap()), ..crate::world::Pose::UP };
                }
                g.world.entities.push(e);
            }
            let pic = *crate::picture::ALL.iter().find(|p| p.name() == get("mode", "octant")).unwrap();
            crate::picture::set(pic);
            let held = g.tank.clone();
            // `film=FROM,TO,FPS` takes every frame of a stretch
            let secs = match nums(get("film", "0"))[..] {
                [from, to, fps] => (0..((to - from) * fps) as i32).map(|i| from + i as f32 / fps).collect(),
                _ => nums(get("secs", "0")),
            };
            // `drive=SEC:THROTTLE:TURN,...`: played for real and written as a
            // video, NAME.mp4, with its sounds in NAME.sounds (the trailer)
            let drive: Vec<[f32; 3]> = get("drive", "").split(',').filter(|d| !d.is_empty()).map(|d| std::array::from_fn(|i| d.split(':').nth(i).unwrap().parse().unwrap())).collect();
            if !drive.is_empty() {
                g.lock = true;
                let (skip, fire) = (nums(get("skip", "0"))[0], nums(get("firing", "0,99")));
                film(&mut g, &out.join(name), (nums(get("cols", "200"))[0] as u16, nums(get("rows", "56"))[0] as u16), skip, nums(get("len", "6"))[0], |t| {
                    let d = drive.iter().rev().find(|d| d[0] <= t).unwrap();
                    let on = t >= fire[0] && t < fire[1];
                    crate::tank::Controls { throttle: Some(d[1]), turn: d[2], fire_main: on, fire_chain: on, fire_missile: get("rocket", "99").parse::<f32>().is_ok_and(|r| (r..r + 0.1).contains(&t)), ..Default::default() }
                });
                continue;
            }
            let mut tick = 0;
            for (k, s) in secs.iter().enumerate() {
                while tick < (s * 30.0) as i32 {
                    tick += 1;
                    let fire = get("fire", "0") == "1";
                    g.update(&crate::tank::Controls { fire_main: fire, fire_chain: fire, ..Default::default() });
                    // `whole=1`: nothing is worn down, so no health bars
                    if get("whole", "0") == "1" {
                        g.world.entities.iter_mut().filter(|e| e.alive).for_each(|e| e.hp = e.max_hp);
                    }
                    (g.tank.x, g.tank.y, g.tank.heading, g.tank.turret, g.chase_heading) = (held.x, held.y, held.heading, held.turret, face);
                    g.tank.main_ammo = held.main_ammo;
                    if let Some(i) = g.world.player_tank {
                        g.world.entities[i].hp = g.world.entities[i].max_hp;
                    }
                }
                let area = Rect::new(0, 0, nums(get("cols", "200"))[0] as u16, nums(get("rows", "56"))[0] as u16);
                g.show_aim = false;
                let mut buf = Buffer::empty(area);
                draw(&mut buf, area, &g);
                std::fs::write(out.join(format!("{name}-{k:03}.ppm")), pixels(&buf, area, pic)).unwrap();
            }
        }
        crate::picture::set(crate::picture::Picture::Half);
    }

    /// `len` seconds of play after `skip`, as OUT.mp4 (by ffmpeg) and the
    /// sounds the supertank would hear, a line each: second, volume, file.
    fn film(g: &mut Game, out: &std::path::Path, size: (u16, u16), skip: f32, len: f32, controls: impl Fn(f32) -> crate::tank::Controls) {
        use std::io::Write;
        let area = Rect::new(0, 0, size.0, size.1);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(size.0, size.1)).unwrap();
        let mut ffmpeg = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "image2pipe", "-c:v", "ppm", "-framerate", "30", "-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "12", "-pix_fmt", "yuv420p"])
            .arg(out.with_extension("mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (mut sounds, from) = (String::new(), (skip * 30.0) as i32);
        g.show_aim = false;
        for tick in 0..from + (len * 30.0) as i32 {
            // the star of the film does not die
            if let Some(i) = g.world.player_tank {
                (g.world.entities[i].hp, g.world.entities[i].max_hp) = (1e6, 1e6);
            }
            g.tank.main_ammo = g.tank.main_ammo.max(10);
            g.update(&controls(tick as f32 / 30.0));
            g.world.messages.clear();
            crate::render::follow_camera(g, area);
            for s in std::mem::take(&mut g.world.sounds) {
                let far = s.at.map_or(0.0, |(x, y)| (x - g.tank.x).hypot(y - g.tank.y));
                let volume = s.volume * (1.0 - far / 28.0).max(0.0);
                if tick >= from && volume > 0.02 {
                    sounds += &format!("{:.3} {volume:.3} {}\n", (tick - from) as f32 / 30.0, s.name);
                }
            }
            if tick >= from {
                term.draw(|f| crate::render::draw_view(f, area, g)).unwrap();
                ffmpeg.stdin.as_mut().unwrap().write_all(&pixels(term.backend().buffer(), area, crate::picture::current())).unwrap();
            }
        }
        drop(ffmpeg.stdin.take());
        assert!(ffmpeg.wait().unwrap().success());
        std::fs::write(out.with_extension("sounds"), sounds).unwrap();
    }

    /// A drawn view as a ppm picture, 8x16 pixels a cell.
    fn pixels(buf: &Buffer, area: Rect, p: crate::picture::Picture) -> Vec<u8> {
        use ratatui::symbols::pixel::{OCTANTS, QUADRANTS, SEXTANTS};
        let (w, h) = (area.width as usize, area.height as usize);
        let (nx, ny) = p.grid();
        let mut ppm = format!("P6 {} {} 255\n", w * 8, h * 16).into_bytes();
        for y in 0..h * 16 {
            for x in 0..w * 8 {
                let cell = &buf[((x / 8) as u16, (y / 16) as u16)];
                let ch = cell.symbol().chars().next().unwrap();
                let bit = (y % 16) * ny / 16 * nx + (x % 8) * nx / 8;
                let of = |t: &[char]| t.iter().position(|&c| c == ch).unwrap_or(0) >> bit & 1 == 1;
                let ink = match p {
                    // the dots of the view from above
                    _ if ('\u{2800}'..='\u{28FF}').contains(&ch) => {
                        let dot = [[0, 3], [1, 4], [2, 5], [6, 7]][y % 16 / 4][x % 8 / 4];
                        (ch as u32 >> dot) & 1 == 1 && (1..3).contains(&(y % 4)) && (1..3).contains(&(x % 4))
                    }
                    crate::picture::Picture::Half => ch == '▀' && bit == 0,
                    crate::picture::Picture::Quadrant => of(&QUADRANTS),
                    crate::picture::Picture::Sextant => of(&SEXTANTS),
                    crate::picture::Picture::Octant => of(&OCTANTS),
                    crate::picture::Picture::Mosaic => crate::mosaic::covers(ch, (x % 8) as f64 / 8.0 + 0.0625, (y % 16) as f64 / 16.0 + 0.03125),
                };
                let Color::Rgb(r, gr, b) = (if ink { cell.fg } else { cell.bg }) else { panic!() };
                ppm.extend([r, gr, b]);
            }
        }
        ppm
    }

    /// `cargo test --release model_sheet -- --ignored`: everything with a
    /// model on flat ground, as pictures into the folder CHASE_OUT names.
    #[test]
    #[ignore]
    fn model_sheet() {
        let out = std::path::PathBuf::from(std::env::var("CHASE_OUT").expect("CHASE_OUT=folder"));
        let sheets: [(&str, f32, &[&str]); 5] = [
            ("units", 2.6, &["peon_tank", "rocket_tank", "tank_buster", "cobra_tank", "electric_car", "trike", "engineer", "car", "bomb_truck", "bridger", "helicopter", "jet", "bomber", "moneyplane", "stank"]),
            ("bases", 4.2, &["turret", "tower_missile", "tower_electric", "supergun", "garage", "airbase", "bank", "mainbasepad", "takeover_pad", "bridge"]),
            ("scenery1", 2.6, &["palmtree1", "palmtree2", "palmtree3", "pinetree", "brickwall", "greecehouses1", "greecehouses2", "greecehouses3", "cabin_small", "bigwhitetent", "armycratebig", "threelargecrates", "deco_barrerblock", "deco_oilwell", "toilet"]),
            ("scenery2", 2.6, &["ruinsruin", "ruinsonepillar", "ruinstwopillar", "ruinswall1", "ruinswall2", "ruinscorner", "building2squnderconst", "buildwarehouseloadingdock", "silobigfull2x2", "deco_oiltanksandwell", "greclighthouse", "jeruswallfull1", "jerustemple1", "waterpumpbuild", "greecedockfull"]),
            ("large", 8.0, &["templebigfull3x4", "francecastle", "cathedral", "mainbasefull010698", "aircraftcarrier", "battleship", "greeceship1", "greecetug", "floorpad"]),
        ];
        let teams = [Team::Player, Team::Enemy, Team::Rival, Team::Watchers, Team::Allies];
        for (name, gap, kinds) in sheets {
            let mut g = Game::new(0).unwrap();
            g.world.entities.clear();
            g.world.player_tank = None;
            g.terrain.flatten();
            let n = 5.min(kinds.len());
            for (i, kind) in kinds.iter().enumerate() {
                let flying = matches!(*kind, "helicopter" | "jet" | "bomber");
                let class = match *kind {
                    "bridge" => Class::Bridge,
                    "moneyplane" => Class::Plane,
                    _ if name == "units" => Class::Vehicle,
                    _ => Class::Prop,
                };
                let mut e = crate::world::Entity::shown(kind, class, teams[i % 5], 100.0);
                let (row, col) = (i / n, i % n);
                e.x = 50.0 + (col as f32 - (n as f32 - 1.0) / 2.0) * gap;
                e.y = 70.0 - row as f32 * gap * 1.3 - if flying { 1.0 } else { 0.0 };
                (e.heading, e.turret, e.crates) = (0.7, 0.5, 1);
                g.world.entities.push(e);
            }
            (g.tank.x, g.tank.y) = (50.0, 74.0 + gap * 1.2);
            g.tank.heading = -std::f32::consts::FRAC_PI_2;
            let (w, h) = (1280, 720);
            let v = View { s: 1, w, h, horizon: h as f32 * -0.1, focal: w as f32 / 2.0 / (FOV / 2.0).tan(), cam: (50.0, 70.0 + gap * 3.3, gap * 2.6), heading: -std::f32::consts::FRAC_PI_2, first: true };
            let f = scene(&g, &v);
            let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
            ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
            std::fs::write(out.join(format!("sheet-{name}.ppm")), ppm).unwrap();
        }
    }

    /// `cargo test --release roster -- --ignored`: close-ups of what fights,
    /// for the project page (docs/), as pictures into the folder CHASE_OUT names.
    #[test]
    #[ignore]
    fn roster() {
        let out = std::path::PathBuf::from(std::env::var("CHASE_OUT").expect("CHASE_OUT=folder"));
        for (kind, dist) in [
            ("stank", 2.3), ("peon_tank", 1.7), ("rocket_tank", 1.8), ("tank_buster", 2.0), ("cobra_tank", 2.1), ("electric_car", 1.3),
            ("trike", 1.2), ("engineer", 1.4), ("bomb_truck", 1.5), ("bridger", 1.9), ("helicopter", 1.9), ("jet", 1.9), ("bomber", 2.1),
            ("moneyplane", 2.0), ("nephilim", 5.6), ("supergun", 3.7), ("tower_electric", 2.6), ("garage", 5.2),
        ] {
            let mut g = Game::new(0).unwrap();
            g.world.entities.clear();
            g.world.player_tank = None;
            g.terrain.flatten();
            let class = match kind {
                "moneyplane" => Class::Plane,
                "supergun" | "tower_electric" | "garage" => Class::Prop,
                _ => Class::Vehicle,
            };
            let team = if kind == "nephilim" { Team::Watchers } else { Team::Player };
            let mut e = crate::world::Entity::shown(kind, class, team, 100.0);
            (e.x, e.y, e.heading, e.turret, e.crates) = (50.0, 70.0, 0.9, 0.35, 1);
            g.world.entities.push(e);
            (g.tank.x, g.tank.y) = (50.0, 90.0);
            let (w, h) = (480usize, 360usize);
            let flies = match kind { "helicopter" => 1.5, "jet" | "bomber" => 2.2, "moneyplane" => 3.0, _ => 0.0 };
            let ground = g.terrain.height(50.0, 70.0) + flies;
            let v = View { s: 1, w, h, horizon: h as f32 * 0.12, focal: w as f32 / 2.0 / (FOV / 2.0).tan(), cam: (50.0, 70.0 + dist, ground + dist * 0.62), heading: -std::f32::consts::FRAC_PI_2, first: true };
            let f = scene(&g, &v);
            let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
            ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
            std::fs::write(out.join(format!("roster-{kind}.ppm")), ppm).unwrap();
        }
    }

    /// `cargo test --release giant_sheet -- --ignored`: the Nephilim in every
    /// pose, as a picture into the folder CHASE_OUT names: climbing out,
    /// a stride, a stamp, and one from each side.
    #[test]
    #[ignore]
    fn giant_sheet() {
        use crate::world::Pose;
        let out = std::path::PathBuf::from(std::env::var("CHASE_OUT").expect("CHASE_OUT=folder"));
        let mut g = Game::new(0).unwrap();
        g.world.entities.clear();
        g.world.player_tank = None;
        g.terrain.flatten();
        for row in 0..4 {
            for col in 0..6 {
                let t = col as f32 / 5.0;
                let mut e = crate::world::Entity::shown("nephilim", Class::Vehicle, Team::Watchers, 1500.0);
                (e.x, e.y) = (50.0 + (col as f32 - 2.5) * 3.0, 70.0 - row as f32 * 4.5);
                e.heading = 0.9;
                match row {
                    0 => e.heading = t * std::f32::consts::TAU * 5.0 / 6.0 + std::f32::consts::FRAC_PI_2,
                    1 => (e.pose.stride, e.odometer) = (1.0, col as f32 * std::f32::consts::TAU / 18.0),
                    2 => (e.pose.stamp, e.cooldown) = (1.0, [1.6, 0.9, 0.6, 0.3, 0.12, 0.0][col]),
                    _ => e.pose = Pose { up: 0.15 + 0.85 * t, ..Pose::default() },
                }
                g.world.entities.push(e);
            }
        }
        (g.tank.x, g.tank.y) = (50.0, 90.0);
        let (w, h) = (1600, 1100);
        let v = View { s: 1, w, h, horizon: h as f32 * -0.12, focal: w as f32 / 2.0 / (FOV / 2.0).tan(), cam: (50.0, 81.0, 8.5), heading: -std::f32::consts::FRAC_PI_2, first: true };
        let f = scene(&g, &v);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
        std::fs::write(out.join("sheet-nephilim.ppm"), ppm).unwrap();

        // the fall, and the bones as they lie at Babylon
        g.world.entities.clear();
        for k in 0..7 {
            let mut e = crate::world::Entity::shown("nephilim", Class::Vehicle, Team::Watchers, 1500.0);
            (e.x, e.y, e.alive) = (if k < 6 { 39.0 + k as f32 * 4.0 } else { 57.5 }, if k < 6 { 62.0 } else { 70.0 }, false);
            e.pose.down = [0.0, 0.25, 0.45, 0.75, 0.9, 1.0, 1.0][k];
            e.heading = if k < 6 { 0.35 } else { -2.4 };
            g.world.entities.push(e);
        }
        for (kind, x) in [("giant_skull", 4.0), ("giant_spine", -0.5), ("giant_ribs", 1.8), ("giant_ribs", 0.9), ("giant_ribs", 0.1), ("giant_ribs", -0.8), ("giant_ribs", -1.6), ("giant_rib", -5.0)] {
            let mut e = crate::world::Entity::shown(kind, Class::Prop, Team::Scenery, 100.0);
            (e.x, e.y) = (48.0 + x, 70.0);
            g.world.entities.push(e);
        }
        let f = scene(&g, &v);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
        std::fs::write(out.join("sheet-fallen.ppm"), ppm).unwrap();

        // the keyhole with giants on their way out, shut, and a herd
        g.world.entities.clear();
        for (x, kind, alive) in [(44.0, "keyhole", true), (50.5, "keyhole", true), (57.0, "keyhole", false)] {
            let mut e = crate::world::Entity::shown(kind, Class::Tower, Team::Watchers, 5000.0);
            (e.x, e.y, e.alive) = (x, 64.0, alive);
            g.world.entities.push(e);
        }
        for (a, up) in [(2.4f32, 0.35), (0.3, 0.75)] {
            let mut e = crate::world::Entity::shown("nephilim", Class::Vehicle, Team::Watchers, 1500.0);
            (e.x, e.y, e.heading) = (50.5 + a.cos() * 2.6, 64.0 + a.sin() * 2.6, a);
            e.pose = Pose { up, from: (-a.cos() * 2.1, -a.sin() * 2.1), ..Pose::default() };
            g.world.entities.push(e);
        }
        for k in 0..10 {
            let mut e = crate::world::Entity::shown("reindeer", Class::Prop, Team::Scenery, 100.0);
            (e.x, e.y) = (45.8 + (k % 5) as f32 * 2.0, 70.5 + (k / 5) as f32 * 1.7);
            (e.heading, e.odometer, e.pose.stride) = (0.5, k as f32 * 0.16, (k / 5) as f32);
            g.world.entities.push(e);
        }
        let f = scene(&g, &v);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
        std::fs::write(out.join("sheet-keyhole.ppm"), ppm).unwrap();

        // what else is ours, what is left of things, and a tank in pieces
        g.world.entities.clear();
        let kinds = [("relic", 0), ("cornice", 0), ("rubble", 0), ("digsite", 0), ("building_duomo", 0), ("carcass", 1), ("garage", 1), ("turret", 1), ("base_launcher", 1), ("repairer", 1)];
        for (k, (kind, row)) in kinds.into_iter().enumerate() {
            let class = match kind {
                "garage" => Class::Garage,
                "turret" | "base_launcher" => Class::Tower,
                _ => Class::Prop,
            };
            let mut e = crate::world::Entity::shown(kind, class, Team::Enemy, 100.0);
            (e.x, e.y, e.heading) = (41.6 + (k % 5) as f32 * 4.2, 68.0 - row as f32 * 5.0, if kind == "cornice" { 1.2 } else { -2.2 });
            e.alive = !matches!(kind, "garage" | "turret");
            g.world.entities.push(e);
        }
        for (k, kind) in ["peon_tank", "rocket_tank", "helicopter", "tank_buster", "engineer", "stank"].into_iter().enumerate() {
            g.debris.scatter(kind, (41.0 + k as f32 * 3.8, 59.0), 0.0, 0.6, false);
        }
        for (k, cargo) in crate::world::CARGO.into_iter().enumerate() {
            g.world.crates.push(crate::world::Crate { x: 46.0 + k as f32 * 2.0, y: 73.0, cargo, left: 12.6 });
        }
        // working, and shut down
        for (k, kind) in ["tower_electric", "tower_electric", "tower_missile", "tower_missile"].into_iter().enumerate() {
            let mut e = crate::world::Entity::shown(kind, Class::Tower, Team::Enemy, 600.0);
            (e.x, e.y) = (45.0 + k as f32 * 3.4, 65.5);
            e.hp = if k % 2 == 1 { 1.0 } else { 600.0 };
            g.world.entities.push(e);
        }
        for tick in 0..90 {
            g.step_particles();
            if tick == 14 || tick == 89 {
                let f = scene(&g, &v);
                let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
                ppm.extend(f.px.iter().flat_map(|c| [c.0, c.1, c.2]));
                std::fs::write(out.join(format!("sheet-wrecks{tick}.ppm")), ppm).unwrap();
            }
        }
    }

    /// `cargo test --release chase_frame_time -- --ignored --nocapture`:
    /// how long one follow-mode frame takes at several terminal sizes.
    #[test]
    #[ignore]
    fn chase_frame_time() {
        let mut g = Game::new(0).unwrap();
        g.view = GameView::Chase;
        g.chase_heading = g.tank.heading;
        for p in crate::picture::ALL {
            crate::picture::set(p);
            for (w, h) in [(80, 24), (160, 45), (240, 70), (300, 100)] {
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(area);
                let n = 30;
                let t0 = std::time::Instant::now();
                for i in 0..n {
                    g.chase_heading += 0.05 * i as f32;
                    draw(&mut buf, area, &g);
                }
                let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
                let v = view(&g, area);
                let t0 = std::time::Instant::now();
                for _ in 0..n {
                    std::hint::black_box(scene(&g, &v));
                }
                let of = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
                println!("{:>8} {w}x{h}: {ms:.2} ms per frame ({of:.2} the picture)", p.name());
            }
        }
        crate::picture::set(crate::picture::Picture::Half);
    }

    /// An electric tower's bolt shows the whole way from gun to target, not
    /// as a dot at the gun.
    #[test]
    fn beams_show_their_whole_length() {
        let mut g = Game::new(0).unwrap();
        g.help = false;
        g.cycle_view();
        let area = Rect::new(0, 0, 100, 27);
        let shot = |g: &Game| {
            let mut buf = ratatui::buffer::Buffer::empty(area);
            draw(&mut buf, area, g);
            buf
        };
        let before = shot(&g);
        let (h, x, y) = (g.tank.heading, g.tank.x, g.tank.y);
        let ahead = |far: f32, side: f32| (x + h.cos() * far - h.sin() * side, y + h.sin() * far + h.cos() * side);
        let (from, to) = (ahead(4.0, -3.0), ahead(4.0, 3.0));
        g.world.bolts.push(crate::world::Bolt { weapon: "bolt", from, to, ..crate::world::Bolt::shown(from.0, from.1) });
        let after = shot(&g);
        let changed = before.content().iter().zip(after.content()).filter(|(a, b)| a != b).count();
        assert!(changed > 20, "{changed} cells");
    }
}
