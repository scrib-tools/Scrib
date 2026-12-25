# Fighters that shoot use cover (row `ranged-cover`)

A fighter that shoots or casts from afar finds a place near it that hides it from its foe and from which it can come out to shoot, goes there,
comes out, looses, goes back, and leaves when the place is no good any more. Places come from the world's collision and navmesh as they stand;
nobody marks them. Who does it and how gladly is a record. Off (`ai.cover.enabled`). The scene `level-cover-yard` is planned, not built.

## Owner
Page with the options: `docs/reviews/sheet-ranged-cover-2026-12-25.html`. Answered 2026-12-25, evening: **B**, each alone behind something near, steps out
to shoot; easy to flush out; driven out three times: it stands and fights (`moves: 3` in every style of the game). C (a group that covers itself) is not taken.

## Industry comparison
Opened 2026-12-25. Papers on Killzone and The Last of Us, and Unreal's and CryEngine's pages, could not be reached from here; nothing below rests on them.

| Who | What they do | Ours |
|---|---|---|
| Half-Life 2 ([ai_tacticalservices.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/server/ai_tacticalservices.cpp), [ai_behavior_standoff.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/server/ai_behavior_standoff.cpp)) | walks the nav graph outward, cheap tests first, sight ray last; never much toward the foe; 4.6 m, then 12.2 m; moves unforced after 8 to 16 s | same order and distances; candidates from the navmesh, scored instead of first come |
| F.E.A.R. ([AINode.cpp](https://github.com/xfw5/Fear-SDK-1.08/blob/master/Game/ObjectDLL/AINode.cpp)) | placed nodes; one person each; closed 10 s after somebody left; 2 s before being aimed at spoils it | same claims and times, no placed nodes |
| Doom 3 ([AI.cpp](https://github.com/id-Software/DOOM-3/blob/master/neo/game/ai/AI.cpp)) | an attack place is one from which the shot itself flies, tested at the muzzle | the place to come out to is tested from the muzzle |
| The Dark Mod ([AI.cpp](https://github.com/stgatilov/darkmod_src/blob/trunk/game/ai/AI.cpp)) | two rays: eyes and floor must both be hidden; stays a random time between two numbers per character | same |
| Fallout: New Vegas ([its data fields](https://github.com/TES5Edit/TES5Edit/blob/dev-4.1.6/Core/wbDefinitionsFNV.pas)) | cover radius and chance belong to a combat style | `sf.ai.cover` records |
| OpenMW ([aicombat.cpp](https://github.com/OpenMW/openmw/blob/5e8f286aea5adb154b3086fa22db95cd84068fc8/apps/openmw/mwmechanics/aicombat.cpp)) | no cover; steps back from a near blade | that stays, with no cover near |

## Reuse check
Bevy has no such query. Six crates.io searches and two on GitHub found no position query (EQS-like) for Rust; `bevy_mod_spatial_query` finds entities, not
places. Reused of ours: navmesh `nearest` / `raycast` and `NavCorridor`, the shot line and the draw of `sf_combat_bevy`, the `Ranged` tokens, the tactics' band.
No foreign code is copied: Half-Life 2 and F.E.A.R. are read for behaviour only (their licences do not allow more), Doom 3 and The Dark Mod likewise.
`ai-combat.md` describes ring slots and a `RingProbe` (AI36): they are not in the code, nothing here builds on them.

## Design
**Words.** *Hide*: where it stands unseen. *Out*: a step to the side of it, from where the shot flies. *Place*: both.

**Search** (`sf_ai::cover`, no Bevy). Rings around the fighter, 5 m then, when nothing is there, 12 m, 24 candidates each (a third of them half way in), on the navmesh. Cheap tests on all: not claimed or closed,
inside the shot's band, not more than 1.22 x as near the foe as it stands (`nearer`), no walk past the foe. They get rays in the order of their score, a few each tick, one search
at a time over all fighters, the longest waiting first; so the first that holds is the best, and there is no cap of 8: behind one wall most of
24 are in plain sight, which one ray tells. Rays per candidate: eyes to foe and feet to foe must both be blocked; then per side a walkable step
(navmesh ray) and a clear shot from the muzzle 0.2 m short of there (a slowing steer ends short). Hidden but too far from the edge: up to `side_steps`
such steps along, the last hidden one is the hide, tested again. Without it the middle of a wall over 2 m wide was no place. Score: way length, angle to the foe, distance to allies' places. The first full search wins; a new place
replaces a held one only when it is 20 % better.

**In the fight** (states, all in the pure crate; the host feeds and obeys):
`Open` (as today) → `Seek` → `Go` → `Hidden` (1.5 to 3 s, by the actor's seed) → `Out` (until its shot left, at least 1 s, at most `out_max_s`) → `Hidden`…
No draw starts without a clear line (the shot brain's rule); on its way and while unseen in its hide it also holds its fire (`HoldsFire`), or it would stop
in the open for every shot and draw again on the way back. It asks for its token when it comes out.

**Leaving.** Flanked (seen at the hide by the ray every 0.5 s, twice in a row), struck there, foe nearer than `leave_m`, or 8 to 16 s passed and a better place is
there. Flanked and struck count only after 2 s in the place, unless the foe is near. The place is closed for 10 s to everybody. After `moves` places in one fight
driven out of, it stays in the open and fights as today. No place: `Open`, next search after `ai.cover.retry_s`. Not there after `go_max_s`,
or no path: given up, closed, not counted as a move. A better place is compared with what the held one cost when it was taken.

**Claims.** One book: a place belongs to one fighter; another's must be 1.5 m off. A claim goes with its holder (death, despawn, sleep, the fight's end, the switch).

**Data.** `sf.ai.cover` (a style: `chance`, `hidden_s`, `out_s`, `leave_m`, `moves`), `sf.ai.cover_of` (host key → style, as `sf.ai.temperament_of`). No row: no cover.
One more style, or one more kind of person who does it, needs: a file. Creatures of the game have no row.

**Seams.** `sf_ai_bevy::cover` runs after `AiFighterSystems` and beside the chase: while a fighter goes to or stands in a place, it owns `NpcSteer`, and the chase leaves
it alone. Combat never learns of cover. Not saved: a load searches again. Nobody shoots or nobody fights: no system runs.

**Tunables** `ai.cover.*`: `enabled` (off), `near_m` 5, `far_m` 12, `candidates` 24 per ring, `rays_per_tick` 8, `nearer` 1.22, `side_steps` 3,
`toward_m` 4, `crowd_m` 3, `stay_min_s` 8, `stay_max_s` 16, `out_min_s` 1, `go_max_s` 5, `recheck_s` 0.5, `settle_s` 2, `closed_s` 10,
`spacing_m` 1.5, `better` 0.2, `side_m` 0.9, `retry_s` 4. Sources as in the table; `candidates`, `rays_per_tick`, `side_steps`, `toward_m`, `crowd_m`, `out_min_s`, `go_max_s`, `better`, `side_m`, `retry_s`, `spacing_m` are guesses.

## Slices
1. The pure search, the book, the states, the records, with tests. 2. The host, a yard with four walls headless, the scene. 3. Low cover: crouch behind it, stand up to shoot
(first check: can a fighter hold crouch, and is a draw refused while crouched). 4. Those who cast, when the magic spec gives fighters a cast; the host reads "shoots", not "bow".

## As built (2026-12-25)
Slice 1: `sf_ai::cover` (`search`, `book`, `run`, `style`). Slice 2, the engine half: `sf_ai_bevy::cover` (`AiCover` on a fighter with a `Launcher` in an
`Engage` fight, `AiUsesCover` = its style from the host, `AiCoverStyles` read by `load_concern_feeds`), the seam in combat (`HoldsFire`, `NpcBrain::shot_left`),
the yard headless with a stand-in brain. Styles in the game: `bevyrrowind/base/records/cover.ron` (`glad`, `seldom`;
people by class, no creature), put on by `mw_walkers_bevy::relations::name_covers`; a level actor's `cover:` (`sf_level::Actor`) wins. **Open in slice 2:** the scene.
**The last steps** to a place, and between hide and out, are a walk that brakes with the mover's own plan (`step_to`, `ArrivalParams::speed`). Before, it ran
until 0.45 m short of it, coasted past and swayed.
**It loses its foe** (6 s without a sight, `ai.awareness.alert_hold_s`: `Engage` becomes `Search`): it keeps its cover, with the foe where it was last seen. It
goes on to its hide, comes out at once, looks there for `out_min_s`; sees it: the fight goes on in the same place; does not: it lets the place go,
unclosed, and searches like anybody. While it searches it looks for no place.

## Tests
Pure: a place that shows the feet is refused; nobody shares one; a closed one stays closed 10 s; the ray budget holds with ten who search; the same input gives the same place.
Yard: an archer beside a wall goes behind it, comes out, looses, goes back; the foe walks round and it leaves; no wall: exactly today's fight; no row: never.
Real brain (`cover_brain_tests.rs`: sight, drive, shots, tokens): one archer goes out and back at least three times in 30 s, each time with its shot, and starts
no draw and holds no token in its hide; four behind two walls each shoot in turn, never more than two tokens, no place for two; a foe that is gone is looked for.
No test says who wins.
