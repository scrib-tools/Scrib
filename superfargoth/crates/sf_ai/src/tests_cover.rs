//! Cover (row `ranged-cover`) in a made-up yard of boxes: what counts as a place, who may have it, what a search costs a tick, and
//! what a fighter does with its place.

use std::collections::BTreeMap;

use glam::Vec3;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::*;

const EYE: f32 = 1.6;
const FOE: Vec3 = Vec3::new(0.0, 0.0, 20.0);
const TICK_S: f32 = 1.0 / 60.0;

fn cfg() -> CoverConfig {
    CoverConfig {
        near_m: 5.0,
        far_m: 12.0,
        candidates: 24,
        rays_per_tick: 8,
        nearer: 1.22,
        side_m: 0.9,
        side_steps: 3,
        toward_m: 4.0,
        crowd_m: 3.0,
        spacing_m: 1.5,
        closed_s: 10.0,
        recheck_s: 0.5,
        settle_s: 2.0,
        stay_s: (8.0, 16.0),
        better: 0.2,
        retry_s: 4.0,
        out_min_s: 1.0,
        go_max_s: 5.0,
    }
}

fn style() -> CoverDef {
    CoverDef { chance: 1.0, hidden_s: (1.5, 3.0), out_s: 5.0, leave_m: 4.0, moves: 2 }
}

fn at(p: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(p)
}

fn rel(p: WorldPos) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(p)
}

/// Boxes on a floor without an end; who stands where, and how many rays were cast.
#[derive(Default)]
struct Yard {
    boxes: Vec<(Vec3, Vec3)>,
    who: BTreeMap<ActorKey, Vec3>,
    held: Option<(CoverPlace, f32)>,
    rays: u32,
}

impl Yard {
    fn new(boxes: &[(Vec3, Vec3)], who: &[(u128, Vec3)]) -> Self {
        Self { boxes: boxes.to_vec(), who: who.iter().map(|(k, p)| (ActorKey(*k), *p)).collect(), ..Self::default() }
    }

    fn open(&self, a: Vec3, b: Vec3, grow: f32) -> bool {
        !self.boxes.iter().any(|(lo, hi)| {
            let (lo, hi, d) = (*lo - grow, *hi + grow, b - a);
            let (t0, t1) = ((lo - a) / d, (hi - a) / d);
            t0.min(t1).max_element().max(0.0) <= t0.max(t1).min_element().min(1.0)
        })
    }
}

impl CoverWorld for Yard {
    fn turn(&mut self, who: ActorKey) -> Option<CoverAsk> {
        let feet = at(*self.who.get(&who)?);
        Some(CoverAsk { who, feet, eye_m: EYE, muzzle_m: 1.4, foe: at(FOE), foe_eye_m: EYE, foe_core_m: 1.0, band_m: (3.0, 40.0), held: self.held })
    }

    fn stand(&mut self, p: WorldPos) -> Option<WorldPos> {
        let free = |(lo, hi): &(Vec3, Vec3)| {
            let (d, r) = (rel(p), 0.3);
            d.x < lo.x - r || d.x > hi.x + r || d.z < lo.z - r || d.z > hi.z + r
        };
        self.boxes.iter().all(free).then_some(p)
    }

    fn walk(&mut self, _: WorldPos, to: WorldPos) -> Option<WorldPos> {
        self.stand(to)
    }

    fn sees(&mut self, eye: WorldPos, p: WorldPos) -> bool {
        self.rays += 1;
        self.open(rel(eye), rel(p), 0.0)
    }

    fn shoots(&mut self, muzzle: WorldPos, p: WorldPos) -> bool {
        self.rays += 1;
        self.open(rel(muzzle), rel(p), 0.05)
    }
}

/// A wall across the way to the foe, from `x0` to `x1`, `gap` over the floor.
fn wall(x0: f32, x1: f32, gap: f32) -> (Vec3, Vec3) {
    (Vec3::new(x0, gap, 3.0), Vec3::new(x1, 2.5, 3.4))
}

const BESIDE: Vec3 = Vec3::new(0.0, 0.0, 0.0);

/// Every wanting actor's answer, and the most rays of a tick.
fn search(yard: &mut Yard, desk: &mut CoverDesk, from: u64) -> (BTreeMap<ActorKey, Option<CoverPlace>>, u32) {
    let (mut got, mut most) = (BTreeMap::new(), 0);
    for who in yard.who.keys() {
        desk.wants(*who, from);
    }
    for now in from..from + 2000 {
        let cast = yard.rays;
        let said = desk.tick(&cfg(), now, 8, yard, |who, answer| {
            got.insert(who, answer.map(|a| a.0));
        });
        assert_eq!(said, yard.rays - cast, "it says what it cast");
        most = most.max(said);
        if desk.is_idle() {
            break;
        }
    }
    (got, most)
}

