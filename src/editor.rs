//! The map editor: `calvary --edit map.cmap` (or `--new NAME WxH TILE` for a
//! blank one). It edits a `Level` in place and shows it through the game's
//! own renderer, so what you see is what plays.
//!
//! Tools (keys 1-9): raise, lower, smooth, flatten terrain; paint tiles;
//! place objects; draw paths; erase objects; shore (land beside water
//! under the brush takes the chosen coast's edge tiles, `,` `.` the coast). Arrows/WASD or the mouse move
//! the cursor, Space or the left button applies (hold to keep applying),
//! `[` `]` brush size, `,` `.` previous/next tile or object kind, T tile set,
//! F tile flags (water/blocking), P owner, R turns the object under the
//! cursor an eighth of a turn (Shift+R back; on open ground, the heading
//! the place tool uses), K ties objects to a takeover pad (K on the pad,
//! then K on each; they go over to whoever takes it), Enter ends a path chain, B marks
//! the path node under the cursor as a bridge spot, L whose roads the path
//! tool draws (ours and the enemy's back along them, the rival's, the
//! enemy's own), I the map's rules (win, lose, build, money, music, night; Tab
//! steps through them, Enter sets one), U undo, Tab map view, +/- zoom,
//! F5 test-play (F6 with the supertank at the cursor; Esc comes back),
//! F2 save, F7 picture mode, Esc quit (twice if unsaved).

use crate::cmap;
use crate::game::{Game, View};
use crate::level::{check_sum32, Level, ObjectRec, TileInfo};
use crate::render;
use crate::terrain;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::DefaultTerminal;
use std::io;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tool {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Paint,
    Place,
    Path,
    Erase,
    Shore,
}

const TOOLS: [(Tool, &str); 9] = [
    (Tool::Raise, "raise"),
    (Tool::Lower, "lower"),
    (Tool::Smooth, "smooth"),
    (Tool::Flatten, "flatten"),
    (Tool::Paint, "paint"),
    (Tool::Place, "place"),
    (Tool::Path, "path"),
    (Tool::Erase, "erase"),
    (Tool::Shore, "shore"),
];

/// The original's shore tiles, the land versions (plain ground): for each
/// coast, the tile for land with water along one side, for a point of land
/// with water round a corner, and for land with water only cornerwise (a
/// small bite of water). In the 1998 engine these were textures turned to
/// draw the shoreline; here each is a colour between land and water, so a
/// coast steps down to the water instead of meeting it in a hard edge.
/// Each coast with its water, which only decides which corner tile is the
/// wetter one (the original's names do not say it the same way in every set).
const SHORES: [(&str, [&str; 3], &str); 5] = [
    ("sand", ["seaandsandside", "seaandsandsmlcorner", "seaandsandbigcorner"], "seawaterfull2"),
    ("rock", ["seaandrockside", "seaandrocksmlcorner", "seaandrockbigcorner"], "seawaterfull2"),
    ("marsh", ["marsh-watr_shore", "marsh-watr_peninsula", "marsh-watr_inlet"], "watr1"),
    ("snowy river", ["watr1_muddy_snow1_side", "watr1_muddy_snow1_shallow_ends", "watr1_muddy_snow1_shallow_inlet"], "watr1"),
    ("lava rock", ["lavarockside", "lavarockcornersml", "lavarockcornerbig"], "lavafull"),
];

/// A coast's three tiles in the shore tool's order: one side, a point of
/// land (the wetter corner), water only cornerwise (the drier corner).
fn shore_tiles(k: usize) -> [&'static str; 3] {
    let (_, [side, a, b], water) = SHORES[k];
    let wet = |n: &str| {
        let (c, w) = (terrain::tile_color(n).unwrap_or((0, 0, 0)), terrain::tile_color(water).unwrap_or((0, 0, 0)));
        let d = |p: u8, q: u8| (p as i32 - q as i32).pow(2);
        d(c.0, w.0) + d(c.1, w.1) + d(c.2, w.2)
    };
    if wet(a) <= wet(b) { [side, a, b] } else { [side, b, a] }
}

/// Tile sets for the palette, by name prefix in the original's texture names
/// ("used" is whatever the map already has).
const TILE_SETS: [&str; 16] =
    ["used", "grass", "greece", "sea", "snow", "watr", "egypt", "france", "rome", "crom", "lava", "marsh", "castle", "temple", "rock", "alien"];

/// What the place tool can put down: structures, the supertank start, money
/// planes, and the commoner pieces of scenery from the original levels.
const OBJECT_KINDS: [&str; 45] = [
    "mainbasepad",
    "garage",
    "airbase",
    "bank",
    "takeover_pad",
    "turret",
    "moneyplane",
    "tower_electric",
    "tower_missile",
    "supergun",
    "volcano",
    "cornice",
    "relic",
    "cathedral",
    "francecastle",
    "stank",
    "peon_tank",
    "palmtree1",
    "greecehouses1",
    "greecehouses2",
    "greecehouses3",
    "ruinsonepillar",
    "ruinstwopillar",
    "ruinsruin",
    "brickwall",
    "giant_skull",
    "giant_spine",
    "giant_ribs",
    "giant_rib",
    "onelargecrate",
    "armycratebig",
    "bigwhitetent",
    "cabin_small",
    "silobigfull2x2",
    "greeceship1",
    "aircraftcarrier",
    "battleship",
    "nephilim",
    "reindeer",
    "jerustemple1",
    "templebigfull3x4",
    "jeruswallfull1",
    "rubble",
    "keyhole",
    "greclighthouse",
];

const OWNERS: [(u8, &str); 7] = [(1, "player"), (2, "enemy"), (5, "rival"), (6, "watchers"), (7, "allies"), (0, "neutral"), (4, "scenery")];

/// Whose roads the path tool draws (L cycles): ours, which the Europeans
/// (player 2) also drive the other way, as on every map so far; the rival
/// army's (player 5, `R:` links); or the Europeans' own, forward.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Road {
    Ours,
    Rival,
    Enemy,
    Watchers,
}
const ROADS: [(Road, &str); 4] = [(Road::Ours, "ours, enemy back"), (Road::Rival, "rival"), (Road::Enemy, "enemy"), (Road::Watchers, "watchers")];

/// The map's settings the I prompt edits, in order.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Win,
    Lose,
    Build,
    Money,
    Music,
    Night,
}
const FIELDS: [(Field, &str); 6] =
    [(Field::Win, "win"), (Field::Lose, "lose"), (Field::Build, "build"), (Field::Money, "money"), (Field::Music, "music"), (Field::Night, "night")];

/// What the editor asks of its caller when it returns.
pub enum Exit {
    Quit,
    /// Play the map as it stands (unsaved edits included), the supertank at
    /// this position if one is given; then come back to the editor.
    Play(Box<Editor>, Option<(f32, f32)>),
}
const FLAG_SETS: [(u32, &str); 4] = [(0, "ground"), (2, "water"), (4, "blocking"), (6, "deep water")];

