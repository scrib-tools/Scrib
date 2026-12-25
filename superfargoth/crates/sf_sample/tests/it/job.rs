//! A job with a reward: taken or declined, done before or after it was given, paid once, kept by a save; one more by text alone.

use sf_combat_bevy::Combatant;
use sf_sample::Story;
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;
use sf_ui_screens::{QuestLineParts, QuestLineView};

use super::talk::with;
use super::*;

const BEAT: &str = "Beat the big blue one, beyond the ramp and the stairs";
const TELL: &str = "Go back to Ben and tell what you did";
const YES: &str = "I will.";
const DONE: &str = "It is beaten.";
const NO: &str = "Not now.";

/// The sample's files with the brute close before the start, its back to it, and Ben close behind.
fn near() -> Content {
    let mut text = BASE.text("assets/levels/start.ron");
    for (from, to) in [("\"sample/brute\", at: (0.0, 0.0, -22.0), yaw: 180.0", "\"sample/brute\", at: (0.0, 0.0, 4.0), yaw: 0.0"), ("\"sample/ben\", at: (-4.0, 0.0, 5.0)", "\"sample/ben\", at: (0.0, 0.0, 10.5)")] {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&text).expect("the level parses");
    content
}

impl Run {
    fn near() -> Self {
        let mut run = Self::new(near());
        run.frames(30);
        run
    }

    /// The name and the step the HUD shows, `None` while it shows no line.
    pub(super) fn job(&mut self) -> Option<(String, String)> {
        let world = self.app.world_mut();
        let (parts, node) = world.query::<(&QuestLineParts, &Node)>().single(world).expect("the line is on the HUD");
        let text = |e| world.get::<Text>(e).map(|t| t.0.clone()).unwrap_or_default();
        (node.display != Display::None).then(|| (text(parts.quest()), text(parts.step())))
    }

    pub(super) fn step(&mut self) -> String {
        self.job().map(|j| j.1).unwrap_or_default()
    }

    /// Walks to who is behind the start and talks; the choices.
    pub(super) fn ask(&mut self, who: &str) -> Vec<String> {
        self.walk_to(KeyCode::KeyS, &format!("Talk to {who}"));
        self.tap(KeyCode::KeyE);
        self.window().expect("the window is open").1.into_iter().map(|o| o.0).collect()
    }

    pub(super) fn say(&mut self, key: KeyCode) -> String {
        self.digit(key);
        let said = self.line();
        assert!(self.window().expect("open").1.is_empty(), "nothing is left to choose after `{said}`");
        self.tap(KeyCode::Escape);
        said
    }

    /// Walks to the brute with `key` and strikes the last blow.
    fn beat(&mut self, key: KeyCode) {
        let brute = self.creature(Vec3::new(0.0, 0.0, 4.0));
        self.app.world_mut().get_mut::<Combatant>(brute).expect("it fights").fighter.vitals.health.cur = 1.0;
        assert!(self.until(&[key, KeyCode::CapsLock], 900, |r| r.feet().distance(r.at(brute)) < 1.3), "it stops at {}", self.feet());
        for _ in 0..5 {
            if self.health(brute) > 0.0 {
                self.swing();
            }
        }
        assert!(self.health(brute) <= 0.0, "it is not beaten");
    }
}

#[test]
fn declined_then_taken_done_and_paid_once() {
    let mut run = Run::near();
    assert_eq!(run.job(), None);
    assert_eq!(run.ask("Ben"), [YES, NO]);
    assert_eq!(run.say(KeyCode::Digit2), "Ask me again if you change your mind.");
    assert_eq!(run.job(), None);
    assert_eq!(run.ask("Ben"), [YES, NO]);
    run.say(KeyCode::Digit1);
    assert_eq!(run.job(), Some(("The brute".into(), BEAT.into())));
    assert!(run.ask("Ben").is_empty() && run.line() == "It still stands.");
    run.tap(KeyCode::Escape);

    run.beat(KeyCode::KeyW);
    run.frames(5);
    assert_eq!(run.step(), TELL);
    assert!(run.bag().is_empty());
    assert_eq!(run.ask("Ben"), [DONE]);
    assert_eq!(run.say(KeyCode::Digit1), "Then this medal is yours.");
    assert_eq!((run.bag(), run.job()), (vec!["sample/medal".to_owned()], None));
    assert!(run.ask("Ben").is_empty(), "it is paid again");
    run.digit(KeyCode::Digit1);
    assert_eq!((run.line().as_str(), run.bag().len()), ("It is quiet now. Thank you.", 1));
}

