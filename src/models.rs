//! The original's own 3D models (`data/models.txt`, baked from its `.gmod`
//! files by `tools/models.py`, with some of our own), for the follow and first person views: flat
//! polygons, one colour each, in the army's colours.

use crate::sprites::Palette;
use crate::terrain::Rgb;
use std::collections::HashMap;
use std::sync::OnceLock;

pub type V3 = [f32; 3];

#[derive(Clone, Copy, Debug)]
enum Paint {
    Own(Rgb),
    /// The army's colour, at this brightness.
    Body(f32),
    /// The army's lighter colour.
    Mark(f32),
}

pub struct Model {
    verts: Vec<V3>,
    polys: Vec<(Vec<usize>, Paint)>,
    /// The corners of the box it fills.
    pub lo: V3,
    pub hi: V3,
}

/// Where a model stands: its origin and its axes (ahead, across, up), each
/// as long as one of the model's units is in map cells.
#[derive(Clone, Copy)]
pub struct Place {
    pub at: V3,
    pub ahead: V3,
    pub across: V3,
    pub up: V3,
}

fn add(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

impl Place {
    /// At `at`, pointing along `heading`, lying on ground that rises by
    /// `slope` a cell along x and y.
    pub fn new(at: V3, heading: f32, slope: (f32, f32), scale: f32) -> Place {
        let up = unit([-slope.0, -slope.1, 1.0]);
        let (hx, hy) = (heading.cos(), heading.sin());
        let ahead = unit([hx, hy, hx * slope.0 + hy * slope.1]);
        let across = cross(up, ahead);
        let s = |v: V3| [v[0] * scale, v[1] * scale, v[2] * scale];
        Place { at, ahead: s(ahead), across: s(across), up: s(up) }
    }

    /// The same place turned by `angle` about its own upright (a turret).
    pub fn turned(self, angle: f32) -> Place {
        let (c, s) = (angle.cos(), angle.sin());
        let ahead = add([0.0; 3], self.ahead, c);
        let across = add([0.0; 3], self.across, c);
        Place { ahead: add(ahead, self.across, s), across: add(across, self.ahead, -s), ..self }
    }

    /// Tipped up by `angle` about its own cross axis (a mortar's barrel).
    pub fn raised(self, angle: f32) -> Place {
        let (c, s) = (angle.cos(), angle.sin());
        let ahead = add([0.0; 3], self.ahead, c);
        let up = add([0.0; 3], self.up, c);
        Place { ahead: add(ahead, self.up, s), up: add(up, self.ahead, -s), ..self }
    }

    /// The same axes from another of its points.
    pub fn from(self, v: V3) -> Place {
        Place { at: self.point(v), ..self }
    }

    pub fn point(&self, v: V3) -> V3 {
        add(add(add(self.at, self.ahead, v[0]), self.across, v[1]), self.up, v[2])
    }
}

impl Model {
    /// Its corners in place.
    pub fn corners<'a>(&'a self, place: &'a Place) -> impl Iterator<Item = V3> + 'a {
        self.verts.iter().map(|&v| place.point(v))
    }

    /// Every polygon in place, with its colour: lit from the north west like
    /// the ground, on the side turned to `eye`.
    pub fn faces(&self, place: &Place, pal: &Palette, turret: bool, eye: V3, mut each: impl FnMut(&[V3], Rgb)) {
        let verts: Vec<V3> = self.verts.iter().map(|&v| place.point(v)).collect();
        let light = unit([-0.45, -0.5, 0.95]);
        let mut pts = Vec::with_capacity(4);
        for (refs, paint) in &self.polys {
            pts.clear();
            pts.extend(refs.iter().map(|&r| verts[r]));
            let mut n = unit(cross(add(pts[1], pts[0], -1.0), add(pts[2], pts[0], -1.0)));
            if dot(n, add(pts[0], eye, -1.0)) > 0.0 {
                n = [-n[0], -n[1], -n[2]];
            }
            let lit = 0.55 + 0.65 * dot(n, light).max(0.0);
            let (c, k) = match *paint {
                Paint::Own(c) => (c, lit),
                Paint::Body(k) => (if turret { pal.turret } else { pal.body }, lit * k),
                Paint::Mark(k) => (pal.front, lit * k),
            };
            // no brighter than the colour goes, or its hue would shift
            let k = k.min(255.0 / c.0.max(c.1).max(c.2).max(1) as f32);
            let s = |v: u8| (v as f32 * k) as u8;
            each(&pts, (s(c.0), s(c.1), s(c.2)));
        }
    }
}

fn parse(text: &str) -> Result<HashMap<String, Model>, String> {
    let mut all: HashMap<String, Model> = HashMap::new();
    let mut name = String::new();
    for (i, line) in text.lines().enumerate() {
        let bad = || format!("models.txt line {}: {line}", i + 1);
        let w: Vec<&str> = line.split_whitespace().collect();
        let num = |k: usize| w.get(k).and_then(|s| s.parse::<f32>().ok()).ok_or_else(bad);
        match w.first().copied() {
            None | Some("#") => {}
            Some("model") => {
                name = w.get(1).ok_or_else(bad)?.to_string();
                all.insert(name.clone(), Model { verts: Vec::new(), polys: Vec::new(), lo: [f32::MAX; 3], hi: [f32::MIN; 3] });
            }
            Some("v") => {
                let v = [num(1)?, num(2)?, num(3)?];
                let m = all.get_mut(&name).ok_or_else(bad)?;
                for k in 0..3 {
                    m.lo[k] = m.lo[k].min(v[k]);
                    m.hi[k] = m.hi[k].max(v[k]);
                }
                m.verts.push(v);
            }
            Some("p") => {
                let (paint, from) = match w.get(1).copied() {
                    Some("own") => (Paint::Own((num(2)? as u8, num(3)? as u8, num(4)? as u8)), 5),
                    Some("body") => (Paint::Body(num(2)? / 100.0), 3),
                    Some("mark") => (Paint::Mark(num(2)? / 100.0), 3),
                    _ => return Err(bad()),
                };
                let m = all.get_mut(&name).ok_or_else(bad)?;
                let refs = w[from..].iter().map(|s| s.parse().ok().filter(|&r: &usize| r < m.verts.len())).collect::<Option<Vec<_>>>().ok_or_else(bad)?;
                if refs.len() < 3 {
                    return Err(bad());
                }
                m.polys.push((refs, paint));
            }
            _ => return Err(bad()),
        }
    }
    Ok(all)
}

/// A baked model by its name in the original.
pub fn get(name: &str) -> &'static Model {
    static ALL: OnceLock<HashMap<String, Model>> = OnceLock::new();
    &ALL.get_or_init(|| parse(include_str!("../data/models.txt")).expect("bundled models"))[name]
}