pub struct Editor {
    path: String,
    name: String,
    music: Option<String>,
    level: Level,
    game: Game,
    cursor: (f32, f32),
    tool: Tool,
    brush: f32,
    tile_set: usize,
    tile_pick: usize,
    flags: usize,
    object_pick: usize,
    /// Which coast the shore tool lays (`SHORES`).
    shore: usize,
    /// Heading the place tool gives what it puts down (R turns it).
    facing: f32,
    /// The takeover pad K is linking objects to, if any.
    linking: Option<usize>,
    owner: usize,
    /// Last path node of the chain being drawn.
    chain: Option<usize>,
    flatten_to: Option<u8>,
    undo: Vec<(Level, Option<String>)>,
    dirty: bool,
    rebuild: bool,
    applying: bool,
    stroke_started: bool,
    /// When Space last came in: held down it repeats, and that is one stroke.
    last_space: Option<Instant>,
    message: String,
    quit_armed: bool,
    road: usize,
    /// The I prompt: which setting, and its text being typed.
    prompt: Option<(usize, String)>,
}

fn default_health(kind: &str) -> i16 {
    match kind {
        "mainbasepad" | "garage" | "airbase" | "bank" | "aircraftcarrier" => 4000,
        "nephilim" => crate::world::NEPHILIM_HEALTH as i16,
        "keyhole" => crate::world::KEYHOLE_HEALTH as i16,
        "stank" => 1000,
        _ => crate::balance::unit(kind).map_or(100, |s| s.health.max(1) as i16),
    }
}

impl Editor {
    pub fn new(path: &str, level: Level, name: String, music: Option<String>) -> Editor {
        let mut game = Game::from_level(&name, &level);
        game.hide_tank = true;
        game.help = false;
        // a night map is edited by day, and in full (F5 plays it fogged)
        game.world.night = false;
        game.world.lift_fog();
        let cursor = (level.width as f32 / 2.0, level.height as f32 / 2.0);
        Editor {
            path: path.to_string(),
            name,
            music,
            level,
            game,
            cursor,
            tool: Tool::Raise,
            brush: 2.0,
            tile_set: 0,
            tile_pick: 0,
            flags: 0,
            object_pick: 0,
            shore: 0,
            facing: 0.0,
            linking: None,
            owner: 0,
            chain: None,
            flatten_to: None,
            undo: Vec::new(),
            dirty: false,
            rebuild: false,
            applying: false,
            stroke_started: false,
            last_space: None,
            message: "1-9 tools, Space or click to apply, I map rules, F5 play, F2 save, Esc quit".into(),
            quit_armed: false,
            road: 0,
            prompt: None,
        }
    }

    /// A blank map: `w` x `h` cells of one tile at a gentle height.
    pub fn blank(w: usize, h: usize, tile: &str) -> Level {
        Level {
            width: w,
            height: h,
            vert_heights: vec![40; (w + 1) * (h + 1)],
            cell_tiles: vec![1; w * h],
            tiles: vec![
                TileInfo { name: String::new(), checksum: 0, flags: 0, friction: 0.0, damage: 0 },
                TileInfo { name: tile.to_string(), checksum: check_sum32(tile.as_bytes()), flags: terrain::tile_flags_for_name(tile), friction: 0.0, damage: 0 },
            ],
            object_types: Vec::new(),
            objects: Vec::new(),
            rules: Default::default(),
            build: None,
            money: None,
            night: false,
        }
    }

    fn palette(&self) -> Vec<String> {
        let set = TILE_SETS[self.tile_set];
        if set == "used" {
            let mut used: Vec<String> = self.level.cell_tiles.iter().map(|&id| self.level.tiles[id as usize].clone()).filter_map(|t| terrain::tile_name_for(&t)).collect();
            used.sort();
            used.dedup();
            return used;
        }
        terrain::tile_names().into_iter().filter(|n| n.to_lowercase().starts_with(set)).collect()
    }

    fn current_tile(&self) -> Option<String> {
        let p = self.palette();
        (!p.is_empty()).then(|| p[self.tile_pick % p.len()].clone())
    }

    /// Keep `name` picked when the "used" palette has changed under it.
    fn keep_tile(&mut self, name: Option<String>) {
        if let Some(k) = name.and_then(|n| self.palette().iter().position(|p| *p == n)) {
            self.tile_pick = k;
        }
    }

    /// Back one step: the map and its music.
    fn undo_step(&mut self) {
        let Some((level, music)) = self.undo.pop() else {
            self.message = "nothing to undo".into();
            return;
        };
        let tile = self.current_tile();
        (self.level, self.music) = (level, music);
        self.keep_tile(tile);
        // both are object numbers, which may mean something else now
        (self.chain, self.linking) = (None, None);
        self.dirty = true;
        self.rebuild = true;
        self.message = "undone".into();
    }

    fn snapshot(&mut self) {
        self.undo.push((self.level.clone(), self.music.clone()));
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
    }

    fn vert(&mut self, vx: usize, vy: usize) -> &mut u8 {
        &mut self.level.vert_heights[vy * (self.level.width + 1) + vx]
    }

    /// Vertices within the brush, with a 0..1 falloff weight.
    fn brush_verts(&self) -> Vec<(usize, usize, f32)> {
        let (cx, cy, r) = (self.cursor.0, self.cursor.1, self.brush);
        let (w, h) = (self.level.width, self.level.height);
        let mut v = Vec::new();
        for vy in ((cy - r).floor().max(0.0) as usize)..=((cy + r).ceil() as usize).min(h) {
            for vx in ((cx - r).floor().max(0.0) as usize)..=((cx + r).ceil() as usize).min(w) {
                let d = (vx as f32 - cx).hypot(vy as f32 - cy);
                if d <= r {
                    v.push((vx, vy, 1.0 - d / (r + 0.5)));
                }
            }
        }
        v
    }

    /// Whether a cell is water: the water flag, or a water tile laid as
    /// blocking (the original's rivers), but never a shore tile itself.
    fn is_water(&self, x: usize, y: usize) -> bool {
        let t = &self.level.tiles[self.level.cell_tiles[y * self.level.width + x] as usize];
        let name = terrain::tile_name_for(t).unwrap_or_default();
        if SHORES.iter().any(|(_, s, _)| s.contains(&name.as_str())) {
            return false;
        }
        t.flags & crate::level::TILE_WAVE != 0 || name.contains("water") || name.starts_with("watr")
    }

    /// The tile id for `name` with `flags`, added to the map's tile list if
    /// it is not there yet.
    fn tile_id(&mut self, name: &str, flags: u32) -> u16 {
        match self.level.tiles.iter().position(|t| t.name == name && t.flags == flags) {
            Some(i) => i as u16,
            None => {
                self.level.tiles.push(TileInfo { name: name.to_string(), checksum: check_sum32(name.as_bytes()), flags, friction: 0.0, damage: 0 });
                (self.level.tiles.len() - 1) as u16
            }
        }
    }

