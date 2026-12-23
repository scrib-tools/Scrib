//! The files, the runner and the decisions, without a game.

use glam::Vec3;
use sf_action::{ActionClass, CharacterId, LockRequest, Tick};
use sf_vfs::{MemSource, Vfs};

use super::*;

const PLAY: &str = r#"(description: "d", start: Level("yard"), seed: 3, skill: "calm", steps: [(do: "fight", with: (foe: "keg"), expect: [Died("keg")], limit: 100)])"#;
const SKILL: &str = "(reaction_ticks: 10, sees_m: 30.0, sees_deg: 60.0, turns_deg_s: 360.0, stands_m: 2.0, defends: (how: StepBack, chance: 1.0), swings: (at_m: 1.0, into: [Recovering], most: 2, every_ticks: 12))";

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
    assert_eq!(play.steps[0].args::<FightArgs>(), Ok(FightArgs { foe: "keg".to_owned() }));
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

fn who(name: &str) -> Who {
    Who { name: name.to_owned(), id: CharacterId(1) }
}

#[test]
fn a_step_ends_by_its_verb_what_it_expects_and_its_limit() {
    let run = |progress: Progress, dies: bool| {
        let mut runner = Runner::new(Playthrough::parse("p", PLAY).expect("it reads").steps);
        let mut log = EventLog::default();
        for t in 0..200 {
            if t == 50 && dies {
                log.push(Tick(t), What::Died { who: who("keg"), by: None });
            }
            runner.advance(Tick(t), progress.clone(), &log);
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
    Sight { tick: Tick(tick), me: Me { alive: true, ..Me::default() }, seen: vec![foe] }
}

fn fight(skill: Skill, seed: u64) -> Fight {
    Fight::new(FightArgs { foe: "keg".to_owned() }, skill, Dice::new(seed, 0))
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
    assert!(matches!(f.tick(&now).1, Progress::Failed(_)));
}