fn one(yard: &mut Yard, desk: &mut CoverDesk, now: u64) -> Option<CoverPlace> {
    search(yard, desk, now).0[&ActorKey(1)]
}

#[test]
fn a_place_hides_eyes_and_feet_and_the_shot_flies_a_step_beside_it() {
    let mut yard = Yard::new(&[wall(-1.5, 1.5, 0.0)], &[(1, BESIDE)]);
    let place = one(&mut yard, &mut CoverDesk::default(), 0).expect("a wall right there");
    let (hide, out) = (rel(place.hide), rel(place.out));
    let eye = FOE + Vec3::Y * EYE;
    assert!(!yard.open(eye, hide + Vec3::Y * EYE, 0.0) && !yard.open(eye, hide + Vec3::Y * 0.2, 0.0), "{hide}");
    assert!(yard.open(out + Vec3::Y * 1.4, FOE + Vec3::Y, 0.05), "{out}");
    assert!((hide - out).length() < 0.91, "{hide} {out}");
}

#[test]
fn a_place_that_shows_the_feet_is_refused() {
    let mut yard = Yard::new(&[wall(-1.5, 1.5, 1.0)], &[(1, BESIDE)]);
    assert_eq!(one(&mut yard, &mut CoverDesk::default(), 0), None);
    let mut open = Yard::new(&[], &[(1, BESIDE)]);
    assert_eq!(one(&mut open, &mut CoverDesk::default(), 0), None);
}

#[test]
fn behind_a_long_wall_it_goes_to_the_end_of_it() {
    // The whole near ring lies behind it, no candidate within a step of its end by itself in every turn of the ring.
    let mut yard = Yard::new(&[wall(-30.0, 4.0, 0.0)], &[(1, BESIDE)]);
    for now in [0, 1, 2, 3] {
        let place = one(&mut yard, &mut CoverDesk::default(), now).expect("the wall ends 4 m from it");
        assert!((rel(place.hide) - rel(place.out)).length() < 0.91);
    }
}

#[test]
fn nobody_shares_a_place_and_the_search_keeps_to_its_rays() {
    let who: Vec<(u128, Vec3)> = (1..=10u8).map(|k| (k.into(), Vec3::new(0.2 * f32::from(k) - 1.0, 0.0, 0.0))).collect();
    let mut yard = Yard::new(&[wall(-6.0, -3.0, 0.0), wall(0.0, 3.0, 0.0), wall(5.0, 8.0, 0.0)], &who);
    let mut desk = CoverDesk::default();
    let (got, most) = search(&mut yard, &mut desk, 0);
    assert_eq!(got.len(), 10, "everybody gets an answer");
    assert!(most <= 8, "{most}");
    let places: Vec<Vec3> = got.values().flatten().map(|p| rel(p.hide)).collect();
    assert!(places.len() >= 3, "{places:?}");
    for (i, a) in places.iter().enumerate() {
        assert!(places[i + 1..].iter().all(|b| (*a - *b).length() >= 1.5), "{places:?}");
    }
}

#[test]
fn who_waited_longest_searches_first() {
    let mut yard = Yard::new(&[], &[(1, BESIDE), (2, BESIDE)]);
    let mut desk = CoverDesk::default();
    desk.wants(ActorKey(2), 5);
    desk.wants(ActorKey(1), 6);
    let mut order = Vec::new();
    for now in 6..200 {
        desk.tick(&cfg(), now, 8, &mut yard, |who, _| order.push(who.0));
    }
    assert_eq!(order, [2, 1]);
}

#[test]
fn a_closed_place_opens_after_its_time() {
    let mut yard = Yard::new(&[wall(-0.8, 0.8, 0.0)], &[(1, BESIDE)]);
    let mut desk = CoverDesk::default();
    let first = one(&mut yard, &mut desk, 0).unwrap();
    desk.book.close(first.hide, 600);
    let next = one(&mut yard, &mut desk, 599).map(|p| (rel(p.hide) - rel(first.hide)).length());
    assert!(next.is_none_or(|d| d >= 1.5), "{next:?}");
    assert!(!desk.book.free(ActorKey(2), first.hide, 0.1, 599) && desk.book.free(ActorKey(1), first.hide, 0.1, 600));
}

#[test]
fn the_same_input_gives_the_same_place_and_a_better_one_must_be_a_fifth_better() {
    let mut yard = Yard::new(&[wall(-1.5, 1.5, 0.0)], &[(1, BESIDE)]);
    let place = one(&mut yard, &mut CoverDesk::default(), 7).unwrap();
    assert_eq!(one(&mut yard, &mut CoverDesk::default(), 7), Some(place));
    // One far off that it has cost it more: the near one is better. One that cost next to nothing is kept.
    let far = CoverPlace { hide: at(Vec3::new(-11.0, 0.0, 0.0)), out: at(Vec3::new(-11.9, 0.0, 0.0)) };
    yard.held = Some((far, 12.0));
    assert!(one(&mut yard, &mut CoverDesk::default(), 7).is_some());
    yard.held = Some((far, 1.0));
    assert_eq!(one(&mut yard, &mut CoverDesk::default(), 7), None);
}

