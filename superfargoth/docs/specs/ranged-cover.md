# Fighters that shoot use cover (row `ranged-cover`)

A fighter that shoots or casts from afar finds a place near it that hides it from its foe and from which it can come out to shoot, goes there,
comes out, looses, goes back, and leaves when the place is no good any more. Places come from the world's collision and navmesh as they stand;
nobody marks them. Who does it and how gladly is a record. Off in the game (`ai.cover.enabled`), on in the scene `level-cover-yard`.

## Owner
Page with the options: `docs/reviews/sheet-ranged-cover-2026-12-25.html` (no answer yet). Built until then: only what the row in `NEXT.md` asks for
and what options B and C both need (find, claim, go, come out, go back, leave). Not built: anything of C (a group that covers itself). The page's
questions 2 and 3 (how easily one is flushed out, what comes after the third time) are values in the style record, so either answer is a file.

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

**Search** (`sf_ai::cover`, no Bevy). Rings around the fighter, 5 m then 12 m, 24 candidates in all, on the navmesh. Cheap tests on all: not claimed or closed,
inside the shot's band, not more than 1.22 x as near the foe as it stands (`nearer`), no walk past the foe. The best 8 get rays, a few each tick, one search
at a time over all fighters, the longest waiting first. Rays per candidate: eyes to foe and feet to foe must both be blocked; then per side a walkable step
(navmesh ray) and a clear shot from the muzzle there. Score: way length, angle to the foe, distance to allies' places. The first full search wins; a new place
replaces a held one only when it is 20 % better.

**In the fight** (states, all in the pure crate; the host feeds and obeys):
`Open` (as today) → `Seek` → `Go` → `Hidden` (1.5 to 3 s, by the actor's seed) → `Out` (until its shot left, at least 1 s, at most `out_max_s`) → `Hidden`…
No draw starts without a clear line, which is the shot brain's rule already, so a hidden fighter does not draw. It asks for its token when it comes out.

**Leaving.** Flanked (seen at the hide by the ray every 0.5 s, twice in a row), struck there, foe nearer than `leave_m`, or 8 to 16 s passed and a better place is
there. Flanked and struck count only after 2 s in the place, unless the foe is near. The place is closed for 10 s to everybody. After `moves` places in one fight
driven out of, it stays in the open and fights as today. No place: `Open`, next search after `ai.cover.retry_s`.

**Claims.** One book: a place belongs to one fighter; another's must be 1.5 m off. A claim goes with its holder (death, despawn, sleep, the fight's end, the switch).

**Data.** `sf.ai.cover` (a style: `chance`, `hidden_s`, `out_s`, `leave_m`, `moves`), `sf.ai.cover_of` (host key → style, as `sf.ai.temperament_of`). No row: no cover.
One more style, or one more kind of person who does it, needs: a file. Creatures of the game have no row.

**Seams.** `sf_ai_bevy::cover` runs after `AiFighterSystems` and beside the chase: while a fighter goes to or stands in a place, it owns `NpcSteer`, and the chase leaves
it alone. Combat never learns of cover. Not saved: a load searches again. Nobody shoots or nobody fights: no system runs.

**Tunables** `ai.cover.*`: `enabled` (off), `near_m` 5, `far_m` 12, `candidates` 24, `rayed` 8, `rays_per_tick` 8, `recheck_s` 0.5, `settle_s` 2, `closed_s` 10,
`spacing_m` 1.5, `better` 0.2, `side_m` 0.9, `retry_s` 4. Sources as in the table; `candidates`, `rayed`, `rays_per_tick`, `better`, `side_m`, `retry_s`, `spacing_m` are guesses.

## Slices
1. The pure search, the book, the states, the records, with tests. 2. The host, a yard with four walls headless, the scene. 3. Low cover: crouch behind it, stand up to shoot
(first check: can a fighter hold crouch, and is a draw refused while crouched). 4. Those who cast, when the magic spec gives fighters a cast; the host reads "shoots", not "bow".

## Tests
Pure: a place that shows the feet is refused; nobody shares one; a closed one stays closed 10 s; the ray budget holds with ten who search; the same input gives the same place.
Yard: an archer beside a wall goes behind it, comes out, looses, goes back; the foe walks round and it leaves; no wall: exactly today's fight; no row: never.
No test says who wins.