    /// The shore tool: every land cell under the brush that touches water
    /// takes the chosen coast's tile for how the water lies round it (one
    /// side or two facing, a corner, or only cornerwise), keeping its own
    /// flags, so what could be driven on still can.
    fn lay_shore(&mut self) {
        let (cx, cy, r) = (self.cursor.0, self.cursor.1, self.brush);
        let (w, h) = (self.level.width, self.level.height);
        let water = |ed: &Self, x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && ed.is_water(x as usize, y as usize);
        let mut changes = Vec::new();
        for y in ((cy - r).floor().max(0.0) as usize)..((cy + r).ceil() as usize).min(h) {
            for x in ((cx - r).floor().max(0.0) as usize)..((cx + r).ceil() as usize).min(w) {
                if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) > r.max(0.5) || self.is_water(x, y) {
                    continue;
                }
                let (xi, yi) = (x as i32, y as i32);
                let [n, s, e, wst] = [(0, -1), (0, 1), (1, 0), (-1, 0)].map(|(dx, dy)| water(self, xi + dx, yi + dy));
                let diagonal = [(1, 1), (1, -1), (-1, 1), (-1, -1)].iter().any(|&(dx, dy)| water(self, xi + dx, yi + dy));
                let sides = [n, s, e, wst].iter().filter(|&&b| b).count();
                let corner = (n || s) && (e || wst);
                let which = match () {
                    _ if corner => 1,
                    _ if sides > 0 => 0,
                    _ if diagonal => 2,
                    _ => continue,
                };
                changes.push((x, y, which));
            }
        }
        let set = shore_tiles(self.shore);
        for &(x, y, which) in &changes {
            let i = y * w + x;
            let flags = self.level.tiles[self.level.cell_tiles[i] as usize].flags;
            self.level.cell_tiles[i] = self.tile_id(set[which], flags);
        }
        if !changes.is_empty() {
            self.message = format!("{} shore cells, {} coast", changes.len(), SHORES[self.shore].0);
        }
    }

    /// K: tie objects to a takeover pad, so they go over to whoever takes
    /// it (the original's `takeover_objects`). K on a pad starts (or ends)
    /// linking it; K on anything else then adds it or takes it off.
    fn link(&mut self) {
        let c = self.cursor;
        let under = self
            .level
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.kind != "path_object")
            .map(|(i, o)| (i, (o.x - c.0).hypot(o.y - c.1)))
            .filter(|&(_, d)| d < 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        match (under, self.linking) {
            (Some(i), Some(p)) if i == p => {
                self.linking = None;
                self.message = format!("pad done: {} go over with it", self.level.objects[p].takeover.len());
            }
            (Some(i), _) if self.level.objects[i].kind == "takeover_pad" => {
                self.linking = Some(i);
                self.message = format!("linking this pad ({} so far): K on what goes over with it, K here again when done", self.level.objects[i].takeover.len());
            }
            (Some(i), Some(p)) => {
                self.snapshot();
                let kind = self.level.objects[i].kind.clone();
                let list = &mut self.level.objects[p].takeover;
                let added = if let Some(k) = list.iter().position(|&t| t == i) {
                    list.remove(k);
                    false
                } else {
                    list.push(i);
                    true
                };
                let n = list.len();
                self.message = format!("{kind} {} the pad ({n} go over with it)", if added { "tied to" } else { "untied from" });
                self.dirty = true;
                self.rebuild = true;
            }
            _ => self.message = "K: put the cursor on a takeover pad to tie things to it".into(),
        }
    }

    /// R: turn the object under the cursor an eighth of a turn clockwise
    /// (Shift+R back), or with none there, the heading the place tool
    /// puts things down at.
    fn turn(&mut self, d: f32) {
        let step = std::f32::consts::FRAC_PI_4 * d;
        let c = self.cursor;
        let under = self
            .level
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.kind != "path_object")
            .map(|(i, o)| (i, (o.x - c.0).hypot(o.y - c.1)))
            .filter(|&(_, d)| d < 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        match under {
            Some(i) => {
                self.snapshot();
                let o = &mut self.level.objects[i];
                o.theta = snap_heading(o.theta + step);
                self.facing = o.theta;
                self.message = format!("{} turned to face {}", o.kind, compass(o.theta));
                self.dirty = true;
                self.rebuild = true;
            }
            None => {
                self.facing = snap_heading(self.facing + step);
                self.message = format!("placing things facing {}", compass(self.facing));
            }
        }
    }

    fn apply(&mut self) {
        if !self.stroke_started {
            self.stroke_started = true;
            if !matches!(self.tool, Tool::Path) {
                self.snapshot();
            }
            if self.tool == Tool::Flatten {
                let (x, y) = (self.cursor.0.round() as usize, self.cursor.1.round() as usize);
                self.flatten_to = Some(*self.vert(x.min(self.level.width), y.min(self.level.height)));
            }
        }
        match self.tool {
            Tool::Raise | Tool::Lower => {
                let sign = if self.tool == Tool::Raise { 1.0 } else { -1.0 };
                for (vx, vy, k) in self.brush_verts() {
                    let h = self.vert(vx, vy);
                    *h = (*h as f32 + sign * 3.0 * k).round().clamp(0.0, 255.0) as u8;
                }
            }
            Tool::Smooth => {
                let w = self.level.width + 1;
                let old = self.level.vert_heights.clone();
                for (vx, vy, k) in self.brush_verts() {
                    let mut sum = 0.0;
                    let mut n = 0.0;
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (0, 0)] {
                        let (x, y) = (vx as i32 + dx, vy as i32 + dy);
                        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) <= self.level.height {
                            sum += old[y as usize * w + x as usize] as f32;
                            n += 1.0;
                        }
                    }
                    let h = self.vert(vx, vy);
                    *h = (*h as f32 * (1.0 - k * 0.5) + sum / n * k * 0.5).round() as u8;
                }
            }
            Tool::Flatten => {
                let target = self.flatten_to.unwrap_or(40) as f32;
                for (vx, vy, k) in self.brush_verts() {
                    let h = self.vert(vx, vy);
                    *h = (*h as f32 + (target - *h as f32) * k.min(1.0) * 0.5).round() as u8;
                }
            }
            Tool::Shore => self.lay_shore(),
            Tool::Paint => {
                let Some(name) = self.current_tile() else { return };
                let flags = FLAG_SETS[self.flags].0;
                let id = match self.level.tiles.iter().position(|t| t.name == name && t.flags == flags) {
                    Some(i) => i,
                    None => {
                        self.level.tiles.push(TileInfo { name: name.clone(), checksum: check_sum32(name.as_bytes()), flags, friction: 0.0, damage: 0 });
                        self.level.tiles.len() - 1
                    }
                } as u16;
                let (cx, cy, r) = (self.cursor.0, self.cursor.1, self.brush);
                for cy_ in ((cy - r).floor().max(0.0) as usize)..((cy + r).ceil() as usize).min(self.level.height) {
                    for cx_ in ((cx - r).floor().max(0.0) as usize)..((cx + r).ceil() as usize).min(self.level.width) {
                        if (cx_ as f32 + 0.5 - cx).hypot(cy_ as f32 + 0.5 - cy) <= r.max(0.5) {
                            self.level.cell_tiles[cy_ * self.level.width + cx_] = id;
                        }
                    }
                }
                self.keep_tile(Some(name));
            }
            Tool::Place => {
                if self.stroke_started && self.applying_repeat() {
                    return;
                }
                let kind = OBJECT_KINDS[self.object_pick];
                let player = if matches!(kind, "palmtree1" | "onelargecrate" | "armycratebig" | "silobigfull2x2" | "greeceship1" | "greclighthouse" | "bigwhitetent" | "cabin_small")
                    || kind.starts_with("greecehouses")
                    || kind.starts_with("ruins")
                    || kind.starts_with("giant_")
                    || kind == "brickwall" || kind == "reindeer" || kind == "rubble" || kind.starts_with("jerus") || kind == "templebigfull3x4"
                {
                    4
                } else {
                    OWNERS[self.owner].0
                };
                self.level.objects.push(ObjectRec {
                    kind: kind.to_string(),
                    x: self.cursor.0,
                    y: self.cursor.1,
                    z: 0.0,
                    theta: self.facing,
                    health: default_health(kind),
                    player,
                    links_a: vec![],
                    links_e: vec![],
                    links_r: vec![],
                    links_w: vec![],
                    bridge: false,
                    takeover: vec![],
                });
                self.message = format!("placed {kind} ({})", OWNERS.iter().find(|o| o.0 == player).map_or("scenery", |o| o.1));
            }
            Tool::Path => {
                if self.stroke_started && self.applying_repeat() {
                    return;
                }
                self.snapshot();
                // click an existing node to join the chain to it, else add one
                let near = self.level.objects.iter().position(|o| o.kind == "path_object" && (o.x - self.cursor.0).hypot(o.y - self.cursor.1) < 0.8);
                let node = match near {
                    Some(n) => n,
                    None => {
                        self.level.objects.push(ObjectRec {
                            kind: "path_object".into(),
                            x: self.cursor.0,
                            y: self.cursor.1,
                            z: 0.0,
                            theta: 0.0,
                            health: 100,
                            player: 1,
                            links_a: vec![],
                            links_e: vec![],
                            links_r: vec![],
                            links_w: vec![],
                            bridge: false,
                            takeover: vec![],
                        });
                        self.level.objects.len() - 1
                    }
                };
                // ours: team A drives the chain forward, team E back along it;
                // the rival's and the enemy's own roads run forward only
                if let Some(prev) = self.chain.filter(|&p| p != node) {
                    let push = |v: &mut Vec<usize>, n: usize| {
                        if !v.contains(&n) {
                            v.push(n);
                        }
                    };
                    match ROADS[self.road].0 {
                        Road::Ours => {
                            push(&mut self.level.objects[prev].links_a, node);
                            push(&mut self.level.objects[node].links_e, prev);
                        }
                        Road::Rival => push(&mut self.level.objects[prev].links_r, node),
                        Road::Watchers => push(&mut self.level.objects[prev].links_w, node),
                        Road::Enemy => push(&mut self.level.objects[prev].links_e, node),
                    }
                }
                self.chain = Some(node);
                self.message = "path: click the next node, Enter ends the chain, B on a node makes it a bridge spot".into();
            }
            Tool::Erase => {
                if self.stroke_started && self.applying_repeat() {
                    return;
                }
                let hit = self
                    .level
                    .objects
                    .iter()
                    .enumerate()
                    .map(|(i, o)| (i, (o.x - self.cursor.0).hypot(o.y - self.cursor.1)))
                    .filter(|&(_, d)| d < self.brush.max(1.0))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i);
                if let Some(i) = hit {
                    let kind = self.level.objects[i].kind.clone();
                    remove_object(&mut self.level, i);
                    self.linking = None;
                    if self.chain == Some(i) {
                        self.chain = None;
                    }
                    self.message = format!("erased {kind}");
                }
            }
        }
        self.dirty = true;
        self.rebuild = true;
    }

    /// Space: a new stroke, or more of the one under way while it is held
    /// (terminals without release events only send it again and again).
    fn space(&mut self, repeat: bool, now: Instant) {
        let held = repeat || self.last_space.is_some_and(|t| now.duration_since(t) < Duration::from_millis(120));
        self.last_space = Some(now);
        self.stroke_started = held && self.stroke_started;
        let was = std::mem::replace(&mut self.applying, held);
        self.apply();
        self.applying = was;
    }

    /// One-shot tools act once per press, not every frame while held.
    fn applying_repeat(&self) -> bool {
        self.applying
    }

    fn save(&mut self) {
        match cmap::export(&self.level, &self.name, self.music.as_deref(), terrain::tile_name_for).and_then(|t| crate::settings::write_file(std::path::Path::new(&self.path), t.as_bytes()).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.dirty = false;
                self.message = format!("saved {}", self.path);
            }
            Err(e) => self.message = format!("save failed: {e}"),
        }
    }

    fn rebuild_view(&mut self) {
        let (view, zoom, camera) = (self.game.view, self.game.zoom, self.game.camera);
        self.game = Game::from_level(&self.name, &self.level);
        self.game.hide_tank = true;
        self.game.help = false;
        self.game.world.night = false;
        self.game.world.lift_fog();
        self.game.view = view;
        self.game.zoom = zoom;
        self.game.camera = camera;
        self.rebuild = false;
    }

    fn status(&self) -> Vec<Line<'static>> {
        let amber = Style::default().fg(Color::Rgb(255, 180, 40));
        let green = Style::default().fg(Color::Rgb(80, 220, 120));
        let dim = Style::default().fg(Color::Rgb(70, 110, 80));
        let mut tools = vec![Span::styled(" EDIT ", Style::default().fg(Color::Black).bg(Color::Rgb(255, 180, 40)).add_modifier(Modifier::BOLD))];
        for (k, (t, name)) in TOOLS.iter().enumerate() {
            let style = if *t == self.tool { Style::default().fg(Color::Black).bg(Color::Rgb(80, 220, 120)) } else { dim };
            tools.push(Span::styled(format!(" {} {name} ", k + 1), style));
        }
        let h = {
            let (x, y) = (self.cursor.0.round() as usize, self.cursor.1.round() as usize);
            self.level.vert_heights[y.min(self.level.height) * (self.level.width + 1) + x.min(self.level.width)]
        };
        let detail = match self.tool {
            Tool::Paint => format!(
                "tile {} [{}] set {} ({}/{})  flags {}",
                self.current_tile().unwrap_or_else(|| "-".into()),
                self.tile_pick % self.palette().len().max(1) + 1,
                TILE_SETS[self.tile_set],
                self.tile_pick % self.palette().len().max(1) + 1,
                self.palette().len(),
                FLAG_SETS[self.flags].1
            ),
            Tool::Shore => format!("coast {} (, .): land beside water under the brush steps down to it", SHORES[self.shore].0),
            Tool::Place => format!("object {}  facing {} (R)  owner {}", OBJECT_KINDS[self.object_pick], compass(self.facing), OWNERS[self.owner].1),
            Tool::Path => format!("path chain {}  roads {} (L)", if self.chain.is_some() { "open" } else { "-" }, ROADS[self.road].1),
            _ => String::new(),
        };
        let info = Line::from(vec![
            Span::styled(format!(" {} ", self.name), amber),
            Span::styled(format!("{}x{}", self.level.width, self.level.height), green),
            Span::styled(format!("  cursor {:.0},{:.0} h {h}  brush {:.0}  ", self.cursor.0, self.cursor.1, self.brush), dim),
            Span::styled(detail, green),
            Span::styled(if self.dirty { "  *unsaved" } else { "" }.to_string(), amber),
        ]);
        let msg = match &self.prompt {
            Some((f, text)) => Line::from(vec![
                Span::styled(format!(" {}: ", FIELDS[*f].1), amber),
                Span::styled(format!("{text}_"), green),
                if self.message.is_empty() {
                    Span::styled(format!("   {}", field_help(FIELDS[*f].0)), dim)
                } else {
                    Span::styled(format!("   {}", self.message), amber)
                },
            ]),
            None => Line::from(Span::styled(format!(" {}", self.message), dim)),
        };
        vec![Line::from(tools), info, msg]
    }
}

