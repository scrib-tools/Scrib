# NPC AI: combat drive, ring slots, morale (AI15, AI36, AI37; MA10)

Status (2026-12-01): spec (AI15-R, the one research pass for the combat AI big feature; owner 2026-12-01), nothing
built. Split from [ai.md](ai.md) "Combat AI" (size). It wraps combat's C6 ([combat-npc.md](combat-npc.md): tokens,
move picker, skill reactions) and decides what C6 leaves out: *whether* and *whom* to fight, where to stand while
waiting, when to run or give up. Lane roadmap `docs/roadmaps/ai.md` Stage 6; ledger `docs/ledger/ai.md`.

## Goal

A hostile NPC or creature that sees its enemy walks up and fights through C6; the ones without an attack token
stand on reachable slots around the target instead of piling up; one that loses sight searches the last known place,
then gives up and goes home; friends who hear the fight come to help; a beaten one breaks and runs, cries out, rallies
when safe, or yields when cornered. Same rules for any target (player, NPC, creature); deterministic on the host.

Non-goals: what to press (C6), ranged and spell attackers (C8e; the `Ranged` role is declared, not built), crime
reports and guard arrests (crime LW9a, AI22/AI29), companions (Stage 7), the player surrendering (crime), a ransom
or plea dialogue after a yield (dialogue lane, "Proposed next"), and any view-aware behaviour (combat decision 19).

## Reuse check (2026-12-01)

- **Bevy 0.20**: no AI or tactics crate in its workspace (the registry's `bevy_*-0.20` list: ecs, app, animation,
  render, ui... nothing for agents). Nothing to reuse.
- **Crates**: the 2026-11-25 survey ([ai research §7](../../../docs/research/gameplay-2026-11-25/ai.md)) holds:
  big-brain archived, bevior_tree / moonshine-behavior / bevy_gearbox are BT or state-machine shells, none does
  attack slots or morale; a crates.io query "combat ai" (2026-12-01, by recent update) returns no action-combat AI
  crate. Build in our own `sf_ai` (Bevy-free core) + `sf_ai_bevy` glue, as every other AI row.
- **Ours, reused**: `sf_ai::drive` (IAUS drives, momentum, commit), `htn` (methods), `exec` (`MoveTo`, `Face`, `Wait`),
  `search` (AI8f search at LKP), `perception` (`Awareness` bands, `Notify` AI8e, `Stimulus::Damage` MA15b),
  `temperament` (AI49 picks), `alloc` (`Pin::Combat` keeps a fighter at tier 2), `sf_ai_bevy::barks::cue` (AI30),
  `sf_nav` `Goal::Away` (flee) and partial paths; combat's `sf_combat::npc` / `tokens` (C6a-d, built) and
  `HitLanded` / `CombatantDied` (C15); the game's `mw_ai::settings` Fight and Flee ratings (MA4d, MA4f).

## Industry comparison

