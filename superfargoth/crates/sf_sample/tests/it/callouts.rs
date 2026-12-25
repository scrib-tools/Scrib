//! What foes shout (call-outs.md): lost behind a wall, found again, badly hurt, a friend down; muffled by a wall; off, only the first shout.

use sf_ai::PerceptTarget;
use sf_ai_bevy::AiAwareness;
use sf_ids::PlayerKey;
use sf_rpg::barks::{BarkCue, BarkUrgency};
use sf_rpg::rules::DialogueTick;
use sf_ui_bevy::WordsOverHead;
use sf_ui_screens::talk_host::BarkSettings;

use super::*;

/// The brutes' places.
const LEFT: Vec3 = Vec3::new(-2.0, 0.0, -6.0);
const RIGHT: Vec3 = Vec3::new(2.0, 0.0, -6.0);
/// Behind the wall's middle.
const HIDDEN: Vec3 = Vec3::new(8.0, 0.1, 7.5);

/// Before the brutes, near enough to be seen.
const SEEN: Vec3 = Vec3::new(0.0, 0.1, 1.0);

fn yard(on: bool) -> Run {
    let mut content = Content::load("callouts").expect("the level loads");
    attack::set(&mut content, "ai.callouts.enabled", if on { "true" } else { "false" });
    let mut run = Run::new(content);
    // The queue's wall-clock budget puts a line off on a busy machine; these tests are about which.
    run.app.world_mut().resource_mut::<BarkSettings>().tick_budget_ms = 60_000.0;
    run
}

impl Run {
    fn move_to(&mut self, at: Vec3) {
        let player = self.player;
        self.app.world_mut().get_mut::<ActionBody>(player).expect("a body").loco.position = WorldPos::ORIGIN.offset(at);
    }

    fn over(&self, who: Entity) -> Option<String> {
        self.app.world().get::<WordsOverHead>(who).map(|w| w.text.clone())
    }

    /// Everything said for `n` frames, each line once; the player is kept alive.
    fn hears(&mut self, n: u32) -> Vec<String> {
        let mut said: Vec<String> = Vec::new();
        for _ in 0..n {
            self.frames(1);
            let player = self.player;
            let mut fighter = self.app.world_mut().get_mut::<sf_combat_bevy::Combatant>(player).expect("it fights");
            fighter.fighter.vitals.health.cur = fighter.fighter.vitals.health.max;
            let world = self.app.world_mut();
            for w in world.query::<&WordsOverHead>().iter(world) {
                if !said.contains(&w.text) {
                    said.push(w.text.clone());
                }
            }
        }
        said
    }

    /// Goes on until these words stand over a head, `most` frames; what else was said is told when they never come.
    fn hears_say(&mut self, words: &str, most: u32) {
        let mut said = Vec::new();
        let there = (0..most).any(|_| {
            said.extend(self.hears(1));
            said.last().is_some_and(|w| w == words)
        });
        said.dedup();
        let world = self.app.world_mut();
        let bands: Vec<_> = world.query::<&AiAwareness>().iter(world).map(|a| a.0.band(PerceptTarget::Player(PlayerKey(1)))).collect();
        assert!(there, "not `{words}` but {said:?}, {bands:?}");
    }

    /// Leaves `who` this much health, so that one blow of the player's decides.
    fn weaken(&mut self, who: Entity, health: f32) {
        self.app.world_mut().get_mut::<sf_combat_bevy::Combatant>(who).expect("it fights").fighter.vitals.health.cur = health;
    }

    /// Strikes `who` from right before it, until `done`.
    fn strikes(&mut self, who: Entity, done: impl Fn(&Self) -> bool) -> Vec<String> {
        let mut said = Vec::new();
        for _ in 0..20 {
            let at = self.at(who);
            self.move_to(at + Vec3::new(0.0, 0.1, 1.1));
            self.mouse(true);
            said.extend(self.hears(3));
            self.mouse(false);
            said.extend(self.hears(45));
            if done(self) {
                break;
            }
        }
        said
    }
}

#[test]
fn it_says_that_it_lost_you_and_found_you_and_the_words_go() {
    let mut run = yard(true);
    run.move_to(SEEN);
    run.hears_say("There you are!", 600);
    run.move_to(HIDDEN);
    run.hears_say("Where did you go?", 600);
    let world = run.app.world_mut();
    let hunts = world.query::<(Entity, &WordsOverHead)>().iter(world).find(|(_, w)| w.text == "Where did you go?").expect("the one who says it").0;
    // The gap between two lines of one.
    run.hears(130);
    let ahead = sf_controller::forward(run.app.world().get::<ActionBody>(hunts).expect("a body").loco.motion.yaw);
    let at = run.at(hunts);
    run.move_to(at + 2.0 * ahead + 0.1 * Vec3::Y);
    run.hears_say("Found you!", 240);
    run.move_to(Vec3::new(0.0, 0.1, 28.0));
    run.frames(480);
    let world = run.app.world_mut();
    assert!(world.query::<&WordsOverHead>().iter(world).all(|w| w.text != "Found you!"), "it still stands there");
}