#[test]
fn beaten_before_it_was_asked_for_is_paid_too() {
    let mut run = Run::near();
    run.beat(KeyCode::KeyW);
    assert_eq!(run.ask("Ben"), [DONE, NO]);
    run.say(KeyCode::Digit2);
    assert_eq!(run.ask("Ben"), [DONE, NO], "declined, it is still to be had");
    run.say(KeyCode::Digit1);
    assert_eq!((run.bag(), run.job()), (vec!["sample/medal".to_owned()], None));
    assert!(run.ask("Ben").is_empty());
}

#[test]
fn a_save_keeps_the_job_at_each_stage() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), near());
    run.ask("Ben");
    run.say(KeyCode::Digit1);
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.beat(KeyCode::KeyW);
    run.frames(5);
    assert_eq!(run.step(), TELL);
    let seen = run.app.world().resource::<QuestLineView>().changes;
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    assert_eq!(run.step(), BEAT, "the brute lives again");
    assert_eq!(run.app.world().resource::<QuestLineView>().changes, seen, "a load is no news");
    // The camera is behind the loaded player, who faces Ben.
    run.beat(KeyCode::KeyS);
    run.frames(5);
    assert_eq!(run.told(KeyCode::F5), "Saved");

    let mut next = Run::at_home(folder.path(), near());
    assert_eq!(next.job(), None);
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    assert_eq!(next.step(), TELL);
    assert_eq!(next.ask("Ben"), [DONE]);
    next.say(KeyCode::Digit1);
    assert_eq!(next.told(KeyCode::F5), "Saved");
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    // Still before Ben.
    next.tap(KeyCode::KeyE);
    assert_eq!((next.line().as_str(), next.bag()), ("It is quiet now. Thank you.", vec!["sample/medal".to_owned()]));
}

/// Something to fetch, for another person: records and a line of the level.
const FETCH: &str = r#"[
    define(kind: "sample.person", id: "test/bo", value: (name: "Bo", interact: "sample/person", height: 1.5, radius: 0.3)),
    define(kind: "sf.quest.steps", id: "fetch", value: (steps: [(from: 1, text: "a stone for Bo."), (from: 2, text: "Bo waits.")])),
    define(kind: "sf.dialogue.rule", id: "fetch/ask", value: (concept: Greeting, criteria: ["speaker.id is test/bo", "quest.fetch.status = 0"],
        line: Some((topic: "greeting", response: "a stone?")), options: Some("fetch"))),
    define(kind: "sf.dialogue.rule", id: "fetch/yes", value: (concept: Named("option.fetch"), criteria: ["quest.fetch.status = 0"],
        line: Some((topic: "greeting", response: "yes.")), then: Some((concept: "fetch/begin", who: Speaker)))),
    define(kind: "sf.dialogue.rule", id: "fetch/begin", value: (concept: Named("fetch/begin"),
        line: Some((topic: "greeting", response: "good.")), effects: [Stage(quest: "fetch", stage: 1)])),
    define(kind: "sf.dialogue.rule", id: "fetch/has", value: (concept: Named("quest.next"),
        criteria: ["quest.fetch.stage = 1", "player.item.sample/stone >= 1"], effects: [Stage(quest: "fetch", stage: 2)])),
    define(kind: "sf.dialogue.rule", id: "fetch/lost", value: (concept: Named("quest.next"),
        criteria: ["quest.fetch.stage = 2", "player.item.sample/stone = 0"], effects: [Stage(quest: "fetch", stage: 1)])),
    define(kind: "sf.dialogue.rule", id: "fetch/pay", value: (concept: Greeting, criteria: ["speaker.id is test/bo", "quest.fetch.stage = 2"],
        line: Some((topic: "greeting", response: "thanks.")),
        effects: [Item(item: "sample/stone", count: -1), Item(item: "sample/plank", count: 2), Stage(quest: "fetch", stage: 3, finish: true)])),
    define(kind: "sf.dialogue.rule", id: "fetch/after", value: (concept: Greeting, criteria: ["speaker.id is test/bo", "quest.fetch.status = 2"],
        line: Some((topic: "greeting", response: "bye.")))),
]"#;