| Technique | Who, source (read 2026-12-01) | Here |
|---|---|---|
| Attack tokens per target and attack kind, steal by placement | Doom 2016 (combat-npc.md "Tokens", C6a) | C6, as built |
| **Stage manager**: one central assigner per target; slots on a world-aligned ring of 8; *grid capacity* (creature weights) caps who may approach, *attack capacity* caps attacks; inner **attack** circle (melee band) and outer **approach** circle; creatures without a slot wait outside and are given a free slot to stand at, "natural flanking without any creature knowing about another"; a slot is released right after the attack (rotation); reassigned every frame to cut total travel; a creature mid-attack **locks** its slot; capacities scale with difficulty | Kingdoms of Amalur: Reckoning, M. Dawe, "Beyond the Kung-Fu Circle", *Game AI Pro* ch. 28 ([PDF](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter28_Beyond_the_Kung-Fu_Circle_A_Flexible_System_for_Managing_NPC_Attacks.pdf)) | AI36 ring book: slots, two circles, central greedy reassignment, lock while committed. Attack capacity = C6 tokens (already) |
| **Strafe slots**: initial pick by the NPC's incoming direction, then alternate sides and try the next further slot; candidate slots checked with nav probes and collision casts | The Last of Us Part II, A. Chou, "Melee AI in TLOU2", GDC 2021 ([slides](https://media.gdcvault.com/GDC+2021/Melee+AI+in+The+Last+of+Us+Part+II.pdf), p. 21-24) | AI36 slot candidates: incoming side first, alternate, then outer ring; each nav-probed |
| Ring sampling + tests: `Points: Circle` generator around the target, items filtered by pathfinding and dot tests | UE5 EQS ([generators](https://dev.epicgames.com/documentation/en-us/unreal-engine/eqs-node-reference-generators-in-unreal-engine)); CryEngine Tactical Point System, a query language over world points ([docs](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756813/pages/23306474)) | Same shape, fixed in code: ring points, nav probe, score (no query language: one use) |
| Target choice by threat beats nearest/weakest orderings | Tremblay and Dragert, FDG 2014 ([paper](https://www.cs.mcgill.ca/~jtremb59/Papers/fdg2014_paper_32.pdf); abstract, read via search) | Target score = threat (damage taken from it) x distance x stickiness |
| **Morale states** Confident / Steady / Wavering / Breaking / Fleeing; checks are dice rolls against *bravery*, on events: an ally killed (harder the more powerful and the closer the ally), heavy wounds (negative), an enemy slain (positive, scaled the same way); Fleeing moves away from all visible enemies, then rallies by a check once at a distance, back to Wavering; undead immune | Battle Brothers, Dev Blog #20 "Bravery and Morale" ([blog](https://battlebrothersgame.com/?p=883)) | AI37 morale ladder and checks, real-time (events, not turns) |
| **Yield**: a beaten combatant surrenders; the victor lets them go, finishes them, or takes a price; not every foe offers or accepts it (bandits, mortal enemies); a repeat surrender waits | Kingdom Come: Deliverance codex "Surrender" ([wiki](https://kingdomcomedeliverance.wiki.gg/wiki/Combat)) | AI37 yield: who may yield is data; the attacker decides; one yield per fight per pair |
| Fear breaks enemies: a perfect parry can panic foes into dropping weapons or running; killing the leader | Ghost of Tsushima ([Gamesbeat](https://gamesbeat.com/?p=188808), via search; no developer source) | Not built: a morale *event* hook (`MoraleEvent::Terrify`) for combat to send later |
| Combat start is mutual for NPC-vs-creature; `startCombat` shouts a taunt and pushes `AiCombat` | OpenMW commit 5be37f04 (search snippet), `aicombat.cpp`, ported ratings MA4d/MA4f @ 5f3aafb | MA10 Classic: Fight rating → hostility, Flee rating → Fleeing |

Gaps kept: no squad roles beyond Melee/Ranged (Halo/F.E.A.R. squads are shooters), no influence maps (KoA suggests
pairing one; our nav probe is enough for melee rings).

## Hostility (AI15a)

Who an actor will fight is **state**, never a score: `Hostilities` per actor, a bounded list (`ai.combat.max_hostile`,
lowest-scored evicted) of `Hostile { target: ActorKey, reason, since_tick, threat: f32, last_hit_tick }`.
`HostileReason`: `Attacked` (it hit me), `AllyCalled { by }` (alert sharing, AI36), `Rating` (the host's on-sight rule:
Morrowind's Fight rating, MA10), `Script` (a directive with a fight kind), `Host` (the host's own: crime's wanted, a
faction war; LW9a, later). **No escalation ladder** (ai.md "Drives"): only these writers add an entry; comfort,
needs and failed lawful options never do.
- **Being attacked** (`HitLanded` credit → `AiDamaged`, MA15b): the defender's temperament answers through the concern
  table's `attacked` kind (the victim owns the concern; new shipped row `attacked.owner.any` = Confront; remaps: `fight`, `confront`, `test` keep
  Confront = fight back; `flee` → Flee; `freeze` → Glance = cower). Fight back adds `Attacked`; Flee starts AI37's
  Fleeing; cower does nothing but awareness. `threat += damage / max_health` per hit.
- **Forgetting**: an entry whose target is dead or unseen for `ai.combat.forget_s` is dropped (the search, AI8f, runs
  in between); `threat` decays by half every `ai.combat.threat_half_s`. A yielded target (AI37) is dropped at once.
- **Concern**: a hostile target counts as *concerned* for sight (ai.md "Who sight concerns", MA4g), so its awareness
  climbs to Alerted.
- **Saved**: yes, in the AI save section (version bump; OpenMW saves `AiCombat` packages, so a reload mid-fight
  resumes it). Ring and morale clocks are per-tick (`serde(skip)`), the morale state is saved.

## Combat and Flee drives (AI15b)

Shipped `sf.ai.drive` records (`superfargoth/base/framework/records/sf_ai_drives.ron`), row 1 of the interrupt contract (weight 5):
- `combat` = `combat.target` (the best target's score, below, > 0 only with a hostile whose band is Searching or
  Alerted) x `combat.willing` (1 unless morale is Breaking or Fleeing, then 0). Momentum and
  `ai.combat.commit_s` stop flip-flop between targets and drives.
- `flee` = `morale.flee` (1 at Fleeing, `ai.morale.breaking_flee` at Breaking, else 0). Low health beats fighting
  through morale (AI37), never through a separate health curve, so one number decides.
- Winning `combat` pins the actor (`Pin::Combat`, tier 2) and pushes no directive: the drive's own HTN root `combat`
  runs; losing it resumes the stack by replanning (ai.md interrupt contract).

## Target choice (AI15a)

Every `ai.combat.retarget_s` and at once on an event (hit by another hostile, target dead, lost or yielded), each
`Hostile` is scored: `threat_term x dist_term x reach_term x keep`, where `threat_term = (1 - w) + w x min(threat, 1)` with `w` = `ai.combat.threat_w`,
`dist_term` linear from 1 at 0 m to `ai.combat.dist_floor` at `ai.combat.target_max_m`, `reach_term` 1 with a nav path
(or 3D class) else `ai.combat.unreachable_mul`, `keep` = 1 + `ai.combat.keep_bonus` for the current target. The best
becomes `CombatTarget { target, since }` only if it beats the current one by `ai.combat.switch_margin`. Ties: lower
`ActorKey`. NPC-vs-NPC uses the same rules and the same token pools (KoA: every character carries its own grid;
combat-npc.md open question 1, answered here: same pools).

## The combat root (HTN, AI15b/AI15c)

Methods of task `combat`, in priority order (shared library, ai.md "Behaviours"):
1. **engage** (target Alerted and seen): `Engage(target)`, a long-running operator (below).
2. **reposition** (target seen, no way to it: on a roof, across water; decided by the agents, owner to confirm). No way = the
   path failed, or its end does not count. An end counts on the target's level (a step up or down) within the ring, or where the
   fighter hits from it without coming nearer: within its openers' sweep (`NpcBrain::reach_m`, no travel) less the arrival
   radius, by the picker's own height rule (combat-npc.md). So it fights from below whom it reaches at a ledge's edge, and backs
   off from one a step farther in, also when that step is taken in the fight. The fighter goes
   `ai.combat.unreachable_back_m` away, or as far as the ground goes, and stands facing the target. It asks again after
   `ai.combat.reposition_wait_s` or when the target moved, and stands until a path leads there; a clear view of the ground to
   the target ends it at once. The target counts as out of reach meanwhile (AI15a), so another hostile is taken instead.
   OpenMW's `aicombat.cpp` does alike: only a full path counts, near enough to hit is as good, else it stops attacking, runs
   off and looks again after a while. We neither drop the hostility nor flee.
3. **search** (band Searching): the AI8f search at the LKP, unchanged.
4. **hold** (none of the above): `Face` the LKP and `Wait`; the drive drops when the hostility is forgotten.

`Engage` per tick: walk (walker) or steer (fighter) toward the target until within `ai.combat.engage_m` of the ring
radius, then hand the fighter to C6. C6's `NpcIntent` drives the rest: `Attack`/`React`: C6 presses; `Close { to_m }`:
steer to `to_m`; `Wait { ring_m }`: steer to the actor's ring slot (AI36; before AI36: hold at `ring_m` facing the
target). On engage it sends `bark.attack` (Combat urgency) through `barks::cue`, once per fight.

**The C6 seam (combat lane, C6e).** A walker (`Mover`) becomes an action character only through C17a promotion; then
only its `Command` moves it. AI writes, per engaged fighter, *who* it fights and *where it wants to stand*; combat's
C6e system builds `PickInput`, steps tokens, calls `pick`/`react` and writes the whole `Command` (buttons and view
from C6, `stick` from AI's steer). Requested components, in `sf_combat_bevy` (combat never depends on AI):
`NpcEngage { target: Option<CharacterId> }` (also asks C17a to promote, and holds demotion while set),
`NpcSteer { to: Vec3 /* world point */, gait }`, and the per-tick `NpcIntent` readable as a component. `UnawareOf`
(combat-npc.md "Awareness input") is written by AI15c from `Awareness`. Until C6e lands, rows that need a fighter
are parked; walker-side behaviour (approach, search, flee, rally) builds and runs on walkers now. `NpcSteer` must
move *any* promoted NPC, not only an engaged one: C17a promotes every walker within its radius of a drawn weapon, and
walker systems skip a fighter, so a struck NPC that flees, rallies or yields is a fighter AI can move only by steer.

## Ring slots and alert sharing (AI36)

**Ring book** (`sf_ai::combat::ring`, host state, not saved, rebuilt like plans): per target, `ai.ring.slots` (8)
points on a world-aligned circle (KoA) at each fighter's own `ring_m` from C6 (`reach_max + ring_margin_m`), an
**outer** circle at `ring_m + ai.ring.outer_step_m` for overflow. Every `ai.ring.assign_s`, centrally:
1. Fighters holding a committed token keep their slot (locked, KoA).
2. The rest, in order of distance, take candidates: the slot on their incoming bearing first, then alternate left/right
   neighbours, then the outer circle (TLOU2); each candidate must pass the host's `RingProbe` (`sf_nav`: on the mesh
   within `ai.ring.snap_m`, a path from the fighter shorter than `ai.ring.detour_mul` x straight distance, a clear ray
   to the target at `ai.ring.probe_h_m` above the ground); taken slots and slots within `ai.ring.min_gap_m` of another fighter are skipped.
3. A fighter with no slot waits at the outer circle on its bearing; inside the inner circle without a token it leaves
   it (KoA: makes the attackers readable).
Pure, deterministic (sorted by `ActorKey`); the probe is a trait so tests use a fake grid.

**Alert sharing.** On engage the actor shouts: a `NoiseEvent` with `Notify { about: target, lkp }` (AI8e, reach
`ai.combat.shout_m`). A hearer whose relation to the shouter is kin, employer, faction or guard (the host's
`RelationOf`) and whose temperament is `fight`, `confront` or `test` adds `AllyCalled` hostility toward the target
(guards always); `flee` gets a Fleeing check (AI37), `freeze` only the Notify. Awareness still climbs only to Searching
from a Notify (ai.md), so helpers come and look, then fight on sight. **Roles**: `Melee` (rings) now; `Ranged` keeps a
band and line of sight once C8e ships ranged rows (declared, not built).

## Morale, flight and yielding (AI37)

`Morale { state, last_check_tick }`, states `Confident(+1)`, `Steady(0)`, `Wavering(-1)`, `Breaking(-2)`, `Fleeing`,
`Yielded` (Battle Brothers' ladder plus KCD's yield). Start Steady.
- **Bravery** per actor in 0..1 from its temperament record (new `bravery` field, shipped Guess: fight 0.8, confront
  0.55, test 0.5, freeze 0.25, flee 0.1) or `None` = immune (the host marks undead, constructs; BB: undead immune).
- **Checks** (seeded `roll(seed ^ SALT_MORALE, actor, tick)` < `p`): negative on an ally killed within
  `ai.morale.ally_r_m` (`p = bravery + state_mod - ai.morale.ally_dead x power x (1 - d / r)`, `power` = the ally's
  max health over the actor's, capped at `ai.morale.power_cap`), a heavy hit (damage ≥ `ai.morale.heavy_hit` of max health), health falling
  under each `ai.morale.wound_steps` mark, a poise break; positive on a hostile target killed (same weighting). A
  failed negative steps down, a passed positive steps up; `state_mod` = `ai.morale.state_mod` x state (Wavering and
  Breaking make the next check harder, as BB). Outnumbered (hostiles near > allies near) subtracts
  `ai.morale.outnumbered`.
- **Fleeing**: the Flee drive wins; operator `Flee` = nav `Goal::Away { from: hostiles' centroid, min_dist:
  ai.morale.flee_m }`, preferring an ally group or a door when one is within the same distance; cries `bark.flee`
  (Combat urgency) once. **Rally**: no hostile within `ai.morale.rally_m` for `ai.morale.rally_s` → a check every
  `ai.morale.rally_period_s` at bravery; pass → Wavering (combat resumes if hostility remains), fail → keep fleeing, and
  after `ai.morale.give_up_s` the hostility is dropped (goes home).
- **As built 2026-12-22** (`sf_ai_bevy/src/flight.rs`, before the ladder): a temperament that answers a hit with Flee starts
  a flight at once: no checks, no yield, no ally or door preference; the way is a `Goal::Away` from that one threat. It
  adds **no hostility** (the line in "Hostility" stands), so nothing that lists the player's enemies counts the person, and
  a load leaves nothing that would turn them into a fighter. It ends farther than `rally_m` and unseen for `rally_s` while
  standing, or `give_up_s` after the last blow, and the actor walks home. Off in the game until
  the owner has seen it (`ai.flight.enabled`), on in scene `level-ai`: without it a struck scholar just stands.
- **Who starts one** (as built): a hit and a witnessed crime ask the same temperament answer (`AttackAnswers`), so whoever
  would run from a blow runs from a crime too; the host may write `AiFleeRequest` for its own reason (a record's rating).
- **Chased and cornered** (as built; decided by the agents, owner to confirm): `give_up_s` never ends a flight while the
  threat is known within `rally_m` and there is somewhere to run; whoever stood for `rally_s` with the threat that near is
  cornered and the clock ends it. A way that passes the threat nearer than `clear_m` is not taken (a dead end with the
  attacker in the door): the actor stands and faces them until they move. The same in the farthest corner already.
- **Struck from afar** (as built): from `flee_m` or farther off, the place asked for is `flee_m` plus that distance from the
  threat, so the actor runs at least `flee_m`; `flee_m` alone would be met where they stand. From nearer it stays `flee_m`: two
  metres more broke flights in closed yards (the only place that far lay behind the threat, which is no way).
  When the only place that far lies behind the threat (a wall or a shore close behind the actor), the way comes more than
  `nearer_m` nearer to it and is not taken; half of `flee_m` farther is asked for, then half again, down to `replan_m`: the
  actor runs to the wall and stands there.
- **The way as it was checked** (as built): no flight crosses a navmesh link, a walker's own corridor included, since a
  shorter way over a ledge was never checked against the threat. A search that a replaced tile broke is asked again.
- **Yield**: Breaking or Fleeing, the temperament allows it (`can_yield`, shipped true except `fight`; data), and
  cornered: a flee path shorter than `ai.morale.cornered_m`, or a hostile within `ai.morale.yield_r_m` for
  `ai.morale.yield_s` while fleeing. The actor drops `NpcEngage`, plays the host's yield pose (content hook), says
  `bark.yield` (new concept), and sends `Yielded { actor, to }`. Its attackers drop it as a target (NPC attackers
  accept by their temperament's `accepts_yield`; the player decides by acting). Struck again while Yielded: it fights
  back or flees (one yield per fight per pair, KCD). Left alone `ai.morale.yield_hold_s`, it flees and forgets.

## Morrowind mapping (MA10)

- **Classic rules** (`mw.rules.ai.temperament` off): the on-sight rule is MA4d's `is_aggressive` (Fight rating ≥ 100
  with `engages_on_sight` gates) → `Rating` hostility; flight is MA4f's `wants_to_flee` → `Fleeing` at once, no
  ladder, no yield (vanilla). Allies side with allies as `actors.cpp` (AllyCalled for followers and same-faction).
- **Modern** (default): the Fight rating still decides who attacks on sight (`Rating`: bandits, creatures, daedra are
  hostile by content intent); morale replaces the Flee rating, with **bravery** for creatures from their Flee field
  (`1 - Flee / 100`, clamped) and for NPCs from their temperament; base-mod data, no `mw.` copies of `ai.*` tunables.
- **Sheets**: NPC fighters use C17a's sheet and combat's `Tactics` tables per weapon sheet and creature rig (C6e, C6f;
  combat lane content). MA10 adds no table of its own.

## Tunables (`ai.combat.*`, `ai.ring.*`, `ai.morale.*`; net `Gameplay`, all `Guess` unless noted)

| Name | Default | Range, unit | Help |
|---|---|---|---|
| ai.combat.max_hostile | 8 | 1-32 count | hostile entries kept per actor |
| ai.combat.threat_w | 0.5 | 0-1 | weight of threat in the target score |
| ai.combat.forget_s | 60 | 5-600 s | unseen this long: hostility dropped |
| ai.combat.threat_half_s | 20 | 1-300 s | threat half-life |
| ai.combat.retarget_s | 1.0 | 0.1-10 s | target re-score period |
| ai.combat.target_max_m | 40 | 5-200 m | distance where dist_term reaches its floor |
| ai.combat.dist_floor | 0.2 | 0-1 | dist_term at target_max_m |
| ai.combat.unreachable_mul | 0.3 | 0-1 | score factor without a path |
| ai.combat.keep_bonus | 0.25 | 0-2 | current target stickiness |
| ai.combat.switch_margin | 0.15 | 0-1 | a new target must beat the current by this |
| ai.combat.commit_s | 2.0 | 0-10 s | minimum time in the combat drive |
| ai.combat.engage_m | 1.0 | 0-5 m | beyond the ring: approach, inside: C6 |
| ai.combat.reposition_wait_s | 3.0 | 0.5-20 s | between two tries at a target without a way to it |
| ai.combat.unreachable_back_m | 12 | 2-60 m | how far a fighter goes from a target it has no way to |
| ai.combat.chase_replan_m | 1.0 | 0.25-10 m | the target moves this far: the approach replans (AI15b) |
| ai.combat.chase_look_s | 0.25 | 0.05-2 s | between a fighter's looks whether it can walk straight to its target |
| ai.combat.shout_m | 25 | 0-100 m | engage shout reach (Notify) |
| ai.ring.slots | 8 | 4-16 count | slots per circle (KoA: 8) |
| ai.ring.outer_step_m | 1.5 | 0.5-5 m | outer circle offset |
| ai.ring.assign_s | 0.25 | 0.05-2 s | reassignment period |
| ai.ring.snap_m | 0.5 | 0.1-2 m | slot to navmesh tolerance |
| ai.ring.detour_mul | 2.0 | 1-5 | path / straight limit |
| ai.ring.min_gap_m | 0.9 | 0.3-3 m | spacing between waiting fighters |
| ai.ring.probe_h_m | 1.2 | 0.3-3 m | height of the slot-to-target ray |
| ai.morale.ally_r_m | 15 | 1-50 m | ally death felt within |
| ai.morale.ally_dead | 0.35 | 0-1 | check difficulty of an ally's death |
| ai.morale.power_cap | 2.0 | 1-10 | cap on an ally's power ratio |
| ai.morale.heavy_hit | 0.25 | 0.05-1 frac | heavy hit, of max health |
| ai.morale.wound_steps | 0.5, 0.25 | fracs | health marks that trigger a check |
| ai.morale.state_mod | 0.1 | 0-0.5 | per morale step below Steady |
| ai.morale.outnumbered | 0.1 | 0-0.5 | when hostiles outnumber allies nearby |
| ai.morale.breaking_flee | 0.4 | 0-1 | flee drive input at Breaking |
| ai.morale.flee_m | 30 | 5-100 m | flee goal distance; struck from farther off: that much farther still |
| ai.morale.rally_m | 20 | 5-100 m | no hostile within: may rally |
| ai.morale.rally_s | 5 | 1-60 s | calm time before rally checks |
| ai.morale.rally_period_s | 2 | 0.5-10 s | rally check period |
| ai.morale.give_up_s | 30 | 1-600 s | this long after the last blow: goes home |
| ai.morale.replan_m | 5 | 0.5-50 m | the threat moved this far: a new way |
| ai.morale.clear_m | 2 | 0-20 m | a way that passes the threat nearer: not taken |
| ai.morale.nearer_m | 5 | 0-50 m | a way that comes more than this nearer to the threat than the actor stands: not taken |
| ai.morale.hurry | 2.5 | 1-4 | a fleeing walker's speed, times its walk |
| ai.flight.enabled | off | switch | off: a timid person stands where it was struck |
| ai.morale.cornered_m | 4 | 0-20 m | flee path shorter: cornered |
| ai.morale.yield_r_m | 2.5 | 0.5-10 m | hostile this close while fleeing |
| ai.morale.yield_s | 3 | 0.5-20 s | for this long: yield |
| ai.morale.yield_hold_s | 10 | 2-60 s | yielded, left alone: flees |

All registered by `sf_ai_bevy`'s plugins, listed in the game's `CATALOG`, rebuilt from the `Tunables` store.
Temperament `bravery`, `can_yield`, `accepts_yield` and the `attacked` concern rows are data (`concerns.ron`).

## Tests (by row)

- Core, exact: hostility add/forget/threat decay; target scores and switch margin; drive arbitration per temperament
  (fight back vs flee vs cower); ring assignment (incoming side, alternation, outer overflow, locked holder kept, probe
  failure skipped, deterministic order); morale checks with fixed seeds (ally death near vs far, heavy hit, positive
  kill, rally pass/fail, yield when cornered, immune); Classic mapping (Fight 100 → hostile, Flee rating → Fleeing).
- Headless app: a walker hit by the player fights back (temperament fight) or flees (flee), cries the right concept;
  an ally within shout reach turns hostile, a stranger does not; a hidden player is searched for then forgotten;
  store overrides change `forget_s`, `ring.slots`, `morale.flee_m`. Save round-trip of hostility and morale.
- Owner check **AI-8** (lab arena, after C6e): two or three hostile NPCs, two attack and one circles, a beaten one
  flees and rallies or yields.

## Rows

| Row | Deliverable | Files | Needs |
|---|---|---|---|
| AI15a | `Hostilities`, reasons, forget, threat, target choice; `attacked` concern rows; saved | `sf_ai` combat/, concerns.ron, save | - |
| AI15b | `combat`/`flee` drives, combat HTN root (engage-approach on walkers, reposition, search, hold), hostile = concerned, `bark.attack` | `sf_ai`, `sf_ai_bevy` combat.rs, drives.ron | AI15a |
| AI15c | Fighter glue: `NpcEngage`/`NpcSteer` writer, `UnawareOf` writer | `sf_ai_bevy` | combat C6e seam |
| AI36a | Ring book core + `RingProbe` over `sf_nav` | `sf_ai` combat/ring.rs, `sf_ai_bevy` | AI15b |
| AI36b | Alert sharing: engage shout, `AllyCalled` by relation and temperament | `sf_ai`, `sf_ai_bevy` | AI15b |
| AI37a | Morale ladder, bravery data, checks, Flee operator + rally on walkers, `bark.flee` | `sf_ai`, `sf_ai_bevy`, concerns.ron | AI15b |
| AI37b | Yield: cornered rule, `Yielded`, `bark.yield`, accept rules | `sf_ai`, `sf_ai_bevy` | AI37a |
| MA10a | Classic: Fight rating → `Rating`, Flee rating → Fleeing; Modern: bravery from creature Flee | `mw_ai`, `mw_walkers_bevy` | AI15a, AI37a. **Built 2026-12-18 (Fight half)**: `mw_walkers_bevy/src/fight_sight.rs`: `FightSetting` (the modified Fight of the sheet since 2026-12-22, creatures too; disposition kept derived toward the player each tick by `mw_rpg_bevy` `fight_disposition`, as `OpenMW` `getFightTerm` reads `getDerivedDisposition`) from `walkers::attach`; `hostile_on_sight` writes `Rating` when the band is `Alerted` and `mw_ai::engages_on_sight` holds (same rule Modern and Classic). Left: Flee/bravery (AI37a), followers/hidden/dead-target gates |
| CHECK AI-8 | Lab arena fight | ai-lab | AI15c, AI36a, combat C6e |

## As built

- **AI15a (2026-12-01).** `sf_ai::combat` (`hostility.rs`, `target.rs`, `CombatConfig` bound later by AI15a2):
  `Hostilities` sorted by target, a later reason never replaces the first, eviction by threat then oldest sighting then
  highest target; `answer_attack` reads the new `attacked` kind's `attacked.owner.any` = Confront row through the
  victim's temperament (Confront fights back, Flee/Report flees, else cowers). AI save v6 adds `ActorSave.combat`
  (`AiSave::with_combat` / `combat()`; v5 frozen in `legacy::v5`, step registered in `sf_save_bevy`).
- **AI15a2 (2026-12-01).** `sf_ai_bevy::combat`: `AiHostilities` is a resource by actor key (as `AiDirectives`: a
  hostile NPC that streams out and back stays hostile), fed by `answer_hits` from `AiDamaged` (new `harm` field; the
  game's `hurt` = dealt total / `Combatant` max health); Flee writes `AiFleeRequest` for AI37. Forgetting reads the
  meter's `last_seen` (sight, revealing noise, hit). `concerned()` takes hostility (sight + footsteps). A load rebases
  every entry to the current perception tick (`Hostilities::rebase`: the clock is per session). Nine `ai.combat.*`
  declared, bound by `AiConcernPlugin`, in the game `CATALOG`; the drive/ring ones wait for the rows that read them.
- **AI15b (2026-12-01).** Drives `combat` (`combat.target` saturating at 0.05: hostility decides *whether*, the
  score *which*; x `combat.willing`) and `flee` (`morale.flee`) at weight 5 in `drives.ron`; `sf_ai::combat::drive`
  (`CombatInputs`, `combat_method`: Alerted engage, Searching search, else hold). `sf_ai_bevy::decide_combat` scores
  targets every `retarget_s`, runs the one arbiter (directive and notice inputs too), writes `AiCombat` + `AiPin(Combat)`
  and one `bark.attack` per fight. The root runs as the walkers' `Phase::Combat` in `mw_walkers_bevy::reaction` (their
  executor), not as HTN method records: approach at walk gait to `reach + engage_m`, replan past `chase_replan_m`, no
  path = stand `reposition_wait_s` (a partial path's end waits for nav's partial result), search = the AI8f search,
  drive drop = Return. Reachability in the target score is `true` until AI36a's nav probe; commit_s not declared
  (the drive's input is state, so it does not flip-flop; the record's `commit_ticks` stays data).
- **AI15c (2026-12-18).** `sf_ai_bevy::fighter` (`engage_fighters`, `AiFighterSystems` after `AiCombatSystems`): a
  walker in an `Engage` fight inside its ring radius gets `NpcEngage { target }` (the target's `CharacterId`, from its
  `Perceivable` or `AiActor` body), which the game's C17a reads as "promote me" (`mw_player_bevy::npc_fighters`:
  promote with or without a drawn weapon near, never demote while engaged with someone). A fighter: `Engage` =
  `NpcEngage` + `NpcSteer` to the point on the line to the target at C6's last standoff (`Close.to_m`, `Wait.ring_m`;
  the drive's `ring_m` before C6 spoke), the target's live feet when it has a body; `Search` = engaged with nobody,
  steered to the LKP; `Hold` = engaged with nobody, no steer. The steer slows inside `ai.combat.arrive_m` (0.75 m,
  Guess; Reynolds' arrival). `AiEngaged` marks what the AI wrote, so the drive dropping never strips a test level's
  duelist. Perception and the drive read any body (`sf_ai_bevy::body::AiBody` = `Mover` or `ActionBody`: sight
  observers and targets, hearing, `decide_combat`); walker-only steps (executor, discovery, tier allocation) keep
  `Mover`. `fight` sets `Fighter.hostile` once engaged with someone (C17a promotes not hostile). Not built:
  `UnawareOf` + `CombatSystems::Sense` (needs `DefenderState.unaware` fed per unit in `sf_combat::step`); a fighter
  searches by steering to the LKP, not the walkers' AI8f search; the steer is straight unless the chase leads (next). Tests: `sf_ai_bevy` `fighter_tests` (3), `mw_player_bevy` `tests_npc`
  `a_struck_npc_that_fights_back_engages_and_swings_at_the_player` (the game's own sight, hit bridge and concern rows:
  light1 at the player within 4 s), `a_steer_moves_a_promoted_npc_engaged_with_nobody`.
- **The chase (NV9a, 2026-12-23).** `sf_ai_bevy::chase` (`chase_targets`, in `NavSystems::Corridor` after `AiFighterSystems`,
  switch `ai.nav.link.fighters`): when a mesh ray to the target is not clear, the fighter's corridor writes the `NpcSteer`
  instead of the line to the standoff, and an `NpcLook` along the way, which `fight` follows while its intent is `Close` (it
  waits, guards and strikes facing the target). Clear again: this module's own steer stands, unchanged. A fight that starts
  drops an older `NpcLook`. Rules and links: nav.md "Links".
- **No way (NV9a, 2026-12-23; same switch).** `AiChase` remembers per target where it stood and when to ask again;
  `decide_combat` reads it as `reachable` (`found_no_way`), so only targets it tried are ever out of reach. A jump is no other
  place. A walker whose path to the target failed or falls short gets its `NpcEngage` from any distance, is promoted and falls
  under the same rule; one the host cannot promote (no rig or no sheet) stands at the end of its way as before. A fighter told
  to `Wait` without a clear view holds its ring once within it at the target's height. Two hostiles, the near one out of reach:
  the memory lapses after `reposition_wait_s`, so it may try the near one again if that scores higher. Not built: cover,
  shooting back.
