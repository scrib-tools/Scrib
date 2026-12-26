# Brush: bodies that touch in a crowd give way

Row `bodies-crowd`. Rule `sf_controller/src/brush.rs`, host `sf_physics_bevy/src/brush.rs`, the trunk's half in the game's character code
(`mw_walkers_bevy/src/brushed.rs`). Off in the game (`body.brush.enabled`), on in the scene `level-brush-lab`. Steps and falls: `stumble.md`.

## Industry comparison (opened 2026-12-25)
| Who | What it does | Ours |
|---|---|---|
| Overgrowth, the makers' script: https://github.com/WolfireGames/overgrowth `Data/Scripts/aschar.as` (`HandleCollisionsBetweenTwoCharacters` l. 10057, `push_velocity` l. 3129) | Two awake characters closer than 0.7 m: each moved half the overlap, and a push speed from the overlap that fades by 0.9 per frame; the mind is told ("collided"), `enemycontrol.as` l. 1059 hears it as a sound beside it | Same three parts: both give way, the push fades (as steps), the game is told. Our push comes from how fast they met, not from the overlap |
| OpenMW: https://github.com/OpenMW/openmw `apps/openmw/mwmechanics/actors.cpp` (`predictAndAvoidCollisions` l. 1376) | Looks 2 s ahead; who stands gives way (a setting), steps sideways, never backward "otherwise player will be able to push the NPC far away", and turns to who comes | Avoiding is ORCA's (`avoid.rs`), before any touch. The warning holds: a touch is one push, not one per tick |
| JuPedSim, pedestrian research code: https://github.com/PedestrianDynamics/jupedsim `libsimulator/src/operational_models/social_force_model/social_force_model.cpp` | Only bodies that overlap push: a force along the line between them by the overlap, and a friction along the touching sides by their speed past each other | The push along the line; friction left out (a glancing touch turns the trunk by where it lands) |

**Not opened** (hosts blocked in this session): talks on the crowds of Assassin's Creed and Hitman, the papers on turning the shoulder in a narrow passage.

## Reuse check
Bevy, Rapier: capsules of characters are kinematic and don't push each other. `body_block.rs` stops bodies, says nothing. `Shove` and
`Footings` (stumble.md) are the feet; the graph's `HitReact` springs are the trunk. New: only who touched whom, and how hard.

## Design
- Two bodies touch when their outlines are within `gap_m`. They met at speed `v` along the line between them; under `least_mps` nothing happens.
- The push is that of two weights that don't bounce: `J = give x v x m / 2` (equal weights `m`, `body.stumble.mass_kg`); `give` is what a body doesn't soften.
- **The trunk** of both takes `J` at the shoulder that was touched.
- **The feet** take what is left after the body's own way toward the other: whoever walks into somebody is only slowed, whoever stands is pushed. Head-on, both
  stop and nobody steps back. From there `stumble.md` decides: stands, steps or falls, so a sprint into a standing person can knock them down with no rule of its own.
- **Once per touch:** the pair is remembered until it has been apart for `again_s`.
- A body the slot of a chair or bed holds (`Rooted`) keeps its feet. Dormant, held, lying and ghost bodies don't take part. The player and fighters
  take `steered` of the push as speed, which their own steering slows within a moment; no steps and no fall, and nothing in the air or in the middle of a move
  (a fight's numbers are lane `combat`'s).
- `Brushed` tells the game who, by whom, how hard and where: a word, a look, a pickpocket's chance are the game's.
  Morrowind: whom the player runs into with `word_ns` or more says the voice line for being hit (`bark.hit`); no offence.
- Without the feet's switch only trunks move. Off: the system doesn't run.

## Tunables
`body.brush.enabled` (off), `.give`, `.least_mps`, `.gap_m`, `.again_s`, `.steered`, `.trunk_full_ns`, `.word_ns`: `Guess`.

## Owner
Page: `docs/reviews/sheet-brush-2026-12-25.html`. Answer, 2026-12-25 evening: A, natural (the defaults). The player is pushed a little too; running somebody over earns only an
angry word, no offence.
