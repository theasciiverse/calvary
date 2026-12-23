//! What towers, tank busters, units on the road and the computer's supertank
//! do, checked against the original's own numbers.

use super::*;
use crate::game::LEVELS;

const DT: f32 = 1.0 / 30.0;

/// The test level with nothing on it that fights, and no win rules.
fn empty() -> World {
    let mut w = World::from_level(&Level::parse(LEVELS[0].data).unwrap());
    for e in &mut w.entities {
        if e.class != Class::PlayerTank {
            e.alive = false;
        }
    }
    let p = w.player_tank.unwrap();
    (w.entities[p].x, w.entities[p].y) = (2.0, 2.0);
    w.rules.win.clear();
    w.rules.lose.clear();
    w
}

fn put(w: &mut World, kind: &str, class: Class, team: Team, x: f32, y: f32) -> usize {
    let hp = balance::unit(kind).map_or(100.0, |s| s.health as f32);
    let mut e = Entity::shown(kind, class, team, hp);
    (e.x, e.y, e.home, e.order) = (x, y, (x, y), Order::Hold);
    w.entities.push(e);
    w.entities.len() - 1
}

/// Damage a `kind` of tower does in `secs` to something that cannot die.
fn damage_by_tower(kind: &str, secs: f32) -> f32 {
    let mut w = empty();
    put(&mut w, kind, Class::Tower, Team::Enemy, 50.0, 50.0);
    let t = put(&mut w, "bridger", Class::Vehicle, Team::Player, 53.0, 50.0);
    w.entities[t].hp = 1e6;
    for _ in 0..(secs * 30.0) as usize {
        w.step(DT);
    }
    1e6 - w.entities[t].hp
}

#[test]
fn towers_hit_as_hard_as_the_originals() {
    // twenty bolts of 10 in two seconds, then 2.5 to load, after 4 to spin up
    assert_eq!(damage_by_tower("tower_electric", 3.9), 0.0);
    let e = damage_by_tower("tower_electric", 4.0 + 45.0);
    assert!((1800.0..=2200.0).contains(&e), "{e}");
    // six missiles of 50 every three seconds
    let m = damage_by_tower("tower_missile", 45.0);
    assert!((4000.0..=4800.0).contains(&m), "{m}");
}

#[test]
fn a_tower_shuts_down_and_works_again_for_whoever_takes_it() {
    let mut w = empty();
    let t = put(&mut w, "tower_missile", Class::Tower, Team::Enemy, 50.0, 50.0);
    w.hurt_by(t, 5000.0, false);
    assert!(w.entities[t].shut_down() && w.entities[t].alive && !w.entities[t].is_target());
    assert!(crate::rules::Cond::parse("no tower_missile 2").unwrap().holds(&w));
    w.hurt_by(t, 5000.0, false);
    assert!(w.entities[t].alive);
    let e = put(&mut w, "engineer", Class::Vehicle, Team::Player, 51.0, 50.0);
    assert!(w.try_capture(e));
    let t = &w.entities[t];
    assert!(t.team == Team::Player && t.hp == t.max_hp && t.in_service());
}

#[test]
fn a_tank_buster_has_one_rocket() {
    let mut w = empty();
    let b = put(&mut w, "tank_buster", Class::Vehicle, Team::Player, 50.0, 50.0);
    let t = put(&mut w, "tower_missile", Class::Tower, Team::Enemy, 60.0, 50.0);
    w.entities[t].hp = 1e6;
    let mut fired = 0;
    let mut was = 0;
    for _ in 0..30 * 8 {
        w.step(DT);
        let now = w.bolts.iter().filter(|b| b.weapon == "buster_rocket").count();
        fired += now.saturating_sub(was);
        was = now;
    }
    assert_eq!(fired, 1);
    assert!(!w.entities[b].alive);
    assert_eq!(1e6 - w.entities[t].hp, 1000.0);
}

#[test]
fn turrets_cobras_and_superguns_mend_themselves() {
    for (kind, class, a_second) in [("turret", Class::Tower, 10.0), ("supergun", Class::Tower, 20.0), ("cobra_tank", Class::Vehicle, 10.0), ("peon_tank", Class::Vehicle, 0.0), ("tower_missile", Class::Tower, 0.0)] {
        let mut w = empty();
        let i = put(&mut w, kind, class, Team::Enemy, 50.0, 50.0);
        let full = w.entities[i].max_hp;
        w.entities[i].hp = full - 45.0;
        for _ in 0..60 {
            w.step(DT);
        }
        assert!((w.entities[i].hp - (full - 45.0 + 2.0 * a_second)).abs() < 0.5, "{kind} {}", w.entities[i].hp);
        for _ in 0..90 {
            w.step(DT);
        }
        assert!(w.entities[i].hp <= full, "{kind}");
    }
}

