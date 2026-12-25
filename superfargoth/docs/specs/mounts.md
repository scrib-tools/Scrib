# Mounts: get on an animal and ride it

Status 2026-12-25: `sf_mount` (rules) and `sf_mount_bevy` (body, getting on and off, plain stand-in) built; scene `level-ride` (RIDE-1, awaiting owner). Replaces section 8 of
[interaction-vehicles.md](interaction-vehicles.md) where they differ; decks and ships stay there and in [ships.md](ships.md).

## Industry comparison

| Source opened 2026-12-25 | How it does it | Ours |
|---|---|---|
| Veloren, [systems/src/mount.rs](https://github.com/veloren/veloren/blob/master/common/systems/src/mount.rs) | Each tick the rider's inputs become the mount's, and the rider is put at the mount's place plus an offset of both bodies, with its velocity. A creature with a will of its own takes no inputs | The same: `Reins` from the rider's command, the rider carried at the saddle. Shyness is the only will |
| Veloren, [mounting.rs](https://github.com/veloren/veloren/blob/master/common/src/mounting.rs) | A link with create, persist, delete: refused when either is taken or the rider is dead; ends with either; the rider is put in free space, else on the ground below | One rider per mount, ends with either; sides tried in order, none free: stays on |
| Veloren, [states/utils.rs](https://github.com/veloren/veloren/blob/master/common/src/states/utils.rs) `base_ori_rate` | One turn rate per kind of body, not per speed | A turn rate per gait: the faster, the wider the arc |
| Luanti, [boats/init.lua](https://github.com/luanti-org/minetest_game/blob/master/mods/boats/init.lua) | Keys turn the vehicle left and right, whatever the camera does | Not taken: the stick is a direction, as the owner chose |
| [Horse Riding Simulator](https://github.com/Lakshman-YT/Horse-Riding-Simulator) (Godot, its description; no code there was read) | The rider walks to the nearer saddle point; left or right mounting by where one stands | Sides from the file, the nearer free one |

Not opened, their hosts are blocked here: Rockstar's GDC 2021 slides on the horses of Red Dead Redemption 2 (`gta.com.ua`), GameSpot,
Game Developer, Wikipedia. Nothing here is quoted from them. Open them first where the network allows it, before the legs (slice 5).

## Reuse check

- Crates and GitHub: no mount crate for Bevy found (one search, 2026-12-25; also 2026-11-26).
- Ours, used as they are: `KinematicMover` with `SpringParams::turn` (it already turns at a capped rate and goes the way it faces),
  `sf_action_bevy::Carried` (a body moved by another; `sf_interaction_bevy::ladder` is the pattern to follow), `sf_interaction` claims
  and focus, `TickPose`, the block animal of `sf_wildlife_bevy/src/stand_in.rs` as the drawing.
- Not `ActionCharacter` for the mount: its chooser knows walk, run and sprint, not a ladder of gaits.
- No rider clips and no mount clips were found in `mw_graphs` or `bevyrrowind/base` (a search by word; the owner's laptop has more clips). First
  a sitting pose with the hands on the reins and the feet in the stirrups by IK.

## Owner

- 2026-11-11: mounts are a general mechanic: go to one, climb on, ride; fighting from it later.
- 2026-11-25: steering like the horses of Red Dead Redemption 2 (speed, inertia, legs that follow the ground); one may always leave, anywhere.
- 2026-12-25 (`ride.md` on `claude/orders`): walk, trot, gallop over uneven ground, jump a ditch, get off anywhere safe, whistle for it.
- Page with options: `docs/reviews/sheet-mounts-2026-12-25.html`, no answer yet. Until then B, which holds what every option needs.

## Design

- **A mount is a text file**, `superfargoth/base/framework/mounts/mounts.toml`: sizes, saddle, reins, stirrup, sides, gaits (speed, turn), weight, jump, courage.
  One more mount needs a file entry. A game's creature gets one by its own file.
- **`sf_mount`** (no Bevy): `Ride::step` (reins to a wish for the mover), `dares` (the fastest it goes on over the ground ahead), `seat`, `get_off`.
  - A tap on sprint climbs one gait; held, it keeps one above the cruise; let alone it falls back one gait per `settle` and stands.
  - It stops `shy` before a drop deeper than `drop`; the rider jumps a ditch by the jump key, from `jumps_from` upwards.
- **`sf_mount_bevy`**: an entity with a `Mount` has a mover of its own, stepped in `ActionSystems::Command`; its rider is `Carried` at the saddle, so it keeps its body and its camera.
  - Getting on is the verb `ride` of the record `mount/<kind>`. The link is the pair `Riding` / `Mount::rider`, not a claim: a claim is measured from where its object stood and would end as the mount moves.
  - The use key again: it stops, then the rider gets off on the first free side; none free: it stays on. A hit throws the rider off at the mount's speed. (Decided by the agents, owner to confirm.)
  - One that stands without a rider is not stepped; one whose ground is not loaded waits.
- Existing keys only: use (on and off), stick, sprint (faster), sneak (slower), jump. The whistle needs a key or a place in a menu: the owner's pick (page, question 2).
- Nothing runs without a mount in the world. Switch `mounts.enabled`, off in the game, on in its scene.
- Net: input as `Reins`, state is plain data, the mount is host state like any character.

## Slices

1. `sf_mount`: the rules. **Built**, 7 tests.
2. `ride-seat` + `ride-steer`: `sf_mount_bevy` **built**, 5 tests, and the scene `level-ride` (hills, a ditch, a cliff, a wall); open: saved: a rider loads standing beside its mount, the mount where it stood.
3. The rider sits: pose, hands, feet by IK; the body leans with the ground from its front and hind feet.
4. `ride-call`: whistle, it comes round obstacles (navmesh) and waits; follows a road.
5. Legs that follow the ground, stamina, throwing the rider off (only if the owner picks C).
6. `ride-people`: a character's operator writes the same `Reins`.