/// One fighter with a place at its feet; a tick's input is the last one's, changed.
struct Fight {
    run: CoverRun,
    desk: CoverDesk,
    seen: CoverSeen,
    now: u64,
}

impl Fight {
    fn new(style: CoverDef) -> Self {
        let feet = at(BESIDE);
        let seen = CoverSeen { feet, foe: at(FOE), hide_seen: None, struck: false, shooting: false, shot: None, no_way: false, lost: false };
        let mut f = Self { run: CoverRun::new(ActorKey(1), style, 0), desk: CoverDesk::default(), seen, now: 0 };
        f.run(1);
        f
    }

    fn clock(&self) -> PerceptClock {
        PerceptClock { tick: self.now, tick_s: TICK_S }
    }

    /// It gets a place 3 m off.
    fn placed(&mut self) -> CoverPlace {
        assert_eq!(self.run.phase(), CoverPhase::Seek);
        let place = CoverPlace { hide: at(Vec3::X * 3.0), out: at(Vec3::X * 3.9) };
        self.desk.unask(ActorKey(1));
        self.desk.book.claim(ActorKey(1), place);
        self.run.found(Some((place, 3.0)), &cfg(), self.clock());
        assert_eq!((self.run.phase(), self.run.goal()), (CoverPhase::Go, Some(place.hide)));
        place
    }

    fn step(&mut self) {
        self.now += 1;
        let clock = self.clock();
        self.run.step(&self.seen, &cfg(), clock, &mut self.desk);
    }

    /// Ticks until the phase is another, at most `most`.
    fn lasts(&mut self, most: u32) -> u32 {
        let was = self.run.phase();
        (1..=most).find(|_| { self.step(); self.run.phase() != was }).unwrap_or(most + 1)
    }

    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step();
        }
    }

    /// Looks as due, the hide seen by the foe or not.
    fn look(&mut self, by_foe: bool, ticks: u32) {
        for _ in 0..ticks {
            self.seen.hide_seen = self.run.looks(self.now + 1).then_some(by_foe);
            self.step();
        }
        self.seen.hide_seen = None;
    }
}

#[test]
fn it_goes_hides_comes_out_shoots_and_goes_back() {
    let mut f = Fight::new(style());
    let place = f.placed();
    f.run(60);
    assert!(f.run.phase() == CoverPhase::Go && f.run.holds_fire());
    f.seen.feet = place.hide;
    f.step();
    assert!(f.run.phase() == CoverPhase::Hidden && f.run.holds_fire());
    assert!((90..=181).contains(&f.lasts(400)));
    assert!(f.run.phase() == CoverPhase::Out && f.run.goal() == Some(place.out) && !f.run.holds_fire());
    // It draws, and stands out there until the shot left, however long.
    f.seen.shooting = true;
    assert_eq!(f.lasts(400), 401);
    (f.seen.shooting, f.seen.shot) = (false, Some(f.now));
    f.step();
    assert_eq!(f.run.phase(), CoverPhase::Hidden);
    // Without a shot: back after `out_s`. The last shot does not count for this time.
    f.lasts(400);
    assert_eq!(f.run.phase(), CoverPhase::Out);
    assert_eq!(f.lasts(400), 300);
    // A quick shot: a second outside at least.
    f.lasts(400);
    f.seen.shot = Some(f.now);
    assert_eq!(f.lasts(400), 60);
}

#[test]
fn found_out_twice_it_leaves_and_after_its_moves_stays_in_the_open() {
    let mut f = Fight::new(style());
    let place = f.placed();
    f.seen.feet = place.hide;
    f.step();
    // One look that sees it, then one that does not: nothing.
    f.look(true, 20);
    f.look(false, 40);
    assert!(f.run.place().is_some());
    f.look(true, 180);
    assert_eq!((f.run.phase(), f.run.place()), (CoverPhase::Seek, None));
    assert!(!f.desk.book.free(ActorKey(9), place.hide, 0.5, f.now + 300), "closed to everybody");
    assert_eq!(f.desk.book.claim_of(ActorKey(1)), None);
    f.seen.feet = at(BESIDE);
    let place = f.placed();
    f.seen.feet = place.hide;
    f.step();
    f.look(true, 180);
    assert_eq!(f.run.phase(), CoverPhase::Open(None), "driven out twice");
    f.run(2000);
    assert!(f.run.phase() == CoverPhase::Open(None) && f.desk.is_idle());
}

