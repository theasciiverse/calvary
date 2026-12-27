//! Everything on the battlefield except the player's own supertank physics:
//! structures and scenery from the level, the path network, units driving it,
//! combat, money and the computer player.
//!
//! Rules follow the original data: `balance.scm` for unit and weapon numbers,
//! `scheme/start.scm` (10000 starting money, 3 supertanks in reserve) and
//! `scheme/classes.scm` (banks pay a 2000 crate every 500 ticks, garages
//! deploy one unit per 10 ticks). Player 1 in the level is the human (team A,
//! follows the A links), player 2 the computer (team E), player 0 neutral.

mod crates;
mod hero;
#[cfg(test)]
mod original;

pub use crates::{Cargo, Crate, CARGO};

use crate::balance::{self, ORIGINAL_HZ};
use crate::level::Level;
use std::collections::{HashMap, VecDeque};

pub const START_MONEY: i32 = 10000;
/// The supertank in the field and the three `num_stank_lives` behind it.
pub const START_LIVES: u32 = 4;
/// The most that may wait in reserve (`objs/stank_factory.cpp`).
const MOST_SPARE: u32 = 5;
const BANK_CRATE: i32 = 2000;
const CRATE_CAPACITY: i32 = 10;

/// `formation_joe` from the original `objs/ai_joe.cpp`: 6x6 layouts whose
/// digits are unit types (0 supertank, 1 peon tank, 2 electric car, 3 rocket
/// tank, 4 helicopter, 5 jet, 6 engineer, 7 trike). Units follow paths here,
/// so only the build order of each layout matters.
const FORMATIONS: [(&str, &str); 13] = [
    ("stock", "            121212      1 63 1  33  "),
    ("electric brigade", "222222                              "),
    ("hole puncher", "  11   1221 123321                  "),
    ("armored convoy", "12221 23632                         "),
    ("gene's checker", "            1 1 1  1 1 17 7 7  7 7 7"),
    ("peon V", "  1    161  1   1                   "),
    ("heli hell", "  4    4 4                          "),
    ("rockets R us", "111111 3663  3333                   "),
    ("small band", "22    66                            "),
    ("yet another small band", "22    36                            "),
    ("yet another small band", "33    66                            "),
    ("long shot", "6                                   "),
    ("ouch!", "2222  3333                          "),
];

fn formation_unit(c: char) -> Option<&'static str> {
    Some(match c {
        '1' => "peon_tank",
        '2' => "electric_car",
        '3' => "rocket_tank",
        '4' => "helicopter",
        '5' => "jet",
        '6' => "engineer",
        '7' => "trike",
        _ => return None,
    })
}
/// Guns that fire a salvo, a shot every tick, and then reload
/// (`objs/tower_electric.cpp`, `objs/tower_missile.cpp`).
fn salvo(kind: &str) -> Option<u32> {
    match kind {
        "tower_electric" => Some(20),
        "tower_missile" => Some(6),
        _ => None,
    }
}
/// How far a gun comes round in a tick, for what has one that turns; it
/// fires once it is nearer its target than that (`objs/peontank.cpp`,
/// `rocktank.cpp`, `turret.cpp`, `supergun.cpp`, ...).
fn swing(kind: &str) -> Option<f32> {
    match kind {
        "tower_electric" | "tower_missile" | "turret" | "popup_turret" | "verybiggun" | "rocket_tank" => Some(0.1),
        "peon_tank" | "cobra_tank" | "base_launcher" | "gunport" | "battleship" => Some(0.2),
        "supergun" => Some(0.01),
        _ => None,
    }
}
/// The electric tower has to spin up before it can fire: 0.02 a tick to 0.8.
const SPIN_UP: f32 = 40.0 / ORIGINAL_HZ;
/// The tank buster raises its rack, fires its one rocket, and goes up
/// itself this long after (`objs/tank_buster.cpp`).
const RACK_UP: f32 = 10.0 / ORIGINAL_HZ;
const BUSTER_ENDS: f32 = 15.0 / ORIGINAL_HZ;
/// Health a second that comes back by itself (`turret.cpp`,
/// `popup_turret.cpp`, `supergun.cpp`, `verybiggun.cpp`, and the cobra in
/// `scheme/objects.scm`).
fn mends(kind: &str) -> f32 {
    match kind {
        "turret" | "popup_turret" | "verybiggun" | "cobra_tank" => ORIGINAL_HZ,
        "supergun" => 2.0 * ORIGINAL_HZ,
        _ => 0.0,
    }
}
/// A unit on a road stops for an enemy vehicle this close ahead of it.
const ROAD_BLOCK: f32 = 2.0;
const BANK_INTERVAL: f32 = 500.0 / ORIGINAL_HZ;
const DEPLOY_INTERVAL: f32 = 10.0 / ORIGINAL_HZ;
const NODE_REACHED: f32 = 0.35;
/// How far short of an unbridged gap route units stop.
const GAP_WAIT: f32 = 1.4;
const CAPTURE_RANGE: f32 = 2.0;
/// Instant weapons (speed 0 in the table) draw their beam this long.
const BEAM_TIME: f32 = 0.15;
/// Lava (a `lava*` tile with the wave flag) burns whatever stands in it,
/// this much a second. The original animates lava like water; its tiles carry
/// a `damage` value (`tile.h`, set in the editor's tile dialog, saved with
/// the level) that no code ever applied and no tile ever set.
const LAVA_DPS: f32 = 10.0;
/// A `volcano` throws a bomb onto its cone every few seconds, this far out.
const VOLCANO_RANGE: f32 = 14.0;
const LAVA_BOMB_DAMAGE: f32 = 60.0;
const LAVA_BOMB_RADIUS: f32 = 1.5;
/// A snow cornice (Calvary's own) comes down when a shot lands this close,
/// and the avalanche runs this far downhill at this speed, this wide,
/// doing this much to everything on the ground it meets.
const CORNICE_TRIGGER: f32 = 1.6;
const AVALANCHE_RUN: f32 = 12.0;
const AVALANCHE_SPEED: f32 = 6.0;
const AVALANCHE_WIDTH: f32 = 2.2;
const AVALANCHE_DAMAGE: f32 = 250.0;
/// A relic is picked up from this close, and draws route units from this far.
const RELIC_REACH: f32 = 1.5;
const RELIC_LURE: f32 = 8.0;
/// At night an enemy vehicle shows only this close to something of ours.
pub const NIGHT_SIGHT: f32 = 9.0;
/// Fog of war: the supertank clears this far round itself (the original's
/// `g1_unfog_radius` call in `objs/stank.cpp`), units and towers their
/// detection range (`find_target`), our buildings this far past their walls.
const STANK_SIGHT: f32 = 7.0;
const BUILDING_SIGHT: f32 = 4.0;
/// The Nephilim (Calvary's own): giants that lie under the ground until
/// anything with tracks or wheels comes this close, or they are hurt, and
/// wake whoever lies near them as they rise. Awake, they walk at this pace
/// over anything at all and stamp on everything of every army, the Order's
/// own excepted, that stands in reach.
pub const NEPHILIM_HEALTH: f32 = 1500.0;
const NEPHILIM_WAKE: f32 = 7.0;
const NEPHILIM_CHAIN: f32 = 9.0;
const NEPHILIM_SPEED: f32 = 0.4;
const NEPHILIM_SIGHT: f32 = 24.0;
const STOMP_REACH: f32 = 1.2;
const STOMP_RADIUS: f32 = 1.5;
const STOMP_DAMAGE: f32 = 220.0;
pub const STOMP_DELAY: f32 = 1.6;
/// Seconds a Nephilim takes to climb out of the ground (to look at only: it
/// can walk and be hit from the moment it wakes).
const GIANT_RISES: f32 = 1.5;
/// Seconds a dead one takes to fall.
const GIANT_FALLS: f32 = 2.0;
/// Reindeer (Calvary's own scenery, for Lapland) graze near where they
/// were put and run from anything that drives or blows up this close.
const HERD_FRIGHT: f32 = 5.0;
const HERD_RUN: f32 = 1.8;
const HERD_GRAZE: f32 = 0.12;
const HERD_RANGE: f32 = 6.0;
/// Holy sites (Act V; the original's Jerusalem temple models, and the
/// cathedral): scenery nothing can destroy, but every shot that lands on one
/// is counted against whoever fired it, for a map's `harm` rule.
pub fn holy(kind: &str) -> bool {
    matches!(kind, "jerustemple1" | "templebigfull3x4" | "cathedral")
}
/// Rubble (Calvary's own, for the dig): it blocks a road and anything that
/// drives, until an engineer of any side comes this close and clears it.
const RUBBLE_CLEAR: f32 = 1.4;
/// The keyhole (Calvary's own, under Golgotha): while it stands a Nephilim
/// rises beside it this often, up to this many awake at once.
const KEYHOLE_EVERY: f32 = 40.0;
const KEYHOLE_GIANTS: usize = 6;
pub const KEYHOLE_HEALTH: f32 = 5000.0;
/// Sea ice (an `*icepatch*` tile): the damage a cell takes before it breaks
/// into open water. A supergun shell opens a hole at once, a few rockets or
/// bombs crack through, tank guns hardly mark it. Nothing in the original
/// breaks; its tiles are fixed.
pub const ICE_STRENGTH: f32 = 600.0;

/// What the garage (keys 1-8, V) and the airbase (9, 0, B) offer, in the
/// order the HUD lists them.
pub const BUILDABLE: [&str; 14] = [
    "peon_tank",
    "electric_car",
    "rocket_tank",
    "trike",
    "tank_buster",
    "engineer",
    "bomb_truck",
    "cobra_tank",
    "bridger",
    "helicopter",
    "jet",
    "bomber",
    // from a bank and from the HQ, on every map that has them
    "moneyplane",
    "stank",
];
pub const BUILD_KEYS: [&str; 14] = ["1", "2", "3", "4", "5", "6", "7", "8", "V", "9", "0", "B", "P", "N"];
/// Built at the airbase and flown along its (the original's pink) routes.
pub const AIR_UNITS: [&str; 3] = ["helicopter", "jet", "bomber"];

pub fn flies(kind: &str) -> bool {
    AIR_UNITS.contains(&kind)
}

fn factory_for(kind: &str) -> Class {
    if flies(kind) { Class::Airbase } else { Class::Garage }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Team {
    Player,
    Enemy,
    /// A second hostile army (player 5 in a `.cmap`; the original levels
    /// use players 3 and 4 for scenery), at war with both the others.
    Rival,
    /// The Watchers' Order (player 6): black-banded, at war with everyone.
    Watchers,
    /// An allied army (player 7, the Finns of Act IV): at war with every
    /// army but ours, driving our roads (`A:` links) with its own factories.
    Allies,
    Neutral,
    Scenery,
}

/// The sides the computer plays.
pub const COMPUTER_SIDES: [Team; 4] = [Team::Enemy, Team::Rival, Team::Watchers, Team::Allies];
/// Every army.
pub const ARMIES: [Team; 5] = [Team::Player, Team::Enemy, Team::Rival, Team::Watchers, Team::Allies];

impl Team {
    pub fn from_player(p: u8) -> Team {
        match p {
            1 => Team::Player,
            2 => Team::Enemy,
            5 => Team::Rival,
            6 => Team::Watchers,
            7 => Team::Allies,
            0 => Team::Neutral,
            _ => Team::Scenery,
        }
    }

    /// A side with an army: units, factories, money.
    pub fn fights(self) -> bool {
        matches!(self, Team::Player | Team::Enemy | Team::Rival | Team::Watchers | Team::Allies)
    }

    /// Our side or our allies'.
    pub fn friendly(self) -> bool {
        matches!(self, Team::Player | Team::Allies)
    }

    /// Every army is at war with every other, but for us and our allies.
    pub fn hostile(self, other: Team) -> bool {
        self != other && self.fights() && other.fights() && !(self.friendly() && other.friendly())
    }

    /// For the radio: who did something, and whose something is.
    fn whose(self) -> (&'static str, &'static str) {
        match self {
            Team::Player => ("We", "Our"),
            Team::Allies => ("Our allies", "Our allies'"),
            _ => ("The enemy", "The enemy's"),
        }
    }

    pub fn index(self) -> usize {
        match self {
            Team::Player => 0,
            Team::Rival => 2,
            Team::Watchers => 3,
            Team::Allies => 4,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Hq,
    Garage,
    Airbase,
    Bank,
    Tower,
    /// A moving unit from the garage (or placed in the level).
    Vehicle,
    /// The player's supertank: position mirrored from `Tank` every tick.
    PlayerTank,
    /// The computer's supertank, roaming the map (`hero`).
    EnemyTank,
    /// A money plane: flies its bank's crates to the HQ.
    Plane,
    /// A bridger that has parked over a gap: a bridge deck anything can
    /// drive over, until it is shot away.
    Bridge,
    /// The original's takeover pad: an engineer takes it, and it puts up a
    /// turret for its new side; nobody can take it while that turret stands.
    /// It cannot be shot itself.
    Pad,
    /// A relic (Calvary's own): it cannot be shot; a ground unit or a
    /// supertank that reaches it carries it, and drops it where it dies.
    Relic,
    Prop,
}

/// What a unit is doing besides fighting what it meets. As in the original,
/// units always fire at enemies in weapon range on their own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    /// Follow the path network (the default for everything built).
    Route,
    /// Stand still.
    Hold,
    /// Drive (or fly) to a map position, then hold.
    Move(f32, f32),
    /// Go after one enemy until it is destroyed, then hold.
    Attack(usize),
    /// Take a relic home to (x, y), by the roads (anyone's, either way).
    Home(f32, f32),
}

/// A command from the player to the selected units.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Hold,
    Move(f32, f32),
    Attack(usize),
    /// Back onto the nearest route node.
    Resume,
}

/// How a Nephilim holds itself (and a reindeer, whose `stride` is its
/// gallop), each from 0 to 1: out of the ground,
/// striding, stamping; and once dead, fallen (past 1 it sinks, where the ice
/// has gone from under it). Nothing in the battle depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub up: f32,
    pub stride: f32,
    pub stamp: f32,
    pub down: f32,
    /// Where it began to climb, from where it stands: inside the keyhole.
    pub from: (f32, f32),
}

impl Pose {
    pub const UP: Pose = Pose { up: 1.0, stride: 0.0, stamp: 0.0, down: 0.0, from: (0.0, 0.0) };
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub kind: String,
    pub class: Class,
    pub team: Team,
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub turret: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub cooldown: f32,
    pub target: Option<usize>,
    /// Path node this unit is driving to.
    pub next_node: Option<usize>,
    pub odometer: f32,
    /// Seconds of hit flash left.
    pub flash: f32,
    /// Banks: crates waiting. Planes: money carried.
    pub crates: i32,
    /// Planes: the bank they serve.
    pub bank: Option<usize>,
    /// Banks: money planes of its own still to send up.
    planes: u32,
    /// Computer units waiting at the garage for the rest of their convoy.
    pub held: bool,
    pub order: Order,
    home: (f32, f32),
    /// A relic: the unit carrying it.
    pub carrier: Option<usize>,
    /// Bombers: seconds of bombs still to drop after passing over a target.
    pub bombing: f32,
    /// The order to go back to after turning on whoever shot us while we
    /// were busy with something harmless.
    pub resume: Option<Order>,
    /// A takeover pad: what goes over to whoever takes it.
    pub takeover: Vec<usize>,
    /// A Nephilim still lying under the ground, not yet woken.
    pub asleep: bool,
    /// How a Nephilim holds itself, for the views only.
    pub pose: Pose,
    /// Going round a road closed by open water: back to this junction,
    /// then on by this branch of it.
    pub detour: Option<(usize, usize)>,
    /// Shots gone of the salvo, seconds until it is loaded again.
    spent: u32,
    reload: f32,
    /// Seconds an electric tower has spun up, or a tank buster's rack has
    /// been going up.
    spin: f32,
    /// A tank buster that has fired: seconds until it goes up.
    fuse: Option<f32>,
}

impl Entity {
    /// An entity that is only drawn (film playback): no orders, no home.
    pub fn shown(kind: &str, class: Class, team: Team, max_hp: f32) -> Entity {
        Entity {
            kind: kind.to_string(),
            class,
            team,
            x: 0.0,
            y: 0.0,
            heading: 0.0,
            turret: 0.0,
            hp: max_hp,
            max_hp,
            alive: true,
            cooldown: 0.0,
            target: None,
            next_node: None,
            odometer: 0.0,
            flash: 0.0,
            crates: 0,
            bank: None,
            planes: 0,
            held: false,
            order: Order::Route,
            home: (0.0, 0.0),
            carrier: None,
            bombing: 0.0,
            resume: None,
            takeover: Vec::new(),
            asleep: false,
            pose: Pose::UP,
            detour: None,
            spent: 0,
            reload: 0.0,
            spin: 0.0,
            fuse: None,
        }
    }

    pub fn radius(&self) -> f32 {
        match self.class {
            Class::Hq => 1.6,
            Class::Garage | Class::Airbase | Class::Bank => 1.2,
            Class::Tower => 0.7,
            Class::PlayerTank | Class::EnemyTank => 0.9,
            Class::Vehicle => 0.5,
            Class::Plane => 0.45,
            Class::Bridge => 0.5,
            Class::Pad => 1.0,
            Class::Relic => 0.4,
            Class::Prop => match self.kind.as_str() {
                "rubble" => 1.8,
                "templebigfull3x4" => 1.9,
                "jerustemple1" => 0.6,
                "cathedral" => 3.0,
                _ => 0.5,
            },
        }
    }

    /// The original's `DANGEROUS` flag: what units and towers take on by
    /// themselves. Garages, airbases, HQs and banks never set it, nor a
    /// bridger once it is a bridge (`objs/bases.cpp`, `bank.cpp`,
    /// `bridger.cpp`): they fall to the supertank, to bomb trucks and to
    /// attack orders (`g1_map_piece_class::find_target`).
    pub fn dangerous(&self) -> bool {
        matches!(self.class, Class::Vehicle | Class::EnemyTank | Class::PlayerTank | Class::Tower | Class::Plane) && !matches!(self.kind.as_str(), "keyhole" | "repairer")
    }

    /// The original's `SPECIALTARGETS`: kinds that go for anything, dangerous
    /// or not (`car.cpp`, `engineer.cpp`, `moneyplane.cpp`, `repairer.cpp`,
    /// `bomb_truck.cpp`).
    pub fn special_targets(&self) -> bool {
        matches!(self.kind.as_str(), "car" | "engineer" | "moneyplane" | "repairer" | "bomb_truck")
    }

    /// The original's `AERIAL` flag (otherwise `GROUND`): what flies.
    pub fn airborne(&self) -> bool {
        self.class == Class::Plane || (self.class == Class::Vehicle && flies(&self.kind))
    }

    /// How high it flies over the ground, in cells, for blasts: the
    /// original measures a blast's reach in three dimensions
    /// (`g1_apply_damage`). Helicopters keep `FLY_HEIGHT` (1.5, in
    /// `objs/map_piece.h`), money planes twice that; jets and bombers fly at
    /// their air path's heights, about 2.2 over the ground on `test`
    /// (1.05 to 3.94), which our maps do not store, so 2.2.
    pub fn flight_height(&self) -> f32 {
        if !self.airborne() {
            0.0
        } else if self.kind == "helicopter" {
            1.5
        } else if self.class == Class::Plane {
            3.0
        } else {
            2.2
        }
    }

    /// The original's `HIT_GROUND` and `HIT_AERIAL`, as each object sets
    /// them (`objs/*.cpp`): what its weapon can be turned on. Jets only
    /// fight aircraft; cobras, electric cars, bombers and the big guns
    /// only the ground. The peon tank's `HIT_AERIAL` is Grawehr's (the 1998
    /// `peontank.cc` has `HIT_GROUND` alone). Kinds without either flag
    /// (engineers, bomb trucks, bridgers, supply trucks, money planes) go
    /// by their own rules.
    fn hits(&self) -> Option<(bool, bool)> {
        Some(match self.kind.as_str() {
            "stank" | "peon_tank" | "rocket_tank" | "tank_buster" | "helicopter" | "turret" | "popup_turret" | "tower_missile" | "tower_electric" | "gunport" | "battleship" => (true, true),
            "jet" => (false, true),
            "electric_car" | "cobra_tank" | "trike" | "bomber" | "supergun" | "verybiggun" | "base_launcher" | "nephilim" => (true, false),
            _ => return None,
        })
    }

    /// `g1_map_piece_class::can_attack` (`objs/map_piece.cpp`): another
    /// side's target whose `GROUND`/`AERIAL` matches one of our `HIT_`
    /// flags. The base launcher keeps to supertanks (its own `can_attack`
    /// in `objs/base_launcher.cpp`).
    pub fn can_attack(&self, t: &Entity) -> bool {
        if !(t.is_target() && self.team.hostile(t.team)) {
            return false;
        }
        if self.kind == "base_launcher" {
            return matches!(t.class, Class::PlayerTank | Class::EnemyTank);
        }
        self.hits().is_none_or(|(ground, air)| if t.airborne() { air } else { ground })
    }

    /// An electric or missile tower shot to a standstill: the original's
    /// never fall, they shut down at their last point of health, and work
    /// again, whole, for whoever's engineer takes them.
    pub fn shut_down(&self) -> bool {
        self.alive && self.class == Class::Tower && salvo(&self.kind).is_some() && self.hp <= 1.0
    }

    /// Standing and working: what the win and lose rules count.
    pub fn in_service(&self) -> bool {
        self.alive && !self.shut_down()
    }

    pub fn is_target(&self) -> bool {
        self.in_service() && !self.asleep && !matches!(self.class, Class::Prop | Class::Pad | Class::Relic)
    }

