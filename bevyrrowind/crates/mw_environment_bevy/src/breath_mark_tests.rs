//! Who drowns: the player's body whatever character it wears, and who is an `NPC_` record, as long as they are; made-up records.

use bevy_app::App;
use bevy_ecs::prelude::*;
use mw_actors::{CREATURE_KIND, NPC_KIND};
use mw_game_core::player::PlayerBody;
use sf_character_bevy::Character;
use sf_records::RecordId;
use sf_swim_bevy::Drowns;
use sf_tunables_bevy::TunablesPlugin;

#[test]
fn the_player_and_npc_records_are_marked_as_long_as_they_are_one() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    super::add(&mut app, super::BreathGmsts::default());
    let world = app.world_mut();
    let who = |kind: &str| Character::record(kind, RecordId::new("somebody"));
    let drowns = |world: &World, e| world.get::<Drowns>(e).is_some();
    let npc = world.spawn(who(NPC_KIND)).id();
    let creature = world.spawn(who(CREATURE_KIND)).id();
    let player = world.spawn(PlayerBody).id();
    let nobody = world.spawn_empty().id();
    assert_eq!([npc, creature, player, nobody].map(|e| drowns(world, e)), [true, false, true, false]);
    // Another character in the same place.
    world.entity_mut(npc).insert(who(CREATURE_KIND));
    world.entity_mut(creature).insert(who(&NPC_KIND.to_ascii_lowercase()));
    world.entity_mut(player).insert(who(CREATURE_KIND));
    assert_eq!([npc, creature, player].map(|e| drowns(world, e)), [false, true, true]);
    for e in [npc, creature, player] {
        world.entity_mut(e).remove::<Character>();
    }
    assert_eq!([npc, creature, player].map(|e| drowns(world, e)), [false, false, true], "no character: only the player");
    world.despawn(player);
    world.spawn(who(NPC_KIND)).despawn();
}
