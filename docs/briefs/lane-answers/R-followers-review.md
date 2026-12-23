# Review fixes for followers (PR #18, review of 970ea2707; confirmed in code)
1. A follower stops following when the player draws a weapon, and stays behind at doors. `promote` (`mw_player_bevy/src/npc_fighters.rs`) turns every awake
   walker within `mw.combat.npc.promote_radius_m` (6 m) of a drawn weapon into a fighter and removes its `Mover`; followers stand at 3.66 m. The drive
   (`mw_walkers_bevy/src/directive_drive.rs`, `actors` query) and the door party (`follow_doors.rs`, `Company::bodies`) both ask for `&Mover`: no walk, not noted,
   not moved, not in the fare. The same for an escort and for a companion that fights something else. `sf_ai_bevy::body::AiBody` reads both kinds of body.
   Fix: a fighter without a fight of its own still follows or leads its leader; the door party and the fare count both kinds of body.
2. "Who fights the player gives the fight up" at the door is never reached in the game: `set_out` calls `drop_target(player)` only for noted actors, and an
   engaged one has no `Mover`. The test must use a real promoted fighter.
3. With #17 (bc470eebe): its three new `StartTravel` literals need `party: false` (`mw_exterior_bevy/src/long_life_tests.rs`, `sf_world_bevy/src/long_life_tests.rs`
   twice). Whoever merges second adds it.
4. `bring_in` returns false while the body has no `Mover`: a follower promoted right after arrival is placed at the landing again when the weapon is put
   away. A body that is there without a `Mover` counts as arrived.
Tests must run the real promotion, or its exact effect on the body, so that they can fail.
