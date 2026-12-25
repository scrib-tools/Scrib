# `claude/after-hands`: the interaction roadmap to its end (lane hands, 2026-12-25)

**For the owner:** scene `level-fire-things`, switch "Things burn, break and light each other" on its panel (`magic.world.enabled`, off in the game).
Look for: "Set alight" on a crate, it burns, falls apart after about 8 s and lights the next; Water Dart puts out crates and lamps; the lit lamp on the ground,
broken with the club, sets the crate beside it on fire. Nobody has seen it yet.

**State:** compiles, off in the game. Spec: `superfargoth/docs/specs/fire-and-things.md`, slices 1 to 3. CI never ran.

**In Morrowind itself (slice 3):** switch `magic.world.enabled` on in the console and throw a fire bolt at a crate, a basket, a sack or a wooden
chair: it burns and lights its neighbours; an urn does not. Water puts lamps and torches out, fire lights them, a lit one that breaks sets fire. **No game run was made.**

## What was built
- Slice 3: record `sf.effects.thing` (material or lamp to tags; `world_reacts.ron`), `sf_burning_things_bevy/src/stand.rs` (an indexed object gets its
  carrier while the switch is on), the game's sizes in `mw_exterior_bevy/src/reacts.rs` `bodies`. One more material that burns: a line in the file.
- `sf_burning_things_bevy` (new): `Thing(PlacementId)` ties a carrier (`Reacts`) to a usable object; tags for verbs, wear, `meets`, lamps, spilling.
- `sf.effects.state`: `harms`, `lamp`, `spills`. `sf.interact.outcome`: `meets`. `sf_reactions_bevy`: messages `Told`, `StatesChanged`, `Worn`.
  `sf_interaction_bevy`: message `SetLight`. `sf_level_bevy::broken`: a level object that breaks for good is hidden and its body removed.
- Content only in files: `records/fire_things.ron`, `levels/fire-things*.ron`. One more thing that burns needs a def and an object, no Rust.

## Checks
25th, 19:28, `claude/after` of 19:19 with this in it: the tests of `mw_exterior_bevy` on reactions, fire things, picked weather, burning, steps, panels and the
spellmaker's room (24). 18:47: all of `sf_interaction` (218), `sf_burning_things_bevy` (6), `sf_reactions_bevy` (8). 19:18, all of `level::`: 348 green, 4 red, none of
them ours: three are repaired since; `human::tests::all_walk_on_the_ground..` needs the real clips, a cloud session has only their Git LFS pointers.
19:40, on the merge e35ca9c42: 18 of these tests again, and clippy `--all-targets` of `mw_exterior_bevy`, clean.
25th, 18:16, merged state 68f3ca92e: all tests of `mw_interaction_bevy` (131), `sf_interaction_bevy` (224), `sf_burning_things_bevy` (6); clippy
`--all-targets` of these and `sf_reactions_bevy`; the census scripts, wiki refs. 16:28, older state: `mw_exterior_bevy` (335 by module: `level::`,
`reacts`, `teardown`), `sf_effects`, hakari. **Not run:** `cargo deny`. `Bodies` in `reacts.rs` has no
test of its own (the measuring under it, `live_boxes`, has).

## Known gaps
- Slice 3: in rain every object outdoors becomes wet, one look at the sky each, about every 30 s. Since 18:30 it shows no drips (state `wet_rain`),
  which would have filled the 64 effect places fires need. The rays' cost is not measured.
- A static in its cell's batch (furniture nobody moves) has no measured box: its fire stands on the object's origin, as wide as the index's radius.
- Scripts and crime do not know who lit a fire (slice 4). Burnt furniture that cannot break stays and is fresh after a reload.
- A level's broken crate vanishes with its flames: no pieces fly (`DebrisSets` is filled only for the game's `breakables.ron`).
- "Put out all fires" does not bring back what broke. States are not saved.
- If not merged yet: `after-world-reacts` (items) changes the same `step` and `world_reacts.ron`: one conflict is likely in `anything_to_do`; keep both conditions.

- Scene host (`direction.md` 17:50, finding 2; row `level-hosts-home`): `mw_exterior_bevy/src/level/burning.rs` needs the game for four things:
  `mw_assets::gpu_particles::as_model` with `NifAnimation` and `ParticleEmitter` (only for `as_model` effects), `mw_assets::lights::spawn_light` with
  `LightCalibration`, `mw_world::LightInfo` (the lamp, its colour written in Rust), and `super::file_text`. Plain `StandingFx` need none of them.
  `mw_exterior_bevy/src/reacts.rs`: `of` and `thing` name no `mw_*` type; `bodies` and `bathed` do and stay.

## What the code has (read, not run)
| Stage | Built, and in the game | Missing |
|---|---|---|
| 1 use | sit, lie, lean, doors, containers, verbs as records | nothing found |
| 2 hands | carry, drag, throw, furniture, breaking, spilling, noise, bash | thrown things hurt people: built, `interact.impact.hurts_people` is off |
| 3 light, fire | lamps out and lit; fire, water, frost; usable things burn, Morrowind's own too | ground does not burn (IN40, IN41) |
| 4 people | seats, held things, activities; smiths can strike with a hammer (`work.hammer`, group off) | a station of their own, and the player at it (`stations.md`) |
| 5 levers, ladders | levers, buttons, links, ladders, saved; `level-touch-lab` | people climbing ladders: not checked |

`sf_interaction_bevy`'s own `fire.rs` and `rules.rs` have no host. Do not feed them.

## Next
1. Look at slice 3 in Seyda Neen or Balmora once: size and place of the flames on crates, chairs and lamps. Then slice 4, the culprit.
2. The forge: researched and designed, no code: `superfargoth/docs/specs/stations.md`. Its slice 1 needs a machine with the game's data (are there anvils,
   and hammers near them?); slice 2 (repair opened by an object, in `level-touch-lab`) needs none.

## Lines to add when merged
CHANGELOG: "Fire on usable things: what burns breaks, lamps are lit and put out by fire, water and hand, a broken lit lamp sets fire (off; scene `level-fire-things`)."

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev` first; the first Bevy build takes about 12 minutes on 4 cores.
