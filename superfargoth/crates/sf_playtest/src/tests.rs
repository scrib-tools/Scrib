//! The files, the runner and the decisions, without a game.

use glam::{DVec3, Vec2, Vec3};
use sf_action::{ActionClass, CharacterId, LockRequest, Tick, ViewDir};
use sf_vfs::{MemSource, Vfs};

use super::*;

const PLAY: &str = r#"(description: "d", start: Level("yard"), seed: 3, skill: "calm", steps: [(do: "fight", with: (foe: "keg"), expect: [Died("keg")], limit: 100)])"#;
const SKILL: &str = "(reaction_ticks: 10, sees_m: 30.0, sees_deg: 60.0, turns_deg_s: 360.0, looks_ahead_m: 1.5, stands_m: 2.0, defends: (how: StepBack, chance: 1.0), swings: (at_m: 1.0, into: [Recovering], most: 2, every_ticks: 12))";

fn skill(from: &str, to: &str) -> Skill {
    assert!(SKILL.contains(from));
    Skill::parse("s", &SKILL.replacen(from, to, 1)).expect("a skill")
}

#[test]
fn files_are_read_from_the_vfs_and_a_wrong_one_is_named() {
    let vfs = |play: &str, skill: &str| {
        let mut files = MemSource::new("test");
        files.insert("playtests/yard.ron", play).expect("a path");
        files.insert("playtests/skill/calm.ron", skill).expect("a path");
        Vfs::builder().mount(files).build()
    };
    let files = vfs(PLAY, SKILL);
    let play = Playthrough::read(&files, "yard").expect("it reads");
    assert_eq!((play.seed, &play.start), (3, &Start::Level("yard".to_owned())));
    assert_eq!(play.steps[0].args::<FightArgs>(), Ok(FightArgs { foe: "keg".to_owned(), for_ticks: None, of: None }));
    assert_eq!(Skill::read(&files, &play.skill).expect("it reads").reaction_ticks, 10);
    assert!(play.steps[0].args::<Skill>().is_err());

    let wrong = |from: &str, to: &str| Playthrough::read(&vfs(&PLAY.replacen(from, to, 1), SKILL), "yard").unwrap_err().to_string();
    for (e, word) in [(wrong("seed: 3", "seed: 3, sed: 4"), "sed"), (wrong("limit: 100", "limit: 100, wait: 1"), "wait"), (wrong("limit: 100", "limit: 0"), "step 1")] {
        assert!(e.contains("playtests/yard.ron") && e.contains(word), "{e}");
    }
    let e = Skill::read(&vfs(PLAY, &SKILL.replacen("chance: 1.0", "chance: 2.0", 1)), "calm").unwrap_err().to_string();
    assert!(e.contains("playtests/skill/calm.ron") && e.contains("chance"), "{e}");
    let e = Skill::read(&files, "nobody").unwrap_err().to_string();
    assert!(e.contains("playtests/skill/nobody.ron"), "{e}");
    let typo = play.steps[0].clone();
    let e = Playthrough::parse("p", &PLAY.replacen("foe:", "fo:", 1)).expect("the verb reads these").steps[0].args::<FightArgs>().unwrap_err();
    assert!(e.contains("fo") && typo.expect == [Expect::Died("keg".to_owned())], "{e}");
}