/// How the views put something together: the models that stand still, those
/// that turn with its gun, and map cells to one model unit. Things that
/// fight are about as big as their sprites, which are mostly larger than the
/// original's; scenery keeps the original's 0.1 where that can be seen.
#[derive(Clone, Copy)]
pub struct Kit {
    pub hull: &'static [&'static str],
    pub turret: &'static [&'static str],
    pub scale: f32,
    /// Many of the original's buildings have their origin in a corner of
    /// their cell; ours stand in the middle, as their sprites do.
    pub centred: bool,
}

impl Kit {
    /// Its height in map cells.
    pub fn tall(&self) -> f32 {
        self.hull.iter().chain(self.turret).map(|m| get(m).hi[2]).fold(0.0, f32::max) * self.scale
    }

    /// Half its length and width in map cells.
    pub fn half(&self) -> (f32, f32) {
        let m = get(self.hull[0]);
        ((m.hi[0] - m.lo[0]) / 2.0 * self.scale, (m.hi[1] - m.lo[1]) / 2.0 * self.scale)
    }

    /// The point of the model that stands on its map position.
    pub fn origin(&self) -> V3 {
        let m = get(self.hull[0]);
        if self.centred { [(m.lo[0] + m.hi[0]) / 2.0, (m.lo[1] + m.hi[1]) / 2.0, 0.0] } else { [0.0; 3] }
    }
}

