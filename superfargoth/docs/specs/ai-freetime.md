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
  is out (the player snuffed it, rain put it out: IN19 rules). In Modern street lamps are also dark by day: the
  lamplighter walks a dawn round that puts them out (owner Q1, 2026-12-01; Classic: lit all day, as vanilla).

Not here (Proposed next, `.ralph/QUESTIONS.md`): leisure picks (an evening seat in the tavern, a bench in the sun:
utility choices among slots, AI7 drives in game), umbrellas, NPCs shielding their eyes in a storm (OpenMW `idlestorm`,
animation lane), weather per region for actors far from the player.

## Owner decisions this spec implements

- **Q3 (2026-11-25):** NPCs sleep at night except night workers: schedules (MA8), not this spec.
- **Q4 (2026-11-25):** storms empty the streets; commoners shelter, guards and travellers stay; people find cover
  where they can. Modern only: Classic keeps vanilla (nobody shelters).
- **Stage 2 deliverable:** "lamps lit at dusk". **Q1 (2026-12-01):** dark by day in Modern, exterior street lamps
  only (the rounds' lamps); Classic always lit, as recommended (section 5, AI27g).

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

- **Host inputs (Morrowind adapter, AI27d): blend shares of the adapter's own presets**, not the frame's storm or
  precipitation terms. `storm` = the summed `PRECIP`-channel weight (`sf_weather::state::PRECIP`) of the Ashstorm,
  Blight and Blizzard presets in `WorldWeather.0.blend(book, climate, hours)`, weighted by the site's spatial climate
  weights; `rain` = the same for Rain and Thunderstorm (`mw_weather::WeatherType::preset_id`). Why not the frame (REV,
  2026-11-29): `StormFrame` exists only for ash and blight (`mw_weather/src/visual.rs` 267: `wind.storm` 1 for those
  two; the Red Mountain source only in climates with ash or blight chances, `lib.rs` 544), so a blizzard has none; and
  `PrecipFrame::intensity` depends on `Morrowind.ini` drop counts (Rain 450/650 = 0.69, Snow 750/1500 = 0.5, Blizzard
  1, `lib.rs` 397-430), so a threshold on it would rank plain snow next to a downpour. A blend share is 0..1, INI-free,
  and turns on half-way through the transition (`storm_on` 0.5). Plain snow and the clear-sky presets count as neither.
- **Night edges: the held torches' night.** `mw_actors::held::exterior_dark` (`held.rs` 255): dark from
  `DayCycle::night_start - 1` to `sunrise`, so `dusk_h` = 19, `dawn_h` = 6 in vanilla. `DayCycle` comes from
  `Morrowind.ini` `[Weather]` (BG-83, 2026-12-06): the app reads the day corners the sky's tints use
  (`mw_weather::ambient::day_times`: `Sunrise Time`, `Sunset Time` + `Sunset Duration`, vanilla per missing key) into
  `mw_actors_bevy::held::HeldDayCycle`, which the torch rule and AI27d's night edges both read
  (`mw_exterior_bevy::ai_ambient::day_cycle`), so torches and lamps light at the same hour and a modded day moves both.
- **One key set per exterior worldspace, from the player's weather site.** Morrowind simulates only the player's region
  (OpenMW the same). Gap, logged: an actor in another region at tier 0 gets the player's weather. Indoors the
  `WeatherSite` is empty and `CurrentWeather` keeps the last frame (`sf_weather_bevy/src/lib.rs` 88-108), so the writer
  remembers the last exterior site's climates and keeps evaluating `WorldWeather` at the clock's hour: a storm that ends
  while the player shops still ends for the street.
- **Where the writer lives:** `mw_exterior_bevy` (new `ai_ambient.rs`): it already depends on `sf_weather_bevy` and
  `mw_walkers_bevy`; `mw_walkers_bevy` has no weather dependency. It adds `mw_weather`, `mw_actors`, `sf_ai` and
  `sf_ai_bevy` as normal dependencies (the last two were dev-only there; all four already in its graph through
  `mw_game_core` / `mw_walkers_bevy`: no new compile, but a manifest change: deny + hakari).
- **Edges are events.** A key change is an event the tier-0 store can step, as schedule edges are (ai-schedules.md):
  `night` edges are clock times (stepped exactly by `fast_forward`); weather edges are host events, and a time skip
  applies the keys at the end of the span only (the weather is not replayed inside a wait).

## 2. The free-time pick (`sf_ai::free_time`, pure)

On a key edge (and on an actor's first serve, and on promotion), each eligible actor gets **one** pick, gates in order:

1. **Shelter**: `storm || rain`, the actor stands in an exterior, `AmbientRules::shelters(actor)` (role: section 4), and
   it is not already sheltered: one upward ray from its head at pick time, cast like the light exposure's roof ray
   (`sf_ai_bevy/src/light.rs` 14-26). The exposure keeps no per-actor roof flag (only the light level, and only for
   `Perceivable` targets), so the pick casts its own. Tier 0 casts nothing and counts as not covered. Then the shelter
   act (section 3).
2. **Lamp round**: the actor is its town's lamplighter (`AmbientRules::lamp_round(actor)` returns its lamps) and the
   `night` key just turned on (dusk) and some of its lamps are out. Then the round (section 5).
3. Otherwise nothing: the stack serves what it served (the routine, a schedule window).

Both gates may pass at once (a lamplighter at a stormy dusk, AI27b): the round is pushed first and the shelter pair over
it, so the lamps are walked once the storm ends instead of skipped for the night.

**Source and rank.** Picks push directives with a new `DirectiveSource::Ambient`, **appended last** to the enum, so
old saved stacks decode unchanged (the encoding is the variant index). Modern rank: Quest > Script > Memory > (Reaction,
not a variant yet: AI19-21) > **Ambient** > Schedule > Record (ai.md row 5; ai-schedules.md "Owner Q4": above
`Schedule`). So a storm pre-empts a commoner's outdoor window, a quest or script order is never pre-empted by weather,
and when the storm ends the schedule window (or the record wander) serves again by the stack, no restore.

- **The rank must stop being the declaration order (REV).** `ModernPolicy::rank` is `(spec.source, spec.priority)` on
  the derived `Ord` (`sf_ai/src/directive.rs` 107-111, 256): appended last, `Ambient` would outrank `Quest`. AI27a
  adds an explicit `DirectiveSource::modern_rank() -> u8` (Record 0, Schedule 1, Ambient 2, Memory 3, Script 4, Quest 5;
  Reaction slots in later) and `ModernPolicy::rank` uses it, so declaration order is only the encoding.
- **The save format moves (REV).** The AI section's goldens trace `DirectiveSource`'s shape, and the legacy v1 and v2
  shapes trace the live enum (`sf_save_bevy/src/tests_formats.rs` 100-175), so any new variant breaks them. AI27a
  bumps `AI_VERSION` 3 to 4 (`sf_ai/src/save.rs` 55) and freezes the old enum as `legacy::v3::DirectiveSource` (the
  v1/v2 legacy types then use it). The migration maps each source 1:1, as `legacy::v2::DirectiveKind` did. A new golden
  is generated, and `test -p sf_save_bevy` must pass with the old goldens unchanged.
- **Morrowind's `StackPolicy`** (the game's: `mw_walkers_bevy/src/directives.rs` 99) treats an `Ambient` push as a
  `Schedule` push: it cancels nothing and is inserted above the topmost `Record` / `Schedule` / `Ambient` entry, below
  scripts and quests (`mw_ai/src/policy.rs` 139-146 widened by one source; ai-schedules.md "What an adapter must
  provide"). A schedule window pushed during a storm already lands under the shelter pair, because its rule stops at
  the topmost `Record` / `Schedule`. A script push still cancels the pair (vanilla `cancelOther`).

**Ending.** The host finishes an actor's `Ambient` shelter directives when both weather keys are off, at the minute after a per-actor
delay `hash(actor) mod ai.shelter.leave_jitter_s` (deterministic; people trickle out, nobody pops out in a wave). A
round ends when its last lamp is done or at the `dawn` edge, whichever is first. Ambient directives are found by their
source in the stack: no separate map, so a load needs nothing extra (directives are saved, keys are recomputed).

**Why gates, not utility.** Two activities, each behind binary conditions, decided on an event: Skyrim's package stack
(first valid package) is the standard for that. Utility scoring (AI7 `sf_ai::drive`) joins when free time has real
choices to weigh (leisure seats, Proposed next); the pick function is the seam it will replace.

## 3. Shelter: "people find cover where they can"

`ShelterEnv` (host seam) answers, for an actor at a spot, the first that resolves, in this order:

1. **Home**: the actor's `home` anchor (MA8 resolves it; not built yet, so this gate resolves nothing until MA8)
   when its route cost is within `ai.shelter.home_max_s` walk seconds. The cost is `WorldRoute::cost_s`
   (`sf_nav/src/world_graph.rs` 304-325: straight-line walks between door fronts at the actor's speed), on the
   worldspace graph as `ai.sendto` plans it (`mw_walkers_bevy/src/send_to.rs` 52-75, no lock opened, refused doors
   closed).
2. **A public interior**: the nearest interior the adapter lists as public (Morrowind: a cell whose occupants include a
   publican, a temple or guild service NPC; refused doors excluded, AI12c) within `ai.shelter.public_max_s`.
3. **A covered spot outdoors**: up to `ai.shelter.cover_rays` navmesh points sampled on rings around the actor (fixed
   angles, rings `ai.shelter.cover_step_m` apart out to `ai.shelter.cover_search_m`; deterministic), kept where the
   host's upward ray hits geometry within `ai.shelter.roof_max_h_m`; the nearest by path that no other shelterer took
   (one per `ai.shelter.cover_spacing_m`). Tiers 1-2 only (rays need loaded physics). The rays are one batched
   `sf_controller::GroundProbe::probe` call, as the light exposure casts its roof rays, charged to
   `max_rays_per_tick`. Not the `sf_ai::RayQueue`: its results come a tick or more late and merge by (observer, kind,
   subject), and the light exposure avoids it for the same reason (`sf_ai_bevy/src/light.rs` 20-26).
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
  Tier 0 already walks `Use(id)` to the placement and arrives on `ActivityRef::Use(id)` (`sf_ai/src/logical.rs`
  169-170). That activity then holds: there is no arrival hook and nothing finishes it (REV).
- **The act at the lamp (walker host, AI27e).** Walk to the navmesh point nearest the lamp's foot (a light slot has no entrances). A light's origin is its flame, so a lantern hung higher than the on-navmesh box (`DEFAULT_EXTENT`, 4 m half height) over bare ground has none there: the walk then takes the point nearest the middle of the box from the origin down `ai.ambient.lamp_hang_max_m` (AI27e2; Detour's `findNearestPoly` with a taller box, the slot host's query). There, send `ActivateCommand` with
  **`verb: Some(VERB_RELIGHT)`**, never `None`, as the walker's `InteractionUser` (the door pass's pattern,
  `door_pass.rs` 342-350). The default verb toggles (`sf_interaction_bevy/src/light.rs` 255-262: lit means snuff), so
  `None` would put out a lamp someone lit first. An explicit relight on a lit lamp is refused (`LightState::use_verb`:
  `AlreadyLit`, `sf_interaction/src/light.rs` 100-125), which is "only while out" with no race on the same tick. Then
  finish the directive (`DirectiveStack::finish`). A refused use (gate, rule, already lit) finishes it too.
- **Tier 0 (AI27e adds the hook).** The step itself finishes the use: `LogicalEnv::use_arrived(actor, id, source)`
  (default false: the `Use` activity holds) is asked at the arrival minute, inside the step, and true finishes the
  directive there (`Completed`), so a 3 h wait walks the whole round as playing it out does (a host scan after the step
  would finish one lamp per tick, after the skip). The walkers answer true for an `Ambient` `Use` and note the relight;
  after the step they send the same `ActivateCommand` (validation reads the index and claims, not a body:
  `sf_interaction_bevy/src/activate.rs` 269-287). A lamp whose cell is not loaded is not in the `InteractionIndex`: tier
  0's placement lookup does not know it, the state holds with no route, and the host finishes the directive before the
  next step with no relight. Gap, logged: an unloaded lamp keeps its saved state (writing a placement's saved light
  state is interaction's, IN19). `LightChanged` carries the lamplighter as culprit at tiers 1-2, `None` at tier 0
  (no `InteractionUser` entity); `Relit` merges `Darkened` away (world-reactions.md).
- **Dark by day (owner Q1 2026-12-01, AI27g):** `AmbientRules::lamps_dark_by_day` (default false; Morrowind: the
  switch `mw.rules.ai.lamps_dark_by_day`, on in Modern). At the dawn edge the lamplighter gets the round of its lamps that
  are **lit** (`dawn_round_order`, same order rule), and every night edge ends the round before it (dawn the dusk one,
  dusk the dawn one). The directive stays `Use(lamp)`: no new kind, no save change. The act is read at the lamp from the
  clock (`lamp_act`: put out by day when dark by day, light otherwise), so the host sends `VERB_SNUFF` by day and
  `VERB_RELIGHT` by night; tier 0 reads it at the step's end, which leaves every lamp a skip walked in the state of the
  skip's end hour. A snuff on a lamp already out is refused and finishes the use. Interiors, fires and carried lights are
  never in a round, so they keep vanilla's state. Gap: a lamp whose cell is not loaded at dawn keeps its state (lit) until
  the next round reaches it while loaded; a rest state by the clock for streamed-in lamps needs interaction's saved-state
  seam (IN19), not built.

## Tunables (`ai.ambient.*`, `ai.shelter.*`; `Gameplay`, scope `Dev`, all Guess)

| Key | Default | Range | Unit | Note |
|---|---|---|---|---|
| `ai.ambient.storm_on` / `storm_off` | 0.5 / 0.3 | 0-1 | ratio | storm presets' blend share (section 1) |
| `ai.ambient.rain_on` / `rain_off` | 0.6 / 0.4 | 0-1 | ratio | rain presets' blend share (KCD, Witcher: rain, not snow) |
| `ai.shelter.home_max_s` | 90 | 10-600 | s | walk time to home worth taking |
| `ai.shelter.public_max_s` | 60 | 10-600 | s | walk time to a public interior |
| `ai.shelter.cover_search_m` / `cover_step_m` | 20 / 4 | 4-60 / 1-10 | m | covered-spot rings |
| `ai.shelter.cover_rays` | 24 | 4-64 | count | upward rays per pick, per actor |
| `ai.shelter.roof_max_h_m` | 6 | 2-20 | m | a hit this high or lower is a roof |
| `ai.shelter.cover_spacing_m` | 0.8 | 0.4-3 | m | one shelterer per spot |
| `ai.shelter.stay_radius_m` | 1.5 | 0-10 | m | the stay at the target |
| `ai.ambient.lamp_hang_max_m` | 8 | 0-20 | m | how far under a lamp the walk looks for ground (AI27e2; Seyda Neen's highest lantern over bare ground: 5.8 m) |
| `ai.shelter.leave_jitter_s` | 600 | 0-600 | game s | spread of leaving when the storm ends (AI27b: 60 game s is 2 real s at 30x, a wave; 10 game min is 20 s) |

Rays: picks happen on key edges only (a handful a game hour), so at most `cover_rays` per eligible loaded actor per
edge (plus one "already covered" ray each); one batched probe per tick charged to `max_rays_per_tick` (section 3),
picks past the tick's ray budget wait for the next tick, never a frame spike.

## Net, saves, tiers

Host only. Keys are recomputed (not saved); `Ambient` directives are saved in the stack like any other. Tier
invariance: the same keys give the same pushes at tiers 0-2 except covered spots (tiers 1-2 only, section 3).

## Build plan

| Row | Deliverable | Crates | Verify |
|---|---|---|---|
| AI27a | `sf_ai::ambient` (`AmbientInput`, `AmbientKeys` hysteresis, night edges as times, `AmbientRules` seam with `None`) + `DirectiveSource::Ambient` appended last, explicit `modern_rank` (above `Schedule`, below `Memory`), AI save v4 with `legacy::v3::DirectiveSource` | `sf_ai`, `sf_save_bevy` (golden + legacy shapes) | exact: hysteresis table, edges over a day, `ModernPolicy` order with every source; v3 stack loads as v4 unchanged; `test -p sf_save_bevy` |
| AI27b | `sf_ai::free_time`: the gated pick, `ShelterEnv` order (home, public, covered, none), the round's nearest-neighbour order, the end with jitter | `sf_ai` | exact picks on a synthetic day (dusk, a 13-15 h storm): stacks per hour; a 3 h `fast_forward` = the same pushes |
| AI27c | `sf_ai_bevy` shell: `AiAmbient` keys resource (host-written), edge system for tiers 1-2 and the tier-0 hook, `ai.stats` ambient line | `sf_ai_bevy` | headless: a key edge pushes for awake and tier-0 actors, ends after the jitter |
| AI27d | Morrowind wiring: keys from `WorldWeather` preset blend shares + `exterior_dark` edges (writer in `mw_exterior_bevy/src/ai_ambient.rs`), `AmbientRules` (who shelters, public interiors), `MorrowindPolicy` for `Ambient`, covered-spot sampler (batched upward probe) | `mw_ai`, `mw_walkers_bevy`, `mw_exterior_bevy` (new file + deps `mw_weather`, `mw_actors`) | headless storm on a flat town; real install: Balmora has eligible NPCs and public interiors with unrefused doors (reachability, PROMPT step 4) |
| AI27e | Walker host for `Use(light)`: walk to the slot, explicit `VERB_RELIGHT`, finish; the tier-0 hook (scan `Use(lamp)` activities, same command, finish; unloaded lamp: finish only) | `mw_walkers_bevy` | headless: three lamps, two out, one lit by the player first: both out ones lit, the lit one still lit (refused, not toggled), all three directives done; the same at tier 0 |
| AI27f | Data: Balmora and Seyda Neen street lamps + one lamplighter each (`bevyrrowind/base/ai/lamp_rounds.ron`, before MA8's pack; Balmora waits on BG-85: its street lamps are glow lights) | `mw_ai`, `mw_exterior_bevy`, data | real install: lamps are registered lights reachable on the navmesh, the lamplighter resolves |
| AI27e2 | Hanging lamps: the walk target is the navmesh point under the lamp (the host's box reaches down a hang height, tunable), not only around its origin | `mw_walkers_bevy` | headless: a lamp 6 m over flat ground is lit; real install: Seyda Neen's 8 lamps all have ground in the box |
| AI27g | Dark by day (owner Q1 yes, 2026-12-01): dawn round of the lit lamps, act by the clock; rest state of unloaded lamps left to IN19 | `sf_ai`, `mw_ai`, `mw_walkers_bevy`, `mw_exterior_bevy` | headless day |

The owner looks at all of it in **AI-4** (MA8: Balmora day, wait, storm).

**As built AI27a (2026-11-29):**
- `sf_ai/src/ambient.rs` holds `AmbientInput`, `AmbientConfig` (hysteresis defaults, bound by AI27c), `NightEdges`
  (`is_night` by hour, `is_night_at` / `next_edge` as minute instants on the calendar) and `AmbientKeys::update` /
  `first` / `change_from` (`AmbientChange`: shelter and night edges). It also holds the `AmbientRules` trait and
  `NoAmbientRules` (classic).
- `DirectiveSource::Ambient` is appended last. `modern_rank` and `Ord` now follow the rank, not the declaration order.
- The AI save moves to v4 (`legacy::v3` frozen, step 3 registered, golden `sf.ai.v4.json`). The v3 golden is now
  checked against the frozen types.
- `ClaimTier::of(Ambient)` = `Schedule`.
- Tests: `tests_ambient` (6) and `a_v3_sf_ai_loads_unchanged_through_the_step_and_v4_keeps_ambient`.

**As built AI27b (2026-11-29):**
- `sf_ai/src/free_time.rs`: `FreeTime::pick` (the two gates; both may pass at once, a lamplighter at a stormy dusk, and
  `apply` then pushes the round under the shelter pair, walked when the storm ends), `apply`, `on_change` (dawn ends the
  round); `ShelterEnv` + `find_shelter` (home, public, covered, none), `LampEnv` + `round_order` (nearest-neighbour,
  ties by id), `leave_at` (the minute after `off + hash mod jitter`: always after the clear, so tier 0 meets it),
  `end_shelter` / `end_round`. `AmbientEnv` wraps a `LogicalEnv`: lamplighters' night edges and shelterers' leave
  minutes are window edges. `LogicalEnv::on_window_edge` now gets the actor's `pos`.
- Tests: `tests_free_time` (8: the host's day per hour, stormy dusk, a 3 h fast-forward over dusk = minute steps = the
  host's pushes, the storm's end at tier 0, shelter order, gates, round order, leave spread).

**As built AI27c (2026-11-29):**
- `sf_ai_bevy/src/ambient.rs`: `AiAmbient` (the game's `AmbientRules` + calendar; the host calls `read` once per tick,
  which keeps the hysteresis and notes when the shelter key turned off), `AiAmbientTick::apply` in
  `AiAmbientSystems::Edges` (after the schedule edges): tier 1-2 actors get `on_change` on their first tick at tier 1-2
  and on every key change, and their shelter ends at `leave_at`; tier-0 actors get weather changes only, through
  `TierZeroShelter` (no rays), with their state woken. The first tick after the rules appear applies no night change
  (a load at night is not a dusk).
- `AiTierZero::step_ambient` / `fast_forward_ambient` wrap the env in `AmbientEnv`. The game passes `AmbientSeams`
  (its `ShelterEnv` + `LampEnv`).
- Tunables bound here: `ai.ambient.*` and `ai.shelter.stay_radius_m` / `leave_jitter_s`. The cover-search ones belong
  to the game's `ShelterEnv` (AI27d). `ai.stats` prints an ambient line. Tests: `ambient_tests` (3).

**As built AI27d1 (2026-11-29; AI27d is split: d1 rules, d2 walker host, d3 weather writer):**
- `mw_ai/src/ambient.rs`: `shelter_veto` (no `AI_W` distance, essential, scripted except `nolore`, class `Guard`,
  travel destinations; position-addressed and own-cell-dialogue NPCs join with MA8's validator), `is_public_occupant`
  (publican, or a Temple / Imperial Cult / guild NPC offering spells, training, spellmaking, enchanting or repairs),
  `AmbientIndex::build(db)`, `MorrowindAmbientRules` (night given, shelterers, `with_round`). `MorrowindPolicy`: an
  `Ambient` push inserts above the topmost `Record` / `Schedule` / `Ambient` entry.
- Vanilla: 1573 placed shelterers (vetoed: 985 no wander, 597 scripted, 267 guards, 19 essential), 64 public
  interiors. Balmora: 6 of 16 street NPCs shelter, no guard; 7 public interiors with an open door out (Temple, both
  guilds, 4 taverns). Tests: `tests_ambient` (3), two `tests_policy` cases, `balmora_shelterers_and_public_interiors`.

**As built AI27d2a (2026-11-29; d2 split: a = public interiors + wiring, b = covered spots):**
- `mw_walkers_bevy/src/ambient.rs`: `GameShelter` (outdoors = `AmbientShelters::exterior`; public interior =
  `nearest_public`: interiors with a door out into the actor's worldspace within straight reach, then
  `WorldGraph::route` at its walk speed, live door states, no lock opened, `cost_s <= ai.shelter.public_max_s` (60 s),
  target `send_to::cell_entry`), `NoLamps` until AI27e, `apply_ambient` in `AiAmbientSystems::Edges` (`Renewing`,
  `AiRuns`, `follow_renewed`); the tier-0 step and skip use `step_ambient` / `fast_forward_ambient` with the same seams.
- Gaps: an interior reached only through another interior is not offered; a bodiless tier-0 actor (unloaded cell) has
  no walk speed, so it gets no shelter (it holds at tier 0 anyway). Tests: `ambient_tests` (2).

**As built AI27d2b (2026-11-29):**
- `mw_walkers_bevy/src/ambient.rs` `CoverProbe`: `covered` = one upward ray from the head top (`roof_query`, to
  `roof_max_h_m` over the feet); `covered_spot` = `ring_offsets` (rays split over the rings by radius, cumulative floor,
  even rings turned half a step) snapped to the actor's navmesh, minus points within `cover_spacing_m` of another
  candidate or a held `Ambient` `StayNear` home, cast in one batch nearest first. **Nearest by straight distance**, not
  path (one A* per candidate is too dear; the `GoTo` plans the walk). Probe = the walkers' ground (physics or `MwGround`).
- Budget: `max_rays_per_tick` less the last tick's `light_cast`; `AiAmbientSystems::Edges` now runs before
  `AiPerceptionSystems::Sight` and writes `AiRays::host_cast`, which sight subtracts. Out of rays: `covered` reads true
  (no pick), the actor is retried next tick (`AiAmbientTick::retry`) and its search resumes past the samples already cast
  (`CoverSearches` bit mask). Gap: under a sight load that takes the whole budget every tick, cover picks wait.
  Tests: `ambient_tests` (+4).

**As built AI27d3 (2026-11-29):**
- `mw_exterior_bevy/src/ai_ambient.rs`: `add` (with the walkers, `exterior.rs`) builds `AmbientIndex` and inserts
  `AiAmbient` (`MorrowindAmbientRules`, `night_edges(DayCycle::default())` = 19/6, the content's calendar or the
  default) and `AmbientShelters`; `read_ambient` (`FixedUpdate`, before `AiAmbientSystems::Edges`) reads `shares` (PRECIP
  weight of Ashstorm/Blight/Blizzard and Rain/Thunderstorm in `WorldWeather`'s blend, climate-weighted) at the AI
  calendar's hour. `AmbientReader` keeps the last non-empty site, so an empty one (indoors) still evaluates. No records:
  shares 0, night still moves. Tests: `ai_ambient_tests` (3). NPC free time is now live in the game.

**As built AI27e (2026-11-29):**
- `mw_walkers_bevy/src/lamp_round.rs`: `GameLamps` (the `LampEnv` of the edges and tier 0's `Use` placements: a
  registered `Lights` entry at its object's origin in the active worldspace, out when unlit; replaces `NoLamps` in
  `apply_ambient`); `drive_lamp_uses` (tiers 1-2, after `drive_directives`, `Part::Lamp` has the pose, so the
  wander pauses): an `Ambient` `Use` walks to the navmesh point nearest the foot, there sends a slotless `VERB_RELIGHT` as its
  `InteractionUser` (`priority_ambient`) and finishes; unknown lamp, no navmesh point or a failed path finish with none.
- Tier 0: `LogicalEnv::use_arrived` (sf_ai, default false; forwarded by `ScheduledEnv`, `AmbientEnv`, `StoreEnv`) finishes
  the use at its arrival minute inside the step; `WorldGraphEnv::with_use_arrived` + `TierZeroRelights` send the relights
  after it; `finish_unwalkable` (before the step, `AiTierZero::parts_mut`) ends a held one with no route. Tests:
  `lamp_round_tests` (2).

**As built AI27f (2026-11-29):**
- `bevyrrowind/base/ai/lamp_rounds.ron` (town = exterior cells' name, lamplighter NPC record, lamp light records) read by
  `mw_ai::lamp_rounds` (`LampRoundsData::resolve`: lamps = the listed lights' placements in the town; lamplighter = the
  record's lowest placement there, refused on any `shelter_veto` or service; `RoundSkip` per town), installed by
  `mw_exterior_bevy::ai_ambient::add` through `with_round` (one log line per town).
- Vanilla: Seyda Neen only, `eldafire` and the 8 `light_com_lantern_02` (fire lights with a def). Balmora's 37
  `light_de_streetlight_01_223` are glow lights, never registered (BG-85). One lantern hangs 5.8 m over bare ground with
  no walkway in the host's box: its use finishes unlit until AI27e2. Test: `seyda_neen_lamp_round_resolves_..` (terrain
  and path nodes stand in for the navmesh).

**As built AI27e2 (2026-11-29):**
- `mw_walkers_bevy/src/lamp_round.rs` `lamp_goal`: the navmesh point nearest the lamp's origin in `DEFAULT_EXTENT`,
  else the one nearest the middle of a box from the origin down `ai.ambient.lamp_hang_max_m` (8 m; skipped when that is
  within the first box), as wide. `LampSettings` binds the tunable (`lamp_round::add`, from `logical::add`).
- Tests: `a_lantern_hung_over_bare_ground_is_lit_from_the_ground_under_it` (6 m up: relit standing <= 0.6 m under it;
  hang 4 m: skipped unlit); the real-install Seyda Neen test now finds ground for all 8 lanterns.

**As built AI27g (2026-12-01):**
- `sf_ai`: `AmbientRules::lamps_dark_by_day` (default false), `dawn_round_order`, `LampAct` + `lamp_act`; `FreeTime::on_change`
  ends the round on either night edge and, at dawn with the rules dark by day, pushes the lit lamps' round.
- `mw_walkers_bevy::lamp_round`: `LAMPS_DARK_BY_DAY` (`mw.rules.ai.lamps_dark_by_day`, on, `TUNABLES` with the hang height,
  both in the game's `CATALOG`), `act_now`, `LampRoundStats::snuffs`; tiers 1-2 and tier 0 send the act's verb.
  `mw_ai::MorrowindAmbientRules::with_dark_by_day`; `mw_exterior_bevy::ai_ambient` registers the switch and rebuilds
  `AiAmbient` on a change (`sync_dark_by_day`). Tests: `dark_by_day_rules_walk_a_dawn_round_of_the_lit_lamps` (sf_ai),
  `street_lamps_dark_by_day_go_out_at_dawn_and_light_at_dusk` (tier 0, skips 05:00 -> 12:00 -> 22:00 -> 05:00),
  `the_dark_by_day_switch_is_on_by_default_and_an_override_rebuilds_the_rules`.

## Review (AI27-REV, 2026-11-29, against code at `7a4271dd`)

The fixes are folded into the sections above. Six claims were wrong or incomplete:
1. Blizzards have no `StormFrame`, and precipitation intensity is INI-scaled. Inputs are now preset blend shares (section 1).
2. `DayCycle` is never read from the INI, and torches light at 19:00, not 20:00. Edges are now `exterior_dark`'s (section 1).
3. Appending `Ambient` to a derived-`Ord` enum would rank it above `Quest`. AI27a now adds an explicit rank (section 2).
4. Any new variant breaks the AI save goldens. AI27a now bumps the AI save to v4 (section 2).
5. The light's default verb toggles. The lamplighter now sends an explicit `VERB_RELIGHT` (section 5).
6. A tier-0 `Use` arrival holds forever with no hook. AI27e now adds the hook (section 5).

Smaller corrections: the covered-spot rays use the light exposure's batched probe, not the `RayQueue`; the
"already sheltered" test casts its own ray; the home gate waits for MA8.

Confirmed as written: `MorrowindPolicy` takes `Ambient` with a one-source widening, `send_to::cell_entry` / `plan` /
`WorldRoute::cost_s` exist, `ActivateCommand` validation needs no body, and world-reactions lists `Relit` merging
`Darkened`.

## Owner question

**Q1 (lamps by day). Answered 2026-12-01: yes, as recommended (AI27g).** Should town street lamps be dark by day, with the lamplighter putting them out at dawn and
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