#[test]
fn a_blow_counts_in_the_hide_once_settled_and_a_near_foe_at_once() {
    let mut f = Fight::new(style());
    let place = f.placed();
    f.seen.feet = place.hide;
    f.step();
    f.seen.struck = true;
    f.run(60);
    assert!(f.run.place().is_some(), "not in the first two seconds");
    f.seen.struck = false;
    f.seen.foe = place.hide.offset(Vec3::Z * 3.0);
    f.step();
    assert!(f.run.place().is_none() && matches!(f.run.phase(), CoverPhase::Open(Some(_))));
    // It looks for no other while the foe stands beside it.
    f.run(1000);
    assert!(matches!(f.run.phase(), CoverPhase::Open(Some(_))));
}

#[test]
fn no_way_or_a_long_one_is_given_up_and_costs_no_move() {
    for (no_way, ticks) in [(true, 1), (false, 300)] {
        let mut f = Fight::new(style());
        f.placed();
        f.seen.no_way = no_way;
        assert_eq!(f.lasts(2000), ticks);
        assert!(matches!(f.run.phase(), CoverPhase::Open(Some(_))));
        f.seen.no_way = false;
        assert_eq!(f.lasts(2000), 240, "tries again after `retry_s`");
    }
}

#[test]
fn who_loses_its_foe_comes_out_to_look_and_lets_the_place_go_unclosed() {
    let mut f = Fight::new(style());
    let place = f.placed();
    f.seen.lost = true;
    f.run(60);
    assert_eq!(f.run.phase(), CoverPhase::Go, "it goes on to its place");
    f.seen.feet = place.hide;
    f.step();
    assert_eq!((f.run.phase(), f.lasts(400), f.run.phase()), (CoverPhase::Hidden, 1, CoverPhase::Out), "it does not wait there");
    // Sees it again from there: the fight goes on in the same place.
    f.run(30);
    f.seen.lost = false;
    assert_eq!((f.lasts(400), f.run.phase(), f.run.place()), (270, CoverPhase::Hidden, Some(place)));
    // Still nobody: it leaves, others may have the place, and it seeks none until it sees somebody.
    f.seen.lost = true;
    f.step();
    assert_eq!((f.lasts(400), f.run.place()), (60, None));
    assert!(f.desk.book.free(ActorKey(9), place.hide, 0.5, f.now));
    f.run(2000);
    assert!(matches!(f.run.phase(), CoverPhase::Open(Some(_))) && f.desk.is_idle());
    f.seen.lost = false;
    f.step();
    assert_eq!(f.run.phase(), CoverPhase::Seek);
    f.seen.lost = true;
    f.step();
    assert!(matches!(f.run.phase(), CoverPhase::Open(Some(_))) && f.desk.is_idle(), "nor waits for a search");
}

#[test]
fn after_a_while_it_looks_for_a_better_place_and_keeps_this_one_without() {
    let mut f = Fight::new(style());
    let place = f.placed();
    f.seen.feet = place.hide;
    f.step();
    let asks = (0..1400).find(|_| { f.step(); !f.desk.is_idle() }).unwrap();
    assert!((400..=1400).contains(&asks), "{asks}");
    f.desk.unask(ActorKey(1));
    f.run.found(None, &cfg(), f.clock());
    f.step();
    assert!(f.run.place() == Some(place) && f.desk.is_idle());
}

#[test]
fn a_style_is_a_record_and_its_chance_is_thrown_once_a_fight() {
    let mut db = RecordDb::new();
    register_concern_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[
        define(kind: "sf.ai.cover", id: "sly", value: (chance: 0.5, hidden_s: (1.0, 2.0), out_s: 4.0, leave_m: 5.0, moves: 3)),
        define(kind: "sf.ai.cover", id: "wrong", value: (chance: 2.0, hidden_s: (1.0, 2.0), out_s: 4.0, leave_m: 5.0, moves: 3)),
        define(kind: "sf.ai.cover_of", id: "trade:poacher", value: (cover: "sly")),
        define(kind: "sf.ai.cover_of", id: "trade:baker", value: (cover: "nobody wrote it")),
    ]"#;
    let out = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (styles, errors) = CoverStyles::from_db(&db);
    assert_eq!(errors.len(), 2, "{errors:?}");
    let sly = styles.pick(["who:7", "trade:poacher"]).unwrap();
    assert!(styles.pick(["trade:baker"]).is_none() && Some(sly) == styles.id("sly"));
    let style = *styles.get(sly).unwrap();
    let uses = (0..1000).filter(|k| CoverRun::new(ActorKey(*k), style, 9).phase() != CoverPhase::Open(None)).count();
    assert!((400..600).contains(&uses), "{uses}");
}
