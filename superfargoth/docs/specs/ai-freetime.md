# Free time: shelter from storms and dusk lamps (`sf_ai`, AI27)

Spec for ROADMAP 3.10 / `docs/roadmaps/ai.md` Stage 2 row AI27 ("free-time picker, ambient keys, shelter and dusk-lamp
methods"). Parent: [ai.md](ai.md) (interrupt contract row 6 "Activity", "Monitoring is not pre-emption", Perception
"weather"); siblings: [ai-schedules.md](ai-schedules.md) (AI11, owner Q4 note), [ai-slots.md](ai-slots.md) (AI14,
claims, the walker's `ActivateCommand` door pass), [interaction.md](interaction.md) IN19 (`Lit`, snuff / relight,
`LightChanged`), [world-reactions.md](world-reactions.md) (`Snuffed` / `Relit`, "AI27 relights at dusk").

## Goal

What the player sees in Balmora and Seyda Neen (Stage 2 "Ends with"):
- **An ash storm (or a blight storm, a blizzard, a downpour) empties the streets.** Commoners outdoors go in: home if
  they have one near, else into the nearest public interior, else under the nearest roof they can reach; guards on post
  and travellers stay out (owner Q4, 2026-11-25: "yes, and people find cover where they can"). When the storm passes
  they come back out, not all on the same tick.
- **Lamps are lit at dusk.** A town's lamplighter walks a round of its street lamps at dusk and relights every one that
  is out (the player snuffed it, rain put it out: IN19 rules). Whether street lamps are also dark by day (a dawn round
  that puts them out) is owner question Q1 (below); until answered the dusk round only relights what is out.

Not here (Proposed next, `.ralph/QUESTIONS.md`): leisure picks (an evening seat in the tavern, a bench in the sun:
utility choices among slots, AI7 drives in game), umbrellas, NPCs shielding their eyes in a storm (OpenMW `idlestorm`,
animation lane), weather per region for actors far from the player.

## Owner decisions this spec implements

- **Q3 (2026-11-25):** NPCs sleep at night except night workers: schedules (MA8), not this spec.
- **Q4 (2026-11-25):** storms empty the streets; commoners shelter, guards and travellers stay; people find cover
  where they can. Modern only: Classic keeps vanilla (nobody shelters).
- **Stage 2 deliverable:** "lamps lit at dusk". **Open: Q1** (dark by day or not), recommended answer below.

## Industry comparison (sources read 2026-11-29; U = search summary or abstract, not read in full)