#[test]
fn a_blow_makes_it_cry() {
    let mut run = yard(true);
    run.move_to(SEEN);
    let one = run.creature(LEFT);
    let whole = run.health(one);
    let before = run.hears(480);
    let met = run.health(one);
    // Struck by the other meanwhile, it cried then, and is not due again yet.
    let said = run.strikes(one, |r| r.health(one) < met);
    let cried = |said: &[String]| said.iter().any(|w| w == "Ow!");
    assert_eq!(cried(&before), met < whole, "{before:?}, {met} of {whole}");
    assert!(cried(&before) || cried(&said), "{before:?}, then {said:?}, {} left of {met} of {whole}", run.health(one));
}

#[test]
fn badly_hurt_it_says_so_and_the_other_says_that_it_fell() {
    let mut run = yard(true);
    // Without the cry at any blow: said just before, it silences the bad wound (call-outs.md "Open").
    let def = |on, say: &str, below| sf_ai::CalloutDef { on, say: say.into(), urgency: BarkUrgency::Combat, after_s: 0.0, again_s: 8.0, chance: 1.0, below, within_m: 20.0 };
    let two = [("hurt", def(sf_ai::CallOn::Hurt, "bark.hurt", Some(0.35))), ("friend", def(sf_ai::CallOn::FriendDown, "bark.friend_down", None))];
    let refused = run.app.world_mut().resource_mut::<sf_ai_bevy::AiCallouts>().set(two.map(|(id, d)| (id.into(), d)));
    assert!(refused.is_empty(), "{refused:?}");
    run.move_to(SEEN);
    run.hears(480);
    let one = run.creature(LEFT);
    run.weaken(one, 25.0);
    let said = run.strikes(one, |r| r.health(one) < 21.0);
    assert!(said.contains(&"That hurt badly!".to_owned()), "{said:?}, {} left", run.health(one));
    run.hears(360);
    run.weaken(one, 5.0);
    let mut said = run.strikes(one, |r| r.health(one) <= 0.0);
    said.extend(run.hears(30));
    assert!(said.contains(&"You killed them!".to_owned()), "{said:?}, {} left", run.health(one));
    assert!(run.over(one).is_none(), "the dead speak");
}

#[test]
fn switched_off_only_the_first_shout_is_left() {
    let mut run = yard(false);
    run.move_to(SEEN);
    let mut said = run.hears(600);
    run.move_to(HIDDEN);
    said.extend(run.hears(420));
    // Each fight begins with it, so whoever starts another says it again; no call-out comes with it.
    assert!(!said.is_empty() && said.iter().all(|w| w == "There you are!"), "{said:?}");
}

/// 25 m off: through a wall that is too far, in the open it is not.
#[test]
fn a_far_speaker_behind_a_wall_is_not_heard() {
    let heard = |at: Vec3| {
        let mut run = yard(true);
        run.move_to(at);
        run.frames(5);
        let world = run.app.world_mut();
        let speaker = world.query::<(&sf_ai_bevy::AiActor, &Transform)>().iter(world).find(|(_, t)| t.translation.distance(RIGHT) < 1.0).expect("a brute").0.0;
        world.write_message(BarkCue::new(speaker, "bark.lost", BarkUrgency::Alarm, DialogueTick(0)));
        run.hears(5).len()
    };
    assert_eq!((heard(Vec3::new(14.0, 0.1, 16.0)), heard(Vec3::new(-14.0, 0.1, 16.0))), (0, 1));
}

/// Loaded while one searches: no words are left, and nobody gives up on whom they never sought.
#[test]
fn a_load_leaves_no_words_behind() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::saving(Content::load("callouts").expect("the level loads"), Some(folder.path()));
    run.app.world_mut().resource_mut::<BarkSettings>().tick_budget_ms = 60_000.0;
    run.frames(60);
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.move_to(SEEN);
    run.hears_say("There you are!", 600);
    run.move_to(HIDDEN);
    run.hears_say("Where did you go?", 600);
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    assert_eq!(run.hears(400), Vec::<String>::new());
}
