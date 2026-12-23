//! The original's own 3D models (`data/models.txt`, baked from its `.gmod`
//! files by `tools/models.py`), for the follow and first person views: flat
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

    pub fn point(&self, v: V3) -> V3 {
        add(add(add(self.at, self.ahead, v[0]), self.across, v[1]), self.up, v[2])
    }
}

impl Model {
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
                all.insert(name.clone(), Model { verts: Vec::new(), polys: Vec::new() });
            }
            Some("v") => {
                let v = [num(1)?, num(2)?, num(3)?];
                all.get_mut(&name).ok_or_else(bad)?.verts.push(v);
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

/// A thing the views draw with models: hull, turret, and map cells to one
/// model unit. Buildings keep the original's 0.1; vehicles are as long as
/// their sprites, which are larger than the original's.
pub struct Kit {
    pub hull: &'static str,
    pub turret: Option<&'static str>,
    pub scale: f32,
    /// Height in map cells, for the health bar.
    pub tall: f32,
    /// Half its length and width, for the shadow.
    pub foot: (f32, f32),
}

pub fn kit(kind: &str) -> Option<Kit> {
    Some(match kind {
        "stank" => Kit { hull: "supertankbase", turret: Some("supertanktop_full"), scale: 0.316, tall: 0.75, foot: (0.85, 0.58) },
        "peon_tank" => Kit { hull: "peon_body", turret: Some("peon_turret"), scale: 0.342, tall: 0.42, foot: (0.46, 0.3) },
        "garage" => Kit { hull: "garage", turret: None, scale: 0.1, tall: 1.7, foot: (1.25, 0.78) },
        "helicopter" => Kit { hull: "heli_body", turret: None, scale: 0.3, tall: 0.3, foot: (0.55, 0.16) },
        _ => return None,
    })
}

/// The supertank's turret ring over its hull's origin (the model's own
/// "Turret" mount point), in model units.
pub const STANK_RING: V3 = [0.01, -0.03, 1.48];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_has_its_models() {
        for kind in ["stank", "peon_tank", "garage", "helicopter"] {
            let k = kit(kind).unwrap();
            assert!(!get(k.hull).polys.is_empty());
            if let Some(t) = k.turret {
                assert!(!get(t).polys.is_empty());
            }
        }
        assert!(!get("heli_blades").polys.is_empty());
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