/// How a Nephilim stands: the lengths of its legs and where its limbs hang,
/// in map cells as its parts are.
const THIGH: f32 = 0.72;
const SHIN: f32 = 0.7;
const ANKLE: f32 = 0.12;
const HIP: f32 = 0.25;
const NECK: V3 = [0.05, 0.0, 1.14];
const SHOULDER: V3 = [0.02, 0.74, 0.88];
/// Its height from the ground.
pub const GIANT: f32 = 3.2;
/// Radians of its stride for each cell it walks: about right for its feet
/// not to slide.
const GAIT: f32 = 3.0;

/// The parts of a Nephilim in a pose, `place` being the ground under it.
/// `walked` is how far it has come, `until` the seconds until its next stamp
/// (which the raised foot comes down with).
pub fn giant(place: Place, pose: crate::world::Pose, walked: f32, until: f32) -> Vec<(&'static str, Place, bool)> {
    let mut parts = Vec::with_capacity(12);
    let ease = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (up, walk, stamp) = (ease(pose.up), pose.stride, pose.stamp);
    // the foot goes up slowly and comes down in the last quarter second
    let foot = stamp * ease((1.1 - until) / 0.7) * ease(until / 0.25);
    let phase = walked * GAIT;
    // dead: onto its knees, then over them onto its face, ever faster
    let kneel = ease(pose.down / 0.4);
    let fall = ((pose.down - 0.4) / 0.6).clamp(0.0, 1.0).powi(2);
    let over = 1.5 * fall;
    let to = |a: f32, b: f32, k: f32| a + (b - a) * k;
    // left, then right: hip and knee
    let leg = |k: usize| {
        let p = phase + k as f32 * std::f32::consts::PI;
        let (lift, plant) = if k == 1 { (foot, stamp * (1.0 - foot)) } else { (0.0, 0.0) };
        let hip = 0.4 * walk * p.sin() + 1.25 * lift + 0.3 * plant + 0.12;
        let knee = 0.75 * walk * p.cos().max(0.0) + 1.45 * lift + 0.2 * plant + 0.2;
        // (the shins stay on the ground as the rest goes over)
        (to(hip, 0.0, kneel), to(knee, std::f32::consts::FRAC_PI_2, kneel) - over)
    };
    let reach = |(hip, knee): (f32, f32)| THIGH * hip.cos() + SHIN * (hip - knee - over).cos();
    // the lower foot stands on the ground
    let hips = reach(leg(0)).max(reach(leg(1)));
    let low = ANKLE + 0.14 * fall - (1.0 - up) * GIANT - (pose.down - 1.0).max(0.0);
    let base = place.from([0.0, 0.0, low]).raised(-over).from([0.0, 0.0, hips]);
    // bent under the ground's weight, back with the foot, down with the blow
    let lean = to(0.14 + 0.6 * (1.0 - up) - 0.3 * foot + 0.2 * stamp * (1.0 - foot), 0.35 * (1.0 - fall), kneel);
    let body = base.raised(-lean);
    parts.push(("nephilim_body", body, false));
    parts.push(("nephilim_skull", body.from(NECK).raised(lean * 0.8 * (1.0 - 1.6 * kneel) + 0.25 * fall), false));
    for (k, side) in [(0, 1.0), (1, -1.0)] {
        let (hip, knee) = leg(k);
        let thigh = base.from([0.0, HIP * side, 0.0]).raised(hip);
        let shin = thigh.from([0.0, 0.0, -THIGH]).raised(-knee);
        parts.push(("nephilim_thigh", thigh, false));
        parts.push(("nephilim_shin", shin, false));
        parts.push(("nephilim_foot", shin.from([0.0, 0.0, -SHIN]).raised(knee - hip + over), false));
        // arms against the legs; both reaching up as it climbs out
        let swing = -0.45 * walk * (phase + k as f32 * std::f32::consts::PI).sin() + lean + 0.9 * foot + 1.9 * (1.0 - up);
        // one arm flung out ahead, one along its side
        let swing = to(to(swing, 0.3, kneel), if k == 0 { 2.9 } else { 0.1 }, fall);
        let elbow = to(0.35 + 0.5 * foot, 0.1, fall);
        let arm = body.from([SHOULDER[0], SHOULDER[1] * side, SHOULDER[2]]).raised(swing);
        parts.push(("nephilim_arm", arm, false));
        parts.push(("nephilim_forearm", arm.from([0.0, 0.0, -0.66]).raised(elbow), false));
    }
    parts
}