    fn stats(&self) -> Option<&'static balance::UnitStats> {
        // the battleship model has no row of its own: it fights as a gun port
        balance::unit(if self.kind == "battleship" { "gunport" } else { &self.kind })
    }

    fn weapon(&self) -> Option<&'static str> {
        match self.class {
            // the supertanks' weapon slot is nil in the table; they carry the 120mm
            Class::EnemyTank => Some("b120mm"),
            Class::PlayerTank => None,
            _ => self.stats().and_then(|s| s.weapon.as_deref()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PathNode {
    pub x: f32,
    pub y: f32,
    pub links_a: Vec<usize>,
    pub links_e: Vec<usize>,
    /// The rival army's links.
    pub links_r: Vec<usize>,
    /// The Watchers' links.
    pub links_w: Vec<usize>,
    /// A gap a bridger can span (the original's `bridgeable_spot`).
    pub bridge_spot: bool,
    /// The bridge laid here (an entity), while it stands.
    pub bridge: Option<usize>,
    /// Which way the route runs through the node, for the bridge deck.
    pub dir: f32,
    /// On an aircraft's route only.
    pub air: bool,
}

impl PathNode {
    pub fn links(&self, team: Team) -> &[usize] {
        match team {
            Team::Enemy => &self.links_e,
            Team::Rival => &self.links_r,
            Team::Watchers => &self.links_w,
            _ => &self.links_a,
        }
    }
}

impl Bolt {
    /// A bolt that is only drawn (film playback).
    pub fn shown(x: f32, y: f32) -> Bolt {
        Bolt { weapon: "", team: Team::Neutral, x, y, from: (x, y), to: (x, y), target: None, shooter: None, speed: 0.0, beam: 0.0 }
    }
}

/// A shot fired by a unit or structure. It flies to its target point and does
/// its damage on arrival; guided missiles keep steering at their target.
#[derive(Clone, Debug)]
pub struct Bolt {
    pub weapon: &'static str,
    pub team: Team,
    pub x: f32,
    pub y: f32,
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub target: Option<usize>,
    /// Who fired it, so the one it hits can turn on them.
    pub shooter: Option<usize>,
    pub speed: f32,
    /// Remaining display time for instant beams.
    pub beam: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Blast {
    pub x: f32,
    pub y: f32,
    pub power: f32,
    /// Powder snow (an avalanche), not fire.
    pub snow: bool,
}

/// An avalanche running downhill from a fallen cornice.
#[derive(Clone, Debug)]
pub struct Avalanche {
    pub x: f32,
    pub y: f32,
    pub dir: f32,
    run: f32,
    puff: f32,
    hit: Vec<usize>,
}

/// A sound for the audio layer: a file from `audio::SFX`, where it happened
/// (None: the radio, heard everywhere) and how loud.
#[derive(Clone, Copy, Debug)]
pub struct Sfx {
    pub name: &'static str,
    pub at: Option<(f32, f32)>,
    pub volume: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Playing,
    Won,
    Lost,
}

pub struct World {
    pub entities: Vec<Entity>,
    pub nodes: Vec<PathNode>,
    pub bolts: Vec<Bolt>,
    /// Explosions for the renderer's particle system, drained by `Game`.
    pub blasts: Vec<Blast>,
    /// Sounds for the audio layer, drained by the main loop.
    pub sounds: Vec<Sfx>,
    pub money: [i32; 5],
    /// Supertanks: the one in the field and those in reserve.
    pub lives: u32,
    /// Supertanks lost so far.
    lost: u32,
    /// The computer sides' supertanks in reserve.
    spare: [u32; 5],
    pub player_tank: Option<usize>,
    pub messages: VecDeque<(f32, String)>,
    pub outcome: Outcome,
    /// Why the battle was won or lost, once it is.
    pub verdict: String,
    /// The map's win and lose conditions.
    rules: crate::rules::Rules,
    /// What the factories may build (None: everything).
    build: Option<Vec<String>>,
    /// Seconds each `hold` condition has been held, by its text, and who
    /// was last on the site (for the radio messages).
    hold_time: HashMap<String, f32>,
    hold_side: HashMap<String, Option<Team>>,
    /// Blocking cells (the tile flag), row major, `width` wide: units under
    /// orders stop at them; routes are trusted as the map maker drew them.
    blocked: Vec<bool>,
    /// Lava cells, row major like `blocked`.
    lava: Vec<bool>,
    /// Volcano craters, and the time to each one's next bomb.
    pub volcanoes: Vec<(f32, f32, f32)>,
    pub avalanches: Vec<Avalanche>,
    pub crates: Vec<Crate>,
    heroes: Vec<hero::Hero>,
    /// Fought at night: enemy vehicles are seen only near our own.
    pub night: bool,
    /// Fog of war, on every map as in the original (each `map_cell` starts
    /// `FOGGED`): cells our side has not seen yet, row major. None: lifted
    /// (the editor, films, the credits).
    pub fog: Option<Vec<bool>>,
    /// Set when the fog lifts somewhere, for the renderers to copy it.
    pub fog_changed: bool,
    fog_clock: f32,
    /// Shots each army has landed on holy sites (by `Team::index`).
    pub holy_hits: [u32; 5],
    keyhole_clock: f32,
    /// Strength left in each sea-ice cell: 0 where there is none, -1 where
    /// it broke through.
    ice: Vec<f32>,
    /// Ice cells hit since the renderers last looked: (cell, strength left
    /// as a fraction; 0 broken through).
    pub ice_hits: Vec<(usize, f32)>,
    width: usize,
    /// Junction choices: path node -> which of its links new units take.
    pub route_choice: HashMap<usize, usize>,
    /// The player's supertank kills, scored at the victim's cost as the
    /// original's `add_points` does.
    pub points: i32,
    /// Damage over time: (victim, damage per original tick, ticks left,
    /// dealt by the player's supertank).
    burns: Vec<(usize, f32, u32, bool)>,
    burn_clock: f32,
    queues: [VecDeque<&'static str>; 5],
    deploy_timer: [f32; 5],
    bank_timer: f32,
    ai_timer: [f32; 5],
    /// Formation being built (index into FORMATIONS) and the next unit in it.
    ai_form: [Option<usize>; 5],
    ai_place: [usize; 5],
    time: f32,
    rng: u64,
}

impl World {
    pub fn from_level(level: &Level) -> World {
        let mut node_of = HashMap::new();
        let mut nodes = Vec::new();
        for (i, o) in level.objects.iter().enumerate() {
            if o.kind == "path_object" {
                node_of.insert(i, nodes.len());
                nodes.push(PathNode { x: o.x, y: o.y, links_a: Vec::new(), links_e: Vec::new(), links_r: Vec::new(), links_w: Vec::new(), bridge_spot: o.bridge, bridge: None, dir: 0.0, air: false });
            }
        }
        for (i, o) in level.objects.iter().enumerate() {
            if let Some(&n) = node_of.get(&i) {
                nodes[n].links_a = o.links_a.iter().filter_map(|l| node_of.get(l).copied()).collect();
                nodes[n].links_e = o.links_e.iter().filter_map(|l| node_of.get(l).copied()).collect();
                nodes[n].links_r = o.links_r.iter().filter_map(|l| node_of.get(l).copied()).collect();
                nodes[n].links_w = o.links_w.iter().filter_map(|l| node_of.get(l).copied()).collect();
            }
        }
        // the route's direction through each node: toward its next node, or
        // away from the node that leads to it
        for n in 0..nodes.len() {
            let from = (0..nodes.len()).find(|&m| nodes[m].links_a.contains(&n) || nodes[m].links_e.contains(&n) || nodes[m].links_r.contains(&n) || nodes[m].links_w.contains(&n));
            let to = nodes[n].links_a.first().or(nodes[n].links_e.first()).or(nodes[n].links_r.first()).or(nodes[n].links_w.first()).copied();
            let (ax, ay, bx, by) = match (from, to) {
                (_, Some(t)) => (nodes[n].x, nodes[n].y, nodes[t].x, nodes[t].y),
                (Some(f), None) => (nodes[f].x, nodes[f].y, nodes[n].x, nodes[n].y),
                _ => continue,
            };
            nodes[n].dir = (by - ay).atan2(bx - ax);
        }
        let blocked = (0..level.width * level.height).map(|i| crate::terrain::tile_flags(level.tile(i % level.width, i / level.width)) & crate::level::TILE_BLOCKING != 0).collect();
        let ice = (0..level.width * level.height)
            .map(|i| {
                let t = level.tile(i % level.width, i / level.width);
                if crate::terrain::tile_name_for(t).is_some_and(|n| n.contains("icepatch")) { ICE_STRENGTH } else { 0.0 }
            })
            .collect();
        let lava = (0..level.width * level.height)
            .map(|i| {
                let t = level.tile(i % level.width, i / level.width);
                crate::terrain::tile_flags(t) & crate::level::TILE_WAVE != 0 && crate::terrain::tile_name_for(t).is_some_and(|n| n.starts_with("lava"))
            })
            .collect();
        let mut volcanoes = Vec::new();

        let mut entities = Vec::new();
        let mut player_tank = None;
        // which entity each object line became, for the takeover lists
        let mut entity_of = vec![None; level.objects.len()];
        for (oi, o) in level.objects.iter().enumerate() {
            let team = Team::from_player(o.player);
            let class = match o.kind.as_str() {
                // `convoy` is the original's unit-grouping object (its table row
                // is "a dummy entry"), and these others are helpers of its
                // engine: nothing to put on the field
                "" | "path_object" | "field_camera" | "sfx_obj" | "lightbulb" | "moneycrate" | "tunnel" | "tunnel_entrance" | "convoy" | "damager" | "particle_emitter" => continue,
                "volcano" => {
                    volcanoes.push((o.x, o.y, 3.0));
                    continue;
                }
                "moneyplane" if team.fights() => Class::Plane,
                "moneyplane" => continue,
                "mainbasepad" => Class::Hq,
                "garage" => Class::Garage,
                "airbase" => Class::Airbase,
                "bank" => Class::Bank,
                "takeover_pad" => Class::Pad,
                "relic" => Class::Relic,
                "tower_electric" | "tower_missile" | "turret" | "popup_turret" | "verybiggun" | "supergun" | "gunport" | "base_launcher" | "battleship" | "repairer" => Class::Tower,
                // the original's carrier model, unused in its levels: an
                // airbase at sea
                "aircraftcarrier" => Class::Airbase,
                "keyhole" if team.fights() => Class::Tower,
                "nephilim" if team.fights() => Class::Vehicle,
                "stank" if team == Team::Player => {
                    if player_tank.is_some() {
                        continue;
                    }
                    player_tank = Some(entities.len());
                    Class::PlayerTank
                }
                "stank" => Class::EnemyTank,
                k if balance::unit(k).is_some() && team.fights() => Class::Vehicle,
                _ => Class::Prop,
            };
            let max_hp = match o.kind.as_str() {
                _ if o.health > 0 => o.health as f32,
                "nephilim" => NEPHILIM_HEALTH,
                "keyhole" => KEYHOLE_HEALTH,
                "battleship" => balance::unit("gunport").map_or(500.0, |s| s.health as f32),
                // (the repairer's row says 0)
                k => balance::unit(k).map(|s| s.health as f32).filter(|&h| h > 0.0).unwrap_or(100.0),
            };
            entity_of[oi] = Some(entities.len());
            let side = match class {
                Class::Prop => Team::Scenery,
                Class::Relic => Team::Neutral,
                _ => team,
            };
            let mut e = Entity::shown(&o.kind, class, side, max_hp);
            (e.x, e.y, e.heading, e.home) = (o.x, o.y, o.theta, (o.x, o.y));
            e.asleep = o.kind == "nephilim";
            e.pose = Pose::default();
            entities.push(e);
        }
        // each bank has one money plane to send up (`moneyplanes`); those the
        // map put in the air already are a side's own
        for b in 0..entities.len() {
            let team = entities[b].team;
            if entities[b].class == Class::Bank && !entities.iter().any(|e| e.class == Class::Plane && e.team == team) {
                entities[b].planes = 1;
            }
        }
        for (oi, o) in level.objects.iter().enumerate() {
            if let Some(e) = entity_of[oi] {
                entities[e].takeover = o.takeover.iter().filter_map(|&t| entity_of.get(t).copied().flatten()).collect();
            }
        }
        let mut w = World {
            entities,
            nodes,
            bolts: Vec::new(),
            blasts: Vec::new(),
            sounds: Vec::new(),
            money: level.money.unwrap_or([START_MONEY; 5]),
            lives: START_LIVES,
            lost: 0,
            spare: [START_LIVES - 1; 5],
            player_tank,
            messages: VecDeque::new(),
            outcome: Outcome::Playing,
            verdict: String::new(),
            rules: level.rules.clone(),
            build: level.build.clone(),
            hold_time: HashMap::new(),
            hold_side: HashMap::new(),
            blocked,
            lava,
            volcanoes,
            avalanches: Vec::new(),
            crates: Vec::new(),
            heroes: Vec::new(),
            night: level.night,
            fog: Some(vec![true; level.width * level.height]),
            fog_changed: true,
            fog_clock: 0.0,
            holy_hits: [0; 5],
            keyhole_clock: KEYHOLE_EVERY,
            ice,
            ice_hits: Vec::new(),
            width: level.width,
            route_choice: HashMap::new(),
            points: 0,
            burns: Vec::new(),
            burn_clock: 0.0,
            queues: Default::default(),
            deploy_timer: [0.0; 5],
            bank_timer: 0.0,
            ai_timer: [5.0; 5],
            ai_form: [None; 5],
            ai_place: [0; 5],
            time: 0.0,
            rng: 0x2545_F491_4F6C_DD1D,
        };
        w.mark_air_routes();
        // each money plane serves the nearest bank of its team
        for i in 0..w.entities.len() {
            if w.entities[i].class == Class::Plane {
                let (x, y, team) = (w.entities[i].x, w.entities[i].y, w.entities[i].team);
                w.entities[i].bank = w.nearest_bank(x, y, team);
            }
        }
        // units placed in the level join the nearest route of their team
        for i in 0..w.entities.len() {
            if w.entities[i].class == Class::Vehicle {
                let e = &w.entities[i];
                w.entities[i].next_node = w.join_road(e.x, e.y, e.team, flies(&e.kind));
            }
        }
        // a condition already true before the battle starts cannot be what the
        // map means (no HQ to lose on a sandbox map): drop it
        let rules = std::mem::take(&mut w.rules);
        let (win, lose) = (rules.win.into_iter().filter(|c| !c.holds(&w)).collect(), rules.lose.into_iter().filter(|c| !c.holds(&w)).collect());
        w.rules = crate::rules::Rules { win, lose };
        log::info!("rules: win {:?} lose {:?}", w.rules.win, w.rules.lose);
        log::info!(
            "world: {} entities, {} path nodes, player tank {:?}",
            w.entities.len(),
            w.nodes.len(),
            w.player_tank.map(|i| (w.entities[i].x, w.entities[i].y))
        );
        w
    }

    /// Other luck, for the mission probe.
    #[cfg(test)]
    pub fn shuffle(&mut self) {
        self.rand();
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn sound(&mut self, name: &'static str, at: Option<(f32, f32)>, volume: f32) {
        self.sounds.push(Sfx { name, at, volume });
    }

    /// The original's radio voice lines.
    pub fn radio(&mut self, name: &'static str) {
        self.sound(name, None, 0.9);
    }

    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        log::info!("message: {text}");
        self.messages.push_back((self.time, text));
        while self.messages.len() > 4 {
            self.messages.pop_front();
        }
    }

    pub fn recent_messages(&self) -> impl Iterator<Item = &str> {
        self.messages.iter().filter(move |(t, _)| self.time - t < 8.0).map(|(_, m)| m.as_str())
    }

    /// Nearest path node that has somewhere to go for `team`.
    pub fn nearest_node(&self, x: f32, y: f32, team: Team, with_links: bool) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !with_links || !n.links(team).is_empty())
            .min_by(|a, b| {
                let da = (a.1.x - x).powi(2) + (a.1.y - y).powi(2);
                let db = (b.1.x - x).powi(2) + (b.1.y - y).powi(2);
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }

    /// Mark the nodes only aircraft use: what an airbase's route reaches and
    /// no garage's does (on `test`; most of our maps share one network).
    fn mark_air_routes(&mut self) {
        let reached = |class: Class| {
            let mut seen = vec![false; self.nodes.len()];
            for e in self.entities.iter().filter(|e| e.class == class && e.team.fights()) {
                let mut todo: Vec<usize> = self.nearest_node(e.x, e.y, e.team, true).into_iter().collect();
                let mut mine = vec![false; self.nodes.len()];
                while let Some(n) = todo.pop() {
                    if !std::mem::replace(&mut mine[n], true) {
                        seen[n] = true;
                        todo.extend(self.nodes[n].links(e.team));
                    }
                }
            }
            seen
        };
        let (air, ground) = (reached(Class::Airbase), reached(Class::Garage));
        for (n, node) in self.nodes.iter_mut().enumerate() {
            node.air = air[n] && !ground[n];
        }
    }

    /// The node where a unit at (x, y) gets onto its army's network: the
    /// nearest it can drive straight to over open ground, else the nearest.
    /// Aircraft take any; nothing on the ground takes an air route.
    fn join_road(&self, x: f32, y: f32, team: Team, air: bool) -> Option<usize> {
        if air {
            return self.nearest_node(x, y, team, true);
        }
        let far = |n: &PathNode| (n.x - x).hypot(n.y - y);
        let mut near: Vec<usize> = (0..self.nodes.len()).filter(|&n| !self.nodes[n].air && !self.nodes[n].links(team).is_empty()).collect();
        near.sort_by(|&a, &b| far(&self.nodes[a]).total_cmp(&far(&self.nodes[b])));
        let open = |n: &PathNode| {
            let steps = (far(n) / 0.4).ceil().max(1.0) as usize;
            (0..steps).all(|k| {
                let t = k as f32 / steps as f32;
                self.ground_free(x + (n.x - x) * t, y + (n.y - y) * t)
            })
        };
        near.iter().copied().find(|&n| open(&self.nodes[n])).or(near.first().copied())
    }

    pub fn find(&self, class: Class, team: Team) -> Option<usize> {
        self.entities.iter().position(|e| e.alive && e.class == class && e.team == team)
    }

    pub fn queue_len(&self, team: Team) -> usize {
        self.queues[team.index()].len()
    }

    /// Order a unit from `team`'s garage. Returns false when it cannot be paid for
    /// or there is no garage.
    pub fn order(&mut self, team: Team, kind: &'static str) -> bool {
        match kind {
            "stank" => return team == Team::Player && self.buy_supertank(),
            "moneyplane" => return team == Team::Player && self.buy_plane(),
            _ => {}
        }
        let Some(stats) = balance::unit(kind) else { return false };
        if !self.can_build(kind) || self.find(factory_for(kind), team).is_none() || self.money[team.index()] < stats.cost {
            return false;
        }
        self.money[team.index()] -= stats.cost;
        self.queues[team.index()].push_back(kind);
        log::info!("{team:?} ordered {kind} for {}", stats.cost);
        true
    }

    /// Another supertank for the player's reserve, from the HQ.
    pub fn buy_supertank(&mut self) -> bool {
        let cost = balance::unit("stank").map_or(10000, |s| s.cost);
        if self.find(Class::Hq, Team::Player).is_none() || self.lives > MOST_SPARE || self.money[0] < cost {
            return false;
        }
        self.money[0] -= cost;
        self.lives += 1;
        self.say(format!("Another supertank bought: {} in all", self.lives));
        true
    }

    /// Another money plane, from one of the player's banks.
    pub fn buy_plane(&mut self) -> bool {
        let cost = balance::unit("moneyplane").map_or(500, |s| s.cost);
        if self.money[0] < cost {
            return false;
        }
        let Some(b) = self.random_bank(Team::Player) else { return false };
        self.money[0] -= cost;
        self.launch_plane(b);
        self.say("Another money plane is up");
        true
    }

    fn launch_plane(&mut self, bank: usize) {
        let b = &self.entities[bank];
        let mut e = Entity::shown("moneyplane", Class::Plane, b.team, balance::unit("moneyplane").map_or(50.0, |s| s.health as f32));
        (e.x, e.y, e.home, e.bank) = (b.x, b.y, (b.x, b.y), Some(bank));
        self.entities.push(e);
    }

    /// Whether this map's factories offer `kind` at all.
    pub fn can_build(&self, kind: &str) -> bool {
        // (a map's list is about its garage and airbase)
        matches!(kind, "stank" | "moneyplane") || self.build.as_ref().is_none_or(|b| b.iter().any(|k| k == kind))
    }

    /// Whether `team` has a factory that builds `kind` on this map.
    pub fn offers(&self, team: Team, kind: &str) -> bool {
        match kind {
            "stank" => self.find(Class::Hq, team).is_some(),
            "moneyplane" => self.find(Class::Bank, team).is_some(),
            _ => self.can_build(kind) && self.find(factory_for(kind), team).is_some(),
        }
    }

    /// A bridge spot with no bridge standing on it.
    pub fn gap(&self, node: usize) -> bool {
        let n = &self.nodes[node];
        n.bridge_spot && !n.bridge.is_some_and(|b| self.entities[b].alive)
    }

    /// On a standing bridge deck: one cell long across the gap (the
    /// original's `bridger_road` model is 10 by 5.8 units at its 0.1 model
    /// scale), with a little room either side for the tracks.
    pub fn on_bridge(&self, x: f32, y: f32) -> bool {
        self.nodes.iter().filter_map(|n| n.bridge.filter(|&b| self.entities[b].alive).map(|_| n)).any(|n| {
            let (dx, dy) = (x - n.x, y - n.y);
            let (l, w) = (dx * n.dir.cos() + dy * n.dir.sin(), -dx * n.dir.sin() + dy * n.dir.cos());
            l.abs() <= 0.6 && w.abs() <= 0.6
        })
    }

    /// Ground a unit can drive onto: on the map, not blocking, or bridged.
    fn ground_free(&self, x: f32, y: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            return false;
        }
        let (cx, cy) = (x as usize, y as usize);
        if cx >= self.width || cy * self.width + cx >= self.blocked.len() {
            return false;
        }
        (!self.blocked[cy * self.width + cx] || self.on_bridge(x, y)) && !self.rubble_at(x, y, 0.0)
    }

    /// Rubble standing within `r` of (x, y), past its own size.
    fn rubble_at(&self, x: f32, y: f32, r: f32) -> bool {
        self.entities.iter().any(|e| e.alive && e.kind == "rubble" && (e.x - x).hypot(e.y - y) <= e.radius() + r)
    }

    /// Whether rubble lies on the way from (x, y) toward (tx, ty) within
    /// the next cell or so.
    fn rubble_ahead(&self, x: f32, y: f32, tx: f32, ty: f32) -> bool {
        let d = (tx - x).hypot(ty - y).max(0.01);
        self.rubble_at(x + (tx - x) / d * 0.8, y + (ty - y) / d * 0.8, 0.7)
    }

    /// Whether a shot landing at (x, y) with this blast would reach a holy site.
    fn near_holy(&self, x: f32, y: f32, radius: f32) -> bool {
        self.entities.iter().any(|e| e.alive && holy(&e.kind) && (e.x - x).hypot(e.y - y) <= e.radius() + radius.max(0.3) + 0.3)
    }

    /// A shot landing on a holy site counts against whoever fired it.
    fn strike_holy(&mut self, x: f32, y: f32, radius: f32, team: Team) {
        let r = radius.max(0.3);
        let mut hit = false;
        for e in &mut self.entities {
            if e.alive && holy(&e.kind) && (e.x - x).hypot(e.y - y) <= e.radius() + r {
                e.flash = 0.3;
                hit = true;
            }
        }
        if hit && team.fights() {
            self.holy_hits[team.index()] += 1;
            log::info!("{team:?} fired on a holy site ({} hits)", self.holy_hits[team.index()]);
            if team == Team::Player {
                self.say(format!("We hit a holy site! ({})", self.holy_hits[0]));
            }
        }
    }

    /// An engineer of any side clears rubble it comes up to.
    fn try_clear(&mut self, i: usize) -> bool {
        let (x, y) = (self.entities[i].x, self.entities[i].y);
        let Some(r) = self.entities.iter().position(|e| e.alive && e.kind == "rubble" && (e.x - x).hypot(e.y - y) <= RUBBLE_CLEAR + e.radius() * 0.5) else {
            return false;
        };
        self.entities[r].alive = false;
        let team = self.entities[i].team;
        let (rx, ry) = (self.entities[r].x, self.entities[r].y);
        log::info!("{team:?} engineer cleared rubble at ({rx:.1},{ry:.1})");
        self.blasts.push(Blast { x: rx, y: ry, power: 0.8, snow: false });
        self.say(if team == Team::Player { "Rubble cleared".into() } else { format!("{} cleared rubble", team.whose().0) });
        true
    }

    /// While a keyhole stands, Nephilim rise beside it.
    fn step_keyholes(&mut self, dt: f32) {
        let Some(k) = self.entities.iter().position(|e| e.alive && e.kind == "keyhole") else { return };
        self.keyhole_clock -= dt;
        if self.keyhole_clock > 0.0 {
            return;
        }
        self.keyhole_clock = KEYHOLE_EVERY;
        if self.entities.iter().filter(|e| e.alive && e.kind == "nephilim" && !e.asleep).count() >= KEYHOLE_GIANTS {
            return;
        }
        let (kx, ky, team) = (self.entities[k].x, self.entities[k].y, self.entities[k].team);
        let a = self.rand() * std::f32::consts::TAU;
        let (gx, gy) = (kx + a.cos() * 2.6, ky + a.sin() * 2.6);
        let mut g = Entity::shown("nephilim", Class::Vehicle, team, NEPHILIM_HEALTH);
        (g.x, g.y, g.heading, g.order, g.home) = (gx, gy, a, Order::Hold, (gx, gy));
        (g.cooldown, g.pose) = (STOMP_DELAY, Pose { from: (-a.cos() * 2.1, -a.sin() * 2.1), ..Pose::default() });
        self.entities.push(g);
        self.blasts.push(Blast { x: gx, y: gy, power: 2.2, snow: false });
        self.sound("explosion/generic.mp3", Some((kx, ky)), 1.0);
        self.say("A Nephilim comes up out of the keyhole!");
    }

    /// The bridger `i` parks over gap `node` and becomes its bridge, as the
    /// original's does when it finds a `bridgeable_spot` under it.
    fn lay_bridge(&mut self, i: usize, node: usize) {
        let (x, y, dir) = (self.nodes[node].x, self.nodes[node].y, self.nodes[node].dir);
        let e = &mut self.entities[i];
        e.class = Class::Bridge;
        e.x = x;
        e.y = y;
        e.heading = dir;
        e.next_node = None;
        e.target = None;
        e.order = Order::Hold;
        let team = e.team;
        self.nodes[node].bridge = Some(i);
        log::info!("{team:?} bridge laid at ({x:.1},{y:.1})");
        if team == Team::Player {
            self.say("Bridge laid");
        } else {
            self.say(format!("{} bridged a crossing", team.whose().0));
        }
    }

    /// Switch the player's route at the junction nearest (x, y), within `reach`.
    /// Returns the junction's position when one was switched.
    pub fn switch_junction(&mut self, x: f32, y: f32, reach: f32) -> Option<(f32, f32)> {
        let (node, _) = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.links_a.len() > 1)
            .map(|(i, n)| (i, (n.x - x).hypot(n.y - y)))
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let n = self.nodes[node].links_a.len();
        let c = self.route_choice.entry(node).or_insert(0);
        *c = (*c + 1) % n;
        let (c, nx, ny) = (*c, self.nodes[node].x, self.nodes[node].y);
        self.say(format!("Route switched at junction ({nx:.0},{ny:.0}): branch {} of {n}", c + 1));
        Some((nx, ny))
    }

    fn next_after(&self, node: usize, team: Team) -> Option<usize> {
        let links = self.nodes[node].links(team);
        if links.is_empty() {
            return None;
        }
        let choice = if team == Team::Player { self.route_choice.get(&node).copied().unwrap_or(0) } else { (node * 7 + self.time as usize / 30) % links.len() };
        // the computer does not send anyone up to a gap nobody has bridged
        // while another way is open
        let choice = if team == Team::Player { choice } else { (0..links.len()).map(|k| (choice + k) % links.len()).find(|&k| !self.leads_to_gap(links[k], team)).unwrap_or(choice) };
        Some(links[choice.min(links.len() - 1)])
    }

    /// Sync the player's supertank into the world before the step.
    pub fn place_player_tank(&mut self, x: f32, y: f32, heading: f32) {
        if let Some(i) = self.player_tank {
            let e = &mut self.entities[i];
            e.x = x;
            e.y = y;
            e.heading = heading;
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.step_fallen(dt);
        if self.outcome != Outcome::Playing {
            return;
        }
        self.time += dt;
        self.economy(dt);
        for side in COMPUTER_SIDES {
            // a side with no factory and no HQ plays no part (and draws no
            // random numbers, so maps without it play as they always did)
            if side == Team::Enemy || [Class::Garage, Class::Airbase, Class::Hq].iter().any(|&c| self.find(c, side).is_some()) {
                self.computer_player(side, dt);
            }
        }
        self.deploy(dt);
        for i in 0..self.entities.len() {
            if self.entities[i].alive {
                self.think(i, dt);
            }
        }
        self.step_lava(dt);
        self.step_herds(dt);
        self.step_keyholes(dt);
        self.step_fog(dt);
        self.step_avalanches(dt);
        self.step_relics();
        self.step_crates(dt);
        self.step_bolts(dt);
        self.step_burns(dt);
        for e in &mut self.entities {
            e.flash = (e.flash - dt).max(0.0);
        }
        self.step_holds(dt);
        self.check_rules();
    }

    /// Seconds since the battle began.
    pub fn elapsed(&self) -> f32 {
        self.time
    }

    /// Seconds still to hold out under a `time` win condition, if the map
    /// has one.
    pub fn time_left(&self) -> Option<f32> {
        self.rules.win.iter().find_map(|c| match c {
            crate::rules::Cond::Time(secs) => Some((secs - self.time).max(0.0)),
            _ => None,
        })
    }

    /// How far along we are with what decides the map, where that is a count:
    /// what is left to destroy, what is taken, what got through or was lost.
    /// (A tower shot dark stands, but no longer counts.)
    pub fn progress(&self) -> Vec<String> {
        use crate::rules::Cond;
        let serving = |p: u8, kind: Option<&str>| {
            let team = Team::from_player(p);
            self.entities.iter().filter(|e| e.in_service() && e.team == team && e.class != Class::Prop && kind.is_none_or(|k| e.kind == k)).count()
        };
        let plural = |kind: &str| match kind {
            "tower_electric" | "tower_missile" => "TOWERS".to_string(),
            "garage" => "FACTORIES".to_string(),
            "takeover_pad" => "PADS".to_string(),
            "car" => "TRUCKS".to_string(),
            k => format!("{}S", k.replace('_', " ").to_uppercase()),
        };
        let win = self.rules.win.iter().filter_map(|c| match c {
            Cond::NoUnits(p) if *p != 1 => Some(format!("ENEMIES {}", serving(*p, None))),
            Cond::No(kind, p) if *p != 1 && matches!(kind.as_str(), "tower_electric" | "tower_missile" | "garage") => Some(format!("{} {}", plural(kind), serving(*p, Some(kind)))),
            Cond::Own(kind, 1, n) if *n > 1 => Some(format!("{} {}/{n}", plural(kind), serving(1, Some(kind)))),
            Cond::Reach { player: 1, kind, x, y, r, n } if *n > 1 => {
                let home = self.entities.iter().filter(|e| e.alive && e.team == Team::Player && e.kind == *kind && (e.x - x).hypot(e.y - y) <= *r).count();
                Some(format!("{} {home}/{n}", plural(kind)))
            }
            _ => None,
        });
        let lose = self.rules.lose.iter().filter_map(|c| match c {
            Cond::Lost { player: 1, kind, n } => {
                let gone = self.entities.iter().filter(|e| !e.in_service() && e.team == Team::Player && e.kind == *kind).count();
                Some(format!("LOST {gone}/{n}"))
            }
            _ => None,
        });
        win.chain(lose).collect()
    }

    /// How many hits on holy sites lose us the map, if it has that rule.
    pub fn holy_limit(&self) -> Option<u32> {
        self.rules.lose.iter().find_map(|c| match c {
            crate::rules::Cond::Harm { player: 1, n } => Some(*n),
            _ => None,
        })
    }

    /// Seconds a `hold` condition has been held so far.
    pub fn held_for(&self, c: &crate::rules::Cond) -> f32 {
        self.hold_time.get(&c.text()).copied().unwrap_or(0.0)
    }

    /// The map's sites to hold: (holder's team, x, y, radius, seconds
    /// needed, seconds held).
    pub fn sites(&self) -> Vec<(Team, f32, f32, f32, f32, f32)> {
        self.rules
            .win
            .iter()
            .chain(&self.rules.lose)
            .filter_map(|c| match *c {
                crate::rules::Cond::Hold { player, x, y, r, secs } => Some((Team::from_player(player), x, y, r, secs, self.held_for(c))),
                _ => None,
            })
            .collect()
    }

    /// Run the hold clocks: on while only the holder's ground units or
    /// supertank are on the site, paused while both sides or neither are,
    /// back to zero while only the other side is.
    fn step_holds(&mut self, dt: f32) {
        let conds: Vec<crate::rules::Cond> = self.rules.win.iter().chain(&self.rules.lose).filter(|c| matches!(c, crate::rules::Cond::Hold { .. })).cloned().collect();
        for c in conds {
            let crate::rules::Cond::Hold { player, x, y, r, secs } = c else { continue };
            let key = c.text();
            let t = self.held_for(&c);
            if t >= secs {
                continue;
            }
            let holder = Team::from_player(player);
            let on_site = |team: Team| {
                self.entities.iter().any(|e| {
                    e.alive
                        && !e.asleep
                        && e.team == team
                        && matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank)
                        && !flies(&e.kind)
                        && (e.x - x).hypot(e.y - y) <= r
                })
            };
            let other = if holder == Team::Player { Team::Enemy } else { Team::Player };
            let ours = on_site(holder);
            let theirs = ARMIES.into_iter().any(|t| t.hostile(holder) && on_site(t));
            let side = match (ours, theirs) {
                (true, false) => Some(holder),
                (false, true) => Some(other),
                _ => self.hold_side.get(&key).copied().flatten(),
            };
            let t = match (ours, theirs) {
                (true, false) => t + dt,
                (false, true) => 0.0,
                _ => t,
            };
            self.hold_time.insert(key.clone(), t);
            if self.hold_side.get(&key).copied().flatten() != side {
                self.hold_side.insert(key, side);
                match (side == Some(Team::Player), holder == Team::Player) {
                    (true, true) => self.say(format!("We hold the site: {secs:.0} seconds to go")),
                    (false, true) => self.say("The enemy is on the site: the clock is back to zero"),
                    (true, false) => self.say("We have retaken the site"),
                    (false, false) => self.say(format!("The enemy holds the site: {secs:.0} seconds and it is theirs")),
                }
            }
        }
    }

    /// The map's conditions, losing first as in the original.
    fn check_rules(&mut self) {
        if self.outcome != Outcome::Playing {
            return;
        }
        if let Some(c) = self.rules.lose.iter().find(|c| c.holds(self)) {
            self.verdict = c.describe();
            self.outcome = Outcome::Lost;
        } else if !self.rules.win.is_empty() && self.rules.win.iter().all(|c| c.holds(self)) {
            self.verdict = self.rules.win.first().map_or(String::new(), |c| c.describe());
            self.outcome = Outcome::Won;
        } else {
            return;
        }
        log::info!("outcome {:?}: {}", self.outcome, self.verdict);
    }

    fn nearest_bank(&self, x: f32, y: f32, team: Team) -> Option<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.alive && e.class == Class::Bank && e.team == team)
            .min_by(|a, b| (a.1.x - x).hypot(a.1.y - y).total_cmp(&(b.1.x - x).hypot(b.1.y - y)))
            .map(|(i, _)| i)
    }

    fn random_bank(&mut self, team: Team) -> Option<usize> {
        let banks: Vec<usize> = (0..self.entities.len()).filter(|&b| self.entities[b].alive && self.entities[b].class == Class::Bank && self.entities[b].team == team).collect();
        if banks.is_empty() {
            return None;
        }
        let k = (self.rand() * banks.len() as f32) as usize;
        Some(banks[k.min(banks.len() - 1)])
    }

    /// Banks fill a crate every 500 ticks (up to 10, `crate_capacity`); the
    /// money only arrives when a money plane flies it to the HQ.
    fn economy(&mut self, dt: f32) {
        self.bank_timer -= dt;
        if self.bank_timer <= 0.0 {
            self.bank_timer += BANK_INTERVAL;
            for e in &mut self.entities {
                // (nobody's banks fill up too, for whoever takes them)
                if e.alive && e.class == Class::Bank {
                    e.crates = (e.crates + 1).min(CRATE_CAPACITY);
                }
            }
        }
        for b in 0..self.entities.len() {
            let e = &mut self.entities[b];
            if e.alive && e.class == Class::Bank && e.team.fights() && e.planes > 0 {
                e.planes -= 1;
                self.launch_plane(b);
            }
        }
        for i in 0..self.entities.len() {
            if self.entities[i].alive && self.entities[i].class == Class::Plane {
                self.fly_plane(i, dt);
            }
        }
    }

    /// The original's money plane: to its bank, take the crates, to the HQ,
    /// drop them for money, repeat. Planes fly straight over everything.
    fn fly_plane(&mut self, i: usize, dt: f32) {
        let team = self.entities[i].team;
        let speed = balance::unit("moneyplane").map_or(0.2, |s| s.speed) * ORIGINAL_HZ;
        let bank = self.entities[i].bank.filter(|&b| self.entities[b].alive && self.entities[b].team == team);
        if bank.is_none() {
            self.entities[i].bank = self.random_bank(team);
        }
        let carrying = self.entities[i].crates > 0;
        let goal = if carrying { self.find(Class::Hq, team) } else { self.entities[i].bank };
        let Some(goal) = goal else { return };
        let (gx, gy) = (self.entities[goal].x, self.entities[goal].y);
        let e = &mut self.entities[i];
        let (dx, dy) = (gx - e.x, gy - e.y);
        let d = dx.hypot(dy);
        if d > 0.3 {
            e.heading = dy.atan2(dx);
            let step = (speed * dt).min(d);
            e.x += dx / d * step;
            e.y += dy / d * step;
            return;
        }
        if carrying {
            let amount = e.crates;
            e.crates = 0;
            self.money[team.index()] += amount;
            // the next trip goes to any bank of ours, picked at random as the
            // original's plane does (`objs/moneyplane.cpp`), so captured
            // banks pay too
            self.entities[i].bank = self.random_bank(team);
            if team == Team::Player {
                self.say(format!("Money received: ${amount}"));
                self.radio("narrative/money_received_22khz.mp3");
            }
        } else if self.entities[goal].crates > 0 {
            // one crate a trip
            self.entities[goal].crates -= 1;
            self.entities[i].crates = BANK_CRATE;
        }
    }

    /// The computer player, after the original `ai_joe`: pick one of its
    /// formations at random, build the formation's units one by one (15 ticks
    /// apart, retrying after 20 when the money is short), hold them at the
    /// garage until the formation is complete, release them together as a
    /// convoy, then wait 100 to 600 ticks before the next. A lost supertank is
    /// rebuilt at the HQ when the money allows.
    fn computer_player(&mut self, side: Team, dt: f32) {
        let s = side.index();
        self.ai_timer[s] -= dt;
        if self.ai_timer[s] > 0.0 {
            return;
        }
        let tick = 1.0 / ORIGINAL_HZ;
        if self.find(Class::EnemyTank, side).is_none() && self.resurrect_enemy_tank(side) {
            self.ai_timer[s] = 20.0 * tick;
            return;
        }
        let Some(form) = self.ai_form[s] else {
            let f = (self.rand() * FORMATIONS.len() as f32) as usize % FORMATIONS.len();
            log::info!("computer ({side:?}): formation {}", FORMATIONS[f].0);
            self.ai_form[s] = Some(f);
            self.ai_place[s] = 0;
            self.ai_timer[s] = tick;
            return;
        };
        let units: Vec<&'static str> = FORMATIONS[form].1.chars().filter_map(formation_unit).collect();
        if let Some(&kind) = units.get(self.ai_place[s]) {
            if !self.can_build(kind) || self.find(factory_for(kind), side).is_none() {
                // not built on this map, or its factory is gone: skip
                // rather than wait forever
                self.ai_place[s] += 1;
            } else if self.order(side, kind) {
                self.ai_place[s] += 1;
                self.ai_timer[s] = 15.0 * tick;
            } else {
                self.ai_timer[s] = 20.0 * tick;
            }
            return;
        }
        // formation complete once its units have left the factory queue
        if self.queues[s].is_empty() {
            let mut released = 0;
            for e in &mut self.entities {
                if e.held && e.team == side {
                    e.held = false;
                    released += 1;
                }
            }
            log::info!("computer ({side:?}): convoy of {released} released ({})", FORMATIONS[form].0);
            self.ai_form[s] = None;
            self.ai_timer[s] = (100.0 + self.rand() * 500.0) * tick;
        } else {
            self.ai_timer[s] = 5.0 * tick;
        }
    }

    fn resurrect_enemy_tank(&mut self, side: Team) -> bool {
        let cost = balance::unit("stank").map_or(10000, |s| s.cost);
        let Some(hq) = self.find(Class::Hq, side) else { return false };
        let Some(tank) = self.entities.iter().position(|e| e.class == Class::EnemyTank && e.team == side) else { return false };
        // the first three cost nothing (`num_stank_lives`)
        let s = side.index();
        if self.spare[s] > 0 {
            self.spare[s] -= 1;
        } else if self.money[s] >= cost {
            self.money[s] -= cost;
        } else {
            return false;
        }
        let (x, y) = (self.entities[hq].x + 2.0, self.entities[hq].y);
        let e = &mut self.entities[tank];
        e.alive = true;
        e.hp = e.max_hp;
        e.x = x;
        e.y = y;
        e.home = (x, y);
        e.target = None;
        self.rearm_hero(tank);
        self.say(format!("{} supertank rebuilt", side.whose().1));
        true
    }

    fn deploy(&mut self, dt: f32) {
        for team in ARMIES {
            let t = team.index();
            self.deploy_timer[t] = (self.deploy_timer[t] - dt).max(0.0);
            if self.deploy_timer[t] > 0.0 || self.queues[t].is_empty() {
                continue;
            }
            let kind = self.queues[t].pop_front().unwrap();
            let Some(g) = self.find(factory_for(kind), team) else {
                // the factory was destroyed after the order: give the money back
                self.money[t] += balance::unit(kind).map_or(0, |s| s.cost);
                if team == Team::Player {
                    self.say(format!("Order refunded: {} (factory lost)", kind.replace('_', " ")));
                }
                continue;
            };
            let (gx, gy) = (self.entities[g].x, self.entities[g].y);
            let start = self.nearest_node(gx, gy, team, true);
            let stats = balance::unit(kind).unwrap();
            let mut e = Entity::shown(kind, Class::Vehicle, team, stats.health as f32);
            (e.x, e.y, e.home, e.next_node) = (gx, gy, (gx, gy), start);
            self.entities.push(e);
            self.deploy_timer[t] = DEPLOY_INTERVAL;
            if team != Team::Player {
                let last = self.entities.len() - 1;
                self.entities[last].held = true;
            }
            if team == Team::Player {
                self.say(format!("Vehicle advancing: {kind}"));
                self.radio(crate::audio::ready_voice(kind));
            }
        }
    }

    fn dist(&self, a: usize, b: usize) -> f32 {
        let (ea, eb) = (&self.entities[a], &self.entities[b]);
        (ea.x - eb.x).hypot(ea.y - eb.y)
    }

    fn nearest_hostile(&self, i: usize, range: f32) -> Option<usize> {
        let me = &self.entities[i];
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| me.can_attack(e) && (e.dangerous() || me.special_targets()))
            .map(|(j, e)| (j, (e.x - me.x).hypot(e.y - me.y) - e.radius()))
            .filter(|&(_, d)| d <= range)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(j, _)| j)
    }

    fn think(&mut self, i: usize, dt: f32) {
        let class = self.entities[i].class;
        let team = self.entities[i].team;
        if matches!(team, Team::Neutral | Team::Scenery) || class == Class::PlayerTank {
            return;
        }
        self.entities[i].cooldown = (self.entities[i].cooldown - dt).max(0.0);
        match class {
            Class::Tower | Class::Vehicle | Class::EnemyTank => {}
            _ => return,
        }
        if self.entities[i].kind == "nephilim" {
            let from = self.entities[i].odometer;
            let stamps = self.nephilim(i, dt);
            let e = &mut self.entities[i];
            let walks = e.odometer > from;
            if !e.asleep {
                e.pose.up = (e.pose.up + dt / GIANT_RISES).min(1.0);
                let ease = |v: f32, on: bool| (if on { v + dt * 4.0 } else { v - dt * 4.0 }).clamp(0.0, 1.0);
                (e.pose.stride, e.pose.stamp) = (ease(e.pose.stride, walks), ease(e.pose.stamp, stamps));
            }
            return;
        }
        {
            // what mends itself, and what is loading
            let e = &mut self.entities[i];
            e.hp = (e.hp + mends(&e.kind) * dt).min(e.max_hp.max(e.hp));
            if e.reload > 0.0 {
                e.reload -= dt;
                if e.reload <= 1e-4 {
                    (e.reload, e.spent) = (0.0, 0);
                }
            }
            // a tank buster that has fired is done for
            if let Some(left) = e.fuse {
                e.fuse = Some(left - dt);
                if left <= dt {
                    let hp = e.hp;
                    self.hurt_inner(i, hp);
                }
                return;
            }
        }
        if self.entities[i].kind == "repairer" {
            self.repair(i);
            return;
        }
        if self.entities[i].shut_down() {
            return;
        }
        let stats = self.entities[i].stats();
        let detect = match class {
            // the supertank's row
            Class::EnemyTank => 15.0,
            _ => stats.map_or(5.0, |s| s.detection_range.max(2.0)),
        };
        let weapon = self.entities[i].weapon();
        let wrange = weapon.and_then(balance::weapon).map_or(1.0, |w| w.range.max(1.5)).min(detect.max(1.5));

        // an attack order overrides target choice until that enemy is gone
        let mut order = self.entities[i].order;
        if let Order::Attack(t) = order {
            // gone, or out of our weapon's reach (a jet sent at a tank): the
            // original drops the target (`find_target`)
            // (one that turned on whoever shot it goes back to its order)
            if !self.entities[i].can_attack(&self.entities[t]) {
                order = self.entities[i].resume.take().unwrap_or(Order::Hold);
                self.entities[i].order = order;
            }
        }
        // keep or pick a target; units under orders only take on what is
        // already within weapon range instead of what they can see
        let reach = if matches!(order, Order::Route) { detect } else { wrange };
        let keep = self.entities[i].target.filter(|&t| self.entities[i].can_attack(&self.entities[t]) && self.dist(i, t) - self.entities[t].radius() <= reach);
        let target = match order {
            Order::Attack(t) => Some(t),
            _ => keep.or_else(|| self.nearest_hostile(i, reach)),
        };
        self.entities[i].target = target;
        if class == Class::EnemyTank {
            self.hero(i, target, dt);
            return;
        }

        let kind = self.entities[i].kind.clone();
        // specials: engineers capture, trikes and bomb trucks ram, bridgers
        // become a bridge over the first gap they reach
        if class == Class::Vehicle && kind == "engineer" && (self.try_capture(i) || self.try_clear(i)) {
            return;
        }
        if class == Class::Vehicle && kind == "bridger" {
            let (x, y) = (self.entities[i].x, self.entities[i].y);
            if let Some(n) = (0..self.nodes.len()).find(|&n| self.gap(n) && (self.nodes[n].x - x).hypot(self.nodes[n].y - y) <= 0.5) {
                self.lay_bridge(i, n);
                return;
            }
        }
        if kind == "bomber" {
            self.bomber_pass(i, target, dt);
            return;
        }
        // the electric tower spins down again, and the rack comes down, with
        // nothing to fire at
        if target.is_none() && self.entities[i].spin > 0.0 {
            let e = &mut self.entities[i];
            e.spin = (e.spin - dt).max(0.0);
        }
        // nor any reason to keep the gun to one side
        if let (None, Class::Vehicle, Some(rate)) = (target, class, swing(&kind)) {
            let e = &mut self.entities[i];
            let off = (e.turret + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            e.turret = off - off.clamp(-ORIGINAL_HZ * rate * dt, ORIGINAL_HZ * rate * dt);
        }
        if let Some(t) = target {
            let d = self.dist(i, t) - self.entities[t].radius();
            let (tx, ty) = (self.entities[t].x, self.entities[t].y);
            let e = &mut self.entities[i];
            let aim = (ty - e.y).atan2(tx - e.x);
            // guns have to come round before they fire
            let mut aimed = true;
            let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            if let Some(rate) = swing(&kind) {
                let off = wrap(aim - e.heading - e.turret);
                e.turret += off.clamp(-ORIGINAL_HZ * rate * dt, ORIGINAL_HZ * rate * dt);
                aimed = off.abs() < rate;
            } else if kind == "electric_car" {
                // no turret: it fires ahead, and turns on the spot to do it
                // where it stands (`objs/eleccar.cpp`)
                let off = wrap(aim - e.heading);
                aimed = off.abs() < std::f32::consts::FRAC_PI_4;
                e.turret = 0.0;
                if !aimed && (order == Order::Hold || e.next_node.is_none() || matches!(order, Order::Attack(_)) && d <= wrange) {
                    e.heading += off.clamp(-ORIGINAL_HZ * 0.2 * dt, ORIGINAL_HZ * 0.2 * dt);
                }
            } else {
                e.turret = aim - e.heading;
            }
            if kind == "tower_electric" {
                e.spin = (e.spin + dt).min(SPIN_UP);
                aimed &= e.spin >= SPIN_UP - 1e-3;
            }
            if matches!(kind.as_str(), "trike" | "bomb_truck") {
                if d <= 0.6 {
                    let (x, y) = (e.x, e.y);
                    e.alive = false;
                    if kind == "trike" {
                        // the trike hurts only what it runs into (`objs/trike.cpp`)
                        let amount = balance::weapon("trike").map_or(1000.0, |w| w.damage_to(&self.entities[t].kind));
                        self.hurt_by(t, amount, false);
                    } else {
                        self.damage("bomb_truck", x, y, Some(t), team);
                    }
                    self.blasts.push(Blast { x, y, power: 2.0, snow: false });
                    return;
                }
                self.drive_off_route(i, tx, ty, dt);
                return;
            }
            if let Some(w) = weapon {
                if d <= wrange {
                    // our side and our allies keep the holy places a no-fire
                    // zone: a shot that would land on one is not fired
                    let blast = balance::weapon(w).map_or(0.0, |s| s.radius);
                    if team.friendly() && self.near_holy(tx, ty, blast) {
                        return;
                    }
                    if kind == "tank_buster" {
                        self.entities[i].spin += dt;
                        aimed = self.entities[i].spin >= RACK_UP;
                    }
                    let delay = stats.map_or(1.0, |s| s.fire_delay).max(1.0) / ORIGINAL_HZ;
                    let full = salvo(&kind);
                    let loaded = full.is_none_or(|n| self.entities[i].spent < n);
                    if aimed && loaded && self.entities[i].cooldown <= 1e-4 {
                        let e = &mut self.entities[i];
                        if full.is_some() {
                            // the reload runs from the last shot fired
                            (e.spent, e.reload, e.cooldown) = (e.spent + 1, delay, 1.0 / ORIGINAL_HZ);
                        } else {
                            e.cooldown = delay;
                        }
                        self.fire(i, w, t);
                        if kind == "tank_buster" {
                            self.entities[i].fuse = Some(BUSTER_ENDS);
                            return;
                        }
                    }
                    // on the road or sent somewhere, a unit drives on as it
                    // fires (`g1_map_piece_class::think`); at the end of its
                    // road, or sent at this very enemy, it stands
                    let drives = match order {
                        Order::Route => self.entities[i].next_node.is_some() || flies(&kind),
                        Order::Move(..) | Order::Home(..) => true,
                        Order::Hold | Order::Attack(_) => false,
                    };
                    if !drives {
                        return;
                    }
                }
            }
            if matches!(order, Order::Attack(_)) {
                self.drive_off_route(i, tx, ty, dt);
                return;
            }
        }
        match class {
            Class::Vehicle if self.entities[i].held => {}
            Class::Vehicle => match order {
                Order::Route if self.way_barred(i) => {}
                Order::Route => self.follow_path(i, dt),
                Order::Hold => {}
                Order::Move(x, y) => {
                    let (arrived, stuck) = self.drive_off_route(i, x, y, dt);
                    if arrived || stuck {
                        self.entities[i].order = Order::Hold;
                    }
                }
                Order::Attack(_) => self.entities[i].order = Order::Hold,
                Order::Home(x, y) => self.go_home(i, x, y, dt),
            },
            _ => {}
        }
    }

    /// Whether an enemy vehicle stands close ahead on the road: whoever is
    /// armed stops for it (`g1_map_piece_class::check_move`).
    fn way_barred(&self, i: usize) -> bool {
        let me = &self.entities[i];
        let Some(n) = me.next_node.filter(|_| me.weapon().is_some() && !me.airborne()) else { return false };
        let (dx, dy) = (self.nodes[n].x - me.x, self.nodes[n].y - me.y);
        let d = dx.hypot(dy).max(1e-3);
        self.entities.iter().any(|e| {
            if !(e.class == Class::Vehicle && e.is_target() && !e.airborne() && me.can_attack(e)) {
                return false;
            }
            let (ex, ey) = (e.x - me.x, e.y - me.y);
            let along = (ex * dx + ey * dy) / d;
            along > 0.0 && along < ROAD_BLOCK + me.radius() && (ex * dy - ey * dx).abs() / d < 0.8
        })
    }

    /// The repairer (`objs/repairer.cpp`): a crane on a pad that mends the
    /// nearest damaged ground unit of its own side within its reach (3
    /// cells), 5 points every 5 ticks, 50 to a supertank.
    fn repair(&mut self, i: usize) {
        let me = &self.entities[i];
        let (reach, delay) = me.stats().map_or((3.0, 5.0), |s| (s.detection_range, s.fire_delay));
        let hurt = (0..self.entities.len())
            .filter(|&j| {
                let e = &self.entities[j];
                e.alive && e.team == me.team && !e.airborne() && matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && e.hp < e.max_hp && self.dist(i, j) <= reach
            })
            .min_by(|&a, &b| self.dist(i, a).total_cmp(&self.dist(i, b)));
        let Some(j) = hurt else { return };
        let (dx, dy) = (self.entities[j].x - me.x, self.entities[j].y - me.y);
        let at = (me.x, me.y);
        let amount = balance::weapon("repairer").map_or(5.0, |w| w.damage_to(if self.entities[j].kind == "stank" { "stank" } else { "" }));
        self.entities[i].turret = dy.atan2(dx) - self.entities[i].heading;
        if self.entities[i].cooldown > 0.0 {
            return;
        }
        self.entities[i].cooldown = delay.max(1.0) / ORIGINAL_HZ;
        let e = &mut self.entities[j];
        e.hp = (e.hp + amount).min(e.max_hp);
        let to = (e.x, e.y);
        self.bolts.push(Bolt { weapon: "electric_beam", team: Team::Neutral, x: to.0, y: to.1, from: at, to, target: None, shooter: None, speed: 0.0, beam: BEAM_TIME });
    }

    /// A bomber's run (`objs/bomber.cpp`): it bombs a target only while the
    /// target is ahead of it, flying on all the while, and drops for 20 ticks
    /// more once over it; then the target is let go and the bomber goes back
    /// to its route. Bombs fall from under the plane.
    fn bomber_pass(&mut self, i: usize, target: Option<usize>, dt: f32) {
        let e = &self.entities[i];
        let ahead = target.filter(|&t| {
            let (dx, dy) = (self.entities[t].x - e.x, self.entities[t].y - e.y);
            let off = (dy.atan2(dx) - e.heading).rem_euclid(std::f32::consts::TAU);
            !(std::f32::consts::FRAC_PI_2..=3.0 * std::f32::consts::FRAC_PI_2).contains(&off) && (dx.abs() >= 1.0 || dy.abs() >= 1.0)
        });
        let in_range = ahead.is_some_and(|t| self.dist(i, t) - self.entities[t].radius() <= e.stats().map_or(6.0, |s| s.detection_range));
        if target.is_some() && ahead.is_none() {
            // over it or past it: drop a while longer, then let it go
            let e = &mut self.entities[i];
            e.bombing = 20.0 / ORIGINAL_HZ;
            e.target = None;
            if matches!(e.order, Order::Attack(_)) {
                e.order = Order::Route;
            }
        }
        if in_range {
            self.entities[i].bombing = 20.0 / ORIGINAL_HZ;
        }
        let e = &mut self.entities[i];
        e.bombing = (e.bombing - dt).max(0.0);
        if e.bombing > 0.0 && e.cooldown == 0.0 {
            e.cooldown = e.stats().map_or(1.0, |s| s.fire_delay).max(1.0) / ORIGINAL_HZ;
            let (x, y, h) = (e.x, e.y, e.heading);
            let (team, w) = (e.team, e.weapon().unwrap_or("dropped_bomb"));
            self.bolts.push(Bolt { weapon: w, team, x, y, from: (x, y), to: (x + h.cos() * 0.6, y + h.sin() * 0.6), target: None, shooter: Some(i), speed: 2.0, beam: 0.0 });
        }
        // and it never stops to bomb: it flies on its route, or at its target
        match self.entities[i].order {
            Order::Attack(t) => {
                let (tx, ty) = (self.entities[t].x, self.entities[t].y);
                self.drive_off_route(i, tx, ty, dt);
            }
            Order::Route => self.follow_path(i, dt),
            Order::Move(x, y) => {
                if self.drive_off_route(i, x, y, dt).0 {
                    self.entities[i].order = Order::Hold;
                }
            }
            _ => {}
        }
    }

    fn speed_of(&self, i: usize) -> f32 {
        let e = &self.entities[i];
        if e.kind == "nephilim" {
            return NEPHILIM_SPEED;
        }
        let s = if e.class == Class::EnemyTank { balance::unit("stank").map_or(0.3, |s| s.speed) * 0.6 } else { e.stats().map_or(0.08, |s| s.speed) };
        s * ORIGINAL_HZ
    }

    fn drive_towards(&mut self, i: usize, tx: f32, ty: f32, dt: f32) -> bool {
        let speed = self.speed_of(i);
        let e = &self.entities[i];
        let (dx, dy) = (tx - e.x, ty - e.y);
        let d = dx.hypot(dy);
        if d < 1e-3 {
            return true;
        }
        let turn_rate = self.entities[i].stats().map_or(2.0, |s| s.turn_speed * ORIGINAL_HZ).clamp(1.0, 6.0);
        let e = &mut self.entities[i];
        let want = dy.atan2(dx);
        let mut diff = (want - e.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let turn = turn_rate * dt;
        let off = diff.abs();
        diff = diff.clamp(-turn, turn);
        e.heading += diff;
        let step = if flies(&e.kind) {
            // aircraft fly straight at the waypoint and bank round to face it
            let (dx, dy) = (dx / d, dy / d);
            let step = (speed * dt).min(d);
            e.x += dx * step;
            e.y += dy * step;
            e.odometer += step;
            return d - step < NODE_REACHED * 2.0;
        } else if off > 0.9 {
            // tracks pivot on the spot: far off course, turn first, then drive;
            // otherwise a unit can orbit a waypoint inside its turning circle
            0.0
        } else {
            (speed * dt * (1.0 - off / 1.2)).min(d)
        };
        e.x += e.heading.cos() * step;
        e.y += e.heading.sin() * step;
        e.odometer += step;
        d - step < NODE_REACHED
    }

    /// Driving anywhere but along a route: ground units stop at blocking
    /// ground (water, rock) unless a bridge spans it. Returns (arrived, stuck).
    fn drive_off_route(&mut self, i: usize, tx: f32, ty: f32, dt: f32) -> (bool, bool) {
        let (px, py) = (self.entities[i].x, self.entities[i].y);
        let arrived = self.drive_towards(i, tx, ty, dt);
        let e = &self.entities[i];
        if flies(&e.kind) || self.ground_free(e.x, e.y) || !self.ground_free(px, py) {
            return (arrived, false);
        }
        let e = &mut self.entities[i];
        e.x = px;
        e.y = py;
        (false, true)
    }

    fn follow_path(&mut self, i: usize, dt: f32) {
        let team = self.entities[i].team;
        if self.entities[i].next_node.is_none() && self.entities[i].kind == "car" {
            // supply trucks stop where their route ends
            return;
        }
        if self.entities[i].next_node.is_none() && flies(&self.entities[i].kind) {
            // aircraft go round again: back to the start of their route
            let (hx, hy) = self.entities[i].home;
            self.entities[i].next_node = self.nearest_node(hx, hy, team, true);
        }
        let Some(node) = self.entities[i].next_node else {
            // end of the line: go for the nearest enemy structure
            let me = &self.entities[i];
            let goal = self
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e.is_target() && team.hostile(e.team) && e.class != Class::Vehicle)
                .min_by(|a, b| ((a.1.x - me.x).hypot(a.1.y - me.y)).total_cmp(&(b.1.x - me.x).hypot(b.1.y - me.y)))
                .map(|(_, e)| (e.x, e.y));
            if let Some((gx, gy)) = goal {
                self.drive_off_route(i, gx, gy, dt);
            }
            return;
        };
        let (nx, ny) = (self.nodes[node].x, self.nodes[node].y);
        // a gap stops everything on the ground but the bridger that spans it
        let e = &self.entities[i];
        if self.gap(node) && e.kind != "bridger" && !flies(&e.kind) && (nx - e.x).hypot(ny - e.y) <= GAP_WAIT {
            return;
        }
        // rubble on the road stops everything but the engineer that clears it
        if e.kind != "engineer" && !flies(&e.kind) && self.rubble_ahead(e.x, e.y, nx, ny) {
            return;
        }
        // and open water where the ice on the road broke closes the road:
        // back to the last junction before it and on by another branch, or
        // wait if every way is closed
        if !flies(&e.kind) && self.water_ahead(e.x, e.y, nx, ny) {
            if let Some((from, b)) = self.detour(node, team) {
                let (bx, by) = (self.nodes[b].x, self.nodes[b].y);
                let (x, y) = (self.entities[i].x, self.entities[i].y);
                let e_open = !self.water_on(x, y, bx, by);
                let e = &mut self.entities[i];
                if e_open {
                    e.next_node = Some(b);
                } else {
                    (e.next_node, e.detour) = (Some(from), Some((from, b)));
                }
            }
            return;
        }
        if self.drive_towards(i, nx, ny, dt) {
            self.entities[i].next_node = match self.entities[i].detour.take() {
                Some((j, b)) if j == node => Some(b),
                _ => self.next_after(node, team),
            };
        }
    }

    /// Path nodes linked to `n` by any army's road, in either direction.
    fn road_neighbours(&self, n: usize) -> Vec<usize> {
        let p = &self.nodes[n];
        let mut out: Vec<usize> = [&p.links_a, &p.links_e, &p.links_r, &p.links_w].into_iter().flatten().copied().collect();
        out.extend((0..self.nodes.len()).filter(|&m| {
            let q = &self.nodes[m];
            [&q.links_a, &q.links_e, &q.links_r, &q.links_w].into_iter().any(|l| l.contains(&n))
        }));
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Drive a relic home to (x, y): node to node along the shortest way by
    /// the roads to the node nearest home, then straight in. With no road
    /// between, straight there.
    fn go_home(&mut self, i: usize, x: f32, y: f32, dt: f32) {
        let goal = self.nearest_node(x, y, Team::Player, false);
        let here = self.entities[i].next_node.or_else(|| self.nearest_node(self.entities[i].x, self.entities[i].y, Team::Player, false));
        let (Some(goal), Some(node)) = (goal, here) else {
            self.entities[i].order = Order::Move(x, y);
            return;
        };
        self.entities[i].next_node = Some(node);
        let (nx, ny) = (self.nodes[node].x, self.nodes[node].y);
        let e = &self.entities[i];
        if self.gap(node) && (nx - e.x).hypot(ny - e.y) <= GAP_WAIT || self.water_ahead(e.x, e.y, nx, ny) || (e.kind != "engineer" && self.rubble_ahead(e.x, e.y, nx, ny)) {
            return;
        }
        if !self.drive_towards(i, nx, ny, dt) {
            return;
        }
        if node == goal {
            self.entities[i].order = Order::Move(x, y);
            return;
        }
        // shortest road distance to the goal, from every node
        let mut dist = vec![f32::INFINITY; self.nodes.len()];
        let mut todo = vec![goal];
        dist[goal] = 0.0;
        while let Some(a) = todo.pop() {
            for b in self.road_neighbours(a) {
                let d = dist[a] + (self.nodes[a].x - self.nodes[b].x).hypot(self.nodes[a].y - self.nodes[b].y);
                if d < dist[b] {
                    dist[b] = d;
                    todo.push(b);
                }
            }
        }
        let next = self.road_neighbours(node).into_iter().filter(|&b| dist[b].is_finite()).min_by(|&a, &b| {
            let via = |m: usize| dist[m] + (self.nodes[node].x - self.nodes[m].x).hypot(self.nodes[node].y - self.nodes[m].y);
            via(a).total_cmp(&via(b))
        });
        match next {
            Some(b) if dist[b] < dist[node] => self.entities[i].next_node = Some(b),
            _ => self.entities[i].order = Order::Move(x, y),
        }
    }

    /// The live turret standing on takeover pad `pad`, if any.
    pub fn pad_turret(&self, pad: usize) -> Option<usize> {
        let p = &self.entities[pad];
        (0..self.entities.len()).find(|&t| {
            let e = &self.entities[t];
            e.alive && e.class == Class::Tower && (e.x - p.x).hypot(e.y - p.y) < 0.6
        })
    }

    fn try_capture(&mut self, i: usize) -> bool {
        let me = self.entities[i].clone();
        let spot = (0..self.entities.len()).find(|&s| {
            let e = &self.entities[s];
            e.alive
                && matches!(e.class, Class::Bank | Class::Tower | Class::Pad)
                // (an ally's stays an ally's, and the keyhole is nobody's to take)
                && (e.team == Team::Neutral || e.team.hostile(me.team))
                && e.kind != "keyhole"
                && (e.x - me.x).hypot(e.y - me.y) <= CAPTURE_RANGE + e.radius()
                && !(e.class == Class::Pad && self.pad_turret(s).is_some())
        });
        let Some(s) = spot else { return false };
        let kind = self.entities[s].kind.clone();
        let (class, was) = (self.entities[s].class, self.entities[s].team);
        if me.team == Team::Player {
            self.radio(match class {
                Class::Bank => "narrative/bank_captured_22khz.mp3",
                Class::Tower => "narrative/turret_captured_22khz.mp3",
                _ => "narrative/building_captured_22khz.mp3",
            });
        } else if was == Team::Player {
            self.radio(if class == Class::Bank { "narrative/bank_lost_22khz.mp3" } else { "narrative/turret_lost_22khz.mp3" });
        }
        self.entities[s].team = me.team;
        self.entities[s].target = None;
        if salvo(&kind).is_some() {
            // taken over, it is made whole again
            self.entities[s].hp = self.entities[s].max_hp;
        }
        self.entities[i].alive = false;
        if class == Class::Pad {
            // what the pad stands for goes over with it, then its turret
            // goes up for the new side (`objs/takeover_pad.cpp`)
            let mut handed = 0;
            for t in self.entities[s].takeover.clone() {
                let e = &mut self.entities[t];
                if e.alive && e.team != me.team {
                    (e.team, e.target, e.order, e.held) = (me.team, None, Order::Hold, false);
                    handed += 1;
                }
            }
            if handed > 0 {
                let whose = if me.team == Team::Player { "ours" } else if me.team.friendly() { "our allies'" } else { "theirs" };
                self.say(format!("{handed} more went over with the pad: {whose} now"));
            }
            let (x, y) = (self.entities[s].x, self.entities[s].y);
            let hp = balance::unit("turret").map_or(200.0, |u| u.health as f32);
            let mut t = Entity::shown("turret", Class::Tower, me.team, hp);
            (t.x, t.y, t.home) = (x, y, (x, y));
            self.entities.push(t);
        }
        self.say(format!("{} captured a {}", me.team.whose().0, kind.replace('_', " ")));
        true
    }

    fn fire(&mut self, i: usize, weapon: &'static str, target: usize) {
        let Some(w) = balance::weapon(weapon) else { return };
        let at = (self.entities[i].x, self.entities[i].y);
        // (a burst of lightning is one crackle, not twenty)
        if self.entities[i].kind != "tower_electric" || self.entities[i].spent == 1 {
            self.sound(crate::audio::fire_sound(weapon), Some(at), 0.5);
        }
        let (e, t) = (&self.entities[i], &self.entities[target]);
        let mut speed = if w.speed <= 0.0 { 0.0 } else { (w.speed * ORIGINAL_HZ).max(4.0) };
        if weapon == "super_mortar" {
            // a shell lobbed at 30 to 45 degrees, which can be dodged
            // (`objs/supergun.cpp`, `deploy_to`; gravity 0.05 a tick squared)
            let dist = ((t.x - e.x).hypot(t.y - e.y) - 2.0).max(3.0);
            let pitch = std::f32::consts::PI / 6.0 + self.rand() * std::f32::consts::PI / 12.0;
            let ticks = (2.0 * dist * pitch.tan() / 0.05).sqrt();
            speed = dist / ticks * ORIGINAL_HZ;
        }
        let (e, t) = (&self.entities[i], &self.entities[target]);
        let aim = e.heading + e.turret;
        let muzzle = (e.x + aim.cos() * e.radius() * 0.8, e.y + aim.sin() * e.radius() * 0.8);
        self.bolts.push(Bolt {
            weapon,
            team: e.team,
            x: muzzle.0,
            y: muzzle.1,
            from: muzzle,
            to: (t.x, t.y),
            target: Some(target),
            shooter: Some(i),
            speed,
            beam: BEAM_TIME,
        });
        if speed == 0.0 {
            self.damage_from(weapon, t.x, t.y, Some(target), e.team, false, Some(i));
        }
    }

    fn step_bolts(&mut self, dt: f32) {
        let mut hits = Vec::new();
        let entities = &self.entities;
        self.bolts.retain_mut(|b| {
            if b.speed == 0.0 {
                b.beam -= dt;
                return b.beam > 0.0;
            }
            if b.weapon.contains("missile") || b.weapon.contains("rocket") {
                if let Some(t) = b.target.filter(|&t| entities[t].alive) {
                    b.to = (entities[t].x, entities[t].y);
                }
            }
            let (dx, dy) = (b.to.0 - b.x, b.to.1 - b.y);
            let d = dx.hypot(dy);
            let step = b.speed * dt;
            if d <= step {
                hits.push((b.weapon, b.to.0, b.to.1, b.target, b.team, b.shooter));
                return false;
            }
            b.x += dx / d * step;
            b.y += dy / d * step;
            true
        });
        for (w, x, y, target, team, shooter) in hits {
            if w == "lava_bomb" {
                self.lava_bomb(x, y);
                continue;
            }
            // a moving target may have left the spot
            let direct = target.filter(|&t| (self.entities[t].x - x).hypot(self.entities[t].y - y) <= self.entities[t].radius() + 0.4);
            self.damage_from(w, x, y, direct, team, false, shooter);
            let power = balance::weapon(w).map_or(0.4, |s| if s.area { 0.6 + s.radius * 0.3 } else { 0.4 });
            self.blasts.push(Blast { x, y, power, snow: false });
        }
    }

    /// Whether (x, y) is a lava cell.
    pub fn lava_at(&self, x: f32, y: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            return false;
        }
        let (cx, cy) = (x as usize, y as usize);
        cx < self.width && self.lava.get(cy * self.width + cx).copied().unwrap_or(false)
    }

    /// A Nephilim: asleep until stirred; awake, after the nearest thing of
    /// any other army, on foot over anything, stamping when in reach (true
    /// while it is).
    fn nephilim(&mut self, i: usize, dt: f32) -> bool {
        let (x, y) = (self.entities[i].x, self.entities[i].y);
        if self.entities[i].asleep {
            let stirred = self.entities[i].hp < self.entities[i].max_hp
                || self.entities.iter().any(|o| {
                    o.alive && o.team.fights() && o.kind != "nephilim" && matches!(o.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && !o.airborne() && (o.x - x).hypot(o.y - y) <= NEPHILIM_WAKE
                });
            if stirred {
                self.wake(i);
            }
            return false;
        }
        let me = &self.entities[i];
        let target = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, o)| me.can_attack(o))
            .map(|(j, o)| (j, (o.x - x).hypot(o.y - y) - o.radius()))
            .filter(|&(_, d)| d <= NEPHILIM_SIGHT)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((t, d)) = target else { return false };
        let (tx, ty) = (self.entities[t].x, self.entities[t].y);
        if d > STOMP_REACH {
            self.drive_towards(i, tx, ty, dt);
            return false;
        }
        self.entities[i].heading = (ty - y).atan2(tx - x);
        if self.entities[i].cooldown > 0.0 {
            return true;
        }
        self.entities[i].cooldown = STOMP_DELAY;
        // the foot comes down between the giant and what it stamps on
        let (fx, fy) = (x + (tx - x) * 0.7, y + (ty - y) * 0.7);
        let team = self.entities[i].team;
        let hit: Vec<usize> = (0..self.entities.len())
            .filter(|&j| {
                let o = &self.entities[j];
                j == t || (o.is_target() && team.hostile(o.team) && !o.airborne() && (o.x - fx).hypot(o.y - fy) <= STOMP_RADIUS + o.radius())
            })
            .collect();
        for j in hit {
            self.hurt_by(j, STOMP_DAMAGE, false);
        }
        self.crack_ice(fx, fy, STOMP_RADIUS, STOMP_DAMAGE);
        self.blasts.push(Blast { x: fx, y: fy, power: 1.4, snow: true });
        self.sound("explosion/generic.mp3", Some((fx, fy)), 1.0);
        true
    }

    /// Dead Nephilim go down on their knees and then on their faces, and stay
    /// there. To look at only, so it goes on when the battle is decided.
    fn step_fallen(&mut self, dt: f32) {
        for i in 0..self.entities.len() {
            let e = &self.entities[i];
            if e.alive || e.kind != "nephilim" || e.pose.down >= 2.0 {
                continue;
            }
            let was = e.pose.down;
            // its chest comes down here
            let (x, y) = (e.x + e.heading.cos() * 1.3, e.y + e.heading.sin() * 1.3);
            if was < 1.0 {
                self.entities[i].pose.down = (was + dt / GIANT_FALLS).min(1.0);
                if self.entities[i].pose.down >= 1.0 {
                    self.blasts.push(Blast { x, y, power: 1.6, snow: true });
                    self.sound("explosion/generic.mp3", Some((x, y)), 1.0);
                }
            } else if self.broken_ice(x, y) {
                self.entities[i].pose.down = (was + dt / 3.0).min(2.0);
            }
        }
    }

    /// A Nephilim rises, and stirs those lying near it.
    fn wake(&mut self, i: usize) {
        let mut rising = vec![i];
        let mut woke = 0;
        while let Some(n) = rising.pop() {
            if !self.entities[n].asleep {
                continue;
            }
            self.entities[n].asleep = false;
            self.entities[n].cooldown = STOMP_DELAY;
            woke += 1;
            let (x, y) = (self.entities[n].x, self.entities[n].y);
            self.blasts.push(Blast { x, y, power: 2.2, snow: true });
            rising.extend((0..self.entities.len()).filter(|&m| {
                let o = &self.entities[m];
                o.alive && o.asleep && (o.x - x).hypot(o.y - y) <= NEPHILIM_CHAIN
            }));
        }
        let (x, y) = (self.entities[i].x, self.entities[i].y);
        log::info!("{woke} Nephilim woke at ({x:.1},{y:.1})");
        self.sound("explosion/generic.mp3", Some((x, y)), 1.0);
        self.say(if woke > 1 { "The Nephilim are waking!" } else { "A Nephilim is waking!" });
    }

    /// Reindeer graze near where they were put and bolt from anything that
    /// drives up or blows up near them.
    fn step_herds(&mut self, dt: f32) {
        let blasts: Vec<(f32, f32)> = self.blasts.iter().map(|b| (b.x, b.y)).collect();
        for j in 0..self.entities.len() {
            let e = &self.entities[j];
            if !e.alive || e.kind != "reindeer" {
                continue;
            }
            let (x, y) = (e.x, e.y);
            let threat = self
                .entities
                .iter()
                .filter(|o| o.alive && matches!(o.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && !o.airborne() && !o.asleep)
                .map(|o| (o.x, o.y))
                .chain(blasts.iter().copied())
                .filter(|&(ox, oy)| (ox - x).hypot(oy - y) <= HERD_FRIGHT)
                .min_by(|a, b| (a.0 - x).hypot(a.1 - y).total_cmp(&(b.0 - x).hypot(b.1 - y)));
            let (want, speed) = match threat {
                Some((ox, oy)) => ((y - oy).atan2(x - ox), HERD_RUN),
                None => {
                    let (hx, hy) = self.entities[j].home;
                    let wander = (self.rand() - 0.5) * 2.0;
                    if (hx - x).hypot(hy - y) > HERD_RANGE {
                        ((hy - y).atan2(hx - x), HERD_GRAZE * 2.0)
                    } else {
                        (self.entities[j].heading + wander * dt * 2.0, if self.rand() < 0.6 { HERD_GRAZE } else { 0.0 })
                    }
                }
            };
            let e = &self.entities[j];
            let turn = (want - e.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let heading = e.heading + turn.clamp(-6.0 * dt, 6.0 * dt);
            let (nx, ny) = (x + heading.cos() * speed * dt, y + heading.sin() * speed * dt);
            let free = self.ground_free(nx, ny);
            let e = &mut self.entities[j];
            let gallop = if threat.is_some() { dt * 4.0 } else { dt * -1.5 };
            e.pose.stride = (e.pose.stride + gallop).clamp(0.0, 1.0);
            if free {
                (e.x, e.y) = (nx, ny);
                e.odometer += speed * dt;
                e.heading = heading;
            } else {
                // a bank, the water or a wall: turn aside
                e.heading = heading + 1.2;
            }
        }
    }

    /// Lift the fog round everything of ours and our allies', as often as
    /// five times a second.
    fn step_fog(&mut self, dt: f32) {
        self.fog_clock -= dt;
        if self.fog.is_none() || self.fog_clock > 0.0 {
            return;
        }
        self.fog_clock = 0.2;
        let eyes: Vec<(f32, f32, f32)> = self
            .entities
            .iter()
            .filter(|e| e.alive && e.team.friendly() && !matches!(e.class, Class::Prop | Class::Relic | Class::Pad | Class::Bridge))
            .map(|e| {
                let r = match e.class {
                    Class::PlayerTank | Class::EnemyTank => STANK_SIGHT,
                    Class::Vehicle | Class::Tower | Class::Plane => e.stats().map_or(5.0, |s| s.detection_range).max(3.0),
                    _ => e.radius() + BUILDING_SIGHT,
                };
                (e.x, e.y, r)
            })
            .collect();
        let (w, h) = (self.width, self.blocked.len() / self.width.max(1));
        let Some(fog) = self.fog.as_mut() else { return };
        for (x, y, r) in eyes {
            let (x0, x1) = ((x - r).floor().max(0.0) as usize, ((x + r).ceil() as usize).min(w));
            let (y0, y1) = ((y - r).floor().max(0.0) as usize, ((y + r).ceil() as usize).min(h));
            for cy in y0..y1 {
                for cx in x0..x1 {
                    let i = cy * w + cx;
                    if fog[i] && (cx as f32 + 0.5 - x).hypot(cy as f32 + 0.5 - y) <= r {
                        fog[i] = false;
                        self.fog_changed = true;
                    }
                }
            }
        }
    }

    /// Show the whole map: the editor, films and the credits are not fought.
    pub fn lift_fog(&mut self) {
        self.fog = None;
        self.fog_changed = true;
    }

    /// Whether the cell under (x, y) is still in the fog.
    pub fn fogged(&self, x: f32, y: f32) -> bool {
        let Some(fog) = &self.fog else { return false };
        x >= 0.0 && y >= 0.0 && (x as usize) < self.width && fog.get(y as usize * self.width + x as usize).copied().unwrap_or(false)
    }

    /// A hit on sea ice: every ice cell within the blast takes the damage,
    /// and one that gives way drowns whatever stands on it.
    fn crack_ice(&mut self, x: f32, y: f32, radius: f32, damage: f32) {
        if damage <= 0.0 || !self.ice.iter().any(|&s| s > 0.0) {
            return;
        }
        let r = radius.max(0.4);
        let (w, h) = (self.width as i32, (self.ice.len() / self.width.max(1)) as i32);
        for cy in (y - r - 0.5).floor() as i32..=(y + r + 0.5).ceil() as i32 {
            for cx in (x - r - 0.5).floor() as i32..=(x + r + 0.5).ceil() as i32 {
                if cx < 0 || cy < 0 || cx >= w || cy >= h {
                    continue;
                }
                let i = (cy * w + cx) as usize;
                // the blast reaches a cell if it touches any of it
                let (nx, ny) = ((x).clamp(cx as f32, cx as f32 + 1.0), (y).clamp(cy as f32, cy as f32 + 1.0));
                if self.ice[i] <= 0.0 || (nx - x).hypot(ny - y) > r {
                    continue;
                }
                self.ice[i] = (self.ice[i] - damage).max(0.0);
                self.ice_hits.push((i, self.ice[i] / ICE_STRENGTH));
                if self.ice[i] > 0.0 {
                    continue;
                }
                self.ice[i] = -1.0;
                self.blocked[i] = true;
                for j in 0..self.entities.len() {
                    let e = &self.entities[j];
                    // giants wade
                    let ground = matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && !flies(&e.kind) && e.kind != "nephilim";
                    if e.alive && ground && e.x.floor() as i32 == cx && e.y.floor() as i32 == cy && !self.on_bridge(e.x, e.y) {
                        let hp = self.entities[j].hp;
                        self.hurt_by(j, hp + 1.0, false);
                    }
                }
                self.sound("explosion/generic.mp3", Some((cx as f32 + 0.5, cy as f32 + 0.5)), 0.6);
            }
        }
    }

    /// Whether the road from `node` comes to an unbridged gap before the next
    /// junction.
    fn leads_to_gap(&self, node: usize, team: Team) -> bool {
        let mut at = node;
        for _ in 0..40 {
            if self.gap(at) {
                return true;
            }
            match self.nodes[at].links(team) {
                [next] => at = *next,
                _ => return false,
            }
        }
        false
    }

    /// A road closed by open water: walking back from `node` to the last
    /// junction before it, that junction and a branch of it whose way out is
    /// not water.
    fn detour(&self, node: usize, team: Team) -> Option<(usize, usize)> {
        let mut at = node;
        for _ in 0..8 {
            let from = (0..self.nodes.len()).find(|&m| self.nodes[m].links(team).contains(&at))?;
            let (fx, fy) = (self.nodes[from].x, self.nodes[from].y);
            let open = self.nodes[from].links(team).iter().copied().find(|&b| b != at && !self.water_on(fx, fy, self.nodes[b].x, self.nodes[b].y));
            if let Some(b) = open {
                return Some((from, b));
            }
            at = from;
        }
        None
    }

    /// Whether the way from (x, y) toward (tx, ty) runs into broken ice
    /// within the next cell.
    fn water_ahead(&self, x: f32, y: f32, tx: f32, ty: f32) -> bool {
        let d = (tx - x).hypot(ty - y);
        if d < 0.01 || !self.ice.iter().any(|&s| s < 0.0) {
            return false;
        }
        let k = (0.9 / d).min(1.0);
        self.broken_ice(x + (tx - x) * k, y + (ty - y) * k)
    }

    /// Whether broken ice lies anywhere on the straight way from (x, y) to
    /// (tx, ty).
    fn water_on(&self, x: f32, y: f32, tx: f32, ty: f32) -> bool {
        let steps = ((tx - x).hypot(ty - y) / 0.4).ceil().max(1.0) as usize;
        self.ice.iter().any(|&s| s < 0.0) && (0..=steps).any(|k| {
            let t = k as f32 / steps as f32;
            self.broken_ice(x + (tx - x) * t, y + (ty - y) * t)
        })
    }

    /// Strength left in cell `i`'s sea ice (0: no ice there).
    #[cfg(test)]
    pub fn ice_at(&self, i: usize) -> f32 {
        self.ice[i]
    }

    /// The ice that is no longer whole: (cell, what is left of it, 0 to 1).
    pub fn broken_so_far(&self) -> Vec<(usize, f32)> {
        self.ice.iter().enumerate().filter(|(_, &s)| s < 0.0 || (s > 0.0 && s < ICE_STRENGTH)).map(|(i, &s)| (i, s.max(0.0) / ICE_STRENGTH)).collect()
    }

    /// Open water where sea ice broke.
    fn broken_ice(&self, x: f32, y: f32) -> bool {
        if x < 0.0 || y < 0.0 || x as usize >= self.width {
            return false;
        }
        let i = y as usize * self.width + x as usize;
        i < self.ice.len() && self.ice[i] < 0.0
    }

    /// Lava burns what drives into it, and volcanoes throw bombs onto their
    /// cones (Calvary's own; see `LAVA_DPS`).
    fn step_lava(&mut self, dt: f32) {
        for j in 0..self.entities.len() {
            let e = &self.entities[j];
            let ground = matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && !flies(&e.kind);
            if e.alive && ground && self.lava_at(e.x, e.y) {
                self.hurt_by(j, LAVA_DPS * dt, false);
            }
        }
        for v in 0..self.volcanoes.len() {
            self.volcanoes[v].2 -= dt;
            if self.volcanoes[v].2 > 0.0 {
                continue;
            }
            let (vx, vy, _) = self.volcanoes[v];
            self.volcanoes[v].2 = 2.0 + self.rand() * 3.0;
            let (a, r) = (self.rand() * std::f32::consts::TAU, self.rand().sqrt() * VOLCANO_RANGE);
            let to = (vx + a.cos() * r, vy + a.sin() * r);
            // thrown high: about two seconds in the air wherever it lands
            let speed = (r / 2.0).max(1.0);
            self.bolts.push(Bolt { weapon: "lava_bomb", team: Team::Neutral, x: vx, y: vy, from: (vx, vy), to, target: None, shooter: None, speed, beam: 0.0 });
        }
    }

    /// Relics (Calvary's own): picked up by the first ground unit or supertank
    /// to reach one, carried home, dropped where the carrier dies. Route
    /// units passing near one lying on the ground go and get it.
    fn step_relics(&mut self) {
        for r in 0..self.entities.len() {
            if self.entities[r].class != Class::Relic || !self.entities[r].alive {
                continue;
            }
            if let Some(c) = self.entities[r].carrier {
                if self.entities[c].alive {
                    (self.entities[r].x, self.entities[r].y) = (self.entities[c].x, self.entities[c].y);
                } else {
                    (self.entities[r].carrier, self.entities[r].team) = (None, Team::Neutral);
                }
                continue;
            }
            let (rx, ry) = (self.entities[r].x, self.entities[r].y);
            let carrier = (0..self.entities.len()).find(|&j| {
                let e = &self.entities[j];
                e.alive && e.team.fights() && matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank) && !flies(&e.kind) && (e.x - rx).hypot(e.y - ry) <= RELIC_REACH
            });
            if let Some(c) = carrier {
                let team = self.entities[c].team;
                (self.entities[r].carrier, self.entities[r].team) = (Some(c), team);
                if team == Team::Player {
                    self.radio("narrative/building_captured_22khz.mp3");
                }
                self.say(match team {
                    Team::Player => "We have the relic! Bring it home",
                    Team::Allies => "Our allies have the relic",
                    _ => "The enemy has the relic!",
                });
                // the carrier heads home (a supply truck keeps to its road);
                // whoever else was going for it goes back to its road
                if self.entities[c].class == Class::Vehicle && self.entities[c].kind != "car" {
                    let home = self.find(Class::Hq, team).or_else(|| self.find(Class::Garage, team)).map(|h| (self.entities[h].x, self.entities[h].y));
                    if let Some((hx, hy)) = home {
                        self.entities[c].order = Order::Home(hx, hy);
                        self.entities[c].next_node = None;
                    }
                }
                for j in 0..self.entities.len() {
                    if j != c && self.entities[j].order == Order::Move(rx, ry) {
                        let (x, y, team) = (self.entities[j].x, self.entities[j].y, self.entities[j].team);
                        self.entities[j].order = Order::Route;
                        self.entities[j].next_node = self.join_road(x, y, team, false);
                    }
                }
                continue;
            }
            for j in 0..self.entities.len() {
                let e = &self.entities[j];
                if e.alive && e.class == Class::Vehicle && e.order == Order::Route && !e.held && !flies(&e.kind) && e.team.fights() && (e.x - rx).hypot(e.y - ry) <= RELIC_LURE {
                    self.entities[j].order = Order::Move(rx, ry);
                }
            }
        }
    }

    /// Whether the strategy map shows `e`: on ground not yet seen nothing
    /// shows but our own and our allies' (the original's radar draws nothing
    /// on a fogged cell; its 3D views show everything).
    pub fn on_radar(&self, e: &Entity) -> bool {
        self.seen(e) && (e.team.friendly() || !self.fogged(e.x, e.y))
    }

    /// Whether the player can see `e`: always, except an enemy vehicle at
    /// night with nothing of ours near it.
    pub fn seen(&self, e: &Entity) -> bool {
        if !self.night || !e.team.hostile(Team::Player) || !matches!(e.class, Class::Vehicle | Class::EnemyTank | Class::Plane) {
            return true;
        }
        self.entities.iter().any(|o| o.alive && o.team.friendly() && o.class != Class::Relic && (o.x - e.x).hypot(o.y - e.y) <= NIGHT_SIGHT)
    }

    /// A shot landing near a snow cornice brings it down, whoever fired.
    fn shake_cornices(&mut self, x: f32, y: f32, radius: f32) {
        for c in 0..self.entities.len() {
            let e = &self.entities[c];
            if e.alive && e.kind == "cornice" && (e.x - x).hypot(e.y - y) <= CORNICE_TRIGGER + radius {
                let (cx, cy, dir) = (e.x, e.y, e.heading);
                self.entities[c].alive = false;
                self.avalanches.push(Avalanche { x: cx, y: cy, dir, run: 0.0, puff: 0.0, hit: Vec::new() });
                self.sound("explosion/generic.mp3", Some((cx, cy)), 1.0);
                self.say("Avalanche!");
            }
        }
    }

    /// Avalanches run downhill along their cornice's heading and sweep
    /// everything on the ground in their way, every side alike.
    fn step_avalanches(&mut self, dt: f32) {
        let mut runs = std::mem::take(&mut self.avalanches);
        for a in &mut runs {
            let step = AVALANCHE_SPEED * dt;
            a.run += step;
            (a.x, a.y) = (a.x + a.dir.cos() * step, a.y + a.dir.sin() * step);
            for j in 0..self.entities.len() {
                let e = &self.entities[j];
                if e.is_target() && !flies(&e.kind) && !a.hit.contains(&j) && (e.x - a.x).hypot(e.y - a.y) <= AVALANCHE_WIDTH + e.radius() {
                    a.hit.push(j);
                    self.hurt_by(j, AVALANCHE_DAMAGE, false);
                }
            }
            a.puff -= dt;
            if a.puff <= 0.0 {
                a.puff = 0.08;
                let side = (self.rand() - 0.5) * 2.0 * AVALANCHE_WIDTH;
                let (px, py) = (a.x - a.dir.sin() * side, a.y + a.dir.cos() * side);
                self.blasts.push(Blast { x: px, y: py, power: 0.9, snow: true });
            }
        }
        runs.retain(|a| a.run < AVALANCHE_RUN);
        self.avalanches = runs;
    }

    /// A volcanic bomb comes down: it hurts every side alike.
    fn lava_bomb(&mut self, x: f32, y: f32) {
        for j in 0..self.entities.len() {
            let e = &self.entities[j];
            if e.is_target() && !flies(&e.kind) && (e.x - x).hypot(e.y - y) <= LAVA_BOMB_RADIUS + e.radius() {
                self.hurt_by(j, LAVA_BOMB_DAMAGE, false);
            }
        }
        self.blasts.push(Blast { x, y, power: 1.1, snow: false });
        self.sound("explosion/generic.mp3", Some((x, y)), 0.6);
    }

    /// Supertanks lost so far.
    pub fn deaths(&self) -> u32 {
        self.lost
    }

    /// The original's kill ratio: points per supertank lost (at least one).
    pub fn kill_ratio(&self) -> f32 {
        self.points as f32 / self.deaths().max(1) as f32
    }

    /// Upgrade level the next supertank is built at.
    pub fn upgrade_level(&self) -> usize {
        let ratio = self.kill_ratio();
        balance::balance().upgrade_kill_ratio.iter().filter(|&&need| ratio >= need).count()
    }

    fn step_burns(&mut self, dt: f32) {
        self.burn_clock += dt;
        while self.burn_clock >= 1.0 / ORIGINAL_HZ {
            self.burn_clock -= 1.0 / ORIGINAL_HZ;
            let burns = std::mem::take(&mut self.burns);
            for (j, amount, ticks, by_stank) in burns {
                if !self.entities[j].alive {
                    continue;
                }
                self.hurt_by(j, amount, by_stank);
                if ticks > 1 {
                    self.burns.push((j, amount, ticks - 1, by_stank));
                }
            }
        }
    }

    /// Apply `weapon`'s damage at (x, y) from `team`. Area weapons hurt every
    /// hostile within their radius; single-target weapons only `direct`.
    pub fn damage(&mut self, weapon: &str, x: f32, y: f32, direct: Option<usize>, team: Team) {
        self.damage_by(weapon, x, y, direct, team, false);
    }

    /// As `damage`, noting whether the player's supertank dealt it (for points).
    /// A single-target weapon with a tick count (acid, napalm, electric beams)
    /// does its damage once per original tick for that many ticks.
    pub fn damage_by(&mut self, weapon: &str, x: f32, y: f32, direct: Option<usize>, team: Team, by_stank: bool) {
        let from = if by_stank { self.player_tank } else { None };
        self.damage_from(weapon, x, y, direct, team, by_stank, from);
    }

    /// As `damage_by`, naming who fired (`from`), so that what it hits can
    /// turn on them.
    #[allow(clippy::too_many_arguments)]
    pub fn damage_from(&mut self, weapon: &str, x: f32, y: f32, direct: Option<usize>, team: Team, by_stank: bool, from: Option<usize>) {
        let Some(w) = balance::weapon(weapon) else { return };
        self.shake_cornices(x, y, w.radius);
        self.crack_ice(x, y, w.radius, w.damage);
        self.strike_holy(x, y, w.radius, team);
        let victims: Vec<(usize, f32)> = if w.area {
            // a blast goes off where the shot meets its target: up in the
            // air on an aircraft it was aimed at, else on the ground; its
            // reach counts height, so a small blast on the ground misses
            // what flies over it
            let h = direct.map_or(0.0, |d| self.entities[d].flight_height());
            (0..self.entities.len())
                .filter_map(|j| {
                    let e = &self.entities[j];
                    // a body's size widens the reach sideways only, so on
                    // the ground this is the reach it always was
                    let side = ((e.x - x).hypot(e.y - y) - e.radius()).max(0.0);
                    let d = side.hypot(e.flight_height() - h);
                    // all of it to what it hit, less and less further out,
                    // and to whoever stands there: friend or foe (`g1_apply_damage`)
                    let share = if Some(j) == direct { 1.0 } else { 1.0 - d / w.radius };
                    (e.is_target() && share > 0.0).then_some((j, share))
                })
                .collect()
        } else {
            direct.into_iter().filter(|&j| self.entities[j].is_target() && team.hostile(self.entities[j].team)).map(|j| (j, 1.0)).collect()
        };
        for (j, share) in victims {
            if let Some(a) = from {
                self.turn_on(j, a);
            }
            let amount = w.damage_to(&self.entities[j].kind);
            if !w.area && w.radius >= 1.0 {
                self.burns.push((j, amount, w.radius as u32, by_stank));
                self.entities[j].flash = 0.15;
            } else {
                self.hurt_by(j, amount * share, by_stank);
            }
        }
    }

    /// Somebody shot us while we were attacking something that cannot
    /// shoot back: go after them instead (`g1_map_piece_class::damage`).
    /// The kinds that go for anything (`SPECIALTARGETS`) keep at their
    /// work. Ours: once the shooter is gone, back to the order we had.
    fn turn_on(&mut self, j: usize, a: usize) {
        let (e, by) = (&self.entities[j], &self.entities[a]);
        let Order::Attack(t) = e.order else { return };
        if t == a || self.entities[t].dangerous() || e.special_targets() || !by.alive || !e.can_attack(by) {
            return;
        }
        log::debug!("{:?} {} turns from {} on {} that shot it", e.team, e.kind, self.entities[t].kind, by.kind);
        let e = &mut self.entities[j];
        e.resume.get_or_insert(e.order);
        e.order = Order::Attack(a);
        e.target = Some(a);
    }

    fn hurt_by(&mut self, j: usize, amount: f32, by_stank: bool) {
        let was_alive = self.entities[j].in_service() && self.entities[j].hp > 0.0;
        self.hurt_inner(j, amount);
        let e = &self.entities[j];
        // (only for what is `DANGEROUS`: a base is worth nothing,
        // `g1_player_piece_class::notify_damage` in `objs/stank.cpp`)
        if by_stank && was_alive && !e.in_service() && e.team.hostile(Team::Player) && e.dangerous() {
            let before = self.upgrade_level();
            let score = match e.class {
                Class::EnemyTank => balance::unit("stank").map_or(0, |s| s.cost),
                _ => e.stats().map_or(0, |s| s.cost),
            };
            self.points += score;
            let after = self.upgrade_level();
            if after > before {
                let (main, rocket, _, armor) = crate::tank::UPGRADE_LEVELS[after.min(2)];
                self.say(format!("Upgrade earned! Next supertank: {main}, {}, {armor} armor", rocket.replace('_', " ")));
            }
        }
    }

    /// Take `amount` off entity `j`, and see to its end if that was all.
    fn hurt_inner(&mut self, j: usize, amount: f32) {
        let e = &mut self.entities[j];
        if !e.in_service() {
            return;
        }
        e.hp -= amount;
        e.flash = 0.15;
        if !matches!(e.class, Class::Vehicle | Class::PlayerTank | Class::EnemyTank | Class::Plane) {
            log::debug!("{:?} {} hit for {amount:.0}, {:.0} left", e.team, e.kind, e.hp);
        }
        if e.class == Class::Tower && salvo(&e.kind).is_some() && e.hp <= 1.0 {
            (e.hp, e.target, e.spin) = (1.0, None, 0.0);
            let (team, kind, at) = (e.team, e.kind.replace('_', " "), (e.x, e.y));
            log::info!("{team:?} {kind} shut down");
            self.sound("fire/electric_tower_power_down_22khz.mp3", Some(at), 1.0);
            if team == Team::Player {
                self.radio("narrative/turret_lost_22khz.mp3");
                self.say(format!("Our {kind} has shut down"));
            } else if team.hostile(Team::Player) {
                // (it stays standing, so say that it is done with)
                self.say(if self.offers(Team::Player, "engineer") {
                    format!("Enemy {kind} knocked out: an engineer can take it")
                } else {
                    format!("Enemy {kind} knocked out")
                });
            }
            return;
        }
        if e.hp > 0.0 {
            return;
        }
        let (class, team, kind, x, y, r) = (e.class, e.team, e.kind.clone(), e.x, e.y, e.radius());
        // a relic falls where its carrier does (a supertank respawns, so
        // waiting for it to be gone would carry the relic home)
        for k in 0..self.entities.len() {
            if self.entities[k].class == Class::Relic && self.entities[k].carrier == Some(j) {
                let relic = &mut self.entities[k];
                (relic.carrier, relic.team, relic.x, relic.y) = (None, Team::Neutral, x, y);
                self.say(if team == Team::Player { "We lost the relic: it is on the ground".into() } else { format!("{} dropped the relic", team.whose().0) });
            }
        }
        if class == Class::PlayerTank {
            // the supertank respawns at the HQ while lives remain
            let e = &mut self.entities[j];
            e.hp = e.max_hp;
            // the next one does not burn on, nor do rockets after this one
            // follow it home
            self.burns.retain(|b| b.0 != j);
            for b in &mut self.bolts {
                b.target = b.target.filter(|&t| t != j);
            }
            self.blasts.push(Blast { x, y, power: 2.5, snow: false });
            self.sound("explosion/generic.mp3", Some((x, y)), 1.0);
            self.radio("narrative/supertank_lost_22khz.mp3");
            self.lives = self.lives.saturating_sub(1);
            self.lost += 1;
            // the last one gone: another, while the HQ stands and can pay
            if self.lives == 0 && self.buy_supertank() {
                log::info!("the last supertank replaced for money");
            }
            if self.lives == 0 {
                self.entities[j].alive = false;
                self.outcome = Outcome::Lost;
                self.verdict = "No supertanks left.".into();
                self.say("Supertank lost. No supertanks left.");
            } else {
                self.say(format!("Supertank lost. {} left.", self.lives));
            }
            return;
        }
        self.entities[j].alive = false;
        // (a giant is no machine to go up in flames)
        let giant = kind == "nephilim";
        self.blasts.push(Blast { x, y, power: 1.0 + r, snow: giant });
        let boom = if !giant && matches!(class, Class::Vehicle | Class::EnemyTank | Class::Plane) { "explosion/ground_vehicle.mp3" } else { "explosion/generic.mp3" };
        self.sound(boom, Some((x, y)), 1.0);
        match (class, team) {
            (Class::Hq, Team::Enemy) => self.radio("narrative/enemy_base_destroyed_22khz.mp3"),
            (Class::Hq, Team::Player) => self.radio("narrative/mission_failed_22khz.mp3"),
            (Class::Bank, Team::Player) => self.radio("narrative/bank_lost_22khz.mp3"),
            (Class::Tower, Team::Player) => self.radio("narrative/turret_lost_22khz.mp3"),
            _ => {}
        }
        log::info!("destroyed {team:?} {kind}");
        if team != Team::Player && class != Class::Prop {
            self.maybe_crate(x, y);
        }
        if class == Class::Bridge {
            self.say(if team.friendly() { "Our bridge is down" } else { "Enemy bridge destroyed" });
            return;
        }
        // whether that decides the battle is the map's rules' call (`check_rules`)
        match (class, team) {
            (Class::Hq, Team::Enemy) => self.say("Enemy base destroyed!"),
            (Class::Hq, Team::Player) => self.say("Our base has been destroyed."),
            (Class::EnemyTank, Team::Allies) => self.say("Our allies lost their supertank"),
            (Class::EnemyTank, _) => self.say("Enemy supertank destroyed!"),
            (_, Team::Enemy | Team::Rival | Team::Watchers) if class != Class::Vehicle => self.say(format!("Destroyed enemy {}", kind.replace('_', " "))),
            (_, Team::Player) if class != Class::Vehicle => self.say(format!("Lost our {}", kind.replace('_', " "))),
            _ => {}
        }
    }

    /// The player's unit nearest (x, y) within `reach`, for selection.
    pub fn player_unit_at(&self, x: f32, y: f32, reach: f32) -> Option<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.alive && e.class == Class::Vehicle && e.team == Team::Player)
            .map(|(i, e)| (i, (e.x - x).hypot(e.y - y)))
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The player's units inside a map rectangle (corners in any order).
    pub fn player_units_in(&self, a: (f32, f32), b: (f32, f32)) -> Vec<usize> {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        (0..self.entities.len())
            .filter(|&i| {
                let e = &self.entities[i];
                e.alive && e.class == Class::Vehicle && e.team == Team::Player && (x0..=x1).contains(&e.x) && (y0..=y1).contains(&e.y)
            })
            .collect()
    }

    /// The enemy nearest (x, y) within `reach`: a right-click attack target.
    /// `on_map`: pointed at on the strategy map, which hides what is in the fog.
    pub fn enemy_at(&self, x: f32, y: f32, reach: f32, on_map: bool) -> Option<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_target() && e.team.hostile(Team::Player) && if on_map { self.on_radar(e) } else { self.seen(e) })
            .map(|(i, e)| (i, (e.x - x).hypot(e.y - y) - e.radius()))
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Give the selected player units a command. Several units sent to one
    /// spot spread into a small grid around it.
    pub fn command(&mut self, selected: &[usize], cmd: Command) {
        let units: Vec<usize> = selected.iter().copied().filter(|&i| self.entities[i].alive && self.entities[i].team == Team::Player).collect();
        let side = (units.len() as f32).sqrt().ceil().max(1.0) as usize;
        for (k, &i) in units.iter().enumerate() {
            let order = match cmd {
                Command::Hold => Order::Hold,
                Command::Attack(t) => Order::Attack(t),
                Command::Move(x, y) => {
                    let (gx, gy) = ((k % side) as f32 - (side as f32 - 1.0) / 2.0, (k / side) as f32 - (side as f32 - 1.0) / 2.0);
                    Order::Move(x + gx * 1.2, y + gy * 1.2)
                }
                Command::Resume => {
                    let (x, y, team) = (self.entities[i].x, self.entities[i].y, self.entities[i].team);
                    self.entities[i].next_node = self.join_road(x, y, team, flies(&self.entities[i].kind));
                    Order::Route
                }
            };
            self.entities[i].order = order;
            self.entities[i].target = None;
            self.entities[i].resume = None;
        }
        if !units.is_empty() {
            log::info!("command {cmd:?} to {} units", units.len());
        }
    }

    /// A standing structure overlapping a vehicle of radius `r` at (x, y).
    pub fn blocks(&self, x: f32, y: f32, r: f32) -> bool {
        self.entities.iter().any(|e| {
            e.alive && (matches!(e.class, Class::Hq | Class::Garage | Class::Airbase | Class::Bank | Class::Tower) || e.kind == "rubble") && (e.x - x).hypot(e.y - y) < e.radius() + r
        })
    }

    /// The player's supertank shot something: first hostile or neutral-free
    /// target within reach of (x, y), if any.
    pub fn hit_test(&self, x: f32, y: f32, team: Team) -> Option<usize> {
        self.entities.iter().position(|e| e.is_target() && team.hostile(e.team) && (e.x - x).hypot(e.y - y) <= e.radius())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::LEVELS;

    #[test]
    fn test_level_has_two_sides() {
        let w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        for team in [Team::Player, Team::Enemy] {
            assert!(w.find(Class::Hq, team).is_some(), "{team:?} hq");
            assert!(w.find(Class::Garage, team).is_some(), "{team:?} garage");
        }
        assert!(w.player_tank.is_some());
        assert!(w.find(Class::EnemyTank, Team::Enemy).is_some());
    }

    #[test]
    fn ordered_units_drive_to_the_enemy() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        assert!(w.order(Team::Player, "peon_tank"));
        assert_eq!(w.money[0], START_MONEY - 300);
        let start = {
            w.step(1.0 / 30.0);
            let u = w.entities.iter().rposition(|e| e.class == Class::Vehicle && e.team == Team::Player).unwrap();
            (u, w.entities[u].x)
        };
        for _ in 0..30 * 20 {
            w.step(1.0 / 30.0);
        }
        let u = &w.entities[start.0];
        // peon tanks drive 0.08 cells per original tick; most of 20 s should be driving
        assert!(!u.alive || u.odometer > 10.0, "unit should drive its route: odometer {} at ({:.1},{:.1}) next {:?}", u.odometer, u.x, u.y, u.next_node);
    }
}