/// What a setting's text looks like, under the prompt.
fn field_help(f: Field) -> &'static str {
    match f {
        Field::Win | Field::Lose => "conditions split by ;  e.g. no mainbasepad 2; hold 1 50 40 4 90   (empty: the default)",
        Field::Build => "units split by ,  e.g. peon_tank, bridger   (empty: everything)",
        Field::Money => "players 1 2 5 [6 [7]]  e.g. 10000 5000 5000   (empty: 10000 each)",
        Field::Music => "a track, e.g. Al_Basrah.mp3   (empty: none)",
        Field::Night => "yes: fought at night   (empty: by day)",
    }
}

impl Editor {
    /// The map as it stands, for a test-play.
    pub fn map_for_play(&self) -> (Level, String, Option<String>) {
        (self.level.clone(), self.name.clone(), self.music.clone())
    }

    /// A setting as the prompt shows it.
    fn field_text(&self, f: Field) -> String {
        let conds = |v: &[crate::rules::Cond]| v.iter().map(|c| c.text()).collect::<Vec<_>>().join("; ");
        let default = self.level.rules.is_default();
        match f {
            Field::Win if default => String::new(),
            Field::Lose if default => String::new(),
            Field::Win => conds(&self.level.rules.win),
            Field::Lose => conds(&self.level.rules.lose),
            Field::Build => self.level.build.as_ref().map_or(String::new(), |b| b.join(", ")),
            Field::Money => self.level.money.map_or(String::new(), |m| {
                let n = (3..5).rev().find(|&k| m[k] != crate::world::START_MONEY).map_or(3, |k| k + 1);
                m[..n].iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")
            }),
            Field::Music => self.music.clone().unwrap_or_default(),
            Field::Night => if self.level.night { "yes".into() } else { String::new() },
        }
    }

