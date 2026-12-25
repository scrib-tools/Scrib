# Stumble: a pushed body catches itself, or falls

Row `bodies-stumble` (physics.md "Behaviours", Balance: the stumble step, designed there and never built). Engine: `sf_controller/src/balance.rs`
(rule), `sf_physics_bevy/src/stumble.rs` (host). Off in the game (`body.stumble.enabled`), on in the scene `level-stumble-lab`.

## Industry comparison (opened 2026-12-25)
| Who | What it does | Ours |
|---|---|---|
| GTA V, Euphoria's balancer, its message fields read as code: https://gist.github.com/alexguirre/915f90002f44622e09dc5c793c18b3ef `configureBalance` | Steps to where the body will be (`predictionTime` 0.2 s ahead; larger: fewer, bigger steps), clamps the step (`stepClampScale`), gives up after `maxSteps` or `maxBalanceTime`, or when it leans too far (`balanceAbortThreshold` 0.6, `giveUpHeight`) | Same parts: foot to where the balance goes, longest step, step limit, a lean nobody can catch |
| Overgrowth (Wolfire), the makers' script: https://github.com/WolfireGames/overgrowth `Data/Scripts/aschar.as` (`HandleRagdollRecovery`, l. 5002) | A hit is a state of its own (`_hit_reaction_state`); a ragdoll lasts at least 1 s (`_ragdoll_recovery_time`), and one gets up only when the body has come to rest; a roll out of it is allowed after 0.2 s | For `bodies-knockdown`: least time down, then rest, then up |
| Delirium in our tree, `bevyrrowind/vendor/delirium/src/partial.rs` | Upper body physical, legs from the clip; a hard hit (50 N s) ends it in a full takeover | Stays the look of a hit where it is on; this rule moves the feet, which the partial ragdoll does not |
| Robotics, the instantaneous capture point (paper on its extension to a moving height, section I): https://arxiv.org/abs/2106.14741 | For a stick with its weight at a fixed height: with the foot's pressure at that point the point stands still and the body comes to rest; one that lies outside the feet can't be caught without a step | The same point and the same law (`p' = w (p - c)` below). It holds for a fixed height only: a body that ducks or jumps while pushed is outside it, as is ours |

**Not opened:** Unreal's pages.

## Reuse check
Bevy, Rapier: no balance. Delirium: GPL-3.0-only, simulates a whole body, too dear for a street. `sf_ragdoll::balance` (static: centre of mass against the
feet) knows no speed, so it cannot tell a shove from a stand. Ours: about 150 lines, no allocation, runs only for bodies that stumble.

## Design
The body is a stick on its foot, its weight at height `h`. With `w = sqrt(g / h)`, the point `p = x + v / w` (`x` weight over foot, `v` its speed) says where
the foot must go to stop: the weight moves by `x' = w (p - x)`, and `p` runs away from the foot's pressure `c` by `p' = w (p - c)`.
- `|p|` within the foot: it stands; only the pose answers.
- Beyond: a step of `step_s` lands at `p`, at most `step_m` long. Each step multiplies `p` by `k = exp(w step_s)` and takes `step_m` off, so what starts
  under `step_m / (k - 1)` shrinks and is caught, what starts above grows: **a fall, known at the push**. No threshold is written by hand.
- Downhill a step reaches less far (`downhill` x grade). More than `steps_max` steps: a fall too.
- The mover walks with the weight's speed, facing as before, so walls, ledges and slopes act as ever and the gait's own steps show.
- With 75 kg, 1.8 m: stands to about 28 N s, falls from about 135 N s.

Host: `Shove` in, `LostBalance` out (what a fall is stays the game's). The driver's intent is put aside for the tick and given back.

## Tunables
`body.stumble.enabled` (off), `.mass_kg`, `.foot_m`, `.step_m`, `.step_s`, `.steps_max`, `.downhill`: all `Guess`.

## Owner
Page: `docs/reviews/sheet-stumble-2026-12-25.html`, not answered. Until then only the rule every option needs; the options are values of the same tunables.