/// The parts of a reindeer: grazing (head down, but for a look round now and
/// then), or galloping as far as `run` goes. `seed` sets one of a herd apart.
pub fn reindeer(place: Place, run: f32, walked: f32, time: f32, seed: f32) -> Vec<(&'static str, Place, bool)> {
    use std::f32::consts::{PI, TAU};
    let to = |a: f32, b: f32, k: f32| a + (b - a) * k;
    let phase = walked * 8.0 + seed;
    let bound = run * 0.07 * phase.sin().abs();
    let body = place.from([0.0, 0.0, 0.36 + bound]).raised(run * 0.14 * phase.cos());
    let look = ((time * 0.4 + seed * 1.7).sin() * 4.0 - 2.2).clamp(0.0, 1.0).max(run);
    let mut parts = vec![
        ("reindeer_body", body, false),
        ("reindeer_head", body.from([0.2, 0.0, 0.16]).raised(to(-1.35 + 0.06 * (time * 3.0 + seed).sin(), -0.1, look)), false),
    ];
    // walking, legs crosswise; at a gallop the pairs go nearly together
    for (ahead, side, walks, runs) in [(0.16, 1.0, 0.0, 0.0), (0.16, -1.0, PI, 0.7), (-0.16, 1.0, PI, PI), (-0.16, -1.0, TAU, PI + 0.7)] {
        let p = phase + to(walks, runs, run);
        let hip = to(0.3, 0.75, run) * p.sin();
        let knee = to(0.4, 1.2, run) * p.cos().max(0.0);
        let leg = body.from([ahead, 0.07 * side, 0.0]).raised(hip);
        parts.push(("reindeer_leg", leg, false));
        parts.push(("reindeer_shank", leg.from([0.0, 0.0, -0.17]).raised(-knee), false));
    }
    parts
}