#[test]
fn units_on_the_road_drive_on_as_they_fire() {
    let mut w = empty();
    let n = (0..w.nodes.len()).find(|&n| !w.nodes[n].links_a.is_empty() && !w.gap(n)).unwrap();
    let to = w.nodes[n].links_a[0];
    let ((x, y), (tx, ty)) = ((w.nodes[n].x, w.nodes[n].y), (w.nodes[to].x, w.nodes[to].y));
    let d = (tx - x).hypot(ty - y);
    let (dx, dy) = ((tx - x) / d, (ty - y) / d);
    let u = put(&mut w, "peon_tank", Class::Vehicle, Team::Player, x, y);
    (w.entities[u].order, w.entities[u].next_node, w.entities[u].heading) = (Order::Route, Some(to), dy.atan2(dx));
    // a tower beside the road does not stop it
    let t = put(&mut w, "supergun", Class::Tower, Team::Enemy, x - dy * 2.5, y + dx * 2.5);
    w.entities[t].cooldown = 1e6;
    for _ in 0..30 {
        w.step(DT);
    }
    let went = (w.entities[u].x - x).hypot(w.entities[u].y - y);
    assert!(went > 0.6, "{went}");
    assert!(w.entities[t].hp < w.entities[t].max_hp || !w.bolts.is_empty());
    // an enemy vehicle on the road ahead does
    let me = (w.entities[u].x, w.entities[u].y);
    let e = put(&mut w, "bridger", Class::Vehicle, Team::Enemy, me.0 + dx * 1.5, me.1 + dy * 1.5);
    w.entities[e].hp = 1e6;
    for _ in 0..30 {
        w.step(DT);
    }
    let went = (w.entities[u].x - me.0).hypot(w.entities[u].y - me.1);
    assert!(went < 0.1, "{went}");
}

#[test]
fn the_computers_supertank_roams_and_keeps_to_open_ground() {
    let level = Level::parse(LEVELS[0].data).unwrap();
    let mut w = World::from_level(&level);
    let i = w.entities.iter().position(|e| e.class == Class::EnemyTank).unwrap();
    for e in &mut w.entities {
        if e.team == Team::Player && e.class != Class::PlayerTank {
            e.alive = false;
        }
    }
    let p = w.player_tank.unwrap();
    w.entities[p].alive = false;
    w.rules.lose.clear();
    w.rules.win.clear();
    let from = (w.entities[i].x, w.entities[i].y);
    let mut far: f32 = 0.0;
    for _ in 0..30 * 120 {
        w.step(DT);
        let e = &w.entities[i];
        assert!(w.ground_free(e.x, e.y) || e.odometer < 3.0, "({}, {})", e.x, e.y);
        far = far.max((e.x - from.0).hypot(e.y - from.1));
    }
    assert!(far > 15.0, "{far}");
}

#[test]
fn a_supertank_meets_another_with_a_rocket_first() {
    let mut w = empty();
    let i = put(&mut w, "stank", Class::EnemyTank, Team::Enemy, 50.0, 50.0);
    w.entities[i].order = Order::Route;
    let p = w.player_tank.unwrap();
    (w.entities[p].x, w.entities[p].y) = (57.0, 50.0);
    let mut fired = Vec::new();
    for _ in 0..30 * 15 {
        w.step(DT);
        for b in w.bolts.iter().filter(|b| b.shooter == Some(i)) {
            if !fired.contains(&b.weapon) {
                fired.push(b.weapon);
            }
        }
    }
    assert_eq!(fired.first(), Some(&"heavy_rocket"));
    assert!(fired.contains(&"b120mm"), "{fired:?}");
}

#[test]
fn one_in_eight_leaves_a_crate_and_ours_never() {
    let mut w = empty();
    let (x, y) = (0..150 * 100).map(|c| ((c % 100) as f32 + 0.5, (c / 100) as f32 + 0.5)).find(|&(x, y)| x > 20.0 && y > 20.0 && w.ground_free(x, y)).unwrap();
    for k in 0..800 {
        let team = if k % 2 == 0 { Team::Enemy } else { Team::Player };
        let i = put(&mut w, "peon_tank", Class::Vehicle, team, x, y);
        let before = w.crates.len();
        w.hurt_by(i, 1000.0, false);
        assert!(team == Team::Enemy || w.crates.len() == before);
    }
    let n = w.crates.len();
    assert!((30..=72).contains(&n), "{n}");
    // what nobody has room for stays, and all of it is gone in 20 seconds
    assert!(w.take_crate(x, y, |_| false).is_none());
    assert!(w.take_crate(x, y, |c| c == Cargo::Money).is_some());
    for _ in 0..30 * 20 + 2 {
        w.step(DT);
    }
    assert!(w.crates.is_empty());
}

