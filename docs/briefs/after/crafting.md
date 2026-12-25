# After version 1: making things (branch `claude/after-crafting`)

**For the owner's test:** no switch, it is a level of the sample: `cargo run -p sf_sample making`. Take everything out of the crate ahead (E), go to
the pot at the left, press E, throw things together. Look for: is it clear what "?" means, is "Taste" easy to find, do the notebook's pages help?

State 2026-12-25: the order's rows 1 to 4 are built, nothing is half done. `main` (batch 18), `claude/ui` and `claude/after-hosts` are merged in.
The making screen is the interface pass's now; pages, tasting and making without a name are built anew on it: the pages stand at the end of the
list, "Taste" is a button in the middle under what is said about the item. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`.
Spec: `superfargoth/docs/specs/crafting.md`.

## What works
- `sf_crafting` (Bevy-free): traits, ways, outcomes, powers and pages as text records; `Making::mix`, `Staged`, `Pot`, `Notebook`.
- Morrowind's potions are staged by it, no difference for a player. The making screen shows the notebook's pages.
- The sample has a pot and a bench, by window or in the world, tasting, pages to find, all saved. A fifth kind (dye) is files alone.
- The list of what one has tells what each stack can do.

## How to try it
`cargo run -p sf_sample making`: the crate ahead holds the things (E), pot to the left, bench to the right (E).
Try rootle + emberleaf + slow salt in the pot, reed + barb and two fizz powders at the bench, then anything odd.
Is it clear what "?" means? Do the pages help?

## Checked
On this branch with `claude/after` in it (2026-12-25): clippy with all targets on `sf_ui_screens`, `sf_sample`, `mw_rpg_bevy`; `mw_crafting` 20; `mw_rpg_bevy`
alchemy, item use, window work 32; the sample's making 12. Just before that merge: `sf_crafting` 18; `sf_ui_screens` whole, 442 passed and 2 red; the sample's `it` whole,
135 passed and 2 red. The four are repaired (a long word ran out of the taste's button; three old expectations) and passed again by name, not whole. Both censuses, catalog, wiki refs.
**CI never ran on this branch.** Not run: `cargo hakari` (`sf_sample` depends on `sf_crafting`), `cargo deny`. No Morrowind install here. Nobody has seen it run.

## Saves of the sample
Version 4: version 3 is `main`'s (what is written on lying pieces, `Laid`), 4 adds the notebook. A test loads 1, 2 and 3. Saves made by this branch
before 2026-12-25 (its own version 3) are misread or refused; it never shipped.

## For the look
- Pot in the world: hold a thing (I, choose it), face the pot, E throws it in; things put down near it go in with one E (CR6b); the next E mixes;
  empty, E opens the window. Does one miss taking a thing out again?
- Is "Taste" / "Try out" beside every item too much? The page: a white thing behind the crate; pick it up (E), open the list (I), choose it.

## Left
1. The fire under a pot (CR6c): waits for `claude/after-particles` in `main`.
2. **Made things do nothing yet**: a meal heals nobody, a bomb does not burst. What an item does belongs to the lane items (`sf_effects::item`). Proposal:
   the attack button uses what is in the hand (eat, throw), said by its record; powers map to numbers there. It needs no new key. Luanti does it so
   (`builtin/game/item.lua` `do_item_eat`).
3. On the making screen two stacks with different powers look alike in the list and the places; the middle tells them apart.

## Decided by the agents, owner to confirm
- What lies near goes in by a press of its own before the mix, never a made thing with powers; walls are not looked at.
- What may be tasted: everything that goes into a way that has a word for it (`taste`); no question first, no effect on the taster.
- Opposites weaken each other; in Zelda two different effects wipe each other out.
- An unknown result is one "?": neither how many pieces nor how many powers. Powers fed by a known trait are named.
- The sample's character has no skills: `sample.making.skill` (0.5, a guess) stands for it.

## Lines for the shared files
- CHANGELOG: `2026-12-24 Making things: throw things together at a table or in a pot and something comes out, with a notebook, tasting and pages to find, all by text files (sf_crafting); Morrowind's potions are staged by it.`
- DECISIONS: `2026-12-24 (owner) Crafting: one general way for food, potions, arrows and bombs; mix freely with a notebook; learn by tasting and mixing; low skill weakens, never loses; anywhere, better at a good table.`
- ROADMAP 2.7: `crafting core CR1 [x], potions moved onto it CR2 [x], screen CR3 [x], sample CR4 [x], tasting and pages CR5 [x], in the world CR6a, CR6b [x], fire under the pot CR6c [ ]`.

## Next for the lane `screens`
`claude/after-haze` into `claude/after`: 2 conflicts with `claude/ui` when last tried (`mw_fx_bevy/src/lib.rs`, `docs/ledger/particles.md`); handoff `haze.md` there.
Then CR6c here (`particles` first), or the next free row of `NEXT.md`.