    /// Take the prompt's text into the map, or say what is wrong with it.
    fn set_field(&mut self, f: Field, text: &str) -> Result<(), String> {
        let list = |t: &str, sep: char| t.split(sep).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
        match f {
            Field::Win | Field::Lose => {
                let (mut win, mut lose) = if self.level.rules.is_default() {
                    (Vec::new(), Vec::new())
                } else {
                    (self.level.rules.win.iter().map(|c| c.text()).collect(), self.level.rules.lose.iter().map(|c| c.text()).collect())
                };
                if f == Field::Win {
                    win = list(text, ';');
                } else {
                    lose = list(text, ';');
                }
                let rules = crate::rules::Rules::parse(&win, &lose)?;
                // a condition on a thing there is no such thing as is true
                // (or false) for ever
                let known = |k: &str| OBJECT_KINDS.contains(&k) || crate::balance::unit(k).is_some() || self.level.objects.iter().any(|o| o.kind == k);
                if let Some(k) = rules.win.iter().chain(&rules.lose).filter_map(|c| c.kind()).find(|k| !known(k)) {
                    return Err(format!("there is no {k:?}"));
                }
                self.level.rules = rules;
            }
            Field::Build => {
                let units = list(text, ',');
                if let Some(bad) = units.iter().find(|k| crate::balance::unit(k).is_none()) {
                    return Err(format!("{bad:?} is not a unit"));
                }
                self.level.build = (!units.is_empty()).then_some(units);
            }
            Field::Money => {
                let n: Vec<i32> = text.split_whitespace().map(|w| w.parse().map_err(|_| format!("{w:?} is not a number"))).collect::<Result<_, _>>()?;
                self.level.money = match n.as_slice() {
                    [] => None,
                    m @ [_, _, _, ..] if m.len() <= 5 => {
                        let mut all = [crate::world::START_MONEY; 5];
                        all[..m.len()].copy_from_slice(m);
                        Some(all)
                    }
                    _ => return Err("three amounts, for players 1, 2 and 5, or four, and 6, or five, and 7".into()),
                };
            }
            Field::Music => {
                let t = text.trim();
                if !t.is_empty() && !crate::audio::MUSIC.iter().any(|(n, _)| *n == t) {
                    let all: Vec<&str> = crate::audio::MUSIC.iter().map(|(n, _)| *n).collect();
                    return Err(format!("not a track; the tracks: {}", all.join(" ")));
                }
                self.music = (!t.is_empty()).then(|| t.to_string());
            }
            Field::Night => {
                self.level.night = match text.trim() {
                    "yes" | "y" | "true" => true,
                    "" | "no" | "n" | "false" => false,
                    t => return Err(format!("{t:?}: yes, or empty for day")),
                };
            }
        }
        Ok(())
    }

    /// A key while the I prompt is open.
    fn prompt_key(&mut self, code: KeyCode) {
        let Some((f, mut text)) = self.prompt.take() else { return };
        match code {
            KeyCode::Esc => {
                self.message = format!("{} unchanged", FIELDS[f].1);
                return;
            }
            KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab => {
                let changed = text.trim() != self.field_text(FIELDS[f].0);
                self.snapshot();
                match self.set_field(FIELDS[f].0, &text) {
                    Ok(()) => {
                        if changed {
                            self.dirty = true;
                            self.rebuild = true;
                        } else {
                            self.undo.pop();
                        }
                        self.message.clear();
                        if code == KeyCode::Enter {
                            self.message = format!("{} set", FIELDS[f].1);
                            return;
                        }
                        let n = if code == KeyCode::Tab { (f + 1) % FIELDS.len() } else { (f + FIELDS.len() - 1) % FIELDS.len() };
                        self.prompt = Some((n, self.field_text(FIELDS[n].0)));
                        return;
                    }
                    Err(e) => {
                        self.undo.pop();
                        self.message = format!("{}: {e}", FIELDS[f].1);
                    }
                }
            }
            KeyCode::Backspace => {
                text.pop();
                self.message.clear();
            }
            KeyCode::Char(c) => {
                text.push(c);
                self.message.clear();
            }
            _ => {}
        }
        self.prompt = Some((f, text));
    }
}

/// Remove object `i`, dropping links to it and renumbering the rest.
fn remove_object(level: &mut Level, i: usize) {
    level.objects.remove(i);
    for o in &mut level.objects {
        for links in [&mut o.links_a, &mut o.links_e, &mut o.links_r, &mut o.links_w, &mut o.takeover] {
            links.retain(|&l| l != i);
            for l in links.iter_mut() {
                if *l > i {
                    *l -= 1;
                }
            }
        }
    }
}

