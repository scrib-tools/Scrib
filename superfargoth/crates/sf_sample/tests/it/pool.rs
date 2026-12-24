//! Water: into the pool and out again, down and up, short of breath, drowned; who stands under water; a level without any.

use bevy::ecs::change_detection::Tick;
use bevy::ecs::schedule::{Schedules, SystemSet};
use sf_action_bevy::PhysicsHeld;
use sf_combat_bevy::{Combatant, CombatantDied};
use sf_controller::MoverMode;
use sf_records::{RecordFormat, apply_record_file};
use sf_swim_bevy::breath::Breath;
use sf_swim_bevy::{Drowns, Sinks, SwimSystems};
use sf_tunables_bevy::{SetBy, SetTunable, Tunables};
use sf_ui_screens::{DeathScreen, HudView};

use super::*;

const DIVE: KeyCode = KeyCode::ControlLeft;
const FAR: Vec3 = Vec3::new(0.0, 0.0, -9.0);

/// Every death told of.
#[derive(Resource, Default)]
struct Deaths(Vec<Entity>);

impl Run {
    /// In the pool level, its breath and its harm these many seconds and health a second.
    fn at_the_pool(hold_s: f32, damage: f32) -> Self {
        Self::at_the_pool_saving(hold_s, damage, None)
    }

    fn at_the_pool_saving(hold_s: f32, damage: f32, folder: Option<&std::path::Path>) -> Self {
        let mut run = Self::built(Content::load("pool").expect("the pool loads"), folder, false, |app| {
            app.init_resource::<Deaths>();
            app.add_systems(Last, |mut died: MessageReader<CombatantDied>, mut all: ResMut<Deaths>| all.0.extend(died.read().map(|d| d.who)));
        });
        for (name, value) in [("swim.breath.hold_s", hold_s), ("swim.breath.damage_per_s", damage)] {
            run.app.world_mut().write_message(SetTunable::new(name, value.to_string(), SetBy::Console));
        }
        run.frames(30);
        run
    }

    fn swims(&self) -> bool {
        matches!(self.body().loco.mode, MoverMode::Swim { .. })
    }

    /// From the start into the deep water between the ramp and the far stairs.
    fn swimming(hold_s: f32, damage: f32) -> Self {
        let mut run = Self::at_the_pool(hold_s, damage);
        assert!(run.until(&[KeyCode::KeyW], 600, |r| r.swims() && r.feet().z < 6.0), "no water at {}", run.feet());
        run
    }

    fn breath_shown(&self) -> Option<f32> {
        self.app.world().resource::<HudView>().bars.iter().find(|b| b.id == "breath").map(|b| b.current)
    }

    fn deaths_of(&self, who: Entity) -> usize {
        self.app.world().resource::<Deaths>().0.iter().filter(|e| **e == who).count()
    }

    fn marked<C: Component>(&self, who: Entity) -> bool {
        self.app.world().get::<C>(who).is_some()
    }
}

#[test]
fn one_walks_in_swims_across_and_climbs_the_stairs() {
    let mut run = Run::at_the_pool(15.0, 10.0);
    assert!(run.grounded() && !run.swims() && run.feet().y.abs() < 0.05, "it starts on the bank, at {}", run.feet());
    let mut swam = false;
    run.key(KeyCode::KeyW, true);
    let out = (0..2400).any(|_| {
        run.frames(1);
        swam |= run.swims();
        run.grounded() && run.feet().z < FAR.z
    });
    run.key(KeyCode::KeyW, false);
    assert!(swam && out && run.feet().y > -0.05, "swam {swam}, now at {}", run.feet());
    assert!(run.breath_shown().is_none() && !run.marked::<Breath>(run.player), "its head was out all the way");
}

#[test]
fn the_ramp_leads_out_too() {
    let mut run = Run::swimming(15.0, 10.0);
    assert!(run.until(&[KeyCode::KeyA], 600, |r| r.feet().x < -3.0), "at {}", run.feet());
    assert!(run.until(&[KeyCode::KeyS], 1200, |r| r.grounded() && r.feet().z > 8.5), "at {}", run.feet());
    assert!(run.feet().y > -0.05 && !run.swims(), "at {}", run.feet());
}

