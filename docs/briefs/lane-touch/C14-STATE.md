# A weapon breaks a crate (C14): state on 2026-12-23, after what is kept and vandalism

**Built, on by default, headless only:** swings, arrows and throws break registered objects (wiki `interaction.md` "Blows (C14)"), breakables are records, a
break never destroys or clears what the player would miss ("Kept"), breaking what is someone's is one vandalism ("Told"), a blow goes through the registered
objects once and then asks only those near it.

**Left, in this order, one commit each:**
1. The lab: a crate with loot and a pot in `bevyrrowind/base/levels/touch-lab.ron`, texts, kit check IN-BREAK, visual-check entry, a headless test over the shipped
   files (`mw_exterior_bevy` `level::touch_lab_tests`). Check first that a level's object disappears when it breaks: `mw_rpg_bevy` `breakable.rs` `take_out_whole` goes
   through `ActivePlacements::remove_live`, else the overlay and the `LiveRoot` / `ItemPivot` with that id; nobody has looked whether a level's object has any of these.
2. The cue. Look: `mw_player_bevy/src/surface_fx.rs` `show` reads `BlowLanded` too, by the material's tag (`TagId::of(record id)` over `sf.fx.surface`); a fixed crate also gives a
   `SwingMetWorld` for the same contact, so drop that one when a `BlowLanded` lies within ~0.6 m in the last ticks. Rows `clay`, `glass`, `cloth` in
   `base/records/surface_fx.ron`. Sound: nothing plays one for a blow; `sf.audio.impact` rows have `cloth` and `wood`, not `clay` and `glass` ("Item Misc Down", "Item Potion
   Down" exist); see how `sf_audio_bevy/src/contacts.rs` plays an `ImpactMap` cue.
3. BG-155: pieces keep their size as they go away (`sf_interaction_bevy/src/debris.rs` `fade`): dither or alpha fade if the material path has it, else sinking; no scaling.

**Found, not fixed:** loot spilled from an owned box is free to take (`LooseItem::owned` has no reader; the new placement has no `ObjectLaw`). `cargo test -p sf_crime_bevy` alone does not
compile: the `physics` feature of `sf_interaction_bevy` does not turn on `sf_physics_bevy/controller`; with `-p mw_crime_bevy` beside it it does.

A weapon does not bash a locked door or chest: out of scope. `cargo hakari` and `cargo deny` were not run. Then `IN-HAND-PLAN.md`.