| Topic | Shipped / reference | Ours | Verdict |
|---|---|---|---|
| Rain shelter | KCD 1.9 patch notes (official): "Many NPCs will now take cover from rain under roofs or trees" [KCD-PN] (U) | covered point under a roof, after home and public interiors | **match**, plus interiors |
| Rain shelter | Witcher 3: some NPCs seek cover when rain starts [PCG-W3] (U); CDPR said Cyberpunk NPCs seek shelter in acid rain, "Witcher 3 as precedent" [WC-CP] (U) | "some": eligibility by role, staggered leave | **match** |
| Umbrellas | Cyberpunk 2077 1.61 (Nov 2022) gives crowd NPCs umbrellas [GS-CP], [TR-CP] (U) | none (Proposed next) | gap, out of scope |
| Storm, Morrowind | vanilla: NPCs shield their eyes facing an ash storm; OpenMW `idlestorm` (Feature #41, `character.cpp`) [OMW-41], [OMW-4240] (U) | Classic = vanilla (no shelter); the eye-shield is the animation lane's | **match** (Classic) |
| Go home in bad weather, Morrowind mods | "Go Home" (Nexus 388): wandering outdoor NPCs go home at night and take shelter in rain [GH-388] (U); OpenMW Lua port: only `Wander` NPCs, whitelisted cells [GH-OMW] (U); Living Cities: schedules, shops lock, lights turned down [UESP-LC] (U) | wander-package commoners in exterior cells, validator exclusions (ai-adapter) | **match** (same population) |
| Choosing the activity | Skyrim: first package of the stack whose conditions hold [CK-PS] (U); The Sims: objects advertise, the Sim scores them [GMTK-Sims] (U); IAUS (Mark, GDC 2013/2015) [IAUS] (U) | ordered gates on an event (shelter > lamp round > routine) | **match** (Skyrim style); utility when real choices come (leisure, Proposed next) |
| Lamplighter | FFXI Lower Jeuno: if no player lights the street lamps, an NPC walks the street lighting them [TVT-SCHED] (U); no shipped AAA source found | one NPC per town walks a round at dusk | **plausible**, few sources: owner Q1 for the look |
| Reuse | `big-brain` (Bevy utility AI, ECS-coupled actions, moved to Codeberg; forks at Bevy 0.17-0.18 in 2025-26) [BB] (U) | our Bevy-free `sf_ai::drive` (AI7) and directive stack already exist | **own**: a crate would duplicate both and lag Bevy 0.20 |

**Bevy native:** nothing (no AI, weather or clock module; ours are `sf_sky_bevy::GameClock`, `sf_weather_bevy::
CurrentWeather`). **Crates:** `big-brain` only (above). **Canonical technique:** smart areas own the activity
(Warhorse [ai-schedules research finding 4]); ambient world state as monitored keys that re-pick a free-time activity
but never a work shift (ai.md "Monitoring is not pre-emption").

## 1. Ambient keys (`sf_ai::ambient`, pure)

`AmbientKeys { storm: bool, rain: bool, night: bool }` per exterior worldspace, from `AmbientInput { storm: f32, rain:
f32, hour: f32 }` (0..1 strengths, game hour) through **hysteresis**: `storm` turns on at `ai.ambient.storm_on` and off
below `ai.ambient.storm_off`; `rain` the same with `rain_on` / `rain_off`; `night` is `hour >= dusk_h || hour < dawn_h`
(edges from the adapter, `AmbientRules::dusk_h` / `dawn_h`). Interiors have no keys (indoors is sheltered).

- **Host inputs (Morrowind adapter, AI27d):** `storm` = the strongest `StormFrame::strength` of `CurrentWeather`
  (ash storm, blight, blizzard: `mw_weather` sets a storm source for those); `rain` = the strongest `PrecipFrame`
  intensity whose kind is rain (ash and blight already count as storm). Night edges: `mw_actors::held::DayCycle` (`held.rs`
  236-250: `Morrowind.ini` `[Weather]` `Sunrise Time`, and `Sunset Time` + `Sunset Duration`; vanilla 6 and 20), the
  same night the held torches already use, so dusk is not a new guess.
- **One key set per exterior worldspace, from the player's weather site.** Morrowind simulates only the player's region
  (OpenMW the same). Gap, logged: an actor in another region at tier 0 gets the player's weather.
- **Edges are events.** A key change is an event the tier-0 store can step, as schedule edges are (ai-schedules.md):
  `night` edges are clock times (stepped exactly by `fast_forward`); weather edges are host events, and a time skip
  applies the keys at the end of the span only (the weather is not replayed inside a wait).

## 2. The free-time pick (`sf_ai::free_time`, pure)

On a key edge (and on an actor's first serve, and on promotion), each eligible actor gets **one** pick, gates in order:

1. **Shelter**: `storm || rain`, the actor stands in an exterior, `AmbientRules::shelters(actor)` (role: section 4), and
   it is not already sheltered (feet covered: the host's upward ray, ai.md "Light exposure"). Then the shelter act
   (section 3).
2. **Lamp round**: the actor is its town's lamplighter (`AmbientRules::lamp_round(actor)` returns its lamps) and the
   `night` key just turned on (dusk) and some of its lamps are out. Then the round (section 5).
3. Otherwise nothing: the stack serves what it served (the routine, a schedule window).

**Source and rank.** Picks push directives with a new `DirectiveSource::Ambient`, **appended last** to the enum (saved
stacks keep their encodings; the row runs `test -p sf_save_bevy`). Modern rank: Quest > Script > Memory > Reaction >
**Ambient** > Schedule > Record (ai.md row 5; ai-schedules.md "Owner Q4": above `Schedule`). So a storm pre-empts a
commoner's outdoor window, a quest or script order is never pre-empted by weather, and when the storm ends the schedule
window (or the record wander) serves again by the stack, no restore. Morrowind's `StackPolicy` treats an `Ambient`
push as a `Schedule` push (cancels nothing, inserted above the topmost `Record` / `Schedule` / `Ambient` entry, below
scripts and quests; ai-schedules.md "What an adapter must provide").

**Ending.** The host finishes an actor's `Ambient` shelter directives when both weather keys are off, after a per-actor
delay `hash(actor) mod ai.shelter.leave_jitter_s` (deterministic; people trickle out, nobody pops out in a wave). A
round ends when its last lamp is done or at the `dawn` edge, whichever is first. Ambient directives are found by their
source in the stack: no separate map, so a load needs nothing extra (directives are saved, keys are recomputed).

**Why gates, not utility.** Two activities, each behind binary conditions, decided on an event: Skyrim's package stack
(first valid package) is the standard for that. Utility scoring (AI7 `sf_ai::drive`) joins when free time has real
choices to weigh (leisure seats, Proposed next); the pick function is the seam it will replace.

## 3. Shelter: "people find cover where they can"

`ShelterEnv` (host seam) answers, for an actor at a spot, the first that resolves, in this order:

1. **Home**: the actor's `home` anchor (MA8 resolves it) when its route cost (the worldspace graph, as `ai.sendto`
   plans it, no lock opened) is within `ai.shelter.home_max_s` walk seconds.
2. **A public interior**: the nearest interior the adapter lists as public (Morrowind: a cell whose occupants include a
   publican, a temple or guild service NPC; refused doors excluded, AI12c) within `ai.shelter.public_max_s`.
3. **A covered spot outdoors**: up to `ai.shelter.cover_rays` navmesh points sampled on rings around the actor (fixed
   angles, rings `ai.shelter.cover_step_m` apart out to `ai.shelter.cover_search_m`; deterministic), kept where the
   host's upward ray hits geometry within `ai.shelter.roof_max_h_m`; the nearest by path that no other shelterer took
   (one per `ai.shelter.cover_spacing_m`). Tiers 1-2 only (rays need loaded physics).
4. **None**: no push. The actor keeps its routine in the storm (Modern adds no idle; the eye-shield idle is the
   animation lane's).

The act: `GoTo(target)` + `StayNear { home: target, radius: ai.shelter.stay_radius_m }`, both `Ambient`, no limit (the
host ends them, section 2). An interior target is the door front inside (`send_to::cell_entry`), so the walk crosses
the load door as any `GoTo` does (AI12: unseen crossing). At tier 0 the pair walks logically like any other pair
(home and public interiors; no covered spots: a tier-0 actor with neither stays where it is).

## 4. Who shelters (adapter `AmbientRules::shelters`)

Morrowind Modern: NPCs (not creatures) whose record package is a wander (`AI_W` with distance > 0), as the "Go Home"
mods do, minus the ai-adapter quest-safety exclusions (scripted, position-addressed, essential, own-cell dialogue),
minus guards (class `Guard`, faction guards), travel-service NPCs (caravaners, boatmen, guild guides), followers and
anyone in combat. A schedule window marked as outdoor work keeps its actor out (the field is MA8's: until then only
roles decide). Classic: nobody (`ai.ambient = classic` installs `AmbientRules::None`).

## 5. Dusk lamps: the lamp round

- **Lamps.** A town's street lamps: `Light` placements in its exterior cells that the adapter lists (Morrowind: data in
  the MA8 pack, by light record id and cell group; interiors, carried lights and fires are never in a round). Each is a
  registered IN19 light (`sf_interaction_bevy::Lights`) with a slot the walker can reach.
- **Lamplighter.** One NPC per town, named in the same data (Morrowind has none; MA8 picks a commoner with a wander
  package and no shop). Dead, absent or excluded: no round, the lamps stay as they are.
- **The round.** At the dusk edge, the lamplighter gets one `DirectiveKind::Use(lamp)` per lamp that is out, `Ambient`
  source, ordered nearest-neighbour from where it stands (ties by placement id; deterministic), the nearest on top.
  Tier 0 already walks `Use(id)` to the placement and arrives on `ActivityRef::Use(id)` (`logical.rs` 169-170).
- **The act at the lamp (walker host, AI27e).** Walk to the light slot's entrance; at it, send `ActivateCommand` with
  the light's default verb as the walker's `InteractionUser` (the door pass's pattern) **only while the lamp is still
  out** (someone else may have lit it); then finish the directive. A refused use (gate, rule) finishes it too. At tier 0
  the arrival applies the same relight through the shell (no view: the walk was unseen), so a 3 h wait lights the same
  lamps as playing it out. `LightChanged` carries the lamplighter as culprit; `Relit` merges `Darkened` away
  (world-reactions.md).
- **Dark by day (owner Q1, parked):** a dawn round that puts the same lamps out, and the lamps' rest state unlit by day.

## Tunables (`ai.ambient.*`, `ai.shelter.*`; `Gameplay`, scope `Dev`, all Guess)

| Key | Default | Range | Unit | Note |
|---|---|---|---|---|
| `ai.ambient.storm_on` / `storm_off` | 0.5 / 0.3 | 0-1 | ratio | storm strength hysteresis |
| `ai.ambient.rain_on` / `rain_off` | 0.6 / 0.4 | 0-1 | ratio | heavy rain only (KCD, Witcher: rain, not drizzle) |
| `ai.shelter.home_max_s` | 90 | 10-600 | s | walk time to home worth taking |
| `ai.shelter.public_max_s` | 60 | 10-600 | s | walk time to a public interior |
| `ai.shelter.cover_search_m` / `cover_step_m` | 20 / 4 | 4-60 / 1-10 | m | covered-spot rings |
| `ai.shelter.cover_rays` | 24 | 4-64 | count | upward rays per pick, per actor |
| `ai.shelter.roof_max_h_m` | 6 | 2-20 | m | a hit this high or lower is a roof |
| `ai.shelter.cover_spacing_m` | 0.8 | 0.4-3 | m | one shelterer per spot |
| `ai.shelter.stay_radius_m` | 1.5 | 0-10 | m | the stay at the target |
| `ai.shelter.leave_jitter_s` | 60 | 0-600 | game s | spread of leaving when the storm ends |

Rays: picks happen on key edges only (a handful a game hour), so at most `cover_rays` per eligible loaded actor per
edge; they go through the sight ray queue (ai.md "Cost and budget"), never a frame spike.

## Net, saves, tiers

Host only. Keys are recomputed (not saved); `Ambient` directives are saved in the stack like any other. Tier
invariance: the same keys give the same pushes at tiers 0-2 except covered spots (tiers 1-2 only, section 3).

## Build plan

| Row | Deliverable | Crates | Verify |
|---|---|---|---|
| AI27a | `sf_ai::ambient` (`AmbientInput`, `AmbientKeys` hysteresis, night edges as times, `AmbientRules` seam with `None`) + `DirectiveSource::Ambient` appended last, rank above `Schedule` | `sf_ai` | exact: hysteresis table, edges over a day; `test -p sf_save_bevy` goldens |
| AI27b | `sf_ai::free_time`: the gated pick, `ShelterEnv` order (home, public, covered, none), the round's nearest-neighbour order, the end with jitter | `sf_ai` | exact picks on a synthetic day (dusk, a 13-15 h storm): stacks per hour; a 3 h `fast_forward` = the same pushes |
| AI27c | `sf_ai_bevy` shell: `AiAmbient` keys resource (host-written), edge system for tiers 1-2 and the tier-0 hook, `ai.stats` ambient line | `sf_ai_bevy` | headless: a key edge pushes for awake and tier-0 actors, ends after the jitter |
| AI27d | Morrowind wiring: keys from `CurrentWeather` + INI dusk/dawn, `AmbientRules` (who shelters, public interiors), `MorrowindPolicy` for `Ambient`, covered-spot sampler (upward ray) | `mw_ai`, `mw_walkers_bevy` | headless storm on a flat town; real install: Balmora has eligible NPCs and public interiors with unrefused doors (reachability, PROMPT step 4) |
| AI27e | Walker host for `Use(light)`: walk to the slot, relight only while out, finish; tier-0 arrival applies it | `mw_walkers_bevy` | headless: two lamps out, one lit by the player first: one activation, both lit, directives done |
| AI27f | Data: Balmora and Seyda Neen street lamps + one lamplighter each (MA8 pack) | `mw_ai`, data | real install: lamps are registered lights reachable on the navmesh, the lamplighter resolves |
| AI27g | **PARKED (owner Q1)** dark by day: dawn round + rest state unlit by day | `mw_ai`, `mw_walkers_bevy` | headless day |

The owner looks at all of it in **AI-4** (MA8: Balmora day, wait, storm).

## Owner question

**Q1 (lamps by day).** Should town street lamps be dark by day, with the lamplighter putting them out at dawn and
lighting them at dusk? *Recommended: yes in Modern, exterior street lamps only (interiors, fires and carried lights
stay lit as in vanilla); Classic keeps vanilla (always lit).* Without it, "lamps lit at dusk" shows only on lamps
someone put out.

## Sources

- [KCD-PN] Kingdom Come: Deliverance patch 1.9 notes, forum: https://forum.kingdomcomerpg.com/t/patchnotes/42808 ;
  DSOGaming: https://www.dsogaming.com/news/kingdom-come-deliverance-patch-1-9-performance-optimizations-mods-improvements-new-features-more/ (U)
- [PCG-W3] PC Gamer, 30 little touches in The Witcher 3: https://pcgamer.com/30-little-touches-in-the-witcher-3-that-show-its-amazing-attention-to-detail (U)
- [WC-CP] Windows Central, Cyberpunk 2077 acid rain: https://www.windowscentral.com/cyberpunk-2077-features-acid-rain-and-other-deadly-environmental-challenges (U)
- [GS-CP] GameSpot, Cyberpunk 2077 patch umbrellas: https://gamespot.com/articles/new-cyberpunk-2077-patch-gives-everyone-in-night-city-an-umbrella/1100-6508989/ ;
  [TR-CP] TechRaptor: https://techraptor.net/gaming/news/cyberpunk-2077-update-adds-fashionable-umbrellas (U)
- [OMW-41] OpenMW, "Implement idlestorm animation (Feature #41)": https://git.cijber.net/mirror/openmw/commit/693a097b21fef5f89b0601cc2f36a988c9d49248 ;
  `character.cpp`: https://git.cijber.net/mirror/openmw/src/commit/ef985ab422d51bb364c180d38a560aca0a86f6eb/apps/openmw/mwmechanics/character.cpp ;
  [OMW-4240] issue: https://gitlab.com/OpenMW/openmw/-/issues/4240 (U)
- [GH-388] Go Home, Morrowind Nexus 388: https://www.nexusmods.com/morrowind/mods/388 ; [GH-OMW] OpenMW port:
  https://modding-openmw.gitlab.io/go-home ; [UESP-LC] Living Cities: https://en.uesp.net/wiki/Morrowind_Mod:Living_Cities (U)
- [CK-PS] Creation Kit, Package Stack: https://ck.uesp.net/wiki/Package_Stack (U, via ai-schedules-2026-11-29.md)
- [GMTK-Sims] The Genius AI Behind The Sims (transcript): https://gameindustrylibrary.com/documents/gmtk-the-genius-ai-behind-the-sims (U)
- [IAUS] Dave Mark, IAUS: https://gameai.com/iaus.php (U); the GDC talks as cited in `sf_ai/src/drive.rs`
- [TVT-SCHED] TV Tropes, NPC Scheduling (FFXI Lower Jeuno lamps): https://tvtropes.org/pmwiki/pmwiki.php/Main/NPCScheduling (U)
- [BB] big-brain: https://codeberg.org/occuros/big-brain , https://docs.rs/crate/big-brain/latest (U)
