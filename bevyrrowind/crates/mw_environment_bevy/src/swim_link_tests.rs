//! The player's body names the host character's entity as its sheet's, whichever of the two comes first, and nobody else's.

use bevy_app::App;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_swim_bevy::SheetElsewhere;
use sf_tunables_bevy::TunablesPlugin;

#[test]
fn the_players_body_is_linked_to_the_host_character() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    super::add(&mut app, None);
    let world = app.world_mut();
    let guest = PlayerCharacter { key: sf_stats_bevy::sf_stats::PlayerKey(HOST_KEY.0 + 1) };
    world.spawn(guest);
    let early = world.spawn(PlayerBody).id();
    let npc = world.spawn_empty().id();
    assert_eq!(world.get::<SheetElsewhere>(early), None, "no host character yet");
    let host = world.spawn(PlayerCharacter { key: HOST_KEY }).id();
    let late = world.spawn(PlayerBody).id();
    for body in [early, late] {
        assert_eq!(world.get::<SheetElsewhere>(body), Some(&SheetElsewhere(host)));
    }
    assert_eq!(world.get::<SheetElsewhere>(npc), None);
    world.despawn(host);
    let anew = world.spawn(PlayerCharacter { key: HOST_KEY }).id();
    assert_eq!(world.get::<SheetElsewhere>(late), Some(&SheetElsewhere(anew)), "a new character");
}