pub fn run(terminal: &mut DefaultTerminal, mut ed: Editor) -> io::Result<Exit> {
    loop {
        if ed.rebuild {
            ed.rebuild_view();
        }
        let size: Rect = terminal.size()?.into();
        ed.game.tank.x = ed.cursor.0;
        ed.game.tank.y = ed.cursor.1;
        render::follow_camera(&mut ed.game, size);
        terminal.draw(|f| {
            let (map, hud) = render::split(f.area());
            render::draw_view(f, map, &ed.game);
            draw_overlay(f, map, &ed);
            f.render_widget(Paragraph::new(ed.status()).style(Style::default().bg(Color::Black)), hud);
        })?;
        if ed.applying {
            ed.apply();
        }
        if !event::poll(Duration::from_millis(33))? {
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release && ed.prompt.is_some() => ed.prompt_key(k.code),
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                let step = if ed.game.view == View::Strategy { 3.0 } else { 1.0 };
                match k.code {
                    KeyCode::Esc | KeyCode::Char('c') if k.code == KeyCode::Esc || k.modifiers.contains(KeyModifiers::CONTROL) => {
                        if !ed.dirty || ed.quit_armed {
                            return Ok(Exit::Quit);
                        }
                        ed.quit_armed = true;
                        ed.message = "unsaved changes: Esc again to quit without saving, F2 to save".into();
                        continue;
                    }
                    KeyCode::F(2) => ed.save(),
                    KeyCode::F(7) => {
                        let p = crate::picture::current().next();
                        crate::picture::choose(p);
                        ed.message = format!("picture: {}", p.label());
                    }
                    KeyCode::F(5) | KeyCode::F(6) => {
                        let at = (k.code == KeyCode::F(6)).then_some(ed.cursor);
                        ed.chain = None;
                        ed.applying = false;
                        ed.quit_armed = false;
                        return Ok(Exit::Play(Box::new(ed), at));
                    }
                    KeyCode::Char('i') => {
                        ed.prompt = Some((0, ed.field_text(FIELDS[0].0)));
                        ed.message = String::new();
                    }
                    KeyCode::Char('l') => {
                        ed.road = (ed.road + 1) % ROADS.len();
                        ed.chain = None;
                        ed.message = format!("path tool draws roads: {}", ROADS[ed.road].1);
                    }
                    KeyCode::Char(c @ '1'..='9') => {
                        ed.tool = TOOLS[c as usize - '1' as usize].0;
                        ed.chain = None;
                    }
                    KeyCode::Left | KeyCode::Char('a') => ed.cursor.0 = (ed.cursor.0 - step).max(0.0),
                    KeyCode::Right | KeyCode::Char('d') => ed.cursor.0 = (ed.cursor.0 + step).min(ed.level.width as f32),
                    KeyCode::Up | KeyCode::Char('w') => ed.cursor.1 = (ed.cursor.1 - step).max(0.0),
                    KeyCode::Down | KeyCode::Char('s') => ed.cursor.1 = (ed.cursor.1 + step).min(ed.level.height as f32),
                    KeyCode::Char(' ') => {
                        ed.space(k.kind == KeyEventKind::Repeat, Instant::now());
                    }
                    KeyCode::Char('[') => ed.brush = (ed.brush - 1.0).max(0.0),
                    KeyCode::Char(']') => ed.brush = (ed.brush + 1.0).min(12.0),
                    KeyCode::Char(',') | KeyCode::Char('.') => {
                        let d: i32 = if k.code == KeyCode::Char('.') { 1 } else { -1 };
                        if ed.tool == Tool::Shore {
                            ed.shore = (ed.shore as i32 + d).rem_euclid(SHORES.len() as i32) as usize;
                        } else if ed.tool == Tool::Place {
                            ed.object_pick = (ed.object_pick as i32 + d).rem_euclid(OBJECT_KINDS.len() as i32) as usize;
                        } else {
                            let n = ed.palette().len().max(1) as i32;
                            ed.tile_pick = (ed.tile_pick as i32 + d).rem_euclid(n) as usize;
                            ed.tool = Tool::Paint;
                        }
                    }
                    KeyCode::Char('t') => {
                        ed.tile_set = (ed.tile_set + 1) % TILE_SETS.len();
                        ed.tile_pick = 0;
                        ed.tool = Tool::Paint;
                    }
                    KeyCode::Char('f') => ed.flags = (ed.flags + 1) % FLAG_SETS.len(),
                    KeyCode::Char('p') => ed.owner = (ed.owner + 1) % OWNERS.len(),
                    KeyCode::Enter => {
                        ed.chain = None;
                        ed.message = "path chain ended".into();
                    }
                    KeyCode::Char('b') => {
                        // the path node under the cursor: a gap a bridger spans, or not
                        let c = ed.cursor;
                        match ed.level.objects.iter().position(|o| o.kind == "path_object" && (o.x - c.0).hypot(o.y - c.1) < 0.8) {
                            Some(n) => {
                                ed.snapshot();
                                let o = &mut ed.level.objects[n];
                                o.bridge = !o.bridge;
                                ed.message = if o.bridge { "bridge spot: a bridger spans this node" } else { "bridge spot removed" }.into();
                                ed.dirty = true;
                                ed.rebuild = true;
                            }
                            None => ed.message = "B marks a path node as a bridge spot: put the cursor on one".into(),
                        }
                    }
                    KeyCode::Char('k') => ed.link(),
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        let d = if k.code == KeyCode::Char('R') { -1.0 } else { 1.0 };
                        ed.turn(d);
                    }
                    KeyCode::Char('u') => ed.undo_step(),
                    KeyCode::Tab => ed.game.toggle_view(),
                    KeyCode::Char('+') | KeyCode::Char('=') => ed.game.zoom_by(1),
                    KeyCode::Char('-') => ed.game.zoom_by(-1),
                    _ => {}
                }
                ed.quit_armed = false;
            }
            Event::Mouse(m) => {
                let size: Rect = terminal.size()?.into();
                let on_map = render::screen_to_map(&ed.game, size, m.column, m.row);
                if let Some((x, y, _)) = on_map {
                    ed.cursor = (x.clamp(0.0, ed.level.width as f32), y.clamp(0.0, ed.level.height as f32));
                }
                match m.kind {
                    MouseEventKind::Down(MouseButton::Left) if on_map.is_some() => {
                        ed.stroke_started = false;
                        ed.apply();
                        ed.applying = true;
                    }
                    MouseEventKind::Up(MouseButton::Left) => ed.applying = false,
                    MouseEventKind::ScrollUp => ed.game.zoom_by(1),
                    MouseEventKind::ScrollDown => ed.game.zoom_by(-1),
                    _ => {}
                }
                ed.quit_armed = false;
            }
            _ => {}
        }
    }
}