pub fn kit(kind: &str) -> Option<Kit> {
    let k = |hull, turret, scale| Some(Kit { hull, turret, scale, centred: false });
    let c = |hull, scale| Some(Kit { hull, turret: &[], scale, centred: true });
    match kind.strip_prefix("deco_").unwrap_or(kind) {
        "stank" => k(&["supertankbase"], &["supertanktop_full"], 0.316),
        "peon_tank" => k(&["peon_body"], &["peon_turret"], 0.342),
        "rocket_tank" => k(&["rocket_truck"], &["rocket_truck_top"], 0.3),
        "tank_buster" => k(&["buster_body", "buster_rocket"], &[], 0.3),
        "cobra_tank" => k(&["super_cobra_body"], &["super_cobra_turret"], 0.245),
        "electric_car" => k(&["elec_body", "elec_wheel", "elec_gun"], &[], 0.27),
        "trike" => k(&["trike_body", "trike_wheels"], &[], 0.2),
        // the original's supply car is the engineer's truck too; ours is larger
        "engineer" => k(&["engineer_body", "engineer_back_wheels", "engineer_front_wheels"], &[], 0.18),
        "car" => k(&["engineer_body", "engineer_back_wheels", "engineer_front_wheels"], &[], 0.24),
        "bomb_truck" => k(&["bomb_truck"], &[], 0.21),
        "bridger" => k(&["bridger_wheels", "deck"], &[], 0.12),
        "helicopter" => k(&["heli_body"], &[], 0.3),
        "jet" => k(&["jet_body", "jet_engines"], &[], 0.27),
        "bomber" => k(&["bomber"], &[], 0.17),
        "moneyplane" => k(&["moneyplane"], &[], 0.17),
        "turret" => k(&["aagun_base"], &["aagun_turret", "aagun_guns"], 0.44),
        "tower_missile" => k(&["tower_missile_bottom"], &["tower_missile_base", "tower_missile_launcher"], 0.16),
        "tower_electric" => k(&["tower_electric_bottom"], &["tower_electric_base", "tower_electric_pod", "tower_electric_fingers"], 0.13),
        "supergun" => k(&["supergun_base"], &[], 0.13),
        "garage" => k(&["garage"], &[], 0.1),
        "airbase" => k(&["airbase"], &[], 0.08),
        "bank" => k(&["bank"], &[], 0.08),
        "mainbasepad" => k(&["mainbasepad"], &[], 0.3),
        "takeover_pad" => k(&["takeover_pad"], &[], 0.33),
        "battleship" => c(&["battleship"], 0.1),
        "aircraftcarrier" => c(&["aircraftcarrier"], 0.1),
        "bridge" => k(&["deck"], &[], 1.0),

        "palmtree1" => k(&["palmtree1"], &[], 0.4),
        "palmtree2" => k(&["palmtree2"], &[], 0.4),
        "palmtree3" => k(&["palmtree3"], &[], 0.4),
        "pinetree" => k(&["pinetree"], &[], 1.0),
        "brickwall" => k(&["brickwall"], &[], 1.0),
        "cathedral" => k(&["cathedral"], &[], 1.0),
        "greecehouses1" => c(&["greecehouses1"], 0.1),
        "greecehouses2" => c(&["greecehouses2"], 0.1),
        "greecehouses3" => c(&["greecehouses3"], 0.1),
        "ruinsruin" => c(&["ruinsruin"], 0.1),
        "ruinsruin2" => c(&["ruinsruin2"], 0.1),
        "ruinsonepillar" => c(&["ruinsonepillar"], 0.1),
        "ruinstwopillar" => c(&["ruinstwopillar"], 0.1),
        "ruinstwopillar2" => c(&["ruinstwopillar2"], 0.1),
        "ruinsoneonly" => c(&["ruinsoneonly"], 0.1),
        "ruinstwoonly" => c(&["ruinstwoonly"], 0.1),
        "ruinscorner" => c(&["ruinscorner"], 0.1),
        "ruinspad" => c(&["ruinspad"], 0.1),
        "ruinswall1" => c(&["ruinswall1"], 0.1),
        "ruinswall2" => c(&["ruinswall2"], 0.1),
        "ruinswall3" => c(&["ruinswall3"], 0.1),
        "building2squnderconst" => c(&["building2squnderconst"], 0.1),
        "buildwarehouseloadingdock" => c(&["buildwarehouseloadingdock"], 0.1),
        "builduglystuccolittlewin" => c(&["builduglystuccolittlewin"], 0.1),
        "buildorange2backdoors" => c(&["buildorange2backdoors"], 0.1),
        "silobigfull2x2" => c(&["silobigfull2x2"], 0.1),
        "waterpumpbuild" => c(&["waterpumpbuild"], 0.1),
        "greclighthouse" => c(&["greclighthouse"], 0.15),
        "greeceship1" => c(&["greeceship1"], 0.1),
        "greecetug" => c(&["greecetug"], 0.1),
        "greecedockfull" => c(&["greecedockfull"], 0.1),
        "dockslant" => c(&["dockslant"], 0.1),
        "floorpad" => c(&["floorpad"], 0.1),
        "bridge_end" => c(&["bridge_end"], 0.1),
        "bridgebeam" => c(&["deco_bridgebeam"], 0.1),
        "metalbridgepole" => c(&["deco_metalbridgepole"], 0.1),
        "mainbasefull010698" => c(&["mainbasefull010698"], 0.1),
        "jeruswallfull1" => c(&["jeruswallfull1"], 0.1),
        "jeruswallfull2" => c(&["jeruswallfull2"], 0.1),
        "jerustemple1" => c(&["jerustemple1"], 0.1),
        "templebigfull3x4" => c(&["templebigfull3x4"], 0.1),
        "francecastle" => c(&["francecastle"], 0.1),
        "cabin_small" => c(&["cabin_small"], 0.12),
        "bigwhitetent" => c(&["bigwhitetent"], 0.19),
        "armycratebig" => c(&["armycratebig"], 0.28),
        "armycratesml" => c(&["armycratesml"], 0.28),
        "onelargecrate" => c(&["onelargecrate"], 0.25),
        "threelargecrates" => c(&["threelargecrates"], 0.2),
        "barrerblock" => c(&["deco_barrerblock"], 0.4),
        "oilwell" => c(&["deco_oilwell"], 0.2),
        "oiltanksandwell" => c(&["deco_oiltanksandwell"], 0.12),
        "toilet" => c(&["toilet"], 0.6),
        "relic" => k(&["relic"], &[], 1.0),
        "crate_health" => c(&["crate_health"], 0.8),
        "crate_missiles" => c(&["crate_missiles"], 0.8),
        "crate_bullets" => c(&["crate_bullets"], 0.8),
        "crate_minigun" => c(&["crate_minigun"], 0.8),
        "crate_money" => c(&["crate_money"], 0.8),
        "cornice" => k(&["cornice"], &[], 1.0),
        "rubble" => k(&["rubble"], &[], 1.0),
        "digsite" => k(&["digsite"], &[], 1.0),
        "building_duomo" => k(&["building_duomo"], &[], 1.0),
        // the original's: the ruin of any building, and a burnt supertank
        "wreck" => c(&["garage_charred"], 0.1),
        "carcass" => k(&["chunk_supertankbase"], &[], 0.316),
        "base_launcher" => k(&["rocket_truck_top"], &[], 0.3),
        "repairer" => k(&["repair_base"], &["repair_turret", "repair_boom"], 0.1),
        "keyhole" => k(&["keyhole_rim"], &[], 1.0),
        "keyhole_shut" => k(&["keyhole_shut"], &[], 1.0),
        "giant_skull" => k(&["giant_skull"], &[], 1.0),
        "giant_spine" => k(&["giant_spine"], &[], 1.0),
        "giant_ribs" => k(&["giant_ribs"], &[], 1.0),
        "giant_rib" => k(&["giant_rib"], &[], 1.0),
        _ => None,
    }
}