#[test]
fn one_more_job_is_text_alone() {
    // With the stone in the bag already.
    let mut run = Run::new(with(r#"(id: "test/bo", at: (0.0, 0.0, 10.5)), (id: "sample/stone", at: (0.0, 0.0, 7.0)),"#, FETCH));
    run.frames(30);
    run.walk_to(KeyCode::KeyW, "Pick up Stone");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.ask("Bo"), ["yes."]);
    run.say(KeyCode::Digit1);
    assert_eq!(run.job(), Some(("fetch".into(), "Bo waits.".into())));
    // Put down it is still to fetch; picked up again it is there.
    run.until(&[KeyCode::KeyW], 20, |_| false);
    for key in [KeyCode::KeyI, KeyCode::Enter, KeyCode::KeyI, KeyCode::KeyE] {
        run.tap(key);
    }
    assert_eq!((run.bag().len(), run.step().as_str()), (0, "a stone for Bo."));
    run.app.world_mut().write_message(SetTunable::new("quests.hud.tracked_line", "off", SetBy::Console));
    run.frames(3);
    assert_eq!(run.job(), None, "the setting does not reach the line");
    run.app.world_mut().write_message(SetTunable::new("quests.hud.tracked_line", "always", SetBy::Console));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.bag().len(), run.step().as_str()), (1, "Bo waits."));
    let written = run.app.world().resource::<Story>().world.journal.entries().len();
    assert_eq!(written, 2, "each step is written once");
    assert!(run.ask("Bo").is_empty() && run.line() == "thanks.");
    run.tap(KeyCode::Escape);
    assert_eq!((run.bag(), run.job()), (vec!["sample/plank".to_owned()], None));
    run.ask("Bo");
    assert_eq!(run.line(), "bye.");
}

#[test]
fn a_wrong_name_in_a_job_stops_the_start() {
    let refused = |from: &str, to: &str| {
        let text = FETCH.replacen(from, to, 1);
        assert_ne!(text, FETCH);
        SamplePlugin::new(with("", &text)).err().unwrap_or_default()
    };
    assert_eq!(SamplePlugin::new(with("", FETCH)).err(), None);
    for (from, to, rule, names) in [
        ("player.item.sample/stone >= 1", "player.item.sample/stome >= 1", "fetch/has", "sample/stome"),
        ("player.item.sample/stone >= 1", "world.dead.sample/brut >= 1", "fetch/has", "sample/brut"),
        ("player.item.sample/stone >= 1", "memory.world.no_such = 1", "fetch/has", "no_such"),
        ("\"quest.fetch.stage = 1\"", "\"quest.fetsh.stage = 1\"", "fetch/has", "fetsh"),
        ("Item(item: \"sample/plank\"", "Item(item: \"sample/plonk\"", "fetch/pay", "sample/plonk"),
        ("Stage(quest: \"fetch\", stage: 1)", "Stage(quest: \"fetch\", stage: -1)", "fetch/begin", "-1"),
        ("speaker.id is test/bo", "speaker.id is test/bob", "fetch/ask", "test/bob"),
        ("quest.fetch.stage = 1", "quest.fetch.stage >= 1", "fetch/has", "another stage"),
    ] {
        let e = refused(from, to);
        assert!(e.contains(rule) && e.contains(names), "{to}: {e}");
    }
}
