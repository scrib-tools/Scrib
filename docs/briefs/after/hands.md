# `claude/after-hands`: the interaction roadmap to its end (lane hands, 2026-12-25)

**For the owner:** scene `level-fire-things`, switch "Things burn, break and light each other" on its panel (`magic.world.enabled`, off in the game).
Look for: "Set alight" on a crate, it burns, falls apart after about 8 s and lights the next; Water Dart puts out crates and lamps; the lit lamp on the ground,
broken with the club, sets the crate beside it on fire. Nobody has seen it yet.

**State:** compiles, off in the game. Spec: `superfargoth/docs/specs/fire-and-things.md`, slices 1 and 2. CI never ran.

## What was built
- `sf_burning_things_bevy` (new): `Thing(PlacementId)` ties a carrier (`Reacts`) to a usable object; tags for verbs, wear, `meets`, lamps, spilling.
- `sf.effects.state`: `harms`, `lamp`, `spills`. `sf.interact.outcome`: `meets`. `sf_reactions_bevy`: messages `Told`, `StatesChanged`, `Worn`.
  `sf_interaction_bevy`: message `SetLight`. `sf_level_bevy::broken`: a level object that breaks for good is hidden and its body removed.
- Content only in files: `records/fire_things.ron`, `levels/fire-things*.ron`. One more thing that burns needs a def and an object, no Rust.

## Checks
Green (25th, 15:19): clippy `--all-targets` of the eight crates touched; all tests of `sf_effects`, `sf_reactions_bevy`, `sf_burning_things_bevy`;
`level::` of `mw_exterior_bevy` (313); hakari, tunables and content census, catalog, wiki refs. **Not run:** the tests of `sf_interaction`,
`sf_interaction_bevy`, `sf_level_bevy` (its new `broken.rs` has none) and `mw_interaction_bevy` (the limit of three crates an hour), `cargo deny`,
the other modules of the game crates. The headless test covers verbs, states and records of the scene, not the prompt or the club on the lamp.

## Known gaps
- A level's broken crate vanishes with its flames: no pieces fly (`DebrisSets` is filled only for the game's `breakables.ron`).
- "Put out all fires" does not bring back what broke. States are not saved.
- If not merged yet: `after-world-reacts` (items) changes the same `step` and `world_reacts.ron`: one conflict is likely in `anything_to_do`; keep both conditions.

## What the code has (read, not run)
| Stage | Built, and in the game | Missing |
|---|---|---|
| 1 use | sit, lie, lean, doors, containers, verbs as records | nothing found |
| 2 hands | carry, drag, throw, furniture, breaking, spilling, noise, bash | thrown things hurt people: built, `interact.impact.hurts_people` is off |
| 3 light, fire | lamps out and lit; fire, water, frost; usable things burn in the level | Morrowind's own things (slice 3); ground does not burn (IN40, IN41) |
| 4 people | seats, held things, activities; slot kind `Workstation` as data | nothing runs a `Workstation` slot; forge and bench (IN42) |
| 5 levers, ladders | levers, buttons, links, ladders, saved; `level-touch-lab` | people climbing ladders: not checked |

`sf_interaction_bevy`'s own `fire.rs` and `rules.rs` have no host. Do not feed them.

## Next
1. Slice 3: a real breakable gets `Reacts` and `Thing` by the material of its class (`breakables.ron`), a lamp by its light def.
2. The forge: owner, 2026-11-25: people visibly work at it, the player uses the same object for its Morrowind function, no new crafting. Research and spec first.

## Lines to add when merged
CHANGELOG: "Fire on usable things: what burns breaks, lamps are lit and put out by fire, water and hand, a broken lit lamp sets fire (off; scene `level-fire-things`)."

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev` first; the first Bevy build takes about 12 minutes on 4 cores.
