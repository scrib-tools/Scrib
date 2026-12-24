# After version 1: making things (branch `claude/after-crafting`)

State 2026-12-24. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`. Spec: `superfargoth/docs/specs/crafting.md`.

## What works
- The spec is rewritten to the owner's answers; the one of 2026-11-10 is in the archive.
- `sf_crafting` (Bevy-free): what a thing is, where things are thrown together, what comes out, what it can do and recipe pages are text records
  (`sf.craft.*`). `Making::mix` works a mix out, `Staged` holds what the player picked, `Notebook` what they learned. Something always comes out.
- Food, potions, arrows and bombs in one made-up test file; a coating is added by a second file alone.

## How to try it
Nothing to see yet: no game calls it. `cargo test -p sf_crafting` (10 tests).

## Checked
The 10 tests; clippy of the crate with all targets; both censuses; wiki refs. **CI never ran on this branch.** Not run: `cargo hakari`
(not installed here; the crate is in `final-excludes` by hand), `cargo deny`. No other crate was built.

## Next, in this order
1. **CR2, Morrowind's potions on it.** `Brew` in `mw_rpg_bevy/src/alchemy.rs` keeps its places in `Staged`; places, least and no twins come
   from a `sf.craft.way` record `mw.alchemy` without `otherwise` in `bevyrrowind/base/records/` (register the kinds in `mw_mods`
   `register_kinds`). Formulas, roll, skill use and records stay. Existing tests stay green unchanged. Then delete `SLOTS`,
   `MIN_INGREDIENTS`, `fits` and `most` of `mw_crafting::alchemy` where nothing uses them.
2. **CR3 and CR4, screen and sample.** `sf_ui_screens::craft_screen` is free of rules already. Host in `sf_sample`: kinds in `content.rs` `Kinds`,
   items in `items.ron`, a screen record in `ui.ron`, a bench or pot in the level, made things with their powers as `Attrs`. Eating and
   throwing need a meaning for a power there. Then one more kind by a file alone.
3. CR5 the notebook in a save, tasting, pages as items; CR6 in the world.

## Decided by the agents, owner to confirm
- Opposites weaken each other; in Zelda two different effects wipe each other out.
- One taste tells one trait, the strongest not yet known.

## Lines for the shared files
- CHANGELOG: `2026-12-24 Making things, the core: throw things together and something comes out, by text files (sf_crafting, CR1); no screen yet.`
- DECISIONS: `2026-12-24 (owner) Crafting: mix freely with a notebook; learn by tasting and mixing; low skill gives a weaker result, never a lost one; anywhere, better at a good table; one general way for food, potions, arrows and bombs, not potions only.`
- ROADMAP 2.7: `crafting core CR1 [x], potions moved onto it CR2 [ ], screen and sample CR3-CR4 [ ]`.
