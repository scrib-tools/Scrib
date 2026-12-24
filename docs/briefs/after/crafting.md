# After version 1: making things (branch `claude/after-crafting`)

State 2026-12-24, fifth session: **the order's rows 1 to 4 are built**, nothing here is half done. `main` at batch 12 is in; merges clean with main 01880ee3e.
The lane goes on with the row `swim-host`: branch `claude/after-swim-host`, `docs/briefs/after/swim-host.md` there. Order: the top of `docs/briefs/lanes/screens.md` on `claude/orders`. Spec: `superfargoth/docs/specs/crafting.md`.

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
`sf_crafting` 18, `sf_sample` 102 (2 ignored): none failed. Clippy with all targets on both, both censuses, wiki refs. Earlier: craft, idle and sizes in
`sf_ui_screens`, alchemy in `mw_rpg_bevy` 19. **CI never ran on this branch.** Not run: `cargo hakari` (`sf_sample` now depends on
`sf_crafting`), `cargo deny`. No Morrowind install here. Nobody has seen it run.

## The way home
Conflicts, all in `sf_sample`: with `claude/lane-items` 6 files, `claude/after-sample` and `claude/after-hosts` 4 each (`lib.rs`, `list.rs`, `save.rs`, `sample.md`).
**`save.rs`: lane items and this branch both made `VERSION` 3 with different fields. Whoever merges second makes theirs 4**, or a save of one is misread by the other.

## For the look
- Pot in the world: hold a thing (I, choose it), face the pot, E throws it in; things put down near it go in with one E (CR6b); the next E mixes;
  empty, E opens the window. Does one miss taking a thing out again?
- Is "Taste" / "Try out" beside every item too much? The page: a white thing behind the crate; pick it up (E), open the list (I), choose it.

## Left
1. The fire under a pot (CR6c): waits for `claude/after-particles` in `main`.
2. **Made things do nothing yet**: a meal heals nobody, a bomb does not burst. What an item does belongs to the lane items (`sf_effects::item`). Proposal:
   the attack button uses what is in the hand (eat, throw), said by its record; powers map to numbers there. It needs no new key. Luanti does it so
   (`builtin/game/item.lua` `do_item_eat`).
3. On the making screen two stacks with different powers look alike in the places.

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
