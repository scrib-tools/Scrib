# A weapon breaks a crate (C14): state on 2026-12-23, after swings, arrows and breakables as data

**Built, on by default, headless only:** `sf_combat_bevy/src/swing_path.rs` sends `BladeSwept` for every open blade row (player, NPCs, creatures); `mw_rpg_bevy/src/prop_blows.rs` turns it into a
`Blow` (weapon record's damage, fists by `bash_fist_force`, creatures the middle of their range); `sf_interaction_bevy/src/blow.rs` casts it against the bodies, writes one `PropDamage` per blow and
object, and `BlowLanded`. A wall in front stops the blow. `sf_combat` is untouched. Nothing in a fight reads these messages, so hits on people should be as before (tested: who stands behind a crate loses the same with and without it).
Clippy of the four crates and the three census and wiki checks: clean. `cargo hakari` and `cargo deny` were not run (not installed here): `sf_interaction_bevy` has a new optional `sf_controller`.

**Arrows and throws, done** (`prop_blows.rs` `flights`). **Breakables as data, done** (`mw_interaction/src/break_class.rs`, `base/records/breakables.ron`; tests get the classes with `BreakClasses::from_files`). **Slice 1, done:** `mw_rpg_bevy/src/prop_attack_tests.rs` goes from the attack button to the broken box, the culprit and the loot. A level swing at 1.25 m passed over a crate 0.8 m high: `BlowWay::Swing` now
also asks what stands low under the way (`interact.blow.low_m`). A fighter without `InteractionUser` is named by its `CombatSheet`'s owner.

**Left, in this order: 4 the lab, 2 the cue, 5 the pieces** (the numbers are old names)
2. The cue. Look: `mw_player_bevy/src/surface_fx.rs` `show` reads `BlowLanded` too, by the material's tag (`TagId::of(record id)` over `sf.fx.surface`); a fixed crate also gives a `SwingMetWorld` for the same contact, so drop
   that one when a `BlowLanded` lies within ~0.6 m in the last ticks. Rows `clay`, `glass`, `cloth` in `base/records/surface_fx.ron`. Sound: nothing plays one for a blow; `sf.audio.impact` rows have `cloth` and `wood`, not
   `clay` and `glass` ("Item Misc Down", "Item Potion Down" exist); see how `sf_audio_bevy/src/contacts.rs` plays an `ImpactMap` cue.
4. The lab: a crate and a pot in `touch-lab`, texts, kit check IN-BREAK, visual-check entry. Check first that a level's object disappears when it breaks (removal goes through `ActivePlacements`).
5. BG-155 (pieces keep their size). BG-139 is in main, with its test (`sf_interaction_bevy` `a_carried_and_dropped_object_breaks_where_its_body_is`).
A weapon does not bash a locked door or chest: out of scope. Then `IN-HAND-PLAN.md`.