#[test]
fn a_name_that_leads_out_of_its_folder_is_none() {
    for name in ["m1", "far-post_2", "-", "a/b"] {
        assert_eq!(plain_name(name), Ok(()));
    }
    for name in ["", ".", "..", "../m1", "a/../b", "a//b", "/a", "a/", "a\\b", "/", "C:", "m1 ", "m1.ron", "\u{e4}"] {
        assert!(plain_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn a_folder_names_its_playthroughs_in_order() {
    let file = |path: &str| (path.to_owned(), Vec::new());
    let source = [file("playtests/odd/b.ron"), file("playtests/odd/a.ron"), file("playtests/odd/notes.txt"), file("playtests/odd/deep/c.ron"), file("playtests/d.ron")];
    let vfs = Vfs::builder().mount(source.into_iter().fold(MemSource::new("made up"), |s, (path, text)| s.with(&path, text))).build();
    assert_eq!(Playthrough::names(&vfs, "odd"), ["odd/a", "odd/b", "odd/deep/c"]);
    assert!(Playthrough::names(&vfs, "d").is_empty(), "a file is no folder");
}

fn who(name: &str) -> Who {
    Who { name: name.to_owned(), id: CharacterId(1) }
}

#[test]
fn a_step_ends_by_its_verb_what_it_expects_and_its_limit() {
    let run = |progress: Progress, dies: bool| {
        let mut runner = Runner::new(Playthrough::parse("p", PLAY).expect("it reads").steps, &str::to_owned);
        let mut log = EventLog::default();
        for t in 0..200 {
            if t == 50 && dies {
                log.push(Tick(t), What::Died { who: who("keg"), by: None });
            }
            runner.advance(progress.clone(), &Sight { tick: Tick(t), ..Sight::default() }, &log);
        }
        runner.state().clone()
    };
    assert_eq!(run(Progress::Done, true), State::Passed);
    for (state, tick, word) in [(run(Progress::Done, false), 100, "keg"), (run(Progress::Going, true), 100, "not done"), (run(Progress::Failed("why".to_owned()), true), 0, "why")] {
        let State::Failed(f) = state else { panic!("{state:?}") };
        assert!(f.step == 1 && f.verb == "fight" && f.tick == Tick(tick) && f.why.contains(word), "{f}");
    }
}

#[test]
fn a_log_tells_another_event_order_and_tick() {
    let log = |events: &[(u32, &str)]| EventLog(events.iter().map(|(t, n)| Event { tick: Tick(*t), what: What::Died { who: who(n), by: None } }).collect());
    let one = log(&[(1, "a"), (2, "b")]);
    assert_eq!(one.difference(&one.clone()), None);
    for (other, at, only_when) in [(log(&[(1, "a"), (3, "b")]), 1, true), (log(&[(1, "b"), (2, "a")]), 0, false), (log(&[(1, "a")]), 1, false), (log(&[(1, "a"), (2, "b"), (2, "c")]), 2, false)] {
        let d = one.difference(&other).expect("they differ");
        assert_eq!((d.at, d.only_when), (at, only_when), "{d}");
    }
}

/// One tick in front of a foe `gap` away that does `doing` since `since`.
fn sight(tick: u32, gap: f32, doing: Doing, since: u32) -> Sight {
    let foe = Seen { id: CharacterId(7), name: "keg".to_owned(), to: Vec3::new(0.0, 0.0, gap + 0.7), gap, doing, since: Tick(since) };
    Sight { tick: Tick(tick), me: Me { alive: true, ..Me::default() }, seen: vec![foe], ..Sight::default() }
}

fn fight(skill: Skill, seed: u64) -> Fight {
    Fight::new(FightArgs { foe: "keg".to_owned(), for_ticks: None, of: None }, skill, Dice::new(seed, 0))
}

/// A foe 1 m away winds up from tick 20 on: the first tick the player steps back.
fn steps_back_at(skill: Skill, seed: u64) -> Option<u32> {
    let mut f = fight(skill, seed);
    (0..60).find(|&t| {
        let now = if t < 20 { sight(t, 1.0, Doing::Hurt, 0) } else { sight(t, 1.0, Doing::WindingUp, 20) };
        let (hands, _) = f.tick(&now);
        t >= 20 && hands.stick.y < 0.0
    })
}

#[test]
fn a_blow_is_answered_after_the_reaction_time_and_as_often_as_the_skill_says() {
    // Below its distance it backs off anyway; standing right there only the attack makes it.
    let at = |from: &str, to: &str, seed| steps_back_at(Skill { stands_m: 1.1, ..skill(from, to) }, seed);
    assert_eq!(at("reaction_ticks: 10", "reaction_ticks: 10", 1), Some(30));
    assert_eq!(at("reaction_ticks: 10", "reaction_ticks: 25", 1), Some(45));
    assert_eq!(at("chance: 1.0", "chance: 0.0", 1), None);
    let spread: std::collections::BTreeSet<_> = (0..20).map(|s| at("reaction_ticks: 10", "reaction_ticks: 10, reaction_spread_ticks: 4", s)).collect();
    assert!(spread.len() > 3 && spread.iter().all(|t| t.is_some_and(|t| (26..=34).contains(&t))), "{spread:?}");
    let half = (0..200).filter(|s| at("chance: 1.0", "chance: 0.5", *s).is_some()).count();
    assert!((60..140).contains(&half), "{half} of 200");
    for (doing, answers) in [(Doing::Casting, true), (Doing::Striking, true), (Doing::Nothing, false)] {
        let mut f = fight(Skill { stands_m: 1.1, ..skill("most: 2", "most: 2") }, 1);
        assert_eq!((0..60).any(|t| f.tick(&sight(t, 1.0, doing, 0)).0.stick.y < 0.0), answers, "{doing:?}");
    }
    let mut f = fight(skill("how: StepBack", "how: Guard"), 1);
    let guards: Vec<_> = (0..40).filter(|&t| f.tick(&sight(t, 1.0, if t < 20 { Doing::WindingUp } else { Doing::Recovering }, 0)).0.held.contains(ActionClass::Guard)).collect();
    assert_eq!(guards, (0..30).collect::<Vec<_>>(), "until it notices that the blow is over");
}

#[test]
fn it_swings_into_what_the_skill_names_so_often_then_waits() {
    let presses = |s: Skill, doing| {
        let mut f = fight(s, 1);
        let down: Vec<_> = (0..100).map(|t| f.tick(&sight(t, 0.8, doing, 0)).0.held.contains(ActionClass::Light)).collect();
        (0..100).filter(|&t| down[t] && (t == 0 || !down[t - 1])).collect::<Vec<_>>()
    };
    assert_eq!(presses(skill("most: 2", "most: 2"), Doing::Recovering), [0, 12]);
    assert_eq!(presses(skill("most: 2", "most: 3"), Doing::Recovering), [0, 12, 24]);
    assert!(presses(skill("most: 2", "most: 2"), Doing::Nothing).is_empty());
    assert_eq!(presses(skill("[Recovering]", "[Nothing]"), Doing::Nothing).len(), 2);
}

#[test]
fn it_looks_round_locks_on_and_ends_with_a_death() {
    let mut f = fight(skill("stands_m: 2.0", "stands_m: 2.0, locks_on: true"), 1);
    let nobody = Sight { me: Me { alive: true, ..Me::default() }, ..Sight::default() };
    let (hands, _) = f.tick(&nobody);
    assert!(hands.view.expect("it looks").yaw.abs() > 0.05 && hands.lock == LockRequest::None);
    let mut now = sight(1, 3.0, Doing::Nothing, 0);
    assert_eq!(f.tick(&now).0.lock, LockRequest::None, "a game without a lock-on");
    now.me.can_lock = true;
    assert_eq!(f.tick(&now).0.lock, LockRequest::Toggle);
    now.me.locked = Some(CharacterId(7));
    let (hands, progress) = f.tick(&now);
    assert!(hands.lock == LockRequest::None && hands.view.is_none() && progress == Progress::Going);
    assert_eq!(f.tick(&sight(2, 3.0, Doing::Dead, 2)).1, Progress::Done);
    now.me.alive = false;
    assert_eq!(f.tick(&now), (Hands::default(), Progress::Going), "no body yet, as after a load");
    now.me.dead = true;
    assert!(matches!(f.tick(&now).1, Progress::Failed(_)));
}

/// Half a turn away both sides are as near: once round all the same, from wherever one starts.
#[test]
fn it_looks_round_all_the_way() {
    let s = skill("most: 2", "most: 2");
    for start in 0..1000_u16 {
        let mut view = ViewDir { yaw: f32::from(start) * 0.01 - 5.0, ..ViewDir::default() };
        let first = view.yaw;
        for _ in 0..60 {
            view = s.turned_round(view);
        }
        assert!((view.yaw - first - std::f32::consts::TAU).abs() < 0.01, "from {first} to {}", view.yaw);
    }
}

/// A menu: `Yes` and `No` side by side under a list of two.
fn menu(lit: u64) -> Sight {
    let row = |id, words: &str, path: &[(usize, bool)]| Row { id, words: vec![words.to_owned()], greyed: id == 5, path: path.to_vec() };
    let rows = vec![row(1, "Not now", &[(0, false)]), row(2, "2. Load", &[(1, false)]), row(3, "Yes", &[(2, false), (0, true)]), row(4, "No", &[(2, false), (1, true)]), row(5, "Quit", &[(3, false)])];
    Sight { screen: Screen { rows, lit: Some(lit), ..Screen::default() }, ..Sight::default() }
}

#[test]
fn a_row_is_reached_as_it_is_seen_and_a_stuck_highlight_ends_it() {
    let choose = |key: &str| Choose::new(&ChooseArgs { row: key.to_owned() }, &|k| if k == "no" { "No".to_owned() } else { k.to_owned() });
    let first = |key: &str, lit| {
        let mut hands = Hands::default();
        let progress = choose(key).tick(&menu(lit), &mut hands);
        (hands.key, progress)
    };
    assert_eq!(first("no", 3).0, Some(Key::To(Way::Right)), "the row that says just that, not `Not now`");
    assert_eq!(first("Yes", 4).0, Some(Key::To(Way::Left)));
    assert_eq!(first("Load", 1).0, Some(Key::To(Way::Down)));
    assert_eq!(first("Load", 3).0, Some(Key::To(Way::Up)));
    assert_eq!(first("Load", 2).0, Some(Key::Confirm));
    assert_eq!(first("load", 2).0, Some(Key::Confirm), "`2. Load`, though it has a number and other letters at once");
    assert_eq!(first("Nothing", 2), (None, Progress::Going));
    assert!(matches!(first("Quit", 2).1, Progress::Failed(_)));
    let mut stuck = choose("no");
    let end = (0..200).find_map(|_| if let Progress::Failed(why) = stuck.tick(&menu(1), &mut Hands::default()) { Some(why) } else { None });
    assert!(end.is_some_and(|why| why.contains("No")));
}

#[test]
fn an_old_notice_does_not_say_that_a_save_is_done() {
    let notice = |there: bool| {
        let lines = if there { vec![Line { screen: String::new(), words: "Saved".to_owned() }] } else { Vec::new() };
        Sight { screen: Screen { lines, ..Screen::default() }, ..Sight::default() }
    };
    let mut save = Ask::new(AskArgs { press: "a.save".to_owned(), says: "Saved".to_owned() }, &str::to_owned);
    let mut tick = |there| {
        let mut hands = Hands::default();
        let progress = save.tick(&notice(there), &mut hands);
        (hands.key.is_some(), progress)
    };
    assert_eq!((0..50).map(|_| tick(true)).find(|t| *t != (false, Progress::Going)), None);
    assert_eq!(tick(false), (true, Progress::Going));
    assert_eq!((0..50).map(|_| tick(false).1).find(|p| *p != Progress::Going), None);
    assert_eq!(tick(true).1, Progress::Done);
}

/// A list of six under a game that draws once in so many ticks: keys reach it with the next frame, and the player sees what the last one drew.
/// The rows confirmed until `ticks` are over.
fn chosen(per_frame: u32, wanted: &[&str], ticks: u32) -> Vec<String> {
    let names = ["a", "b", "c", "d", "e", "f"];
    let rows: Vec<_> = (0..).zip(names).map(|(i, n)| Row { id: i, words: vec![n.to_owned()], greyed: false, path: vec![(usize::try_from(i).expect("small"), false)] }).collect();
    let mut sight = Sight { screen: Screen { rows, lit: Some(0), ..Screen::default() }, ..Sight::default() };
    let (mut lit, mut chosen, mut asked, mut down) = (0_u64, Vec::new(), Vec::<Key>::new(), Vec::<Key>::new());
    let mut todo = wanted.iter().map(|w| Choose::new(&ChooseArgs { row: (*w).to_owned() }, &str::to_owned));
    let mut verb = todo.next();
    for _ in 0..ticks / per_frame {
        for key in asked.iter().filter(|k| !down.contains(k)) {
            match key {
                Key::To(Way::Down) => lit = (lit + 1).min(5),
                Key::To(Way::Up) => lit = lit.saturating_sub(1),
                Key::Confirm => chosen.push(names[usize::try_from(lit).expect("small")].to_owned()),
                _ => {}
            }
        }
        down = std::mem::take(&mut asked);
        for _ in 0..per_frame {
            let Some(now) = &mut verb else { break };
            let mut hands = Hands::default();
            match now.tick(&sight, &mut hands) {
                Progress::Done => verb = todo.next(),
                Progress::Going => {}
                Progress::Failed(why) => panic!("{per_frame} ticks a frame: {why}"),
            }
            sight.typing |= hands.key.is_some();
            asked.extend(hands.key.filter(|k| !asked.contains(k)));
        }
        sight.screen.lit = Some(lit);
        sight.typing &= !(down.is_empty() && asked.is_empty());
    }
    chosen
}

#[test]
fn a_row_is_chosen_at_any_frame_rate() {
    for per_frame in 1..=15 {
        assert_eq!(chosen(per_frame, &["e", "b", "b", "f"], 3000), ["e", "b", "b", "f"], "{per_frame} ticks a frame");
    }
}

/// The step before ends in the player's tick; the death comes later in the same tick.
#[test]
fn a_death_in_the_tick_a_step_begins_is_not_missed() {
    let steps = PLAY.replacen("steps: [", "steps: [(do: \"press\", with: Button(Jump), limit: 9), ", 1).replacen("do: \"fight\", with: (foe: \"keg\")", "do: \"wait_for\", with: Died(\"keg\")", 1);
    let mut runner = Runner::new(Playthrough::parse("p", &steps).expect("it reads").steps, &str::to_owned);
    let mut wait = WaitFor::new(Expect::Died("keg".to_owned()), &str::to_owned);
    let mut log = EventLog::default();
    // One of the same name died before: that one is not meant.
    log.push(Tick(0), What::Died { who: who("keg"), by: None });
    runner.advance(Progress::Done, &Sight::default(), &log);
    assert_eq!(wait.tick(&Sight::default(), &log, runner.before()), Progress::Going);
    log.push(Tick(0), What::Died { who: who("keg"), by: None });
    assert_eq!(wait.tick(&Sight::default(), &log, runner.before()), Progress::Done);
}

/// A wall across the way at z = 2, from x = -3 to x = 1; the thing stands behind it.
struct Wall(DVec3);

impl Eyes for Wall {
    fn find(&self, name: &str) -> Option<Vec3> {
        (name == "keg").then(|| (DVec3::new(0.0, 0.0, 5.0) - self.0).as_vec3())
    }

    fn room(&self, way: Vec2, most: f32) -> f32 {
        let at = self.0.as_vec3();
        let far = (2.0 - at.z) / way.y;
        let hits = far >= 0.0 && far.is_finite() && (-3.0..=1.0).contains(&(at.x + way.x * far));
        if hits { far.min(most) } else { most }
    }
}

#[test]
fn it_walks_around_a_wall_to_what_it_sees() {
    let mut walk = GoTo::new(GoToArgs { to: Place::Thing("keg".to_owned()), near: 1.0, by: Vec::new() }, skill("most: 2", "most: 2"));
    let mut at = DVec3::ZERO;
    for t in 0..600 {
        let sight = Sight { tick: Tick(t), me: Me { alive: true, at, ..Me::default() }, ..Sight::default() };
        let mut hands = Hands::default();
        if walk.tick(&sight, &Wall(at), &mut hands) == Progress::Done {
            assert!(at.distance(DVec3::new(0.0, 0.0, 5.0)) <= 1.0);
            return;
        }
        let next = at + DVec3::new(f64::from(hands.stick.x), 0.0, f64::from(hands.stick.y)) * 0.05;
        assert!(!((at.z - 2.0) * (next.z - 2.0) < 0.0 && (-3.0..=1.0).contains(&next.x)), "through the wall at {next}");
        at = next;
    }
    panic!("it stands at {at}");
}

/// Nothing in view and nothing solid; the map knows one way, round by a corner.
struct Map(DVec3);

/// A cup on the floor is only offered to eyes that look down at it.
#[test]
fn it_looks_down_at_what_lies_at_its_feet() {
    let at = DVec3::new(0.0, 0.0, 4.6);
    let mut verb = Use::new(UseArgs { what: Place::Thing("keg".to_owned()), says: vec!["Take".to_owned()] }, skill("", ""), &str::to_owned).expect("its words");
    let mut sight = Sight::default();
    (sight.me.alive, sight.me.at) = (true, at);
    let mut lowest = 0.0_f32;
    for _ in 0..200 {
        let mut hands = Hands::default();
        verb.tick(&sight, &Wall(at), &mut hands);
        assert_eq!(hands.stick, Vec2::ZERO, "it walks over what lies there");
        if hands.held.contains(ActionClass::Interact) {
            return;
        }
        sight.me.view = hands.view.expect("it looks");
        lowest = lowest.min(sight.me.view.pitch);
        if sight.me.view.pitch < -1.3 {
            sight.screen.prompt = Some("Take cup".to_owned());
        }
    }
    panic!("it never takes it; lowest {lowest}");
}

/// Where the game lets nobody look straight down, what lies right at the feet is taken from a step back.
#[test]
fn it_steps_back_from_what_lies_lower_than_it_can_look() {
    const LOWEST: f32 = -1.22;
    let mut at = DVec3::new(0.0, 0.0, 4.75);
    let mut verb = Use::new(UseArgs { what: Place::Thing("keg".to_owned()), says: vec!["Take".to_owned()] }, skill("", ""), &str::to_owned).expect("its words");
    let mut sight = Sight::default();
    sight.me.alive = true;
    for _ in 0..600 {
        sight.me.at = at;
        let mut hands = Hands::default();
        verb.tick(&sight, &Wall(at), &mut hands);
        if hands.held.contains(ActionClass::Interact) {
            assert!(at.z < 4.6, "from {at}");
            return;
        }
        sight.me.view = hands.view.expect("it looks");
        sight.me.view.pitch = sight.me.view.pitch.max(LOWEST);
        at += DVec3::new(f64::from(hands.stick.x), 0.0, f64::from(hands.stick.y)) * 0.05;
        // Where the eyes' line meets the floor.
        let meets = at.z + 1.5 / f64::from(-sight.me.view.pitch.min(-0.01)).tan();
        sight.screen.prompt = ((meets - 5.0).abs() < 0.1).then(|| "Take cup".to_owned());
    }
    panic!("it never takes it; it stands at {at}");
}

/// With a wall close behind there is no room for the whole step back: it looks from where it got to.
#[test]
fn a_wall_behind_ends_the_step_back() {
    const LOWEST: f32 = -1.22;
    let mut at = DVec3::new(0.0, 0.0, 4.75);
    let mut verb = Use::new(UseArgs { what: Place::Thing("keg".to_owned()), says: vec!["Take".to_owned()] }, skill("", ""), &str::to_owned).expect("its words");
    let mut sight = Sight::default();
    sight.me.alive = true;
    let (mut backed, mut looks_up_and_down) = (0, 0);
    for _ in 0..600 {
        sight.me.at = at;
        let mut hands = Hands::default();
        verb.tick(&sight, &Wall(at), &mut hands);
        if hands.stick.y < 0.0 {
            backed += 1;
        } else if backed > 0 && sight.me.view.pitch < -1.0 {
            looks_up_and_down += 1;
        }
        sight.me.view = hands.view.expect("it looks");
        sight.me.view.pitch = sight.me.view.pitch.max(LOWEST);
        at.z = (at.z + f64::from(hands.stick.y) * 0.05).max(4.5);
    }
    assert!((1..60).contains(&backed) && looks_up_and_down > 20, "{backed} ticks back, {looks_up_and_down} ticks looking");
}

const CORNER: DVec3 = DVec3::new(6.0, 0.0, 0.0);
const DOOR: DVec3 = DVec3::new(6.0, 0.0, 6.0);

impl Eyes for Map {
    fn find(&self, _: &str) -> Option<Vec3> {
        Some((DOOR - self.0).as_vec3())
    }

    fn room(&self, _: Vec2, most: f32) -> f32 {
        most
    }

    fn way(&self, to: Vec3) -> Option<Vec<Vec3>> {
        // From the first leg over the corner, from the second straight.
        let first = self.0.z < 0.5 && self.0.x < 5.0;
        Some(first.then(|| (CORNER - self.0).as_vec3()).into_iter().chain([to]).collect())
    }
}

#[test]
fn it_walks_by_the_corners_the_map_gives() {
    let mut walk = GoTo::new(GoToArgs { to: Place::Thing("door".to_owned()), near: 1.0, by: Vec::new() }, skill("most: 2", "most: 2"));
    let (mut at, mut nearest) = (DVec3::ZERO, f64::INFINITY);
    for t in 0..600 {
        let sight = Sight { tick: Tick(t), me: Me { alive: true, at, ..Me::default() }, ..Sight::default() };
        let mut hands = Hands::default();
        if walk.tick(&sight, &Map(at), &mut hands) == Progress::Done {
            assert!(at.distance(DOOR) <= 1.0 && nearest < 1.0, "{at}, {nearest:.2} m past the corner");
            return;
        }
        at += DVec3::new(f64::from(hands.stick.x), 0.0, f64::from(hands.stick.y)) * 0.05;
        nearest = nearest.min(at.distance(CORNER));
    }
    panic!("it stands at {at}");
}

/// With `for_ticks` a death is not the end: the next of that name, and done when the time is up.
#[test]
fn a_fight_for_a_time_goes_on_with_the_next_foe() {
    let mut f = Fight::new(FightArgs { foe: "keg".to_owned(), for_ticks: Some(100), of: None }, skill("into: [Recovering]", "into: [Hurt]"), Dice::new(1, 0));
    let mut swings = 0;
    for t in 0..100 {
        let mut now = sight(t, 0.5, if t < 20 { Doing::Hurt } else { Doing::Dead }, 0);
        let next = Seen { id: CharacterId(8), gap: 0.6, doing: Doing::Hurt, since: Tick(0), ..now.seen[0].clone() };
        now.seen.push(next);
        let (hands, progress) = f.tick(&now);
        assert_eq!(progress, Progress::Going, "tick {t}");
        swings += u32::from(t > 25 && hands.held.contains(ActionClass::Light));
    }
    assert!(swings > 0, "it swings at the second one");
    assert_eq!(f.tick(&sight(100, 0.5, Doing::Hurt, 0)).1, Progress::Done);
}

/// A fight nobody came to is no fight, and one whose foes are all dead does not go on over the empty floor.
#[test]
fn a_fight_for_a_time_needs_somebody_and_ends_with_the_last_one() {
    let end_of = |of: Option<usize>, doing: fn(u32) -> Option<Doing>| {
        let mut f = Fight::new(FightArgs { foe: "keg".to_owned(), for_ticks: Some(1000), of }, skill("into: [Recovering]", "into: [Hurt]"), Dice::new(1, 0));
        (0..=1000).find_map(|t| {
            let mut now = sight(t, 0.5, doing(t).unwrap_or(Doing::Nothing), 0);
            if doing(t).is_none() { now.seen.clear(); }
            Some((t, f.tick(&now).1)).filter(|(_, p)| *p != Progress::Going)
        }).expect("it ends")
    };
    let end = |doing| end_of(None, doing);
    let (at, nobody) = end(|_| None);
    assert!(at == 1000 && matches!(&nobody, Progress::Failed(why) if why.contains("no \"keg\" came into view")), "{at}: {nobody:?}");
    let (at, all_dead) = end(|t| Some(if t < 100 { Doing::Hurt } else { Doing::Dead }));
    assert!(all_dead == Progress::Done && (100..500).contains(&at), "{at}: {all_dead:?}");
    // Told how many there are, it does not look for more; one short, it does.
    let falls = |t| Some(if t < 100 { Doing::Hurt } else { Doing::Dead });
    assert_eq!(end_of(Some(1), falls), (100, Progress::Done));
    assert_eq!(end_of(Some(2), falls), (at, Progress::Done));
}

/// Counts are held against the step's beginning or as they are; what nobody counted is never so.
#[test]
fn what_is_counted_is_held_against_the_steps_beginning() {
    let paid = Sight { counts: [("coins".to_owned(), Count { now: 130, before: 30 })].into(), here: "yard".to_owned(), ..Sight::default() };
    let met = |text: &str| ron::from_str::<Expect>(text).expect("it reads").met(&paid, &EventLog::default(), 0);
    for so in [r#"Gained("coins", 100)"#, r#"GainedAtLeast("coins", 99)"#, r#"GainedAtLeast("coins", 100)"#, r#"Is("coins", 130)"#, r#"AtMost("coins", 130)"#, r#"In("yard")"#, "Not(Alive)", r#"Not(In("barn"))"#] {
        assert!(met(so), "{so}");
    }
    for not in [r#"Gained("coins", 130)"#, r#"GainedAtLeast("coins", 101)"#, r#"GainedAtLeast("hats", 0)"#, r#"Is("coins", 100)"#, r#"Is("hats", 0)"#, r#"AtMost("coins", 129)"#, r#"AtMost("hats", 9)"#, r#"Gained("hats", 0)"#, "Alive"] {
        assert!(!met(not), "{not}");
    }
    assert_eq!(ron::from_str::<Expect>(r#"Not(Is("coins", 1))"#).expect("it reads").counted(), Some("coins"));
}

/// Two parts of a world: a keg far off in the other one, which loads once somebody is there, and a door to it.
struct Far {
    here: &'static str,
    loaded: bool,
    waits: bool,
    /// The one side of the keg with a floor, as a step from it.
    free: Vec3,
}

impl Land for Far {
    fn find(&self, name: &str) -> Option<Spot> {
        let yaw = (name == "door").then_some(1.0);
        ["keg", "door"].contains(&name).then(|| Spot { space: "barn".to_owned(), at: DVec3::new(100.0, 0.0, 0.0), yaw })
    }
    fn here(&self) -> String {
        self.here.to_owned()
    }
    fn waits(&self) -> Option<String> {
        self.waits.then(|| "the barn to load".to_owned())
    }
    fn loaded(&self, _: DVec3) -> bool {
        self.loaded
    }
    fn floor(&self, at: DVec3) -> Option<DVec3> {
        ((at - DVec3::new(100.0, 0.0, 0.0)).as_vec3().dot(self.free) > 0.9).then_some(at)
    }
    fn clear(&self, _: DVec3, _: DVec3) -> bool {
        true
    }
}

#[test]
fn a_jump_goes_to_a_place_that_is_not_loaded_then_beside_its_goal() {
    let at = |x: f64, z: f64| {
        let mut s = sight(1, 2.0, Doing::Nothing, 0);
        s.me.at = DVec3::new(x, 0.0, z);
        s
    };
    let to = |name: &str| JumpTo::new(GoToArgs { to: Place::Thing(name.to_owned()), near: 1.5, by: Vec::new() });
    let asks = |jump: &mut JumpTo, sight: &Sight, land: &Far| {
        let mut hands = Hands::default();
        let progress = jump.tick(sight, land, &mut hands);
        (progress, hands.jump)
    };
    let mut land = Far { here: "yard", loaded: false, waits: false, free: Vec3::Z };
    let mut keg = to("keg");
    let (_, first) = asks(&mut keg, &at(0.0, 0.0), &land);
    assert_eq!(first.map(|s| (s.space, s.at.x, s.yaw)), Some(("barn".to_owned(), 100.0, None)), "to where it is");
    land.waits = true;
    assert_eq!(asks(&mut keg, &at(0.0, 0.0), &land), (Progress::Going, None), "one jump, not one a tick");
    assert_eq!(keg.waits_for(), "the barn to load");
    (land.here, land.loaded, land.waits) = ("barn", true, false);
    // It stands in the keg: near enough, but no place to stand.
    let spot = asks(&mut keg, &at(100.0, 0.0), &land).1.expect("a second one, beside it");
    let (off, yaw) = ((spot.at - DVec3::new(100.0, 0.0, 0.0)).as_vec3(), spot.yaw.expect("a way to look"));
    assert!(off.z > 0.9 && off.length() <= 1.5, "where the floor is: {off}");
    assert!(Vec3::new(yaw.sin(), 0.0, yaw.cos()).dot(-off.normalize()) > 0.99, "it faces the keg");
    assert_eq!(asks(&mut keg, &at(spot.at.x, spot.at.z), &land), (Progress::Done, None));

    land.free = Vec3::ZERO;
    let Progress::Failed(why) = asks(&mut to("keg"), &at(200.0, 0.0), &land).0 else { panic!("no floor at all") };
    assert!(why.contains("no free floor"), "{why}");

    // Behind a door is an exact place, and the end of it.
    land.here = "yard";
    let mut door = to("door");
    assert_eq!(asks(&mut door, &at(0.0, 0.0), &land).1.and_then(|s| s.yaw), Some(1.0));
    land.here = "barn";
    assert_eq!(asks(&mut door, &at(100.0, 0.0), &land), (Progress::Done, None));
}

/// The game may take a jump back to where the player last stood: it is asked for again, and not without end.
#[test]
fn a_jump_the_game_takes_back_is_asked_for_again_then_fails() {
    let mut land = Far { here: "yard", loaded: true, waits: false, free: Vec3::Z };
    let at_home = sight(1, 2.0, Doing::Nothing, 0);
    for name in ["keg", "door"] {
        let mut jump = JumpTo::new(GoToArgs { to: Place::Thing(name.to_owned()), near: 1.5, by: Vec::new() });
        let mut asked = 0;
        let why = (0..20).find_map(|t| {
            // Three looks under way, then back where it began.
            land.waits = t % 4 != 0;
            let mut hands = Hands::default();
            let progress = jump.tick(&at_home, &land, &mut hands);
            asked += u32::from(hands.jump.is_some());
            if let Progress::Failed(why) = progress { Some(why) } else { assert_eq!(progress, Progress::Going); None }
        });
        assert!(why.as_ref().is_some_and(|w| w.contains("took the jump")), "{name}: {why:?}");
        assert_eq!(asked, 3, "{name}");
    }
}

/// A hill: the floor rises with x, and nothing is felt but from a step above it to a storey below.
struct Hill;

impl Land for Hill {
    fn find(&self, _: &str) -> Option<Spot> {
        None
    }
    fn here(&self) -> String {
        "hill".to_owned()
    }
    fn waits(&self) -> Option<String> {
        None
    }
    fn loaded(&self, at: DVec3) -> bool {
        at.x < 100.0
    }
    fn floor(&self, at: DVec3) -> Option<DVec3> {
        let ground = at.x / 2.0;
        (-2.0..=0.4).contains(&(ground - at.y)).then_some(at.with_y(ground))
    }
    fn clear(&self, _: DVec3, _: DVec3) -> bool {
        true
    }
}

/// A place on the map has no height: the floor there is found up and down the hill. Where the ground is not in yet the game may put the body aside,
/// and the jump goes on from there.
#[test]
fn a_jump_to_a_place_on_the_map_finds_its_floor_and_goes_on_from_aside() {
    let at = |x: f64, y: f64| {
        let mut s = sight(1, 2.0, Doing::Nothing, 0);
        s.me.at = DVec3::new(x, y, 0.0);
        s
    };
    let asks = |jump: &mut JumpTo, sight: &Sight| {
        let mut hands = Hands::default();
        let progress = jump.tick(sight, &Hill, &mut hands);
        (progress, hands.jump)
    };
    for (from, to) in [(0.0, 60.0), (60.0, 0.0)] {
        let mut jump = JumpTo::new(GoToArgs { to: Place::At(to, 0.0), near: 1.0, by: Vec::new() });
        let spot = asks(&mut jump, &at(from, from / 2.0)).1.expect("a jump");
        assert!((spot.at.x - to).abs() <= 1.0 && (spot.at.y - spot.at.x / 2.0).abs() < 1e-6, "{spot:?}");
        assert_eq!(asks(&mut jump, &at(spot.at.x, spot.at.y)), (Progress::Done, None));
    }
    let mut far = JumpTo::new(GoToArgs { to: Place::At(120.0, 0.0), near: 1.0, by: Vec::new() });
    assert_eq!(asks(&mut far, &at(0.0, 0.0)).1.expect("a rough one").yaw, None);
    assert_eq!(asks(&mut far, &at(0.0, 0.0)), (Progress::Going, None), "it has not left yet");
    assert!(asks(&mut far, &at(97.0, 48.5)).1.is_some(), "put aside, it asks again from there");
}