#[test]
fn it_floats_dives_with_the_key_and_the_breath_shows_until_it_is_back() {
    let mut run = Run::swimming(15.0, 10.0);
    run.frames(120);
    let top = run.feet().y;
    assert!((top + 0.2 + 0.75 * 1.8).abs() < 0.02, "it floats at {top}");
    assert!(run.breath_shown().is_none());
    assert!(run.until(&[DIVE], 600, |r| r.feet().y < -3.5), "it dives to {}", run.feet());
    let short = run.breath_shown().expect("the breath shows");
    assert!(short < 100.0 && short.fract() == 0.0);
    // Up by itself, and faster with the key.
    let from = run.feet().y;
    run.frames(60);
    let by_itself = run.feet().y - from;
    let from = run.feet().y;
    run.key(KeyCode::Space, true);
    run.frames(60);
    run.key(KeyCode::Space, false);
    assert!(by_itself > 0.1 && run.feet().y - from > by_itself, "{by_itself} m, then {} m", run.feet().y - from);
    assert!(run.until(&[KeyCode::Space], 600, |r| r.breath_shown().is_none()), "the breath is not back");
    assert!((run.feet().y - top).abs() < 0.02 && run.whole_health(), "it lost health");
}

impl Run {
    fn whole_health(&self) -> bool {
        let pool = self.app.world().get::<Combatant>(self.player).expect("they fight").fighter.vitals.health;
        pool.cur.to_bits() == pool.max.to_bits()
    }
}

#[test]
fn up_in_time_one_is_hurt_and_lives() {
    let mut run = Run::swimming(2.0, 20.0);
    let me = run.player;
    assert!(run.until(&[DIVE], 1200, |r| r.health(me) < 80.0), "no harm");
    assert!(run.until(&[KeyCode::Space], 900, |r| r.breath_shown().is_none()), "the breath is not back");
    let left = run.health(me);
    assert!(left > 0.0 && left < 80.0);
    run.frames(120);
    assert!(run.health(me).to_bits() == left.to_bits() && run.deaths_of(me) == 0);
}

#[test]
fn too_long_under_water_one_drowns_once_sinks_and_comes_back() {
    let mut run = Run::swimming(2.0, 50.0);
    let me = run.player;
    run.key(DIVE, true);
    assert!((0..1200).any(|_| { run.frames(1); run.health(me) <= 0.0 }), "it lives");
    run.key(DIVE, false);
    let screen = |r: &Run| r.app.world().iter_entities().any(|e| e.get::<DeathScreen>().is_some_and(|s| s.focus().is_some()));
    assert!(run.until(&[], 900, screen), "no screen");
    assert_eq!(run.deaths_of(me), 1);
    assert!(run.marked::<PhysicsHeld>(me) && run.feet().y < -3.95, "the body lies on the bottom, not at {}", run.feet());
    assert!(!run.marked::<Breath>(me) && run.breath_shown().is_none());
    run.tap(KeyCode::Enter);
    run.frames(30);
    assert!(run.player != me && run.whole_health() && run.marked::<Drowns>(run.player) && !run.marked::<Sinks>(run.player));
    assert!(run.feet().z > 8.0 && run.grounded(), "back at {}", run.feet());
}

#[test]
fn who_stands_under_water_drowns_if_it_needs_air() {
    let mut run = Run::at_the_pool(2.0, 50.0);
    let (digger, crab) = (run.creature(Vec3::new(3.5, -4.0, 3.0)), run.creature(Vec3::new(3.5, -4.0, -1.0)));
    let stood = [run.at(digger), run.at(crab)];
    let full = run.health(crab);
    assert!(run.until(&[], 900, |r| r.health(digger) <= 0.0), "it lives");
    run.frames(300);
    assert!(run.at(digger).distance(stood[0]) < 0.05 && run.at(crab).distance(stood[1]) < 0.05, "they float");
    assert!(run.deaths_of(digger) == 1 && run.marked::<PhysicsHeld>(digger));
    assert!(run.health(crab).to_bits() == full.to_bits() && run.deaths_of(crab) == 0 && !run.marked::<Breath>(crab));
    let world = run.app.world_mut();
    let lies = world.query_filtered::<(&ChildOf, &Transform), With<sf_sample::Figure>>().iter(world).find(|(of, _)| of.parent() == digger);
    assert!((lies.expect("a drawn body").1.rotation * Vec3::Y).y < 0.1, "the drowned one does not lie");
}

