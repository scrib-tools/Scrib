//! Headless: whom an enforcer looks for ([`crate::pursuit::seek_wanted`]).

use bevy_app::{App, FixedUpdate};
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiPerceptionSettings, AiSeeks};
use sf_ids::{ActorKey, PlayerKey};
use sf_tunables_bevy::{SetBy, SetTunable};

use super::*;
use crate::tests_arrest::{P, app, jur};

const WANTED: PerceptTarget = PerceptTarget::Player(PlayerKey(1));

fn sought(app: &mut App, guard: Entity) -> Vec<PerceptTarget> {
    app.world_mut().run_schedule(FixedUpdate);
    app.world().get::<AiSeeks>(guard).map_or_else(Vec::new, |s| s.0.clone())
}

#[test]
fn only_the_law_that_wants_a_player_looks_for_it_and_only_while_it_does() {
    let mut app = app(0, 0);
    let mut guard = |key, law| app.world_mut().spawn((AiActor(ActorKey(key)), LawEnforcer(jur(law)))).id();
    let (here, elsewhere) = (guard(7, "a"), guard(8, "b"));
    let quarry = PerceptTarget::Actor(ActorKey(50));
    app.world_mut().entity_mut(elsewhere).insert(AiSeeks(vec![quarry]));
    assert!(sought(&mut app, here).is_empty(), "nobody is wanted");

    app.world_mut().resource_mut::<CrimeView>().bounties.insert((P, jur("a")), 60);
    assert_eq!(sought(&mut app, here), [WANTED]);
    assert_eq!(sought(&mut app, elsewhere), [quarry], "another law, and its own quarry kept");

    app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "false", SetBy::Console));
    app.update();
    assert!(sought(&mut app, here).is_empty(), "switched off");
    app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "true", SetBy::Console));
    app.update();
    assert_eq!(sought(&mut app, here), [WANTED]);

    app.world_mut().insert_resource(AiPerceptionSettings::default());
    app.world_mut().resource_mut::<AiPerceptionSettings>().awareness.sought_alertness = 1.0;
    assert!(sought(&mut app, here).is_empty(), "no faster than a stranger: no mark, which would be a concern");
    assert_eq!(sought(&mut app, elsewhere), [quarry], "others' marks stay");
    app.world_mut().resource_mut::<AiPerceptionSettings>().awareness.sought_alertness = 2.0;
    assert_eq!(sought(&mut app, here), [WANTED]);

    app.world_mut().resource_mut::<CrimeView>().bounties.insert((P, jur("a")), 0);
    assert!(sought(&mut app, here).is_empty(), "paid");
    assert_eq!(sought(&mut app, elsewhere), [quarry]);
}
