# A weapon breaks a crate (C14): state on 2026-12-23, after the lab

**Built, on by default, headless only:** swings, arrows and throws break registered objects (wiki `interaction.md` "Blows (C14)"), breakables are records, a
break never destroys or clears what the player would miss ("Kept"), breaking what is someone's is one vandalism ("Told"), a blow goes through the registered
objects once and then asks only those near it. The lab: crate, barrel, pot and cup in `touch-lab.ron` (`placed` records), check IN-BREAK, test `level::touch_lab_tests::breaks`
(streams the shipped level and breaks each one).

**Left, in this order, one commit each:**
1. The cue: done (wiki `interaction.md` "What a blow looks and sounds like").
2. BG-155: pieces keep their size as they go away (`sf_interaction_bevy/src/debris.rs` `fade`): dither or alpha fade if the material path has it, else sinking; no scaling.
3. Spilled loot of an owned container stays its owner's. Today taking it is no theft: `LooseItem::owned` has no reader and the new placement has no `ObjectLaw`. Give the placement of
   `mw_rpg_bevy/src/breakable.rs` `spill` (`owned`, `put_in`, `place_loose`) the container's owner through the path of an owned loose item, saved and restored too; what the player put in stays theirs.
   Test: take spilled loot of an owned crate -> theft; unowned -> none.

A weapon does not bash a locked door or chest: out of scope. `cargo deny` was not run. Then `IN-HAND-PLAN.md`.
