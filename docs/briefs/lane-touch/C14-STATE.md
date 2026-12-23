# A weapon breaks a crate (C14): state on 2026-12-23, after the lab

**Built, on by default, headless only:** swings, arrows and throws break registered objects (wiki `interaction.md` "Blows (C14)"), breakables are records, a
break never destroys or clears what the player would miss ("Kept"), breaking what is someone's is one vandalism ("Told"), a blow goes through the registered
objects once and then asks only those near it. The lab: crate, barrel, pot and cup in `touch-lab.ron` (`placed` records), check IN-BREAK, test `level::touch_lab_tests::breaks`
(streams the shipped level and breaks each one).

**Left, in this order, one commit each:**
1. The cue, not begun. Look: `mw_player_bevy/src/surface_fx.rs` `show` reads only `SwingMetWorld`; let it read `BlowLanded` (`placement, point, normal, material: Option<TagId>`) too, the
   record by the material's tag (`TagId::of(record id)` over `sf.fx.surface`; `SurfaceFx::hit(db, name)` in `sf_fx/src/surface.rs` goes by name). A fixed crate also gives a
   `SwingMetWorld` for the same contact: drop that one when a `BlowLanded` lies within ~0.6 m in the last ticks (declared tunables; mind the order of `BlowSystems` and `SwingWorldSystems`, and
   that the latter runs only while `fx.enabled`). Rows `clay`, `glass`, `cloth`, `straw` in `base/records/surface_fx.ron` (`wood` is there; effects `hit_wood`, `hit_dust`, `hit_stone`...).
   Sound: nothing plays one for a blow. `ImpactMap::impact(surface, surface, impulse)` (`sf_audio/src/impacts.rs`) gives the cue of a surface, `ContactAudio.0.map` holds it, `Surfaces.0.id(name)` its
   number, `PlaySoundScaled` plays it (`sf_audio_bevy/src/contacts.rs`); loaded in `mw_audio_bevy/src/impacts.rs`. `impact_sounds.ron` has `cloth` and `wood`, not `clay`, `glass`, `straw`
   ("Item Misc Down", "Item Potion Down" exist).
2. BG-155: pieces keep their size as they go away (`sf_interaction_bevy/src/debris.rs` `fade`): dither or alpha fade if the material path has it, else sinking; no scaling.
3. Spilled loot of an owned container stays its owner's. Today taking it is no theft: `LooseItem::owned` has no reader and the new placement has no `ObjectLaw`. Give the placement of
   `mw_rpg_bevy/src/breakable.rs` `spill` (`owned`, `put_in`, `place_loose`) the container's owner through the path of an owned loose item, saved and restored too; what the player put in stays theirs.
   Test: take spilled loot of an owned crate -> theft; unowned -> none.

A weapon does not bash a locked door or chest: out of scope. `cargo deny` was not run. Then `IN-HAND-PLAN.md`.