/// Cursor, brush outline and the path network, over the map view.
fn draw_overlay(f: &mut ratatui::Frame, area: Rect, ed: &Editor) {
    let g = &ed.game;
    let buf = f.buffer_mut();
    let mut mark = |x: f32, y: f32, ch: char, color: Color| {
        if let Some(pos) = render::map_to_screen(g, area, x, y) {
            if let Some(cell) = buf.cell_mut(pos) {
                cell.set_char(ch).set_fg(color);
            }
        }
    };
    // path links and nodes: ours white, the enemy's own red, the rival's blue
    // (enemy links that only run ours backwards are not drawn again)
    for (i, o) in ed.level.objects.iter().enumerate().filter(|(_, o)| o.kind == "path_object") {
        let enemy_own = o.links_e.iter().filter(|&&l| !ed.level.objects[l].links_a.contains(&i));
        let roads = o.links_a.iter().map(|&l| (l, Color::Rgb(235, 235, 225))).chain(enemy_own.map(|&l| (l, Color::Rgb(235, 70, 55)))).chain(o.links_r.iter().map(|&l| (l, Color::Rgb(110, 160, 245)))).chain(o.links_w.iter().map(|&l| (l, Color::Rgb(200, 190, 160))));
        for (l, color) in roads.collect::<Vec<_>>() {
            let m = &ed.level.objects[l];
            let steps = ((m.x - o.x).hypot(m.y - o.y) * 2.0).ceil().max(1.0) as usize;
            for s in 1..steps {
                let t = s as f32 / steps as f32;
                mark(o.x + (m.x - o.x) * t, o.y + (m.y - o.y) * t, '·', color);
            }
        }
    }
    for (i, o) in ed.level.objects.iter().enumerate().filter(|(_, o)| o.kind == "path_object") {
        let open = ed.chain == Some(i);
        mark(o.x, o.y, if open { '◆' } else { '◇' }, if open { Color::Rgb(255, 180, 40) } else { Color::Rgb(250, 250, 240) });
    }
    // brush outline
    if matches!(ed.tool, Tool::Raise | Tool::Lower | Tool::Smooth | Tool::Flatten | Tool::Paint | Tool::Erase) && ed.brush >= 1.0 {
        let n = (ed.brush * 12.0) as usize;
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            mark(ed.cursor.0 + a.cos() * ed.brush, ed.cursor.1 + a.sin() * ed.brush, '·', Color::Rgb(255, 180, 40));
        }
    }
    mark(ed.cursor.0, ed.cursor.1, '+', Color::Rgb(255, 180, 40));
}

/// A heading to the nearest eighth of a turn, in 0..2pi.
fn snap_heading(t: f32) -> f32 {
    let step = std::f32::consts::FRAC_PI_4;
    ((t / step).round() * step).rem_euclid(std::f32::consts::TAU)
}