#[cfg(test)]
mod rules {
    use super::*;
    use crate::game::LEVELS;

    #[test]
    fn supertank_kills_earn_points_and_upgrades() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        let foe = w.find(Class::EnemyTank, Team::Enemy).unwrap();
        let (x, y) = (w.entities[foe].x, w.entities[foe].y);
        assert_eq!(w.upgrade_level(), 0);
        while w.entities[foe].alive {
            w.damage_by("b120mm", x, y, Some(foe), Team::Player, true);
        }
        // the supertank's cost (10000) is above the first threshold (1000)
        assert_eq!(w.points, 10000);
        assert_eq!(w.upgrade_level(), 1);
    }

    #[test]
    fn blasts_reach_up_only_as_far_as_their_radius() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        // far from everything else, at (5, 5) and round it
        let put = |w: &mut World, kind: &str, x: f32| {
            let mut e = Entity::shown(kind, Class::Vehicle, Team::Enemy, 10000.0);
            (e.x, e.y) = (x, 5.0);
            w.entities.push(e);
            w.entities.len() - 1
        };
        let heli = put(&mut w, "helicopter", 5.0);
        let jet = put(&mut w, "jet", 5.0);
        let tank = put(&mut w, "peon_tank", 6.0);
        let hp = |w: &World| [heli, jet, tank].map(|i| w.entities[i].hp);
        let full = hp(&w);
        // a heavy rocket (radius 2) on the ground: the helicopter at 1.5 is
        // within reach, the jet at 2.2 is not, the tank beside it is
        w.damage("heavy_rocket", 5.0, 5.0, None, Team::Player);
        let after = hp(&w);
        assert!(after[0] < full[0] && after[1] == full[1] && after[2] < full[2], "{after:?}");
        // a guided missile (radius 1.5) bursting on the helicopter: the jet
        // 0.7 higher is in the blast, the tank 1.5 below and a cell away is not
        let before = hp(&w);
        w.damage("guided_missile", 5.0, 5.0, Some(heli), Team::Player);
        let after = hp(&w);
        assert!(after[0] < before[0] && after[1] < before[1] && after[2] == before[2], "{after:?}");
        // a nuke (radius 4) reaches them all
        let before = hp(&w);
        w.damage("nuke_missile", 5.0, 5.0, None, Team::Player);
        let after = hp(&w);
        assert!((0..3).all(|k| after[k] < before[k]), "{after:?}");
    }

    #[test]
    fn weapons_hit_the_ground_or_the_air_as_their_flags_say() {
        let unit = |kind: &str, team| Entity::shown(kind, Class::Vehicle, team, 100.0);
        let tank = unit("peon_tank", Team::Enemy);
        let heli = unit("helicopter", Team::Enemy);
        let supertank = Entity::shown("stank", Class::PlayerTank, Team::Player, 100.0);
        // jets fight aircraft only; cobras, electric cars and bombers the ground only
        assert!(unit("jet", Team::Player).can_attack(&heli) && !unit("jet", Team::Player).can_attack(&tank));
        for kind in ["cobra_tank", "electric_car", "bomber"] {
            assert!(unit(kind, Team::Player).can_attack(&tank) && !unit(kind, Team::Player).can_attack(&heli), "{kind}");
        }
        for kind in ["rocket_tank", "tank_buster", "helicopter", "peon_tank"] {
            assert!(unit(kind, Team::Player).can_attack(&tank) && unit(kind, Team::Player).can_attack(&heli), "{kind}");
        }
        let turret = Entity::shown("turret", Class::Tower, Team::Player, 200.0);
        assert!(turret.can_attack(&heli) && turret.can_attack(&Entity::shown("moneyplane", Class::Plane, Team::Enemy, 50.0)));
        // the base launcher keeps to supertanks
        let launcher = Entity::shown("base_launcher", Class::Tower, Team::Enemy, 1000.0);
        assert!(launcher.can_attack(&supertank) && !launcher.can_attack(&unit("peon_tank", Team::Player)));
        // and nothing turns on its own side
        assert!(!unit("jet", Team::Enemy).can_attack(&heli));
    }

    #[test]
    fn move_then_hold_and_resume() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        w.order(Team::Player, "peon_tank");
        w.step(1.0 / 30.0);
        let u = w.entities.iter().rposition(|e| e.kind == "peon_tank" && e.team == Team::Player).unwrap();
        let (x, y) = (w.entities[u].x - 3.0, w.entities[u].y);
        w.command(&[u], Command::Move(x, y));
        for _ in 0..30 * 10 {
            w.step(1.0 / 30.0);
        }
        let e = &w.entities[u];
        assert_eq!(e.order, Order::Hold, "arrived and holding");
        assert!((e.x - x).hypot(e.y - y) < 0.6, "at ({:.1},{:.1})", e.x, e.y);
        let parked = (e.x, e.y);
        for _ in 0..30 * 3 {
            w.step(1.0 / 30.0);
        }
        assert_eq!((w.entities[u].x, w.entities[u].y), parked, "holding means not moving");
        w.command(&[u], Command::Resume);
        assert_eq!(w.entities[u].order, Order::Route);
        assert!(w.entities[u].next_node.is_some());
    }

    #[test]
    fn attack_order_chases_and_hits_its_target() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        let foe = w.entities.iter().position(|e| e.class == Class::Tower && e.team == Team::Enemy).unwrap();
        // a peon tank placed 8 cells from the tower, out of its 3-cell gun range
        w.order(Team::Player, "peon_tank");
        w.step(1.0 / 30.0);
        let u = w.entities.iter().rposition(|e| e.kind == "peon_tank" && e.team == Team::Player).unwrap();
        w.entities[u].x = w.entities[foe].x - 8.0;
        w.entities[u].y = w.entities[foe].y;
        let hp = w.entities[foe].hp;
        w.command(&[u], Command::Attack(foe));
        for _ in 0..30 * 20 {
            w.step(1.0 / 30.0);
        }
        assert!(!w.entities[u].alive || w.entities[foe].hp < hp, "the tower should have taken fire");
    }

    #[test]
    fn a_unit_at_a_building_turns_on_whoever_shoots_it() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        let garage = w.entities.iter().position(|e| e.class == Class::Garage && e.team == Team::Enemy).unwrap();
        w.order(Team::Player, "peon_tank");
        w.order(Team::Player, "engineer");
        for _ in 0..30 * 30 {
            if w.entities.iter().any(|e| e.kind == "engineer" && e.team == Team::Player) {
                break;
            }
            w.step(1.0 / 30.0);
        }
        let ours = |w: &World, kind: &str| w.entities.iter().rposition(|e| e.kind == kind && e.team == Team::Player).unwrap();
        let (u, eng) = (ours(&w, "peon_tank"), ours(&w, "engineer"));
        w.command(&[u, eng], Command::Attack(garage));
        let foe = w.entities.iter().position(|e| e.class == Class::Vehicle && e.team == Team::Enemy && e.alive).unwrap_or_else(|| {
            w.order(Team::Enemy, "peon_tank");
            for _ in 0..30 * 30 {
                w.step(1.0 / 30.0);
            }
            w.entities.iter().rposition(|e| e.kind == "peon_tank" && e.team == Team::Enemy).unwrap()
        });
        // the enemy tank's bullets hit both of ours
        w.damage_from("chain_gun", w.entities[u].x, w.entities[u].y, Some(u), Team::Enemy, false, Some(foe));
        w.damage_from("chain_gun", w.entities[eng].x, w.entities[eng].y, Some(eng), Team::Enemy, false, Some(foe));
        assert_eq!(w.entities[u].order, Order::Attack(foe), "the tank turns on its attacker");
        // an engineer goes for anything (SPECIALTARGETS): it keeps at its work
        assert_eq!(w.entities[eng].order, Order::Attack(garage));
        // shot again while already after the attacker: nothing changes
        w.damage_from("chain_gun", w.entities[u].x, w.entities[u].y, Some(u), Team::Enemy, false, Some(foe));
        assert_eq!(w.entities[u].resume, Some(Order::Attack(garage)));
        // with the attacker gone it goes back to the garage (every enemy
        // vehicle taken away, so no other shot turns it again meanwhile;
        // this level is won once the enemy has no units, so not here)
        w.rules.win.clear();
        for e in w.entities.iter_mut().filter(|e| e.team == Team::Enemy && matches!(e.class, Class::Vehicle | Class::EnemyTank)) {
            e.alive = false;
        }
        w.step(1.0 / 30.0);
        assert_eq!(w.entities[u].order, Order::Attack(garage), "after {}", w.entities[match w.entities[u].order { Order::Attack(t) => t, _ => u }].kind);
        assert_eq!(w.entities[u].resume, None);
        // a unit after something dangerous does not turn
        let tower = w.entities.iter().position(|e| e.class == Class::Tower && e.team == Team::Enemy).unwrap();
        w.command(&[u], Command::Attack(tower));
        let other = w.entities.iter().rposition(|e| e.class == Class::Tower && e.team == Team::Enemy && e.alive && e.kind != "base_launcher").unwrap();
        assert_ne!(other, tower);
        w.damage_from("chain_gun", w.entities[u].x, w.entities[u].y, Some(u), Team::Enemy, false, Some(other));
        assert_eq!(w.entities[u].order, Order::Attack(tower));
    }

    #[test]
    fn orders_for_a_lost_factory_are_refunded() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        assert!(w.order(Team::Player, "peon_tank"));
        assert!(w.order(Team::Player, "peon_tank"));
        w.step(1.0 / 30.0); // first one deploys
        let g = w.find(Class::Garage, Team::Player).unwrap();
        w.entities[g].alive = false;
        for _ in 0..30 * 2 {
            w.step(1.0 / 30.0);
        }
        assert_eq!(w.money[0], START_MONEY - 300);
    }

    /// A river across a small map, one bridge spot on the road over it.
    fn river_map() -> World {
        river_map_with("")
    }

    fn river_map_with(header: &str) -> World {
        let mut tiles = String::new();
        for y in 0..30 {
            tiles.push_str(&(if y == 15 { "w" } else { "g" }).repeat(12));
            tiles.push('\n');
        }
        let heights = format!("{}\n", "05".repeat(13)).repeat(31);
        let mut objects = String::from("mainbasepad 1 6 28 0 4000\ngarage 1 3 27 0 1000\nmainbasepad 2 6 2 0 4000\n");
        // nodes 3..=8 run north from the garage; node 6 sits on the river
        for (k, y) in [26.5f32, 21.5, 18.5, 15.5, 12.5, 6.5].iter().enumerate() {
            let n = 3 + k;
            let a = if k < 5 { format!(" A:{}", n + 1) } else { String::new() };
            let bridge = if n == 6 { " bridge" } else { "" };
            objects.push_str(&format!("path_object 1 6.5 {y} 0 100{a}{bridge}\n"));
        }
        let q = "'''";
        let text = format!(
            "name = 'river'\nwidth = 12\nheight = 30\n{header}build = ['peon_tank', 'bridger']\nlegend = {q}\ng 0 grassfull\nw 6 egyptwater1\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n"
        );
        World::from_level(&crate::cmap::parse(&text).unwrap().0)
    }

    #[test]
    fn relics_are_carried_home_and_dropped_where_the_carrier_dies() {
        let tiles = format!("{}\n", "g".repeat(30)).repeat(30);
        let heights = format!("{}\n", "05".repeat(31)).repeat(31);
        let q = "'''";
        let objects = "mainbasepad 1 5 25 0 4000\nmainbasepad 2 25 5 0 4000\nrelic 0 15 15 0 100\n";
        let text = format!(
            "name = 'relic'\nwidth = 30\nheight = 30\nnight = true\nwin = ['reach 1 relic 5 25 3 1']\nlegend = {q}\ng 0 grassfull\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n"
        );
        let mut w = World::from_level(&crate::cmap::parse(&text).unwrap().0);
        let relic = w.entities.iter().position(|e| e.class == Class::Relic).unwrap();
        assert!(!w.entities[relic].is_target(), "a relic cannot be shot");
        let unit = |w: &mut World, team: Team, x: f32, y: f32| {
            // unarmed: nothing shoots
            let mut e = Entity::shown("bridger", Class::Vehicle, team, 50.0);
            (e.x, e.y, e.order) = (x, y, Order::Route);
            w.entities.push(e);
            w.entities.len() - 1
        };
        let theirs = unit(&mut w, Team::Enemy, 15.0, 22.0);
        assert!(!w.seen(&w.entities[theirs]), "at night, nothing of ours near it");
        let ours = unit(&mut w, Team::Player, 15.0, 22.0);
        assert!(w.seen(&w.entities[theirs]));
        w.entities[theirs].alive = false;
        w.step(1.0 / 30.0);
        assert_eq!(w.entities[ours].order, Order::Move(15.0, 15.0), "a route unit nearby goes for it");
        for _ in 0..(15 * 30) {
            w.step(1.0 / 30.0);
            if w.entities[relic].carrier.is_some() {
                break;
            }
        }
        assert_eq!((w.entities[relic].carrier, w.entities[relic].team), (Some(ours), Team::Player));
        assert_eq!(w.entities[ours].order, Order::Home(5.0, 25.0), "and takes it home");
        for _ in 0..(3 * 30) {
            w.step(1.0 / 30.0);
        }
        let at = (w.entities[ours].x, w.entities[ours].y);
        w.hurt_inner(ours, 1000.0);
        assert_eq!((w.entities[relic].carrier, w.entities[relic].team), (None, Team::Neutral));
        assert_eq!((w.entities[relic].x, w.entities[relic].y), at, "dropped where the carrier died");
        // a fresh carrier brings it in: the map is won
        let again = unit(&mut w, Team::Player, at.0, at.1);
        for _ in 0..(40 * 30) {
            w.step(1.0 / 30.0);
        }
        assert_eq!(w.entities[relic].carrier, Some(again));
        assert_eq!(w.outcome, Outcome::Won);
    }

    #[test]
    fn a_shot_near_a_cornice_sends_an_avalanche_downhill() {
        let tiles = format!("{}\n", "g".repeat(30)).repeat(30);
        let heights = format!("{}\n", "05".repeat(31)).repeat(31);
        let q = "'''";
        // the cornice at (15, 5) slides south (heading pi/2)
        let objects = "mainbasepad 1 5 28 0 4000\nmainbasepad 2 25 2 0 4000\ncornice 0 15 5 1.5708 100\n";
        let text = format!(
            "name = 'snow'\nwidth = 30\nheight = 30\nlegend = {q}\ng 0 grassfull\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n"
        );
        let mut w = World::from_level(&crate::cmap::parse(&text).unwrap().0);
        let unit = |w: &mut World, team: Team, x: f32, y: f32| {
            let mut e = Entity::shown("bridger", Class::Vehicle, team, 50.0);
            (e.x, e.y, e.order) = (x, y, Order::Hold);
            w.entities.push(e);
            w.entities.len() - 1
        };
        let below = unit(&mut w, Team::Enemy, 15.0, 12.0);
        let beside = unit(&mut w, Team::Player, 22.0, 12.0);
        w.damage("b120mm", 25.0, 25.0, None, Team::Player);
        assert!(w.avalanches.is_empty(), "a shot far off does nothing");
        w.damage("b120mm", 15.5, 5.5, None, Team::Player);
        assert_eq!(w.avalanches.len(), 1);
        for _ in 0..(4 * 30) {
            w.step(1.0 / 30.0);
        }
        assert!(w.avalanches.is_empty(), "it runs out");
        assert!(!w.entities[below].alive, "what is below it is swept away");
        assert!(w.entities[beside].alive, "what is beside it is not");
    }

    #[test]
    fn lava_burns_and_volcanoes_throw_bombs() {
        let mut tiles = String::new();
        for y in 0..30 {
            tiles.push_str(&(if y == 10 { "L" } else { "g" }).repeat(12));
            tiles.push('\n');
        }
        let heights = format!("{}\n", "05".repeat(13)).repeat(31);
        let q = "'''";
        let objects = "mainbasepad 1 6 28 0 4000\nmainbasepad 2 6 2 0 4000\nvolcano 0 6 20 0 100\n";
        let text = format!(
            "name = 'lava'\nwidth = 12\nheight = 30\nlegend = {q}\ng 0 grassfull\nL 2 lavafull\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n"
        );
        let mut w = World::from_level(&crate::cmap::parse(&text).unwrap().0);
        assert!(w.lava_at(3.5, 10.5) && !w.lava_at(3.5, 11.5));
        assert_eq!(w.volcanoes.len(), 1, "the volcano is no entity, only a crater");
        let mut e = Entity::shown("bridger", Class::Vehicle, Team::Player, 50.0);
        (e.x, e.y, e.order) = (3.5, 10.5, Order::Hold);
        w.entities.push(e);
        let burnt = w.entities.len() - 1;
        let mut landed = Vec::new();
        for _ in 0..(20 * 30) {
            w.step(1.0 / 30.0);
            landed.extend(w.bolts.iter().filter(|b| b.weapon == "lava_bomb").map(|b| b.to));
        }
        assert!(!w.entities[burnt].alive, "50 health lasts five seconds in lava");
        assert!(!landed.is_empty() && landed.iter().all(|&(x, y)| (x - 6.0).hypot(y - 20.0) <= VOLCANO_RANGE + 0.01));
    }

    /// A 12x30 map of sea ice with an HQ at each end, `extra` in its header.
    fn ice_map(extra: &str, objects: &str) -> World {
        let tiles = format!("{}\n", "i".repeat(12)).repeat(30);
        let heights = format!("{}\n", "05".repeat(13)).repeat(31);
        let q = "'''";
        let objects = format!("mainbasepad 1 6 28 0 4000\nmainbasepad 2 6 2 0 4000\n{objects}");
        let text = format!(
            "name = 'ice'\nwidth = 12\nheight = 30\n{extra}legend = {q}\ni 0 snow-mud_icepatch\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n"
        );
        World::from_level(&crate::cmap::parse(&text).unwrap().0)
    }

    #[test]
    fn sea_ice_cracks_and_breaks_under_fire() {
        let mut w = ice_map("", "");
        let mut e = Entity::shown("peon_tank", Class::Vehicle, Team::Enemy, 300.0);
        (e.x, e.y, e.order) = (6.5, 15.5, Order::Hold);
        w.entities.push(e);
        let peon = w.entities.len() - 1;
        // tank guns hardly mark it
        w.damage_by("b120mm", 6.5, 15.5, None, Team::Player, false);
        assert!(w.ice_hits.iter().all(|&(_, left)| left > 0.9) && !w.broken_ice(6.5, 15.5));
        // a supergun shell goes through, and the peon tank with it
        w.damage_by("super_mortar", 6.5, 15.5, None, Team::Player, false);
        assert!(w.broken_ice(6.5, 15.5) && w.broken_ice(8.5, 15.5) && !w.broken_ice(6.5, 20.5));
        assert!(!w.entities[peon].alive, "drowned");
        assert!(!w.ground_free(6.5, 15.5), "open water stops what drives");
        assert!(w.ice_hits.iter().any(|&(i, left)| i == 15 * 12 + 6 && left == 0.0), "the renderers hear of it");
        assert!(w.water_ahead(6.5, 18.2, 6.5, 10.0) && !w.water_ahead(6.5, 18.2, 6.5, 26.0));
    }

    #[test]
    fn nephilim_wake_together_and_stamp_on_everyone() {
        let mut w = ice_map("", "nephilim 6 6 10 0 0\nnephilim 6 9 6 0 0\nnephilim 6 1 1 0 0\nreindeer 4 3 20 0 100\n");
        w.ai_timer = [f32::MAX; 5];
        let giants: Vec<usize> = (0..w.entities.len()).filter(|&i| w.entities[i].kind == "nephilim").collect();
        assert!(giants.iter().all(|&g| w.entities[g].asleep && !w.entities[g].is_target() && w.entities[g].max_hp == NEPHILIM_HEALTH));
        w.step(1.0 / 30.0);
        assert!(giants.iter().all(|&g| w.entities[g].asleep), "nothing near yet");
        let mut e = Entity::shown("peon_tank", Class::Vehicle, Team::Enemy, 300.0);
        (e.x, e.y, e.order) = (6.5, 16.5, Order::Hold);
        w.entities.push(e);
        let peon = w.entities.len() - 1;
        w.step(1.0 / 30.0);
        // the first wakes, and stirs the one within reach of it, not the far one
        assert!(!w.entities[giants[0]].asleep && !w.entities[giants[1]].asleep && w.entities[giants[2]].asleep);
        let deer = w.entities.iter().position(|e| e.kind == "reindeer").unwrap();
        let start = (w.entities[deer].x, w.entities[deer].y);
        assert!(w.entities[giants[0]].pose.up < 0.1 && w.entities[giants[2]].pose == Pose::default(), "only starting to climb out");
        let mut most = Pose::UP;
        most.up = 0.0;
        let mut gallop = 0.0f32;
        for _ in 0..(20 * 30) {
            w.step(1.0 / 30.0);
            let p = w.entities[giants[0]].pose;
            gallop = gallop.max(w.entities[deer].pose.stride);
            most = Pose { up: most.up.max(p.up), stride: most.stride.max(p.stride), stamp: most.stamp.max(p.stamp), ..Pose::UP };
        }
        assert_eq!(most, Pose { up: 1.0, stride: 1.0, stamp: 1.0, ..Pose::UP }, "it rose, walked and stamped");
        assert!(!w.entities[peon].alive, "stamped on");
        assert!(w.entities[giants[0]].alive, "and the giant does not drown in the ice it breaks");
        assert!(w.ice.iter().any(|&s| s < 0.0), "a giant's foot goes through the ice");
        // killed, it falls where it stands and stays down
        let g = giants[0];
        w.blasts.clear();
        w.hurt_by(g, 9999.0, false);
        let at = (w.entities[g].x, w.entities[g].y);
        w.step(1.0 / 30.0);
        assert!(!w.entities[g].alive && (0.01..0.1).contains(&w.entities[g].pose.down));
        w.ice.fill(9999.0);
        for _ in 0..90 {
            w.step(1.0 / 30.0);
        }
        assert_eq!((w.entities[g].pose.down, w.entities[g].x, w.entities[g].y), (1.0, at.0, at.1));
        // and goes under when the ice does
        w.ice.fill(-1.0);
        for _ in 0..100 {
            w.step(1.0 / 30.0);
        }
        assert_eq!(w.entities[g].pose.down, 2.0);
        let (x, y) = (w.entities[deer].x, w.entities[deer].y);
        assert!((x - start.0).hypot(y - start.1) > 0.5, "the reindeer ran");
        assert!(gallop == 1.0, "at a gallop");
    }

    #[test]
    fn a_carrier_is_an_airbase_and_a_battleship_a_gun() {
        let w = ice_map("", "aircraftcarrier 1 3 25 0 4000\nbattleship 2 9 4 0 0\n");
        assert!(w.offers(Team::Player, "helicopter") && !w.offers(Team::Enemy, "helicopter"));
        let ship = w.entities.iter().find(|e| e.kind == "battleship").unwrap();
        assert_eq!((ship.class, ship.weapon(), ship.max_hp), (Class::Tower, Some("b120mm"), 500.0));
    }

    #[test]
    fn a_road_with_a_hole_in_the_ice_is_closed_and_units_take_another() {
        let roads = "path_object 1 6 24 0 100 A:4,5\npath_object 1 1.5 14 0 100 A:6\npath_object 1 9.5 14 0 100 A:6\npath_object 1 6 5 0 100\n";
        let mut w = ice_map("", &format!("peon_tank 1 6 25 0 0\n{roads}"));
        w.ai_timer = [f32::MAX; 5];
        let peon = w.entities.iter().position(|e| e.kind == "peon_tank").unwrap();
        // the west road's ice breaks under a supergun shell
        w.damage_by("super_mortar", 2.5, 15.0, None, Team::Enemy, false);
        assert!(w.broken_ice(2.5, 17.5) && !w.broken_ice(7.0, 20.0));
        for _ in 0..(50 * 30) {
            w.step(1.0 / 30.0);
        }
        let e = &w.entities[peon];
        assert!(e.alive && e.y < 12.0, "back to the fork and round by the east road: at ({:.1},{:.1})", e.x, e.y);
    }

    #[test]
    fn holy_sites_count_the_shots_that_land_on_them() {
        let mut w = ice_map("lose = ['harm 1 2', 'no mainbasepad 1']\n", "jerustemple1 4 6 15 0 100\n");
        assert_eq!(w.holy_limit(), Some(2));
        w.damage_by("b120mm", 9.0, 15.0, None, Team::Player, true);
        assert_eq!(w.holy_hits[0], 0, "a miss by three cells");
        w.damage_by("b120mm", 6.4, 15.2, None, Team::Player, true);
        w.damage_by("guided_missile", 6.0, 16.5, None, Team::Enemy, false);
        assert_eq!((w.holy_hits[0], w.holy_hits[Team::Enemy.index()]), (1, 1));
        assert!(w.entities.iter().any(|e| e.kind == "jerustemple1" && e.alive), "nothing destroys it");
        w.damage_by("b120mm", 6.0, 14.8, None, Team::Player, true);
        w.step(1.0 / 30.0);
        assert_eq!(w.outcome, Outcome::Lost);
        assert_eq!(w.verdict, "We fired on the holy places.");
    }

    #[test]
    fn our_units_hold_fire_on_what_stands_by_a_holy_place() {
        let mut w = ice_map("", "jerustemple1 4 6 15 0 100\npeon_tank 1 6 19.5 0 0\npeon_tank 2 6.5 16.0 0 0\n");
        w.ai_timer = [f32::MAX; 5];
        for e in w.entities.iter_mut().filter(|e| e.kind == "peon_tank") {
            e.order = Order::Hold;
        }
        let theirs = w.entities.iter().position(|e| e.kind == "peon_tank" && e.team == Team::Enemy).unwrap();
        for _ in 0..(5 * 30) {
            w.step(1.0 / 30.0);
        }
        assert_eq!(w.entities[theirs].hp, w.entities[theirs].max_hp, "not shot at, standing at the temple");
        assert_eq!(w.holy_hits[0], 0);
        w.entities[theirs].y = 21.5;
        for _ in 0..(5 * 30) {
            w.step(1.0 / 30.0);
        }
        assert!(w.entities[theirs].hp < w.entities[theirs].max_hp, "away from it, fair game");
    }

    #[test]
    fn rubble_stops_the_road_until_an_engineer_clears_it() {
        let roads = "path_object 1 6 24 0 100 A:5\npath_object 1 6 5 0 100\n";
        let mut w = ice_map("", &format!("peon_tank 1 6 25 0 0\nrubble 4 6 15 0 100\n{roads}"));
        w.ai_timer = [f32::MAX; 5];
        let peon = w.entities.iter().position(|e| e.kind == "peon_tank").unwrap();
        for _ in 0..(20 * 30) {
            w.step(1.0 / 30.0);
        }
        assert!(w.entities[peon].y > 15.5, "waits short of the rubble: at {:.1}", w.entities[peon].y);
        assert!(w.blocks(6.0, 15.0, 0.6) && !w.ground_free(6.0, 15.0), "and nothing drives through it");
        let mut eng = Entity::shown("engineer", Class::Vehicle, Team::Player, 300.0);
        (eng.x, eng.y, eng.order) = (6.0, 13.8, Order::Hold);
        w.entities.push(eng);
        w.step(1.0 / 30.0);
        assert!(!w.entities.iter().any(|e| e.kind == "rubble" && e.alive), "an engineer clears it");
        for _ in 0..(20 * 30) {
            w.step(1.0 / 30.0);
        }
        assert!(w.entities[peon].y < 12.0, "on down the road");
    }

    #[test]
    fn nephilim_come_up_out_of_the_keyhole_while_it_stands() {
        let mut w = ice_map("", "keyhole 6 6 6 0 0\n");
        w.ai_timer = [f32::MAX; 5];
        let k = w.entities.iter().position(|e| e.kind == "keyhole").unwrap();
        assert_eq!((w.entities[k].class, w.entities[k].max_hp, w.entities[k].dangerous()), (Class::Tower, KEYHOLE_HEALTH, false));
        let giants = |w: &World| w.entities.iter().filter(|e| e.kind == "nephilim" && e.alive).count();
        for _ in 0..((KEYHOLE_EVERY as usize + 1) * 30) {
            w.step(1.0 / 30.0);
        }
        assert_eq!(giants(&w), 1);
        w.entities[k].alive = false;
        for e in w.entities.iter_mut().filter(|e| e.kind == "nephilim") {
            e.alive = false;
        }
        for _ in 0..((KEYHOLE_EVERY as usize + 1) * 30) {
            w.step(1.0 / 30.0);
        }
        assert_eq!(giants(&w), 0, "closed, nothing more comes up");
    }

    #[test]
    fn fog_lifts_round_our_side_and_hides_theirs() {
        let mut w = ice_map("", "peon_tank 2 6 14 0 300\npeon_tank 7 6 24 0 300\n");
        w.ai_timer = [f32::MAX; 5];
        let theirs = w.entities.iter().position(|e| e.team == Team::Enemy && e.kind == "peon_tank").unwrap();
        let allied = w.entities.iter().position(|e| e.team == Team::Allies).unwrap();
        for e in &mut w.entities {
            e.order = Order::Hold;
        }
        w.step(1.0 / 30.0);
        assert!(!w.fogged(6.5, 27.5), "round our HQ");
        assert!(!w.fogged(6.5, 22.0), "round the allies' tank");
        assert!(w.fogged(6.5, 2.5) && w.fogged(6.5, 14.5));
        assert!(!w.on_radar(&w.entities[theirs]) && w.on_radar(&w.entities[allied]));
        // the allies are ours to see and not to shoot
        assert!(!w.entities[allied].can_attack(&Entity::shown("peon_tank", Class::Vehicle, Team::Player, 1.0)));
        assert!(w.entities[allied].can_attack(&w.entities[theirs]));
        w.entities[allied].y = 17.0;
        w.fog_clock = 0.0;
        w.step(1.0 / 30.0);
        assert!(!w.fogged(6.5, 14.5) && w.on_radar(&w.entities[theirs]), "seen once something of ours comes near");
    }

    #[test]
    fn holding_a_site_runs_its_clock() {
        let mut w = river_map_with("win = ['hold 1 6 22 3 10']\n");
        let tick = |w: &mut World, secs: f32| {
            for _ in 0..(secs * 30.0) as usize {
                w.step(1.0 / 30.0);
            }
        };
        let unit = |w: &mut World, team: Team, x: f32, y: f32| {
            let mut e = Entity::shown("peon_tank", Class::Vehicle, team, 50.0);
            (e.x, e.y, e.order) = (x, y, Order::Hold);
            // unarmed for the test: nothing shoots
            e.kind = "bridger".into();
            w.entities.push(e);
            w.entities.len() - 1
        };
        tick(&mut w, 2.0);
        assert_eq!(w.sites()[0].5, 0.0, "nobody on the site");
        let ours = unit(&mut w, Team::Player, 6.0, 21.0);
        tick(&mut w, 4.0);
        assert!((w.sites()[0].5 - 4.0).abs() < 0.2);
        // both there: paused
        let theirs = unit(&mut w, Team::Enemy, 7.0, 23.0);
        tick(&mut w, 3.0);
        assert!((w.sites()[0].5 - 4.0).abs() < 0.2);
        // only theirs: back to zero
        w.entities[ours].alive = false;
        tick(&mut w, 1.0);
        assert_eq!(w.sites()[0].5, 0.0);
        w.entities[theirs].alive = false;
        unit(&mut w, Team::Player, 6.0, 22.0);
        tick(&mut w, 9.0);
        assert_eq!(w.outcome, Outcome::Playing);
        tick(&mut w, 1.5);
        assert_eq!(w.outcome, Outcome::Won);
        assert_eq!(w.verdict, "We held the site.");
    }

    #[test]
    fn the_rival_army_fights_both_sides() {
        assert!(Team::Rival.hostile(Team::Enemy) && Team::Rival.hostile(Team::Player) && Team::Enemy.hostile(Team::Rival));
        assert!(!Team::Rival.hostile(Team::Rival) && !Team::Rival.hostile(Team::Neutral));
        assert_eq!(Team::from_player(5), Team::Rival);
        assert_eq!(Team::from_player(6), Team::Watchers);
        for t in [Team::Player, Team::Enemy, Team::Rival] {
            assert!(Team::Watchers.hostile(t) && t.hostile(Team::Watchers));
        }
        assert_eq!(Team::from_player(3), Team::Scenery, "the original levels' scenery stays scenery");
        let mut w = river_map();
        for (team, x) in [(Team::Enemy, 4.0), (Team::Rival, 7.0)] {
            let mut e = Entity::shown("peon_tank", Class::Vehicle, team, 50.0);
            (e.x, e.y, e.order) = (x, 8.0, Order::Hold);
            w.entities.push(e);
        }
        for _ in 0..30 * 30 {
            w.step(1.0 / 30.0);
        }
        let alive = |t: Team| w.entities.iter().any(|e| e.alive && e.team == t && e.kind == "peon_tank");
        assert!(!(alive(Team::Enemy) && alive(Team::Rival)), "the two armies fought it out");
    }

    #[test]
    fn engineers_take_pads_and_pads_raise_turrets() {
        let mut w = river_map_with("win = ['own takeover_pad 1']\n");
        let mut pad = Entity::shown("takeover_pad", Class::Pad, Team::Neutral, 100.0);
        (pad.x, pad.y) = (3.0, 22.0);
        w.entities.push(pad);
        let pad = w.entities.len() - 1;
        let engineer = |w: &mut World, team: Team| {
            let mut e = Entity::shown("engineer", Class::Vehicle, team, 30.0);
            (e.x, e.y, e.order) = (3.0, 23.5, Order::Hold);
            w.entities.push(e);
            w.entities.len() - 1
        };
        // the rules are read at the start: a fresh world sees the pad
        w.rules = crate::rules::Rules::parse(&["own takeover_pad 1".into()], &[]).unwrap();
        assert!(!w.entities[pad].is_target(), "a pad cannot be shot");
        let ours = engineer(&mut w, Team::Player);
        w.step(1.0 / 30.0);
        assert!(!w.entities[ours].alive && w.entities[pad].team == Team::Player);
        let turret = w.pad_turret(pad).expect("a turret goes up on the pad");
        assert_eq!(w.entities[turret].team, Team::Player);
        assert_eq!(w.outcome, Outcome::Won);
        assert_eq!(w.verdict, "We have taken the takeover pad.");
        // while the turret stands nobody takes the pad; once it falls they can
        w.outcome = Outcome::Playing;
        w.rules = crate::rules::Rules { win: vec![], lose: vec![] };
        let theirs = engineer(&mut w, Team::Enemy);
        w.entities[theirs].kind = "engineer".into();
        w.entities[turret].hp = 1e9;
        w.step(1.0 / 30.0);
        assert_eq!(w.entities[pad].team, Team::Player);
        w.entities[turret].alive = false;
        w.entities[theirs].alive = true;
        (w.entities[theirs].x, w.entities[theirs].y) = (3.0, 23.5);
        w.step(1.0 / 30.0);
        assert_eq!(w.entities[pad].team, Team::Enemy);
        assert_eq!(w.entities[w.pad_turret(pad).unwrap()].team, Team::Enemy);
    }

    #[test]
    fn a_pad_hands_over_what_is_tied_to_it() {
        let tiles = format!("{}\n", "g".repeat(30)).repeat(30);
        let heights = format!("{}\n", "05".repeat(31)).repeat(31);
        let q = "'''";
        // line 2 is a path node, which becomes no entity: the links name
        // object lines, and must still find the turret and the tower
        let objects = "mainbasepad 1 5 25 0 4000\nmainbasepad 2 25 5 0 4000\npath_object 1 5 20 0 100\ntakeover_pad 0 15 15 0 100 T:4,5\nturret 2 18 12 0 200\ntower_electric 2 12 18 0 600\nturret 2 20 20 0 200\n";
        let text = format!("name = 'pads'\nwidth = 30\nheight = 30\nlegend = {q}\ng 0 grassfull\n{q}\ntiles = {q}\n{tiles}{q}\nheights = {q}\n{heights}{q}\nobjects = {q}\n{objects}{q}\n");
        let level = crate::cmap::parse(&text).unwrap().0;
        assert_eq!(level.objects[3].takeover, vec![4, 5]);
        let out = crate::cmap::export(&level, "pads", None, crate::terrain::tile_name_for).unwrap();
        assert!(out.contains("takeover_pad 0 15 15 0 100 T:4,5"), "{out}");
        let mut w = World::from_level(&level);
        w.ai_timer = [f32::MAX; 5];
        let at = |w: &World, kind: &str, x: f32| w.entities.iter().position(|e| e.kind == kind && e.x == x).unwrap();
        let (gun, tower, other) = (at(&w, "turret", 18.0), at(&w, "tower_electric", 12.0), at(&w, "turret", 20.0));
        let mut e = Entity::shown("engineer", Class::Vehicle, Team::Player, 30.0);
        (e.x, e.y, e.order) = (15.0, 16.0, Order::Hold);
        w.entities.push(e);
        w.step(1.0 / 30.0);
        assert_eq!(w.entities[at(&w, "takeover_pad", 15.0)].team, Team::Player);
        assert_eq!((w.entities[gun].team, w.entities[tower].team), (Team::Player, Team::Player), "the tied guns go over");
        assert_eq!(w.entities[other].team, Team::Enemy, "an untied one stays");
    }

    #[test]
    fn bridgers_span_gaps_and_units_wait_for_them() {
        let mut w = river_map();
        let spot = w.nodes.iter().position(|n| n.bridge_spot).unwrap();
        assert!(w.gap(spot) && !w.on_bridge(6.5, 15.5));
        assert!(!w.can_build("rocket_tank") && !w.order(Team::Player, "rocket_tank"));
        assert!(w.order(Team::Player, "peon_tank"));
        for _ in 0..30 * 60 {
            w.step(1.0 / 30.0);
        }
        let peon = w.entities.iter().position(|e| e.kind == "peon_tank").unwrap();
        assert!(w.entities[peon].y > 15.5 + GAP_WAIT - 0.1, "the peon waits south of the river, at {}", w.entities[peon].y);
        // ordered straight across, it stops at the water
        w.command(&[peon], Command::Move(6.5, 10.0));
        for _ in 0..30 * 20 {
            w.step(1.0 / 30.0);
        }
        assert!(w.entities[peon].y > 15.0, "no driving through the river");
        w.command(&[peon], Command::Resume);
        assert!(w.order(Team::Player, "bridger"));
        for _ in 0..30 * 60 {
            w.step(1.0 / 30.0);
        }
        let bridge = w.entities.iter().position(|e| e.class == Class::Bridge).expect("the bridger lays itself");
        assert!(!w.gap(spot) && w.on_bridge(6.5, 15.5) && w.on_bridge(6.5, 16.0));
        assert!(w.entities[peon].y < 15.0, "the peon crosses once the bridge is down");
        // shot away, the gap opens again
        w.hurt_inner(bridge, 1000.0);
        assert!(w.gap(spot) && !w.on_bridge(6.5, 15.5));
    }

    #[test]
    fn helicopters_fly_the_air_route() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        assert!(w.order(Team::Player, "helicopter"));
        w.step(1.0 / 30.0);
        let h = w.entities.iter().rposition(|e| e.kind == "helicopter" && e.team == Team::Player).unwrap();
        let airbase = w.find(Class::Airbase, Team::Player).unwrap();
        assert!((w.entities[h].x - w.entities[airbase].x).abs() < 0.1, "starts at the airbase");
        for _ in 0..30 * 15 {
            w.step(1.0 / 30.0);
        }
        // 0.16 cells per tick: 15 s is about 24 cells of route
        assert!(!w.entities[h].alive || w.entities[h].odometer > 15.0, "flew {}", w.entities[h].odometer);
    }

    #[test]
    fn money_planes_fly_crates_home() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        let planes = w.entities.iter().filter(|e| e.class == Class::Plane && e.team == Team::Player).count();
        assert!(planes > 0, "the level places money planes at the banks");
        w.step(1.0 / 30.0);
        assert_eq!(w.money[0], START_MONEY, "no money before the first crate is home");
        for _ in 0..30 * 60 {
            w.step(1.0 / 30.0);
        }
        assert!(w.money[0] >= START_MONEY + BANK_CRATE, "a crate should have been flown home: {}", w.money[0]);
    }

    #[test]
    fn acid_burns_over_forty_ticks() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        w.ai_timer = [f32::MAX; 5];
        let tower = w.entities.iter().position(|e| e.class == Class::Tower && e.team == Team::Enemy).unwrap();
        let (x, y, hp) = (w.entities[tower].x, w.entities[tower].y, w.entities[tower].hp);
        w.damage_by("acid", x, y, Some(tower), Team::Player, true);
        assert_eq!(w.entities[tower].hp, hp, "acid does nothing up front");
        for _ in 0..30 * 5 {
            w.step(1.0 / 30.0);
        }
        // 2 per tick for 40 ticks; other units may chip in, so at least 80
        assert!(hp - w.entities[tower].hp >= 80.0 - 1e-3, "burned {}", hp - w.entities[tower].hp);
    }
}

