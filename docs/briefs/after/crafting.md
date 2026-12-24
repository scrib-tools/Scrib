# After version 1: making things (branch `claude/after-crafting`)

State 2026-12-24, fourth session; `main` at batch 12 is merged in. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`. Spec: `superfargoth/docs/specs/crafting.md`.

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
`sf_crafting` 17, `sf_sample` 98 (2 ignored), the tests named craft, idle and sizes in `sf_ui_screens`, alchemy in `mw_rpg_bevy` 19: none failed.
Clippy with all targets on these four. Both censuses, wiki refs.
**CI never ran on this branch.** Not run: `cargo hakari` (`sf_sample` now depends on `sf_crafting`), `cargo deny`. No Morrowind install here. Nobody has seen it run.
No test of its own: a save of `State` version 2 (the step from 1 has one and passes through it).

## Next, in this order
1. ~~CR5, tasting and pages to find~~ built 2026-12-24, not seen. Is "Taste" / "Try out" beside every item too much? The page: a white
   thing left behind the crate in `making`; pick it up (E), open what you have (I), choose it.
2. The sample's list of what one has does not say how two stacks of one item differ in their powers.
3. Eating, throwing and shooting what was made: a verb each, after a look at shipped games: every game site tried was blocked in the cloud.
4. ~~CR6a~~ built 2026-12-24, not seen: hold a thing (I, choose it), face the pot, E throws it in; with nothing fitting in the hand E mixes; empty, E
   opens the window as before. For the look: does one miss taking a thing out again? Is one thing at a time too slow?
5. **CR6b**, not begun: things lying near a table go in too (a distance `near` on the table's record, nearest first), then a fire under the pot.

## Decided by the agents, owner to confirm
- What may be tasted: everything that goes into a way that has a word for it (`taste`); no question first, no effect on the taster.
- Opposites weaken each other; in Zelda two different effects wipe each other out.
- One taste tells one trait, the strongest not yet known.
- An unknown result is one "?": neither how many pieces nor how many powers. Powers fed by a known trait are named.
- Pages have a box of their own under the items, so a long bag never pushes them out of sight.
- The sample's character has no skills: `sample.making.skill` (0.5, a guess) stands for it.

## Lines for the shared files
- CHANGELOG: `2026-12-24 Making things: throw things together at a table and something comes out, with a notebook, all by text files (sf_crafting, CR1); Morrowind's potions are staged by it (CR2); the making screen shows pages (CR3); a pot and a bench in the sample, level "making" (CR4); a taste tells what a thing is, and pages to find are read into the notebook (CR5); what is in the hand is thrown into a pot and mixed there, without the window (CR6a).`
- DECISIONS: `2026-12-24 (owner) Crafting: mix freely with a notebook; learn by tasting and mixing; low skill gives a weaker result, never a lost one; anywhere, better at a good table; one general way for food, potions, arrows and bombs, not potions only.`
- ROADMAP 2.7: `crafting core CR1 [x], potions moved onto it CR2 [x], screen CR3 [x], sample CR4 [x], tasting and pages CR5 [x], in the world CR6 [~]`.