/// The compass point a heading faces: 0 is east, and +y runs south on the
/// map as drawn, so a quarter turn clockwise is south.
fn compass(t: f32) -> &'static str {
    let k = (t.rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_4).round() as usize % 8;
    ["east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east"][k]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erase_renumbers_path_links() {
        let mut level = Editor::blank(10, 10, "grassfull");
        for x in 0..3 {
            level.objects.push(ObjectRec { kind: "path_object".into(), x: x as f32, y: 1.0, z: 0.0, theta: 0.0, health: 100, player: 1, links_a: vec![], links_e: vec![], links_r: vec![], links_w: vec![], bridge: false, takeover: vec![] });
        }
        level.objects[0].links_a = vec![1, 2];
        level.objects[2].links_e = vec![1, 0];
        remove_object(&mut level, 1);
        assert_eq!(level.objects[0].links_a, vec![1]);
        assert_eq!(level.objects[1].links_e, vec![0]);
    }

    #[test]
    fn r_turns_what_is_under_the_cursor_or_what_comes_next() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        ed.tool = Tool::Place;
        ed.object_pick = OBJECT_KINDS.iter().position(|&k| k == "brickwall").unwrap();
        // on open ground R sets the heading the next thing is put down at
        ed.cursor = (5.0, 5.0);
        ed.turn(1.0);
        ed.turn(1.0);
        ed.apply();
        let o = ed.level.objects.last().unwrap();
        assert!((o.theta - std::f32::consts::FRAC_PI_2).abs() < 1e-5, "{}", o.theta);
        assert_eq!(compass(o.theta), "south");
        // on an object R turns it, and Shift+R turns it back past east
        ed.facing = 0.0;
        ed.cursor = (5.3, 5.2);
        ed.turn(1.0);
        assert_eq!(compass(ed.level.objects.last().unwrap().theta), "south-west");
        for _ in 0..4 {
            ed.turn(-1.0);
        }
        assert_eq!(compass(ed.level.objects.last().unwrap().theta), "north-east");
        assert!(ed.dirty);
        // and undo puts it back
        if let Some(l) = ed.undo.pop() {
            ed.level = l.0;
        }
        assert_eq!(compass(ed.level.objects.last().unwrap().theta), "east");
    }

    #[test]
    fn k_ties_objects_to_a_pad_and_erasing_keeps_the_list_right() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        let put = |ed: &mut Editor, kind: &str, x: f32| {
            ed.level.objects.push(ObjectRec { kind: kind.into(), x, y: 5.0, z: 0.0, theta: 0.0, health: 100, player: 2, links_a: vec![], links_e: vec![], links_r: vec![], links_w: vec![], bridge: false, takeover: vec![] });
        };
        put(&mut ed, "turret", 2.0);
        put(&mut ed, "takeover_pad", 6.0);
        put(&mut ed, "tower_electric", 10.0);
        put(&mut ed, "bank", 14.0);
        let pad = 1;
        ed.cursor = (6.0, 5.0);
        ed.link();
        assert_eq!(ed.linking, Some(pad));
        for x in [10.0, 14.0, 2.0, 14.0] {
            ed.cursor = (x, 5.0);
            ed.link();
        }
        // the bank was tied, then untied
        assert_eq!(ed.level.objects[pad].takeover, vec![2, 0]);
        ed.cursor = (6.0, 5.0);
        ed.link();
        assert_eq!(ed.linking, None);
        // erasing the turret (line 0) renumbers the pad's list
        remove_object(&mut ed.level, 0);
        assert_eq!(ed.level.objects[0].kind, "takeover_pad");
        assert_eq!(ed.level.objects[0].takeover, vec![1]);
    }

    #[test]
    fn the_shore_tool_steps_land_down_to_the_water() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(12, 12, "grassfull"), "t".into(), None);
        let water = ed.tile_id("seawaterfull2", crate::level::TILE_WAVE);
        // a 3x3 sea at 4..=6, and one more water cell at (8, 4)
        for y in 4..=6 {
            for x in 4..=6 {
                ed.level.cell_tiles[y * 12 + x] = water;
            }
        }
        ed.level.cell_tiles[4 * 12 + 8] = water;
        // and land at (8, 3) with water to its south only: a side; (7, 3)
        // has water cornerwise from both pools
        ed.tool = Tool::Shore;
        ed.shore = 0;
        (ed.cursor, ed.brush) = ((6.0, 6.0), 12.0);
        ed.stroke_started = false;
        ed.apply();
        let name = |ed: &Editor, x: usize, y: usize| terrain::tile_name_for(&ed.level.tiles[ed.level.cell_tiles[y * 12 + x] as usize]).unwrap();
        let [side, point, bite] = shore_tiles(0);
        assert_eq!((side, point, bite), ("seaandsandside", "seaandsandsmlcorner", "seaandsandbigcorner"), "the wetter corner first");
        assert_eq!(name(&ed, 5, 3), side, "north of the sea");
        assert_eq!(name(&ed, 3, 5), side, "west of the sea");
        assert_eq!(name(&ed, 3, 3), bite, "off the sea's corner");
        assert_eq!(name(&ed, 7, 4), side, "between the sea and the pool: water east and west");
        assert_eq!(name(&ed, 7, 3), bite, "water only cornerwise");
        assert_eq!(name(&ed, 8, 5), side);
        assert_eq!(name(&ed, 5, 5), "seawaterfull2", "the water stays");
        assert_eq!(name(&ed, 0, 0), "grassfull", "land away from water stays");
        // a point of land: water to its north and east
        let mut ed2 = Editor::new("unused.cmap", Editor::blank(5, 5, "grassfull"), "t".into(), None);
        let water = ed2.tile_id("seawaterfull2", crate::level::TILE_WAVE);
        for (x, y) in [(2, 1), (3, 1), (3, 2)] {
            ed2.level.cell_tiles[y * 5 + x] = water;
        }
        ed2.tool = Tool::Shore;
        (ed2.cursor, ed2.brush) = ((2.5, 2.5), 0.5);
        ed2.apply();
        assert_eq!(terrain::tile_name_for(&ed2.level.tiles[ed2.level.cell_tiles[2 * 5 + 2] as usize]).unwrap(), point);
        // shore tiles keep the land's flags: still ground
        assert_eq!(ed2.level.tiles[ed2.level.cell_tiles[2 * 5 + 2] as usize].flags, 0);
        // and it undoes in one step
        if let Some(l) = ed2.undo.pop() {
            ed2.level = l.0;
        }
        assert_eq!(terrain::tile_name_for(&ed2.level.tiles[ed2.level.cell_tiles[2 * 5 + 2] as usize]).unwrap(), "grassfull");
    }

    #[test]
    fn a_painted_and_saved_map_loads_back() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        ed.tool = Tool::Raise;
        ed.cursor = (10.0, 6.0);
        ed.apply();
        ed.tool = Tool::Paint;
        ed.tile_set = TILE_SETS.iter().position(|s| *s == "snow").unwrap();
        ed.stroke_started = false;
        ed.apply();
        ed.tool = Tool::Path;
        for x in [2.0, 6.0, 10.0] {
            ed.cursor = (x, 3.0);
            ed.stroke_started = false;
            ed.applying = false;
            ed.apply();
        }
        let text = cmap::export(&ed.level, "t", None, terrain::tile_name_for).unwrap();
        let (back, _, _) = cmap::parse(&text).unwrap();
        assert!(back.vert_heights[6 * 21 + 10] > 40, "raised");
        assert!(back.tile(10, 6).name.starts_with("snow"), "painted {}", back.tile(10, 6).name);
        let nodes: Vec<&ObjectRec> = back.objects.iter().filter(|o| o.kind == "path_object").collect();
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].links_a, vec![1]);
        assert_eq!(nodes[2].links_e, vec![1]);
    }

    /// L switches the path tool to the rival's roads; I sets the map's rules,
    /// refusing what would not load.
    #[test]
    fn rival_roads_and_map_rules() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        ed.tool = Tool::Path;
        ed.road = ROADS.iter().position(|r| r.0 == Road::Rival).unwrap();
        for x in [2.0, 8.0] {
            ed.cursor = (x, 3.0);
            ed.applying = false;
            ed.apply();
        }
        assert_eq!(ed.level.objects[0].links_r, vec![1]);
        assert!(ed.level.objects[0].links_a.is_empty() && ed.level.objects[1].links_e.is_empty());
        ed.set_field(Field::Win, "hold 1 5 5 3 60; no mainbasepad 2").unwrap();
        ed.set_field(Field::Build, "peon_tank, bridger").unwrap();
        ed.set_field(Field::Money, "9000 4000 3000").unwrap();
        ed.set_field(Field::Music, "Greece.mp3").unwrap();
        assert!(ed.set_field(Field::Win, "hold 1 5").is_err());
        assert!(ed.set_field(Field::Build, "tractor").is_err());
        assert!(ed.set_field(Field::Money, "9000").is_err());
        assert!(ed.set_field(Field::Music, "Nope.mp3").is_err());
        let text = cmap::export(&ed.level, "t", ed.music.as_deref(), terrain::tile_name_for).unwrap();
        let (back, _, music) = cmap::parse(&text).unwrap();
        assert_eq!(ed.field_text(Field::Win), "hold 1 5 5 3 60; no mainbasepad 2");
        assert_eq!(back.rules.win.len(), 2);
        assert_eq!(back.build, Some(vec!["peon_tank".to_string(), "bridger".to_string()]));
        assert_eq!(back.money, Some([9000, 4000, 3000, crate::world::START_MONEY, crate::world::START_MONEY]));
        assert_eq!(music.as_deref(), Some("Greece.mp3"));
        assert_eq!(back.objects[0].links_r, vec![1]);
    }

    #[test]
    fn undo_lets_go_of_the_pad_being_tied_and_restores_the_music() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        ed.tool = Tool::Place;
        for (x, kind) in [(4.0, "bank"), (10.0, "takeover_pad")] {
            ed.object_pick = OBJECT_KINDS.iter().position(|&k| k == kind).unwrap();
            ed.cursor = (x, 5.0);
            ed.stroke_started = false;
            ed.apply();
        }
        ed.link();
        assert_eq!(ed.linking, Some(1));
        ed.undo_step();
        ed.cursor = (4.0, 5.0);
        ed.link();
        assert_eq!((ed.linking, ed.level.objects.len()), (None, 1));
        ed.snapshot();
        ed.set_field(Field::Music, "Greece.mp3").unwrap();
        ed.undo_step();
        assert_eq!(ed.music, None);
    }

    #[test]
    fn space_held_down_is_one_stroke() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(20, 12, "grassfull"), "t".into(), None);
        ed.tool = Tool::Place;
        ed.cursor = (5.0, 5.0);
        let t0 = Instant::now();
        // the first repeat comes after the system's delay, the rest quickly
        for k in 0..30u64 {
            ed.space(k > 0, t0 + Duration::from_millis(if k == 0 { 0 } else { 400 + k * 33 }));
        }
        assert_eq!((ed.level.objects.len(), ed.undo.len()), (1, 1));
        ed.space(false, t0 + Duration::from_secs(9));
        assert_eq!((ed.level.objects.len(), ed.undo.len()), (2, 2));
    }

    #[test]
    fn painting_the_last_of_a_tile_away_does_not_change_the_brush() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(12, 12, "grassfull"), "t".into(), None);
        let (snow, rubble) = (ed.tile_id("snow1", 0), ed.tile_id("snow_rubble", 0));
        ed.level.cell_tiles.fill(snow);
        ed.level.cell_tiles[0] = 1;
        ed.level.cell_tiles[143] = rubble;
        ed.tool = Tool::Paint;
        ed.brush = 0.5;
        ed.tile_pick = ed.palette().iter().position(|n| n == "snow1").unwrap();
        ed.cursor = (0.5, 0.5);
        ed.apply();
        assert_eq!(ed.current_tile().as_deref(), Some("snow1"));
    }

    #[test]
    fn a_rule_about_nothing_there_is_gets_refused() {
        let mut ed = Editor::new("unused.cmap", Editor::blank(12, 12, "grassfull"), "t".into(), None);
        assert!(ed.set_field(Field::Win, "no mainbasepd 2").is_err());
        assert!(ed.set_field(Field::Win, "no mainbasepad 2; lost 2 car 3").is_ok());
    }
}