#[cfg(test)]
mod sim {
    use super::*;
    use crate::game::LEVELS;

    /// `cargo test --release battle_report -- --ignored --nocapture`: twelve minutes
    /// of both garages building, printed as a report. A balance probe, not a check.
    #[test]
    #[ignore]
    fn battle_report() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        let dt = 1.0 / 30.0;
        for tick in 0..30 * 720 {
            if tick % (30 * 6) == 0 {
                let kind = BUILDABLE[(tick / (30 * 6)) % 4];
                w.order(Team::Player, kind);
            }
            w.step(dt);
            if tick % (30 * 60) == 0 {
                let count = |t: Team| w.entities.iter().filter(|e| e.alive && e.class == Class::Vehicle && e.team == t).count();
                let front = |t: Team| w.entities.iter().filter(|e| e.alive && e.class == Class::Vehicle && e.team == t).map(|e| e.x).fold(f32::NAN, f32::max);
                println!(
                    "t={:3}s money {:?} units P{} E{} furthest player x {:.0} enemy x {:.0} outcome {:?}",
                    tick / 30,
                    w.money,
                    count(Team::Player),
                    count(Team::Enemy),
                    front(Team::Player),
                    w.entities.iter().filter(|e| e.alive && e.class == Class::Vehicle && e.team == Team::Enemy).map(|e| e.x).fold(f32::NAN, f32::min),
                    w.outcome
                );
            }
        }
        for team in [Team::Player, Team::Enemy] {
            let hq = w.entities.iter().find(|e| e.class == Class::Hq && e.team == team).unwrap();
            println!("{team:?} hq hp {} alive {}", hq.hp, hq.alive);
        }
        for (t, m) in &w.messages {
            println!("{t:6.1} {m}");
        }
        let dead: Vec<String> = w.entities.iter().filter(|e| !e.alive && e.class != Class::Vehicle).map(|e| format!("{:?} {}", e.team, e.kind)).collect();
        println!("structures destroyed: {dead:?}");
    }

    fn mission(n: usize) -> World {
        World::from_level(&crate::cmap::parse(crate::campaign::MISSIONS[n - 1].map).unwrap().0)
    }

    fn put(w: &mut World, kind: &str, team: Team, x: f32, y: f32) -> usize {
        let mut e = Entity::shown(kind, Class::Vehicle, team, 100.0);
        (e.x, e.y, e.order) = (x, y, Order::Hold);
        w.entities.push(e);
        w.entities.len() - 1
    }

    #[test]
    fn engineers_leave_an_allys_buildings_and_the_keyhole_alone() {
        let mut w = mission(30);
        let bank = w.entities.iter().position(|e| e.class == Class::Bank && e.team == Team::Allies).unwrap();
        let (x, y) = (w.entities[bank].x, w.entities[bank].y);
        let man = put(&mut w, "engineer", Team::Player, x + 1.0, y);
        w.step(1.0 / 30.0);
        assert!(w.entities[bank].team == Team::Allies && w.entities[man].alive);
        // the last mission is won by destroying the keyhole, not by a clerk
        let mut w = mission(40);
        let k = w.entities.iter().position(|e| e.kind == "keyhole").unwrap();
        let (x, y) = (w.entities[k].x, w.entities[k].y);
        put(&mut w, "engineer", Team::Player, x + 1.5, y);
        w.step(1.0 / 30.0);
        assert!(w.entities[k].team == Team::Watchers && w.outcome == Outcome::Playing);
    }

    #[test]
    fn a_base_earns_the_supertank_nothing() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        for class in [Class::Garage, Class::Bank, Class::Airbase] {
            if let Some(i) = w.find(class, Team::Enemy) {
                w.hurt_by(i, 1e6, true);
                assert!(!w.entities[i].alive);
            }
        }
        assert_eq!((w.points, w.upgrade_level()), (0, 0));
        let i = put(&mut w, "peon_tank", Team::Enemy, 50.0, 50.0);
        w.hurt_by(i, 1e6, true);
        assert!(w.points > 0);
    }

    #[test]
    fn a_new_supertank_does_not_burn_nor_draw_the_rockets_meant_for_the_last() {
        let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        let me = w.player_tank.unwrap();
        w.burns.push((me, 40.0, 20, false));
        w.bolts.push(Bolt { target: Some(me), speed: 1.0, weapon: "guided_missile", ..Bolt::shown(0.0, 0.0) });
        w.hurt_by(me, 1e6, false);
        assert_eq!(w.lives, START_LIVES - 1);
        assert!(w.burns.is_empty() && w.bolts[0].target.is_none());
    }

    #[test]
    fn nothing_on_the_ground_joins_an_air_route() {
        for n in [15, 17] {
            let w = mission(n);
            assert!(w.nodes.iter().any(|m| m.air), "mission {n} has an air route");
            for y in 0..w.blocked.len() / w.width {
                for x in 0..w.width {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    if w.ground_free(x, y) {
                        assert!(w.join_road(x, y, Team::Player, false).is_none_or(|n| !w.nodes[n].air));
                    }
                }
            }
        }
    }

    #[test]
    fn a_repairer_stays_put_and_mends() {
        let mut w = mission(23);
        let r = w.entities.iter().position(|e| e.kind == "repairer" && e.team == Team::Player).unwrap();
        let (x, y) = (w.entities[r].x, w.entities[r].y);
        let i = put(&mut w, "peon_tank", Team::Player, x + 1.5, y);
        w.entities[i].hp = 40.0;
        for _ in 0..90 {
            w.step(1.0 / 30.0);
        }
        assert_eq!((w.entities[r].x, w.entities[r].y), (x, y));
        assert!((60.0..=75.0).contains(&w.entities[i].hp), "{}", w.entities[i].hp);
    }

    #[test]
    fn the_strategy_map_gives_no_target_it_does_not_show() {
        let w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
        let hq = &w.entities[w.find(Class::Hq, Team::Enemy).unwrap()];
        assert!(w.fogged(hq.x, hq.y));
        assert!(w.enemy_at(hq.x, hq.y, 1.0, true).is_none() && w.enemy_at(hq.x, hq.y, 1.0, false).is_some());
    }

    /// Roads run over open ground, but for gaps meant for bridgers, rubble
    /// and a clipped corner; the original's own river on Piraeus apart.
    #[test]
    fn roads_do_not_cross_rock_or_water() {
        for m in crate::campaign::MISSIONS.iter().filter(|m| m.number != 15) {
            let w = mission(m.number as usize);
            for a in w.nodes.iter().filter(|n| !n.air) {
                for t in ARMIES {
                    for b in a.links(t).iter().map(|&b| &w.nodes[b]).filter(|b| !b.air) {
                        let d = (b.x - a.x).hypot(b.y - a.y);
                        let steps = (d / 0.1).ceil() as usize;
                        let off = (0..=steps)
                            .filter(|&k| {
                                let t = k as f32 / steps.max(1) as f32;
                                let (x, y) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                                !w.ground_free(x, y) && !w.rubble_at(x, y, 0.5) && !w.nodes.iter().any(|g| g.bridge_spot && (g.x - x).hypot(g.y - y) < 1.5)
                            })
                            .count() as f32
                            * 0.1;
                        assert!(off < 1.5, "{}: {t:?} ({}, {}) to ({}, {}): {off:.1} cells", m.title, a.x, a.y, b.x, b.y);
                    }
                }
            }
        }
    }
}
