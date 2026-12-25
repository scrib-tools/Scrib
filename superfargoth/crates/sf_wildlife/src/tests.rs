//! A made-up world with made-up animals.

use glam::DVec2;

use crate::herd::{Body, Herd, Land, Manner, Strike, Who};
use crate::kinds::WildlifeFile;
use crate::losses::Losses;
use crate::mind::{Act, Minds};
use crate::place::{Habitat, Home, SQUARE_M, Spot, herds_by_hand, herds_in, square_of};

const FILE: &str = r#"
format = 1
[[kind]]
name = "tuft_ox"
mind = "grazer"
tags = ["grazer"]
fears = ["person", "hunter"]
herds_per_km2 = 6
herd = [4, 9]
classes = ["grassland"]
hat_slope_deg = [0, 0, 15, 25]
awake = [5, 21]
walk_mps = 1.2
run_mps = 7
notice_m = 30
safe_m = 70
roam_m = 80
leash_m = 200
spread_m = 6
thirst_h = 6
climb_deg = 35
health = 40
look = { height_m = 1.4, length_m = 2, color = [0.3, 0.2, 0.1] }
[[kind]]
name = "dusk_cat"
mind = "hunter"
tags = ["hunter"]
hunts = ["grazer"]
herds_per_km2 = 2
herd = [1, 3]
awake = [20, 6]
walk_mps = 1.5
run_mps = 8
notice_m = 40
safe_m = 60
roam_m = 100
leash_m = 150
spread_m = 4
thirst_h = 10
climb_deg = 45
health = 30
hunger_h = 5
bite = { damage = 25, reach_m = 1.5, every_s = 1, flees_below = 0.3 }
look = { height_m = 0.8, length_m = 1.5, color = [0.5, 0.4, 0.2] }
[[kind]]
name = "crag_bull"
mind = "grazer"
tags = ["grazer"]
guards = ["person"]
guard_m = 12
herd = [2, 5]
awake = [0, 0]
walk_mps = 1
run_mps = 8
notice_m = 20
safe_m = 35
roam_m = 30
leash_m = 60
spread_m = 5
thirst_h = 9
climb_deg = 35
health = 100
bite = { damage = 30, reach_m = 2, every_s = 2, flees_below = 0.4 }
look = { height_m = 2, length_m = 3, color = [0.2, 0.2, 0.2] }
[[herd]]
kind = "tuft_ox"
at = [0, 0]
count = 5
"#;

/// Grass west of x = 0, desert east of it; a lake over x > 60; flat but for a cliff at z = -40.
struct Made;

impl Habitat for Made {
    fn spot(&self, at: DVec2) -> Option<Spot> {
        let class = if at.x < 0.0 { "grassland" } else { "desert" };
        Some(Spot { class: Some(class.into()), ..Spot::default() })
    }
}

impl Land for Made {
    fn height(&self, at: DVec2) -> Option<f64> {
        Some(if at.y < -40.0 { 30.0 } else { 0.0 })
    }
    fn wet(&self, at: DVec2) -> bool {
        at.x > 60.0
    }
    fn water_near(&self, at: DVec2, within: f64) -> Option<DVec2> {
        (60.0 - at.x < within).then_some(DVec2::new(59.0, at.y))
    }
}

fn file() -> WildlifeFile {
    WildlifeFile::parse(FILE).unwrap()
}

fn all(f: &WildlifeFile, seed: u64) -> Vec<Home> {
    (-6..6).flat_map(|x| (-6..6).map(move |z| (x, z))).flat_map(|s| herds_in(f, seed, &Made, s)).collect()
}

