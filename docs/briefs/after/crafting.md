# After version 1: making things (branch `claude/after-crafting`)

State 2026-12-24, second session. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`. Spec: `superfargoth/docs/specs/crafting.md`.

## What works
- `sf_crafting` (CR1, Bevy-free): traits, ways, outcomes, powers and pages as text records; `Making::mix`, `Staged`, `Notebook`.
- **CR2:** Morrowind's potions are staged by it. How many ingredients go in is the record `mw.alchemy` (`sf.craft.way`) in
  `bevyrrowind/base/records/brewing.ron`; `Brew` holds a `Staged`. Formulas, roll, skill use, records and screen as before. A player sees no difference.

## How to try it
Brewing as before: `cargo dev scene level-alchemy` (AL-1). The mixing itself has no caller: `cargo test -p sf_crafting`.

## Checked
Green: `sf_crafting` 10, `mw_crafting` 20, `mw_mods` 24 (before the last small change), the tests named alchemy, brew or potion in
`mw_rpg_bevy`, `mw_exterior_bevy` (one needs an install, not run) and `mw_saves_bevy`; no existing brewing test was changed, one is new. Clippy
of `sf_crafting`, `mw_crafting`, `mw_rpg_bevy` with all targets. Both censuses, wiki refs.
Content without the record `mw.alchemy` brews by `mw_crafting::alchemy::usual_way`; a test keeps it equal to the shipped record.
**CI never ran on this branch.** Not run: `cargo hakari`, `cargo deny`; no Morrowind install here, and nobody has seen it run.

## Next, in this order
1. **CR3, the screen for any way** (`sf_ui_screens/src/craft_screen.rs`, tests `tests_craft.rs`): the notebook's pages under the items in the left
   column (`pages_title`, `pages`, `CraftPart::Page`, an intent that asks to stage a page's things), and no name row, also not for the focus, when
   `name_label` is empty. "?" is the host's text. Brewing's model stays as it is.
2. **CR4, the sample.** Read `src/search.rs` first: a table is placed as a container is (a record: shape, name, `interact`, way, table's factor),
   with a verb `make`. Kinds in `content.rs` `Kinds`; the screen in `ui.ron`; names checked at the start as `Loot::read` does; made things are
   stacks with their powers as `Attrs`. Taking the pieces out, adding the result and writing the page is the same for every game: put it in
   `sf_crafting`, not in the sample. Then one more kind by a file alone. `State` in `save.rs` needs a version 3 for the notebook.
   Eating and throwing need a verb of their own, and so has a tool used away from a table: both open, look at how shipped games do it first.
3. CR5 tasting, pages as items; CR6 in the world.

## Decided by the agents, owner to confirm
- Opposites weaken each other; in Zelda two different effects wipe each other out.
- One taste tells one trait, the strongest not yet known.

## Lines for the shared files
- CHANGELOG: `2026-12-24 Making things, the core: throw things together and something comes out, by text files (sf_crafting, CR1); Morrowind's potions are staged by it (CR2). No new screen yet.`
- DECISIONS: `2026-12-24 (owner) Crafting: mix freely with a notebook; learn by tasting and mixing; low skill gives a weaker result, never a lost one; anywhere, better at a good table; one general way for food, potions, arrows and bombs, not potions only.`
- ROADMAP 2.7: `crafting core CR1 [x], potions moved onto it CR2 [x], screen and sample CR3-CR4 [ ]`.
