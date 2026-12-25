# `claude/after-hands`: the interaction roadmap to its end (lane hands, 2026-12-25)

**For the owner:** nothing new to try yet from this lane. What is in the build already: scene `level-touch-lab` (lever, gate, button, bell,
ladder, a crate, a barrel and a pot to break) and `level-world-reacts` (fire, water, frost).

**State:** the stages were read from the code, the first missing part is researched and has its spec. **No code written, nothing compiled, no
test run.** Spec: `superfargoth/docs/specs/fire-and-things.md`.

## What the code has (read, not run; "game" = wired there)
| Stage | Built, and in the game | Missing |
|---|---|---|
| 1 use | sit, lie, lean, doors, containers, verbs as records (`interaction.ron`, `touch.ron`) | nothing found; old looks wait for the owner |
| 2 hands | carry, drag, throw, furniture moved by the player (`furniture_carry.rs`), breaking and spilling, impacts, noise, bash | thrown things hurt people: built, switch `interact.impact.hurts_people` is off. Whether the sample can carry and break: not checked |
| 3 light, fire | lamps out and lit (`light.rs`); fire, water, frost on test objects and bodies (`sf_reactions_bevy`, off) | **fire does not touch lamps, breakables or anything used**; real Morrowind things are no carriers; ground does not burn (IN40, IN41) |
| 4 people | seats, held things, activities as records; slot kind `Workstation` exists as data | no code found that runs a `Workstation` slot; the player's side of a forge or bench (IN42), its queue with a person at work |
| 5 levers, ladders | levers, buttons, links (`link.rs`, `outcome.rs`), ladders (`ladder.rs`, `ladder_climb.rs`), saved; scene `level-touch-lab` | people climbing ladders: not checked |

`sf_interaction_bevy`'s own `fire.rs` and `rules.rs` have no host and run on nothing. Do not feed them: the spec says what replaces them.

## Next, in this order
1. Slices 1 and 2 of the spec (fire, breakables, lamps). The seams, read already: `HostEffects` and `OutcomeData` in `sf_interaction/src/outcome.rs`
   (built in one place, line 226); `StateData` in `sf_effects/src/world.rs`; `step` in `sf_reactions_bevy/src/lib.rs`; a level's carriers in
   `mw_exterior_bevy/src/reacts.rs` `of`, called by `mark` in `level.rs`; an object's placement: `sf_level_bevy::points::points` (`Point::index`). Copy the
   harness of `level/world_reacts_tests.rs`. The new level names this spec, or `tools/design-census.mjs` refuses it.
2. Slice 3, Morrowind's own things.
3. The forge: owner's answer of 2026-11-25: people visibly work at it, the player uses the same object for its Morrowind function, no new crafting.
   It needs its own research and spec first; `opens` of an outcome already opens a screen (`touch/brewing_table`).
Must be in `claude/after` by 18:30 Bangkok, off in the game. After 17:00 no new slice.

## Machine
The first build stopped for want of `wayland-client`: `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev` first
(`lamps.md`), then about 12 minutes for the first Bevy build on 4 cores. Read less than this run did: the table above and the spec replace the roadmap.