/// `seconds` of a herd's life at `hour`, 20 steps a second, looked at after each.
fn live(herd: &mut Herd, f: &WildlifeFile, seconds: u32, hour: f64, others: &[Body<'_>], mut look: impl FnMut(&Herd)) -> Vec<Strike> {
    let minds = Minds::shipped().unwrap();
    let mut strikes = Vec::new();
    for _ in 0..seconds * 20 {
        herd.step(0.05, 0.0, hour, &f.kinds[herd.home.kind], &minds, &Manner::default(), others, &Made, &mut strikes);
        look(herd);
    }
    strikes
}

const SOMEBODY: Who = Who::Other(1);

fn tag(t: &str) -> [String; 1] {
    [t.to_owned()]
}

fn bulls(f: &WildlifeFile) -> Herd {
    let mut herd = Herd::new(Home { id: 5, kind: 2, at: DVec2::ZERO, count: 3 }, &f.kinds[2], &Made);
    live(&mut herd, f, 1, 12.0, &[], |_| {});
    herd
}

fn oxen(f: &WildlifeFile) -> Herd {
    Herd::new(herds_by_hand(f).remove(0), &f.kinds[0], &Made)
}

#[test]
fn herds_live_where_the_climate_suits_them_and_are_the_same_each_time() {
    let f = file();
    let homes = all(&f, 7);
    assert_eq!(homes, all(&f, 7));
    assert_ne!(homes, all(&f, 8));
    let oxen: Vec<_> = homes.iter().filter(|h| h.kind == 0).collect();
    assert!(!oxen.is_empty() && oxen.iter().all(|h| h.at.x < 0.0 && (4..=9).contains(&h.count)));
    assert!(homes.iter().any(|h| h.kind == 1 && h.at.x > 0.0), "a kind that names no class lives anywhere");
    let h = &homes[0];
    assert!(herds_in(&f, 7, &Made, square_of(h.at)).contains(h), "a herd belongs to the square of its home ({SQUARE_M} m)");
}

#[test]
fn another_kind_in_the_file_moves_nobody() {
    let f = file();
    let mut fewer = f.clone();
    fewer.kinds.remove(0);
    let cats: Vec<_> = all(&f, 7).into_iter().filter(|h| h.kind == 1).map(|h| h.id).collect();
    assert!(!cats.is_empty());
    assert_eq!(cats, all(&fewer, 7).iter().map(|h| h.id).collect::<Vec<_>>());
}

#[test]
fn a_herd_wanders_by_day_and_stays_dry_and_off_the_cliff() {
    let f = file();
    let mut herd = oxen(&f);
    let mut far = 0.0_f64;
    live(&mut herd, &f, 600, 12.0, &[], |h| {
        far = far.max(h.middle().length());
        assert!(h.members.iter().all(|m| !Made.wet(m.at) && m.at.y > -40.0), "{:?}", h.members);
    });
    assert!((10.0..100.0).contains(&far), "went {far} m");
}

#[test]
fn it_sleeps_at_night_and_drinks_when_thirsty() {
    let f = file();
    let mut herd = oxen(&f);
    live(&mut herd, &f, 20, 23.0, &[], |h| assert_eq!(h.act, Act::Rest));
    // Seven hours at once: thirsty, whatever it drank before.
    let minds = Minds::shipped().unwrap();
    herd.step(0.05, 7.0, 12.0, &f.kinds[0], &minds, &Manner::default(), &[], &Made, &mut Vec::new());
    let (mut nearest, mut acts) = (f64::INFINITY, Vec::new());
    live(&mut herd, &f, 240, 12.0, &[], |h| {
        nearest = nearest.min(59.0 - h.middle().x);
        if acts.last() != Some(&h.act) {
            acts.push(h.act);
        }
    });
    assert!(nearest < 10.0, "came to {nearest} m from the bank");
    assert!(acts.contains(&Act::Drink) && acts.last() == Some(&Act::Wander), "{acts:?}");
}

#[test]
fn it_flees_from_what_it_fears_until_it_is_safe() {
    let f = file();
    let mut herd = oxen(&f);
    let tags = tag("person");
    let person = [Body { who: SOMEBODY, at: DVec2::new(10.0, 5.0), tags: &tags }];
    let (mut fled, mut safest, mut then) = (false, 0.0_f64, f64::INFINITY);
    live(&mut herd, &f, 120, 12.0, &person, |h| {
        let near = h.members.iter().map(|m| m.at.distance(person[0].at)).fold(f64::INFINITY, f64::min);
        fled |= h.act == Act::Flee;
        safest = safest.max(near);
        if safest >= 70.0 {
            then = then.min(near);
        }
    });
    // Safe, it goes home again, and turns round as soon as it sees the person once more (notice_m 30).
    assert!(fled && safest >= 70.0 && then > 24.0, "fled {fled}, got {safest} m away, then came as near as {then} m");
}

#[test]
fn a_hunter_chases_by_night_but_not_far_from_home() {
    let f = file();
    let home = Home { id: 3, kind: 1, at: DVec2::new(-50.0, 0.0), count: 1 };
    let tags = tag("grazer");
    let prey = |x: f64| [Body { who: SOMEBODY, at: DVec2::new(x, 0.0), tags: &tags }];
    let mut cat = Herd::new(home, &f.kinds[1], &Made);
    let mut nearest = f64::INFINITY;
    live(&mut cat, &f, 10, 22.0, &prey(-75.0), |h| nearest = nearest.min(h.middle().distance(DVec2::new(-75.0, 0.0))));
    assert_eq!(cat.act, Act::Chase);
    assert!(nearest < 6.0, "{nearest} m");
    cat.members[0].at = DVec2::new(-200.0, 0.0);
    live(&mut cat, &f, 2, 22.0, &prey(-215.0), |_| {});
    assert_eq!(cat.act, Act::Wander);
}

#[test]
fn a_file_that_cannot_work_says_why() {
    let says = |from: &str, to: &str| match WildlifeFile::parse(&FILE.replacen(from, to, 1)) {
        Ok(f) => Minds::shipped().unwrap().check(&f).unwrap_err().to_string(),
        Err(e) => e.to_string(),
    };
    assert!(says("\"grazer\"", "\"poet\"").contains("no mind \"poet\""));
    assert!(says("safe_m = 70", "safe_m = 20").contains("tuft_ox: safe_m"));
    assert!(says("kind = \"tuft_ox\"", "kind = \"yeti\"").contains("yeti"));
    assert!(says("guard_m = 12", "guard_m = 90").contains("crag_bull: guard_m"));
    assert!(says("health = 40", "health = 40\nhunts = [\"hunter\"]").contains("no bite"));
    assert!(says("hat_slope_deg = [0, 0, 15, 25]", "hat_slope_deg = [0, 30, 15, 25]").contains("hat"));
}

#[test]
fn members_set_out_one_after_the_other_but_flee_at_once() {
    let f = file();
    let mut herd = oxen(&f);
    let walking = |h: &Herd| h.members.iter().filter(|m| m.speed > 0.0).count();
    let mut some = false;
    live(&mut herd, &f, 30, 12.0, &[], |h| some |= (1..h.members.len()).contains(&walking(h)));
    assert!(some, "they set out as one");
    let tags = tag("person");
    let person = [Body { who: SOMEBODY, at: herd.middle() + DVec2::new(8.0, 0.0), tags: &tags }];
    live(&mut herd, &f, 1, 12.0, &person, |_| {});
    assert_eq!((herd.act, walking(&herd)), (Act::Flee, herd.members.len()));
}

#[test]
fn a_big_one_warns_first_then_one_of_them_charges_and_warns_anew() {
    let f = file();
    let mut herd = bulls(&f);
    let tags = tag("person");
    let person = [Body { who: SOMEBODY, at: herd.middle() + DVec2::new(9.0, 0.0), tags: &tags }];
    let mut acts = Vec::new();
    let struck = live(&mut herd, &f, 3, 12.0, &person, |h| acts.push(h.act));
    assert!(struck.is_empty() && acts.iter().skip(20).all(|a| *a == Act::Warn), "warned: {acts:?}");
    let facing = |m: &crate::herd::Member| {
        let to = (person[0].at - m.at).normalize();
        DVec2::new(-m.yaw.sin(), -m.yaw.cos()).dot(to)
    };
    assert!(herd.members.iter().all(|m| facing(m) > 0.95 && m.speed <= 0.0), "they stand and look at them");
    let mut most = 0;
    let mut after = Vec::new();
    let struck = live(&mut herd, &f, 5, 12.0, &person, |h| {
        most = most.max(h.members.iter().filter(|m| m.speed > 0.0).count());
        after.push(h.act);
    });
    assert_eq!((struck.len(), most), (1, 1), "one charges and strikes once");
    assert_eq!((struck[0].on, struck[0].damage), (SOMEBODY, 30.0));
    assert!(after.contains(&Act::Charge) && after.last() == Some(&Act::Warn), "whoever stays is warned anew");
}

#[test]
fn whoever_goes_when_warned_is_left_alone() {
    let f = file();
    let mut herd = bulls(&f);
    let tags = tag("person");
    let at = |x: f64| [Body { who: SOMEBODY, at: DVec2::new(x, 0.0), tags: &tags }];
    let near = herd.members.iter().map(|m| m.at.x).fold(f64::NEG_INFINITY, f64::max) + 9.0;
    assert!(live(&mut herd, &f, 3, 12.0, &at(near), |_| {}).is_empty());
    assert_eq!(herd.act, Act::Warn);
    assert!(live(&mut herd, &f, 20, 12.0, &at(near + 15.0), |h| assert_ne!(h.act, Act::Charge)).is_empty());
    assert_eq!(herd.act, Act::Wander, "calm again");
}

#[test]
fn struck_it_fights_back_until_it_is_badly_hurt_and_a_shy_one_only_runs() {
    let f = file();
    let manner = Manner::default();
    let tags = tag("stranger");
    let mut herd = bulls(&f);
    let by = [Body { who: SOMEBODY, at: herd.middle() + DVec2::new(14.0, 0.0), tags: &tags }];
    assert!(!herd.hurt(0, 20.0, Some(SOMEBODY), &f.kinds[2], &manner));
    live(&mut herd, &f, 1, 12.0, &by, |h| assert_eq!(h.act, Act::Charge));
    assert!(!herd.hurt(0, 50.0, Some(SOMEBODY), &f.kinds[2], &manner));
    live(&mut herd, &f, 1, 12.0, &by, |h| assert_eq!(h.act, Act::Flee));
    assert!(herd.hurt(0, 50.0, Some(SOMEBODY), &f.kinds[2], &manner), "dead");
    assert!(!herd.hurt(0, 50.0, Some(SOMEBODY), &f.kinds[2], &manner), "once");
    let lies = herd.members[0].at;
    live(&mut herd, &f, 5, 12.0, &by, |h| assert_eq!(h.members[0].at, lies));

    let mut shy = oxen(&f);
    shy.hurt(0, 1.0, Some(SOMEBODY), &f.kinds[0], &manner);
    let by = [Body { who: SOMEBODY, at: shy.middle() + DVec2::new(20.0, 0.0), tags: &tags }];
    live(&mut shy, &f, 1, 12.0, &by, |h| assert_eq!(h.act, Act::Flee));
    live(&mut shy, &f, 40, 12.0, &by, |_| {});
    assert_eq!(shy.act, Act::Wander, "it forgets");
}

#[test]
fn a_hunter_eats_its_kill_and_hunts_again_only_when_hungry() {
    let f = file();
    let tags = tag("grazer");
    let mut cat = Herd::new(Home { id: 3, kind: 1, at: DVec2::new(-50.0, 0.0), count: 1 }, &f.kinds[1], &Made);
    let prey = [Body { who: SOMEBODY, at: DVec2::new(-65.0, 0.0), tags: &tags }];
    assert!(!live(&mut cat, &f, 6, 22.0, &prey, |_| {}).is_empty());
    cat.feed(prey[0].at, &Manner::default());
    live(&mut cat, &f, 10, 22.0, &prey, |h| assert_eq!(h.act, Act::Eat));
    live(&mut cat, &f, 30, 22.0, &prey, |_| {});
    assert_eq!(cat.act, Act::Wander, "full, with prey beside it");
    cat.step(0.6, 5.0, 22.0, &f.kinds[1], &Minds::shipped().unwrap(), &Manner::default(), &prey, &Made, &mut Vec::new());
    assert_eq!(cat.act, Act::Chase, "hungry again");
}

#[test]
fn the_lost_are_missing_until_they_have_grown_back() {
    let mut l = Losses::default();
    l.lose("vale", 7, 1000);
    l.lose("vale", 7, 1500);
    assert_eq!((l.missing("vale", 7, 1600, 1000), l.missing("vale", 8, 1600, 1000), l.missing("hill", 7, 1600, 1000)), (2, 0, 0));
    assert_eq!(l.missing("vale", 7, 2100, 1000), 1);
    l.grow(2600, 1000);
    assert!(l.is_empty());
}
