# Knockdown: how long a body stays down, and how it gets up

Row `bodies-knockdown`. Rule `sf_ragdoll/src/rise.rs`, host `sf_physics_bevy/src/ragdoll.rs` (`RagdollMode::Knockdown`), the ways up read out of the
animation graph by `sf_anim_graph/src/exits.rs`. Off in the game (`body.down.enabled`), on in the scene `level-knockdown-lab`. Falls themselves: `stumble.md`.

## Industry comparison (opened 2026-12-25)
| Who | What it does | Ours |
|---|---|---|
| Overgrowth, the makers' script: https://github.com/WolfireGames/overgrowth `Data/Scripts/aschar.as` (`HandleRagdollRecovery` l. 5002, recovery times l. 5084, `WakeUp` l. 9871) | Down at least 1 s after the ragdoll starts, and until the body is slow; a roll or flip out of it from 0.2 s, if asked for; one standing-up animation | Same two conditions; our time counts from lying still and grows with the blow |
| Advanced Locomotion System (Unreal), community C++: https://github.com/dyanikoglu/ALS-Community `Source/ALSV4_CPP/Private/Character/ALSBaseCharacter.cpp` (`RagdollEnd` l. 205, `SetActorLocationDuringRagdoll` l. 677) | The pelvis's roll says face up or face down; one montage each; the frame is turned 180 degrees when face up; the ragdoll's pose is blended out of | Same idea for any number of ways up: the nearest by the pelvis's tilt, so sides come free |
| OpenMW: https://github.com/OpenMW/openmw `apps/openmw/mwmechanics/character.cpp` (`refreshHitRecoilAnims` l. 380) | Knockdown is one clip, up at its end; knockout loops while fatigue is below zero | Knocked out until a condition ends: not built (Next) |
| Delirium in our tree, `bevyrrowind/crates/mw_delirium/src/takeover.rs` (`pick_get_up`, `get_up_ready`) | Down 0.5 to 2.5 s, at rest 0.3 s, nearest clip by tilt, the first preferred within 20 degrees | The same pick, now in the engine for the ordinary ragdoll, written new from the idea (nothing copied from its GPL-3.0-only solver) |

**Not opened** (hosts blocked in this session): ModDB and Nexus pages on get-up times, talks of the makers.

## Reuse check
Bevy, Rapier: nothing. `sf_ragdoll::react` settles a body (0.5 s under 0.2 m/s, 6 s at most) and has an unused `can_get_up`: used here. `get_up_root` places the
frame for a clip: kept. The clips exist (`getup.*`, `sources.ron`) and the humanoid graph chooses among them by its `get_up` number; only Delirium set it.

## Design
- **Time down** (owner: none, up at once; the numbers below are for a game that wants more), from lying still: `least + per_100ns x blow / 100`, at most `most`, times 1 +- `variation` by the person, so a crowd doesn't rise as one.
- **Ways up** come from the graph file: every transition that waits for the down flag to clear, into a clip that plays once. One with `Equals(choice, n)` is way `n`; one
  without is the plain way, `0`, and comes first. One more way up needs: a state in the graph file and its clip.
- **Pick:** the way whose first pose has the pelvis tilted most like the body's (heading doesn't count: the frame turns). The first wins within `first_margin_deg`.
- **Roll:** only if turning the body half round its spine brings it nearer to the picked way. With a face-down way nobody is rolled over any more.
- Off: as before, the first way, rolled over when face down, up as soon as settled.

- **In this game** people fall through Delirium where it is built in (the default): it already picks the nearest way, and takes our time down for walkers. The rest
  (animals, builds without it) use the engine's own ragdoll. Fighters and the player keep combat's own times.

## Tunables
`body.down.enabled` (off), `.least_s`, `.per_100ns_s`, `.most_s`, `.variation`, `.first_margin_deg`: `Guess`.

## Owner
Page: `docs/reviews/sheet-knockdown-2026-12-25.html`. Answer, 2026-12-25 evening: B, quick: up again at once, not by the blow (`least_s` and `per_100ns_s` 0, the defaults).
Rolling away while down: yes (not built: the player's knockdown is combat's move).
