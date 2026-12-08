//! The village (`levels/village.ron`, owner check IN-VILLAGE) over the real install and the last bake (skips without them).

use bevy::math::Vec3;
use mw_walkers_bevy::doing::LifePlaces;
use sf_ai::ActorKey;
use sf_ai_bevy::{AiActor, AiDirectives, AiSchedules};
use sf_scenekit_bevy::{ActiveKit, KitActions};

use super::live::{HZ, LiveLevel};

/// What the village shows, and what one of its places must hold for it: a placed record or a level spot (none: open ground).
const SHOWN: [(&str, &[&str]); 10] = [
    ("rest.sit", &["furn_com_rm_bench_02"]),
    ("tavern.drink_and_sit", &["furn_com_r_chair_01", "misc_com_tankard_01"]),
    ("tavern.drink_standing", &["furn_com_r_chair_01", "misc_com_tankard_01"]),
    ("rest.counter", &["furn_de_bar_01"]),
    ("rest.lean", &["mw/lean_wall"]),
    ("rest.warm_hands", &["light_pitfire00"]),
    ("rest.watch", &[]),
    ("rest.take_the_air", &[]),
    ("rest.kneel_inspect", &[]),
    ("rest.tipsy", &[]),
];

/// The level loads as the game runs it, everybody has a schedule and somebody has chosen something to do; each activity is
/// offered in a place that holds what it needs; the kit's actions exist.
#[test]
fn the_village_loads_and_its_people_choose() {
    let (_, level) = crate::level::find("village").expect("the village level");
    let Some(mut live) = LiveLevel::open("village", "green", &[]) else { return };
    for _ in 0..5 * HZ {
        live.app.update();
    }
    let people: Vec<(String, ActorKey)> = {
        let awake = live.awake();
        awake.into_iter().map(|(name, e)| (name, live.app.world().get::<AiActor>(e).expect("an AI actor").0)).collect()
    };
    let world = live.app.world();
    let (schedules, stacks) = (world.resource::<AiSchedules>(), world.resource::<AiDirectives>());
    let mut choosing = 0;
    for (name, key) in &people {
        assert!(schedules.rules().schedule_of(*key).is_some(), "{name} keeps no hours");
        let doing = stacks.get(*key).and_then(sf_ai::doing_of);
        println!("{name}: {}", doing.map_or("nothing", |d| d.activity.as_str()));
        choosing += usize::from(doing.is_some());
    }
    assert_eq!(people.len(), level.actors.len());
    assert!(choosing > 0, "nobody chose anything to do");

    let there: Vec<(&str, Vec3)> = (level.placed.iter().map(|p| (p.id.as_str(), p.at)))
        .chain(level.objects.iter().filter_map(|o| Some((o.interact.as_deref()?, o.at))))
        .collect();
    let places = world.resource::<LifePlaces>();
    let ws = crate::level::worldspace("village");
    let data = mw_ai::lab::AiLabData::builtin("village").expect("the village's AI data");
    let areas: Vec<_> = super::ai_lab_data::areas(&data, "village", &ws).collect();
    for (activity, needs) in SHOWN {
        let offered = areas.iter().any(|a| {
            let offers = places.kinds.iter().any(|(kind, offers)| *kind == a.kind && offers.iter().any(|(_, o)| o.activity.as_str() == activity));
            let middle = a.at.pos.to_f64().as_vec3();
            places.areas.get(&a.id).is_some() && offers && needs.iter().all(|n| there.iter().any(|(id, at)| id == n && at.distance(middle) <= a.reach_m))
        });
        assert!(offered, "{activity}: no place offers it with {needs:?}");
    }

    let (kit, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<KitActions>());
    kit.check_bindings(|t| t == "ai.labels", |a| actions.has(a)).expect("every row does something");
    for row in ["speed", "evening"] {
        live.press(row);
    }
    let world = live.app.world_mut();
    let things = world.query::<&sf_physics_bevy::ItemPivot>().iter(world).count();
    println!("{things} things in the world (without any nobody can drink)");
    // What they are at in the evening, by chance: printed only.
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for _ in 0..20 {
        for _ in 0..HZ {
            live.app.update();
        }
        let stacks = live.app.world().resource::<AiDirectives>();
        for d in people.iter().filter_map(|(_, key)| stacks.get(*key).and_then(sf_ai::doing_of)) {
            *seen.entry(d.activity.as_str().to_owned()).or_default() += 1;
        }
    }
    println!("19:00, person-seconds in 20 s at four times the speed: {seen:?}");
}