#[test]
fn a_load_brings_the_drowned_back_lying_on_the_bottom() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_the_pool_saving(2.0, 50.0, Some(folder.path()));
    let at = Vec3::new(3.5, -4.0, 3.0);
    let old = run.creature(at);
    assert!(run.until(&[], 900, |r| r.health(old) <= 0.0), "it lives");
    run.tap(KeyCode::F5);
    run.frames(120);
    run.tap(KeyCode::F9);
    run.frames(300);
    let new = run.creature(at);
    assert!(new != old && run.health(new) <= 0.0 && run.deaths_of(new) == 0, "it died again");
    assert!(run.marked::<PhysicsHeld>(new) && !run.marked::<Breath>(new) && run.at(new).distance(at) < 0.05, "at {}", run.at(new));
}

/// How many systems the fixed step has, and how many of them run in a second.
fn fixed_systems(run: &mut Run) -> (usize, usize) {
    let last = |run: &Run| -> Vec<Tick> {
        let schedule = run.app.world().resource::<Schedules>().get(FixedUpdate).expect("a fixed step");
        schedule.systems().expect("it ran").map(|(_, s)| s.get_last_run()).collect()
    };
    let before = last(run);
    run.frames(60);
    let ran = last(run).into_iter().zip(&before).filter(|(now, before)| now != *before).count();
    (before.len(), ran)
}

/// The same basin with nobody in it, dry and full: the fixed step has seven systems more with water (three of swimming, two of breath,
/// two of the sample), and of these only swimming asks where anybody is.
#[test]
fn a_dry_level_has_none_of_it_and_a_wet_one_rests_when_nobody_is_in() {
    let [dry, wet] = [false, true].map(|wet| {
        let mut content = Content::load("pool").expect("the pool loads");
        content.level.placed.clear();
        content.level.water = content.level.water.filter(|_| wet);
        let mut run = Run::new(content);
        run.frames(30);
        assert_eq!(run.marked::<Drowns>(run.player), wet);
        // Told of all the same, so that a record for one is no mistake.
        let store = run.app.world().resource::<Tunables>();
        assert!(["swim.enter_fraction", "move.swim.speed_scale"].iter().all(|n| store.id(n).is_some()));
        let hold = store.id_of(&sf_water::breath::HOLD_S).expect("it is told of");
        assert!((store.read(hold) - 15.0).abs() < 1e-6, "the record's");
        let sets = [SwimSystems::Swim, SwimSystems::Breathe].map(|set| {
            let schedule = run.app.world().resource::<Schedules>().get(FixedUpdate).expect("a fixed step");
            schedule.graph().systems_in_set(set.intern()).into_iter().flatten().count()
        });
        assert_eq!(sets, if wet { [2, 1] } else { [0, 0] });
        fixed_systems(&mut run)
    });
    assert_eq!((wet.0 - dry.0, wet.1 - dry.1), (7, 3), "dry {dry:?}, wet {wet:?}");
}

#[test]
fn a_swimmer_nobody_is_stops_the_start() {
    let mut content = Content::load("start").expect("the sample's files load");
    let text = "[define(kind: \"sample.swimmer\", id: \"sample/nobody\", value: (drowns: true))]";
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, text, RecordFormat::Ron).expect("the record parses");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let refused = SamplePlugin::new(content).err().expect("it is refused");
    assert!(refused.contains("sample/nobody") && refused.contains("sample.swimmer"), "{refused}");
}
