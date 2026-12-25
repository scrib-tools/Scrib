# After version 1: swimming and breath in the engine (row `swim-host`, lane screens; branch `claude/after-swim-host`)

State 2026-12-24: **all three slices are built.** Swimming and breath are the engine's (`sf_swim_bevy`), and the engine's sample has a pool
on them. CI never ran on this branch, nobody has seen or played it. The row is done: the lane takes the next free one of `NEXT.md`.

## What works
- `sf_swim_bevy`: `SwimPlugin<W>`, `BreathPlugin<W>`, `SwimWater`, `SwimEffects`, `SheetElsewhere`, `Drowns`, `Drowning`; new: `Sinks` (never
  swims: a wader at any depth). The other game's side: `mw_environment_bevy/src/{swim,breath}.rs`.
- The sample, `sf_sample/src/pool.rs`: swim, dive, rise, out by the stairs or the ramp, a breath bar while it is short, drowning, the usual
  death and return. Two creatures stand on the floor: the orange one drowns, the yellow one does not. Who drowns and who sinks:
  `base/assets/records/swimming.ron`. The pool: `levels/pool.ron`. A level without water has none of the systems, only their tunables.
- Changed for all: `Feel::params` scales `swim_depth` with the body's height (else a small body floats with its head under water).

## Try it
`cargo run -p sf_sample pool`. Walk ahead into the water. Space up, left Control down, W ahead; breath 15 s, then 10 health a second.
1. Do you get in, down, up and out again without a hitch?
2. Is the water seen well enough from above and from below? (One see-through blue plane; no fog under water.)
3. Does the breath bar come and go when you expect it?
4. Does drowning look right: you fall over, sink, then the screen?

## Tests (Linux, no game data)
`sf_sample` 98 passed, 2 ignored, then one more pool test (`pool::` 9 passed); `sf_swim_bevy` 13; `sf_water --lib swim` 13;
`mw_environment_bevy --lib` (swim, breath) 26 passed, 2 ignored. Clippy `-D warnings` clean on `sf_swim_bevy`, `sf_sample`,
`mw_environment_bevy`; censuses, wiki refs, hakari ok. The pool ran 60 s in a window on a
software renderer without a shader error or a crash (nobody judged the picture, nobody swam there). Not tested: a change of `sample.water.opacity`.

## Left
- The owner's look. No pulling oneself out over an edge (the sample has no climbing rules), no splash, no sound, no sight under water.
- One can neither drown a person (`sample.person` has no moving body) nor meet a creature that swims after one.
- Bugs found: none.

## Decided by the agents, owner to confirm
Harm is a message, so a game needs no `sf_stats`; who drowns is a mark the game sets; `BreathPlugin` works without `SwimPlugin`. In the
sample: `dive` is left Control and pad left bumper, and sneaks on land; without a record one swims and needs no air; the dead sink;
a breath is not saved (full after loading); 15 s and 10 a second; the two creatures and the look of the water.

## Lines for the coordinator
- CHANGELOG: `2026-12-24: swimming, breath and drowning are the engine's (sf_swim_bevy); the sample has a pool on it (cargo run -p sf_sample pool).`
- ROADMAP `swim-host`: `[~]` built, awaiting the owner's look at the pool.
- Merge (`git merge-tree`, 2026-12-24, after a fetch): `origin/main` clean. Conflicts, all small, keep both sides:
  - `after-crafting`: `sf_sample/src/tunables.rs` (both add one at the end), `sample.md`.
  - `after-hosts`: `sf_sample/src/{controls,lib,view}.rs`, `sample.md`. `BUTTONS` is then 15 long, with `dive`; `pool::add` goes after
    `fights.add`, `pool::draw` is one line in `ViewPlugin`.
  - `after-level-host`: `sf_sample/src/{lib,view}.rs`, `sample.md`, as above.
