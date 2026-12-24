# After version 1: making things (branch `claude/after-crafting`)

State 2026-12-24, third session; `main` at batch 12 is merged in. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`. Spec: `superfargoth/docs/specs/crafting.md`.

## What works
- `sf_crafting` (CR1, Bevy-free): traits, ways, outcomes, powers and pages as text records; `Making::mix`, `Staged`, `Notebook`.
- **CR2:** Morrowind's potions are staged by it; a player sees no difference.
- **CR3:** the making screen (`sf_ui_screens::craft_screen`) shows the notebook's pages under the items; no name row without a `name_label`.
- **CR4:** the sample has a pot and a bench. Throw things together, something comes out with its powers on it, the notebook writes the
  page, a page fills the places again; both are saved. `Staged::make` and `Staged::fill` are the engine's, the host is `sf_sample/src/making.rs`.
  A fifth kind (dye) is files alone (test `a_fifth_kind_is_files_alone`).

## How to try it
`cargo run -p sf_sample making`: the crate ahead holds the things (E), pot to the left, bench to the right (E).
Try rootle + emberleaf + slow salt in the pot, reed + barb and two fizz powders at the bench, then anything odd.
Questions for the look: is it clear what "?" means? Do the pages help? Is the list too long? Brewing as before: `cargo dev scene level-alchemy`.

## Checked
`sf_crafting` 14, `sf_sample` 95 (2 ignored), the tests named craft, idle and sizes in `sf_ui_screens`, alchemy in `mw_rpg_bevy` 19: none failed.
Clippy with all targets on these four. Both censuses, wiki refs.
**CI never ran on this branch.** Not run: `cargo hakari` (`sf_sample` now depends on `sf_crafting`), `cargo deny`. No Morrowind install here. Nobody has seen it run.
No test of its own: a save of `State` version 2 (the step from 1 has one and passes through it).

## Next, in this order
1. ~~CR5a, tasting~~ built 2026-12-24 (spec "The notebook"), not seen. For the look: is "Taste" / "Try out" beside every item too much?
2. **CR5b, pages as items** (`Notebook::find`), not begun. A plan from reading the code, nothing of it tried:
   - `sample.item` gets `page: Option<String>`, the `sf.craft.page` that is read from it; `Tables::read` refuses one that is not there.
   - The verb: no new key. Picked up (E) or found in a crate it is in the bag; choosing it in the list (`list.rs` `choose`) takes it in the hand
     and reads it, and a line (`Toasts`) says what it told, or that one knows it already. It is not used up. Its row's `detail` can say so.
   - One page in the level `making`; tests: a made-up mod's page lying there and one in a crate, a known page read again, F5 and F9.
3. The sample's list of what one has does not say how two stacks of one item differ in their powers.
4. Eating, throwing and shooting what was made: a verb each. Look first at how shipped games do it: the game sites tried were blocked in the
   cloud (uesp.net, zelda.fandom.com, zeldadungeon.net, alphr.com).
5. CR6 in the world: a pot on a fire, things in the hand or lying there.

## Decided by the agents, owner to confirm
- What may be tasted: everything that goes into a way that has a word for it (`taste`); no question first, no effect on the taster.
- Opposites weaken each other; in Zelda two different effects wipe each other out.
- One taste tells one trait, the strongest not yet known.
- An unknown result is one "?": neither how many pieces nor how many powers. Powers fed by a known trait are named.
- Pages have a box of their own under the items, so a long bag never pushes them out of sight.
- The sample's character has no skills: `sample.making.skill` (0.5, a guess) stands for it.

## Lines for the shared files
- CHANGELOG: `2026-12-24 Making things: throw things together at a table and something comes out, with a notebook, all by text files (sf_crafting, CR1); Morrowind's potions are staged by it (CR2); the making screen shows pages (CR3); a pot and a bench in the sample, level "making" (CR4); a taste tells what a thing is (CR5a).`
- DECISIONS: `2026-12-24 (owner) Crafting: mix freely with a notebook; learn by tasting and mixing; low skill gives a weaker result, never a lost one; anywhere, better at a good table; one general way for food, potions, arrows and bombs, not potions only.`
- ROADMAP 2.7: `crafting core CR1 [x], potions moved onto it CR2 [x], screen CR3 [x], sample CR4 [x], tasting CR5a [x], pages as items CR5b [ ], in the world CR6 [ ]`.