/// The supertank's turret ring over its hull's origin (the model's own
/// "Turret" mount point), in model units.
pub const STANK_RING: V3 = [0.01, -0.03, 1.48];
/// The rocket tank's rack ("Rack").
pub const RACK: V3 = [-1.6, 0.0, 1.1];
/// Where a money plane carries its crate ("mountcrate" to the crate's
/// "mount").
pub const CRATE: V3 = [2.2, 0.0, -1.9];
/// The supergun's barrel in its cradle, and how high it points.
pub const MORTAR: V3 = [0.0, 0.0, 7.5];
pub const MORTAR_PITCH: f32 = 0.6;

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything put on the field anywhere has a model, on the campaign's
    /// maps and the original's levels alike.
    #[test]
    fn nothing_on_any_map_is_a_box() {
        let maps = crate::campaign::MISSIONS.iter().map(|m| crate::cmap::parse(m.map).unwrap().0);
        let levels = crate::game::LEVELS.iter().map(|l| crate::level::Level::parse(l.data).unwrap());
        let mut boxes = std::collections::BTreeSet::new();
        for level in maps.chain(levels) {
            for e in crate::world::World::from_level(&level).entities {
                // drawn by their own code
                if kit(&e.kind).is_none() && !matches!(e.kind.as_str(), "nephilim" | "reindeer") {
                    boxes.insert(e.kind);
                }
            }
        }
        assert!(boxes.is_empty(), "{boxes:?}");
    }

    #[test]
    fn every_kit_has_its_models() {
        let mut kinds: Vec<&str> = include_str!("../data/models.txt").lines().filter_map(|l| l.strip_prefix("model ")).collect();
        kinds.extend(crate::world::AIR_UNITS);
        kinds.extend(["stank", "peon_tank", "rocket_tank", "tank_buster", "cobra_tank", "electric_car", "trike", "engineer", "car", "bomb_truck", "bridger"]);
        kinds.extend(["turret", "tower_missile", "tower_electric", "supergun", "garage", "airbase", "bank", "mainbasepad", "takeover_pad", "bridge"]);
        let mut found = 0;
        for k in kinds.iter().filter_map(|k| kit(k)) {
            found += 1;
            // sensible sizes: nothing smaller than a crate or bigger than a ship
            let (l, w) = k.half();
            assert!((0.1..=5.0).contains(&l.max(w)) && (0.04..=6.0).contains(&k.tall()), "{:?} {l} {w} {}", k.hull, k.tall());
            for name in k.hull.iter().chain(k.turret) {
                assert!(!get(name).polys.is_empty(), "{name}");
            }
        }
        assert!(found > 60, "{found}");
        for name in ["heli_blades", "moneycrate", "supergun_barrel"] {
            assert!(!get(name).polys.is_empty());
        }
    }

    #[test]
    fn a_giant_keeps_a_foot_on_the_ground_and_climbs_out_of_it() {
        use crate::world::{Pose, STOMP_DELAY};
        let ground = Place::new([5.0, 5.0, 2.0], 0.7, (0.0, 0.0), 1.0);
        let low = |pose, walked, until| {
            let feet = giant(ground, pose, walked, until).into_iter().filter(|p| p.0 == "nephilim_foot");
            let mut z: Vec<f32> = feet.map(|(m, at, _)| get(m).corners(&at).map(|c| c[2]).fold(f32::MAX, f32::min)).collect();
            z.sort_by(f32::total_cmp);
            z
        };
        for k in 0..60 {
            let walk = low(Pose { stride: 1.0, ..Pose::UP }, k as f32 * 0.05, 0.0);
            let stamp = low(Pose { stamp: 1.0, ..Pose::UP }, 0.3, k as f32 / 59.0 * STOMP_DELAY);
            assert!((walk[0] - 2.0).abs() < 0.02 && (stamp[0] - 2.0).abs() < 0.02, "{k}: {walk:?} {stamp:?}");
        }
        assert!(low(Pose { stamp: 1.0, ..Pose::UP }, 0.0, 0.3)[1] > 2.5, "the foot goes up");
        assert!(low(Pose { stamp: 1.0, ..Pose::UP }, 0.0, 0.0)[1] < 2.15, "and has come down when it hits");
        for k in 0..=20 {
            let pose = Pose { down: k as f32 / 20.0, ..Pose::UP };
            let parts = giant(ground, pose, 0.4, 0.0);
            let z: Vec<f32> = parts.iter().flat_map(|(m, at, _)| get(m).corners(at).map(|c| c[2] - 2.0).collect::<Vec<_>>()).collect();
            let (lo, hi) = (z.iter().copied().fold(f32::MAX, f32::min), z.iter().copied().fold(f32::MIN, f32::max));
            assert!((-0.45..0.1).contains(&lo), "falling {k}: {lo}");
            assert!(k < 20 || hi < 0.8, "flat on the ground: {hi}");
        }
        let top = |pose| giant(ground, pose, 0.0, 0.0).iter().filter(|p| p.0 == "nephilim_skull").flat_map(|(m, at, _)| get(m).corners(at).map(|c| c[2]).collect::<Vec<_>>()).fold(f32::MIN, f32::max);
        assert!(top(Pose::default()) < 2.0, "all under the ground");
        assert!((top(Pose::UP) - 2.0 - GIANT).abs() < 0.15, "{}", top(Pose::UP));
    }

    #[test]
    fn a_place_points_along_its_heading() {
        let near = |a: V3, b: V3| assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-4), "{a:?} {b:?}");
        let p = Place::new([5.0, 6.0, 1.0], std::f32::consts::FRAC_PI_2, (0.0, 0.0), 0.5);
        near(p.point([2.0, 0.0, 0.0]), [5.0, 7.0, 1.0]);
        near(p.turned(std::f32::consts::FRAC_PI_2).point([2.0, 0.0, 0.0]), [4.0, 6.0, 1.0]);
        // climbing: the nose goes up with the ground
        assert!(Place::new([0.0; 3], 0.0, (1.0, 0.0), 1.0).point([1.0, 0.0, 0.0])[2] > 0.7);
    }
}
