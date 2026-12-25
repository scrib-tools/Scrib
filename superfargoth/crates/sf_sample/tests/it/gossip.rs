//! Word gets round: the goat is killed before its owner's eyes, and who only heard of it says from whom; unseen, nobody knows.

use sf_ai_bevy::memory::{AiMemory, AiMemorySettings};
use sf_combat_bevy::Combatant;
use sf_anim_bevy::Animator;
use sf_sample::Standing;
use sf_ui_bevy::Subtitles;

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;

/// `None`: the level's goat; else it stands there, and the player starts 4 m south of it.
fn yard(goat: Option<&str>) -> Run {
    let mut content = Content::load("gossip").expect("the level loads");
    if let Some(at) = goat {
        let text = BASE.text("assets/levels/gossip.ron").replacen("at: (0.0, 0.0, 1.0)", at, 1);
        content.level = Level::parse(&text).expect("the level parses");
    }
    let mut run = Run::new(content);
    run.app.world_mut().resource_mut::<AiMemorySettings>().swap_period_s = 1.0;
    run.frames(60);
    run
}

impl Run {
    fn kill_the_goat(&mut self) {
        let goat = self.creature(Vec3::new(0.0, 0.0, 1.0));
        let z = self.at(goat).z;
        assert!(self.until(&[KeyCode::KeyW, WALK], 400, |r| r.feet().z < z + 1.3), "stopped at {}", self.feet());
        self.swing();
        assert!(self.app.world().get::<Combatant>(goat).expect("a goat").fighter.dead(), "it lives, hit from {}", self.feet());
    }

    /// Through how many mouths each came to know of a deed.
    fn knows(&mut self) -> Vec<(String, u8)> {
        let world = self.app.world_mut();
        let people: Vec<_> = world.query::<&Standing>().iter(world).map(|p| (p.id.to_string(), sf_ids::ActorKey(p.placement.0))).collect();
        let (memory, settings) = (world.resource::<AiMemory>(), world.resource::<AiMemorySettings>());
        let recall = memory.recall(settings, sf_rpg::GameTime::default()).expect("people remember here");
        let mut all: Vec<_> = people.into_iter().filter_map(|(id, key)| Some((id, recall.store.known(key, &recall.rules).first()?.hops))).collect();
        all.sort();
        all
    }
}

#[test]
fn who_saw_it_says_so_and_who_heard_it_says_from_whom() {
    let mut run = yard(None);
    run.kill_the_goat();
    run.frames(400);
    assert_eq!(run.knows(), [("sample/cora".to_owned(), 0), ("sample/dora".to_owned(), 1), ("sample/emil".to_owned(), 2)]);
    run.walk_to(KeyCode::KeyW, "Talk to Cora");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "I saw you kill my goat.");
    run.tap(KeyCode::Escape);
    assert!(run.until(&[KeyCode::KeyA, WALK], 200, |r| r.feet().x < -1.0));
    assert!(run.until(&[KeyCode::KeyW, WALK], 400, |r| r.feet().z < -4.7), "stopped at {}", run.feet());
    run.walk_to(KeyCode::KeyD, "Talk to Dora");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "Cora says you killed a goat.");
}

#[test]
fn unseen_nobody_ever_knows() {
    // Behind Cora's back.
    let mut run = yard(Some("at: (-12.0, 0.0, -20.0)"));
    let goat = run.creature(Vec3::new(-12.0, 0.0, -20.0));
    let player = run.player;
    run.app.world_mut().write_message(sf_combat_bevy::CombatantDied { who: goat, killer: Some(player) });
    run.app.world_mut().get_mut::<ActionBody>(player).expect("a body").loco.position = WorldPos::from_f64(bevy::math::DVec3::new(-12.0, 0.1, -18.5));
    run.frames(400);
    assert!(run.knows().is_empty(), "{:?}", run.knows());
    run.app.world_mut().get_mut::<ActionBody>(player).expect("a body").loco.position = WorldPos::from_f64(bevy::math::DVec3::new(0.0, 0.1, -1.5));
    run.frames(30);
    run.walk_to(KeyCode::KeyW, "Talk to Cora");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "That is my goat. It gives good milk.");
}

#[test]
fn a_save_remembers_what_people_know() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::saving(Content::load("gossip").expect("the level loads"), Some(folder.path()));
    run.frames(60);
    run.kill_the_goat();
    let knew = run.knows();
    assert_eq!(knew, [("sample/cora".to_owned(), 0)]);
    run.tap(KeyCode::F5);
    run.frames(60);
    run.app.world_mut().resource_mut::<AiMemory>().store = sf_ai::memory::MemoryStore::default();
    assert!(run.knows().is_empty());
    run.tap(KeyCode::F9);
    run.frames(120);
    assert_eq!(run.knows(), knew);
}

#[test]
fn news_is_said_aloud_face_to_face() {
    let content = Content::load("gossip").expect("the level loads");
    let mut run = Run::dressed(content);
    run.app.world_mut().resource_mut::<AiMemorySettings>().swap_period_s = 8.0; // longer than one exchange of words
    let (before, dora) = (run.stands("sample/cora").rotation, run.stands("sample/dora").translation);
    run.kill_the_goat();
    // Behind the wall one hears half as far.
    assert!(run.until(&[KeyCode::KeyD, WALK], 200, |r| r.feet().x > 1.5), "stopped at {}", run.feet());
    let (mut heard, mut faced, mut gestured) = (Vec::<String>::new(), false, false);
    for _ in 0..2400 {
        run.frames(1);
        let shown: Vec<_> = run.app.world().resource::<Subtitles>().queue().visible().iter().map(|t| t.text.clone()).collect();
        for line in shown {
            if !heard.contains(&line) {
                heard.push(line);
            }
        }
        let cora = run.stands("sample/cora");
        faced |= (cora.rotation * Vec3::Z).dot((dora - cora.translation).with_y(0.0).normalize()) > 0.99;
        gestured |= run.talks();
    }
    let told = ["Cora: That stranger killed my goat. I saw it.", "Dora: Then I will keep my eyes open.", "Dora: Cora says that stranger killed a goat.", "Emil: Then I will keep my eyes open."];
    assert_eq!(heard, told);
    assert!(faced, "Cora never faced Dora");
    assert!(gestured, "nobody moved while speaking");
    assert!(!run.talks(), "somebody still gestures");
    assert!(run.stands("sample/cora").rotation.angle_between(before) < 0.01, "Cora does not stand as before");
}

impl Run {
    fn stands(&mut self, who: &str) -> Transform {
        let world = self.app.world_mut();
        *world.query::<(&Standing, &Transform)>().iter(world).find(|(p, _)| p.id.as_str() == who).expect("they stand there").1
    }

    /// Whether anybody's figure is told that it speaks.
    fn talks(&mut self) -> bool {
        let world = self.app.world_mut();
        world.query::<&Animator>().iter(world).any(|a| a.param("talk").is_some_and(|id| a.instance.params.get(id)[0] > 0.0))
    }
}
