# A weapon breaks a crate (C14): state on 2026-12-23, after slice 1 (attack button to loot)

**Built, on by default, headless only:** `sf_combat_bevy/src/swing_path.rs` sends `BladeSwept` for every open blade row (player, NPCs, creatures); `mw_rpg_bevy/src/prop_blows.rs` turns it into a
`Blow` (weapon record's damage, fists by `bash_fist_force`, creatures the middle of their range); `sf_interaction_bevy/src/blow.rs` casts it against the bodies, writes one `PropDamage` per blow and
object, and `BlowLanded`. A wall in front stops the blow. `sf_combat` is untouched. Nothing in a fight reads these messages, so hits on people should be as before (tested: who stands behind a crate loses the same with and without it).
Clippy of the four crates and the three census and wiki checks: clean. `cargo hakari` and `cargo deny` were not run (not installed here): `sf_interaction_bevy` has a new optional `sf_controller`.

**Slice 1, done:** `mw_rpg_bevy/src/prop_attack_tests.rs` goes from the attack button to the broken box, the culprit and the loot. A level swing at 1.25 m passed over a crate 0.8 m high: `BlowWay::Swing` now
also asks what stands low under the way (`interact.blow.low_m`). A fighter without `InteractionUser` is named by its `CombatSheet`'s owner.

**Left, in this order**
1. Arrows and throws, in `prop_blows.rs`, no change in `sf_combat*`: a system after `CombatSystems::Delivery`, before `shot::land` (it drops the flight from `ShotsInFlight`) and before `BlowSystems`. Per token a `Local`
   with the last place (first: `ProjectileSpawned.launch.from`) and the culprit; every tick a `Blow` from the last place to `Projectile::pos`, at the end to `ended.at`, a little past it only for `End::World`, nothing for `Cleared`.
   `BlowWay::Flight` (built, tested: spent on the first object), kind `arrow` for thrown too, amount `flying.shot.power.damage`, `nr` = token with the high bit set. The way of every tick is what meets light pots, which the flight
   passes; there is no way to end a flight from outside, so it flies on. The rig: `yard` of `prop_attack_tests.rs` with `bent_stick`.
2. The cue. Look: `mw_player_bevy/src/surface_fx.rs` `show` reads `BlowLanded` too, by the material's tag (`TagId::of(record id)` over `sf.fx.surface`); a fixed crate also gives a `SwingMetWorld` for the same contact, so drop
   that one when a `BlowLanded` lies within ~0.6 m in the last ticks. Rows `clay`, `glass`, `cloth` in `base/records/surface_fx.ron`. Sound: nothing plays one for a blow; `sf.audio.impact` rows have `cloth` and `wood`, not
   `clay` and `glass` ("Item Misc Down", "Item Potion Down" exist); see how `sf_audio_bevy/src/contacts.rs` plays an `ImpactMap` cue.
3. Breakables as data: the Rust name tables of `mw_interaction/src/breakable.rs` as a record file, patchable, baskets (BG-156) a row, a made-up mod's row as the test.
4. The lab: a crate and a pot in `touch-lab`, texts, kit check IN-BREAK, visual-check entry. Check first that a level's object disappears when it breaks (removal goes through `ActivePlacements`).
5. BG-155 (pieces keep their size). BG-139 is in main, with its test (`sf_interaction_bevy` `a_carried_and_dropped_object_breaks_where_its_body_is`).
A weapon does not bash a locked door or chest: out of scope. Then `IN-HAND-PLAN.md`.