#[test]
fn banks_fill_for_whoever_takes_them_and_send_a_plane() {
    let mut w = empty();
    put(&mut w, "mainbasepad", Class::Hq, Team::Player, 40.0, 50.0);
    let b = put(&mut w, "bank", Class::Bank, Team::Neutral, 50.0, 50.0);
    w.entities[b].planes = 1;
    for _ in 0..30 * 120 {
        w.step(DT);
    }
    // one at the start and one every 50 seconds, and nobody to fly them
    assert_eq!(w.entities[b].crates, 3);
    let planes = |w: &World| w.entities.iter().filter(|e| e.alive && e.class == Class::Plane).count();
    assert_eq!(planes(&w), 0);
    let e = put(&mut w, "engineer", Class::Vehicle, Team::Player, 50.0, 51.5);
    assert!(w.try_capture(e));
    let money = w.money[0];
    let mut most = 0;
    for _ in 0..30 * 40 {
        let before = w.money[0];
        w.step(DT);
        most = most.max(w.money[0] - before);
    }
    assert_eq!(planes(&w), 1);
    // a crate a trip: the three, and the one filled at 150 s
    assert_eq!(most, 2000);
    assert_eq!(w.money[0], money + 8000);
}

#[test]
fn supertanks_in_reserve_and_for_money() {
    let mut w = empty();
    let hq = put(&mut w, "mainbasepad", Class::Hq, Team::Player, 40.0, 50.0);
    let p = w.player_tank.unwrap();
    w.money[0] = 25000;
    assert_eq!(w.lives, 4);
    assert!(w.order(Team::Player, "stank") && w.order(Team::Player, "stank"));
    assert_eq!((w.lives, w.money[0]), (6, 5000));
    w.money[0] = 10000;
    // five in reserve is the most
    assert!(!w.order(Team::Player, "stank"));
    for left in (1..6).rev() {
        w.hurt_by(p, 1e6, false);
        assert_eq!((w.lives, w.outcome), (left, Outcome::Playing));
    }
    // the last one gone, the HQ pays for another, once
    w.hurt_by(p, 1e6, false);
    assert_eq!((w.lives, w.money[0], w.outcome), (1, 0, Outcome::Playing));
    w.hurt_by(p, 1e6, false);
    assert_eq!(w.outcome, Outcome::Lost);
    assert_eq!(w.deaths(), 7);
    let _ = hq;

    // the computer's: three for nothing, then for money
    let mut w = empty();
    put(&mut w, "mainbasepad", Class::Hq, Team::Enemy, 60.0, 50.0);
    let t = put(&mut w, "stank", Class::EnemyTank, Team::Enemy, 60.0, 52.0);
    w.money[1] = 9999;
    for k in 0..4 {
        w.entities[t].alive = false;
        assert_eq!(w.resurrect_enemy_tank(Team::Enemy), k < 3);
    }
    w.money[1] = 10000;
    assert!(w.resurrect_enemy_tank(Team::Enemy) && w.money[1] == 0);
}

#[test]
fn blasts_fade_outwards_and_hit_friend_and_foe() {
    let mut w = empty();
    let near = put(&mut w, "bridger", Class::Vehicle, Team::Enemy, 50.0, 50.0);
    let far = put(&mut w, "bridger", Class::Vehicle, Team::Player, 51.25, 50.0);
    for i in [near, far] {
        w.entities[i].hp = 5000.0;
    }
    // a guided missile: 50, over 1.5 cells
    w.damage("guided_missile", 50.0, 50.0, Some(near), Team::Player);
    assert_eq!(w.entities[near].hp, 4950.0);
    let took = 5000.0 - w.entities[far].hp;
    assert!((took - 25.0).abs() < 0.5, "{took}");
}

#[test]
fn guns_come_round_before_they_fire() {
    for (kind, class, secs) in [("supergun", Class::Tower, 20.0), ("rocket_tank", Class::Vehicle, 1.4), ("peon_tank", Class::Vehicle, 0.6)] {
        let mut w = empty();
        put(&mut w, kind, class, Team::Enemy, 50.0, 50.0);
        // behind it, a hundred and some degrees round
        let t = put(&mut w, "bridger", Class::Vehicle, Team::Player, 47.5, 51.0);
        w.entities[t].hp = 1e6;
        let mut first = None;
        for k in 0..30 * 40 {
            w.step(DT);
            if first.is_none() && !w.bolts.is_empty() {
                first = Some(k as f32 * DT);
            }
        }
        let first = first.unwrap();
        assert!(first > secs && first < secs * 2.0 + 0.8, "{kind} {first}");
    }
}

#[test]
fn piraeus_has_the_original_river_crossing() {
    use crate::level::Level;
    let w = World::from_level(&Level::parse(crate::game::LEVELS[0].data).unwrap());
    let gaps: Vec<usize> = (0..w.nodes.len()).filter(|&n| w.gap(n)).collect();
    assert_eq!(gaps.len(), 8);
    assert!(gaps.iter().all(|&n| w.nodes[n].y == 101.5 && (47.5..=54.5).contains(&w.nodes[n].x)));
    // no column of the computer's turns onto it while it is open elsewhere
    for n in 0..w.nodes.len() {
        let links = w.nodes[n].links(Team::Enemy);
        if links.len() > 1 && links.iter().any(|&l| !w.leads_to_gap(l, Team::Enemy)) {
            assert!(!w.leads_to_gap(w.next_after(n, Team::Enemy).unwrap(), Team::Enemy));
        }
    }
}
