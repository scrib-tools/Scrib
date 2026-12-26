# Interaction adapter: Morrowind furniture, crates, beds, mounts and travel on `sf_interaction`

Status: design 2026-11-11 (ROADMAP 3.11), revised 2026-11-26 (IN29); IN32a core built 2026-11-26 (`mw_interaction`:
kinds, defs, activation table; not wired yet). Framework:
[interaction.md](../../../superfargoth/docs/specs/interaction.md),
[world rules](../../../superfargoth/docs/specs/interaction-world-rules.md),
[destruction](../../../superfargoth/docs/specs/interaction-destruction.md); lane:
[interaction roadmap](../../../docs/roadmaps/interaction.md); research:
[world-interactivity-2026-11-11](../../../superfargoth/docs/research/world-interactivity-2026-11-11.md). Related:
[motion-generation.md](motion-generation.md) (MG4 census, clips), [ai-adapter.md](ai-adapter.md) (AIWander, anchors),
[physics-adapter.md](physics-adapter.md) (pick vs grab, ownership), [crime-adapter.md](crime-adapter.md) (offences),
[services-adapter.md](services-adapter.md) (travel), [scripting-adapter.md](scripting-adapter.md) (DQ-6),
[groundcover-adapter.md](groundcover-adapter.md). OpenMW citations: commit 4e718b50, `apps/openmw/`.

## Morrowind has none of this

Vanilla Morrowind and OpenMW have no furniture use, no destruction and no mounts: chairs and beds are statics or
activators, crates are containers, silt striders, boats and gondolas are travel services that fade and advance time.
Everything here is **modern** (owner: modern first, classic behind a seam). The **Classic preset** keeps vanilla:
furniture inert, nothing breaks, nothing burns, lamps stay as placed, travel fades. Each feature is an adapter switch
(`mw.rules.interaction.*`: `sit`, `break`, `bash`, `move_furniture`, `mounts`, `ride_travel`, `snuff`, `fire`,
`throw_hurt`); a switched-off kind or verb is not indexed (interaction.md "Definitions"), so Classic sees Morrowind.

## Activation per record class (IN32 registers these as default verbs)

Today `mw_player_bevy::activatable` (`src/lib.rs:798`) gives the focus a name and prompt verb, the key writes
`Activated` (`sf_script_bevy/src/lib.rs:66`), and default actions read the unhandled `ActivationOutcome` (doors
`mw_doors_bevy`, talk `mw_rpg_bevy/src/dialogue.rs`, take/open `mw_rpg_bevy/src/inventory.rs:235`). IN32 moves each
onto the contract (interaction.md "Activation contract"), behaviour unchanged. Crime's lock and trap gate runs first
(crime.md decision 8; a key unlocks and disarms, a trap fires: `door.cpp:143-180`, `container.cpp:152-200`); OpenMW's
werewolf refusal is a later gate. The gate refuses only `open` (Locked, TrapSprung); `pick` and `probe` are crime
verbs that pass it (crime-locks.md): a readied lockpick (probe) + activate on a locked (trapped) `DOOR`/`CONT` maps
to `pick` (`probe`), IN33. Rows in focus order (files in `mwclass/` unless named):

| Record | Verb | Slot | Default action | Vanilla | Classic |
|---|---|---|---|---|---|
| `NPC_` living | talk; pickpocket sneaking; search if knocked out | none | dialogue; crime A4 | `npc.cpp:798-845` | same |
| `NPC_`/`CREA` dead | search | none | loot (`ContainerOpened`) | `npc.cpp:813-821`, `creature.cpp:441-450` | same |
| `CREA` living | talk if it has dialogue | none | dialogue | `creature.cpp:452-458` | same |
| `CONT` | open (organic harvest later) | none | `TakeRequest` → `ContainerOpened` | `container.cpp:140-200` | same |
| `DOOR` with destination | open | none (not a door slot) | fade travel (`mw_doors_bevy`); NPC use AI12 | `door.cpp:118-124, 183-199` | same |
| `DOOR` without | open / close | `Door` (IN33) | swing; "Locked" from crime's `LockState` | `door.cpp:202-229`, `mwworld/worldimp.cpp:1427-1440` | same |
| `BOOK` | read | none | reader (`reading.rs`); its page takes | `book.cpp:55-62` | same |
| `ALCH INGR MISC WEAP ARMO CLOT APPA LOCK PROB REPA` | take | none (NPC: IN16) | `TakeRequest`, theft by owner | `misc.cpp:63-66` | same |
| `LIGH` carryable | take; snuff / relight | `Light` | take; `Lit` | `light.cpp:93-103` | take |
| `LIGH` fixed flame | snuff / relight (verb-only prompt) | `Light` | `Lit` (IN19) | none, no tooltip (`light.cpp:150`) | inert |
| `ACTI` with `OnActivate` | use | none | the script (DQ-6) | scripting-adapter.md | same |
| `ACTI` without | use (as today) | none | none | `activator.cpp:116-123` | same |
| Census furniture | sit / lie / lean | `Pose` | "Using a slot" | none | off |
| Beds | lie; sit on the edge; sleep (static beds; scripted beds: the script) | `Pose` + slotless `sleep` | `RestRequested` -> rest UI (IN3a), lie first (IN3b) | `guiextensions.cpp:50-59`, crime-adapter.md A3, "Beds and resting" | scripted: rest menu; static: inert |
| Locked `DOOR`/`CONT` | bash (hold list, after pick) | none | IN37 blow → crime `LockRequest::Force` | none | off |

- **Scripts win.** A script containing `OnActivate` suppresses the default and calls `Activate` to run it
  (scripting-adapter.md "Activation"), so a scripted seat sits only when its script allows it; `Activate` re-enters at
  the gates (contract step 7).
- **Prompts.** Statics have no name and no tooltip in vanilla (`hasToolTip`); the adapter gives seat slots a
  verb-only prompt ("Sit", owner Q5), off in Classic. Several uses of one object are verbs in the hold list.
- **Contextual actions (IN47, BG-41;** `superfargoth/docs/specs/interaction-actions.md`**).** Carryable `LIGH`: lit
  `E Take` + `Q Snuff`, unlit `E Take` + `Q Relight`; hold `E` lists them, bash last on a locked object (once IN37c1-c2 offer it). The adapter's `CommitRules`
  give take `Commit::IfOwned` (vanilla counts taking an owned item as theft): an owned candle is `E Snuff` + `Q Take` with the
  hold ring; an owned def-less item (Census office) is `Q Take` with the ring and nothing on `E`.

## Defs from the census (IN32)

**Furniture** (from the MG4 census, `mw_bake::census`, archive/motion-generation-as-built-2026-10-28.md "As built (MG4)"): `STAT`/`ACTI`/`CONT`
whose `furn_*`/`active_*` id or model names a bed/bedroll/hammock/bunk, counter/bar, table/desk, chair/stool/bench/
throne or shelf. Vanilla + expansions: 32 seat, 28 table, 12 counter, 46 bed, 28 shelf base records, ~10.3k
placements, 97 % at scale 1.00. Measured bands: seat 0.14 / 0.48 / 0.54 / 0.64 m, table 0.84 / 0.98, counter 0.94, bed
0.22 / 0.52 / 0.64 / 0.74 (Morrowind furniture runs 15-30 % above real-world heights; plan clips against these).

- `InteractionContent::def_for(base, model)` maps the census kind to an `InteractableDef`: seat → `Pose { seat }`
  (benches: one per `mw.interact.bench_seat_m`, `Guess` 0.55 m, exclusive `group` for overlaps), bed → `Pose { bed }`
  + `seat` on its edge, table/counter → `counter` slots along usable edges (stand and lean) whose `reach` covers the
  top, for hand claims on cups and plates (interaction.md "Claims"); shelf → none (later `browse`). Workstations
  (IN42: anvils, alchemy benches, cooking pots; the player gets Morrowind's repair or alchemy menu) join the table.
- Slot frames, bands and entrance sides come from `interact.cook` on the baked collision (the census top-surface code
  promoted to a cook step); a side blocked by a wall in a placement is dropped at runtime by `EndPoseFree`.
- **Door hinge from the placement, not the bounds.** OpenMW turns a door about its reference's vertical axis, from
  the placed angle to +90° at 90°/s (`worldimp.cpp:1427-1440`): vanilla door meshes pivot at their origin. `DoorDef` =
  hinge at the origin, axis up, 90°, one way, `close_behind` for NPCs; the bounds fallback only for mod doors whose
  origin is off the bounds' edge (the cook lists them).
- Each def carries its material (world rules "Rules layer"), from the table below.
- Mods add or patch `sf.interact.def` records keyed by base id (a mod chair with a better seat frame wins over the
  cook), so content stays a mod (rule 3).
- **Sitting needs no promotion**: slots are derived from the placement, the character attaches; the static stays in
  the static scene. Only moving or breaking a static promotes it (static-scene.md §1).
- IN32's test: exact defs on synthetic records; def counts per kind printed on the install.

As built (IN32a-IN32c2, IN33c1-IN33d, 2026-11-26): [archive/interaction-adapter-history.md](archive/interaction-adapter-history.md).

## Defs from data (IN48)

The game side of superfargoth's [interaction-data.md](../../../superfargoth/docs/specs/interaction-data.md): mod files
add, patch or remove uses over the defs this adapter builds. Nothing here changes a ported rule; the data layers sit
on top of the code defaults.
- **Kinds**: `mw_mods` `ContentAdapter::register_kinds` (`mw_mods/src/lib.rs:465`) calls
  `sf_interaction::data::register_kinds` beside `sf_calendar`'s and `sf_ai`'s. The builtin mod `mw`'s base data is
  `bevyrrowind/base/records/interaction.ron` in `bevyrrowind/base/records/` (`lib.rs:79`): the `sf.interact.verb` records for the
  verbs no `activation::ROWS` row names, and no def layers today (every vanilla def is generated: measured census
  furniture, per-record lights, doors and breakables), so a mod's `patch` of a vanilla record's layer needs that mod
  (or one before it) to `define` the layer first; the modder page says so.
- **Facts** each hook passes: `record` = `placement.base.id` (`RecordId::new` lowercases, `sf_records/src/id.rs:14-19`),
  `model` = `placement.model` (VFS path), `class` = `TagId::of` the lowercased `placement.base.kind`, which holds the
  record's TES3 tag (`mw_world/src/source.rs:336`): `"stat"`, `"acti"`, `"cont"`, `"door"`, `"ligh"`, `"misc"`, ..., so
  a binding writes `class: Some("cont")`. The furniture hook wraps the `Static`, `ACTIVATOR`, `CONTAINER` and
  `Dynamic` (items) spawners (`mw_interaction_bevy/src/index.rs:159-166`).
- **Hooks**: `FurnitureHook` (`index.rs` `activated`: statics, activators, containers, items) resolves before its
  early return, so a data-only layer makes any of those placements interactable; `DoorHook` (`door.rs`) and
  `LightHook` (`light.rs`) resolve their generated defs. Each keeps its residents and re-inserts on
  `InteractionDataChanged`. Placements already sitting in a seat keep their claim until release (the shell's
  re-insert ends holds only on slots the new def drops or disables).
- **Vocabulary**: built from `ROWS` (every `Offered` row's verb and prompt) + the `sf.interact.verb` records; tags from
  the code's tag consts (state `lit`, `locked`, `burning`, `wet`, `charred`; user `npc`; materials `material::*` and `breakable::kind`), families and
  clip families from `defs.rs` (`seat`, `bed`, `counter`; `seat.chair` .. `counter.bar`): `mw_interaction::data`. The
  prompt (`input.rs` `verb_label`) shows a data label when one is defined, else the row's prompt, else `?`.
- **Classic**: data layers apply under every preset; a switch that turns a kind or verb off (`sit`, `bash`) still
  wins, because the hooks apply the switch to the resolved def as they do to the code one. Sit off: a data-resolved
  def keeps its other uses with its `Pose` slots listed `disabled` (a signpost's Read stays); a code def keeps today's
  `bare_of` (only material and destructible, `mw_interaction_bevy/src/breakable.rs:227`).
- **Dev reload**: the host (`mw_exterior_bevy/src/exterior.rs` `reload_interaction_data`) calls
  `mw_interaction_bevy::data::rebuild` when `LiveRecords` changes (a record hot reload; `mw_boot_bevy` does not depend
  on the interaction crates), and `data::insert_records` once at load.
- **IN48e example** (`mw_mods/data/examples/interact_example.ron`, not in `bevyrrowind/base/records/`): the modder page's file with
  real ids, a `read_sign` verb on the signposts (`prefix: Some("furn_de_signpost")`: the four `STAT`s
  `furn_de_signpost_01` .. `_04` in Morrowind.esm, checked 2026-11-29; there is no `ex_signpost`; `active_signpost_01`,
  `_02` are `ACTI`s and are left to their scripts) and a candle without `take` (`light_com_candle_01_64`, a carryable `LIGH` in Arrille's Tradehouse; `_06` is not carryable, so has no `take`; a
  carryable light's `take` is a def verb, `mw_interaction/src/light.rs:96`, so the layer's `verbs: {"take": None}`
  removes it; defined then patched). Built and validated over Morrowind.esm (`tests_reach.rs`, IN48e).
- **What the base data defines** (for modders: a `patch` needs a `define` before it): `sf.interact.verb` records
  `search`, `pickpocket`, `browse`, `pass` (the verbs no offered row names; the rows' verbs, `take`, `sit`, `open`,
  `snuff`, `bash` ..., are the code vocabulary and take a mod's `define` of the same id to relabel); no
  `sf.interact.def` and no `sf.interact.bind` records.
- **IN48f reachability**: in "Seyda Neen, Arrille's Tradehouse" (the IN47e cell), the test takes the first `STAT`
  placement with no def today (printing its record id), writes a temp mod dir with one record file giving it
  `read_sign`, and asserts the player's focus offers "Read" there; deleting the file + `rebuild` -> not offered.

## World rules mapping (IN41, IN38, IN19)

**Material rows** (`sf.interact.material` + a pattern table in `mw_interaction`, checked against the install at cook,
unknown models default to inert stone and are listed; `impact_reach_m` are `Guess` tunables until IN18 measures):

| Source | Patterns (examples) | Material | Burns | Noise kind |
|---|---|---|---|---|
| Objects | `contain_crate*`, `barrel*`, wooden `furn_*`, docks, carts | wood | yes | `impact.wood` |
| Objects | rugs, banners, tapestries, sacks, bedrolls | cloth | fast | `impact.cloth` |
| Objects | hay, straw, baskets | straw | fastest | `impact.straw` |
| Objects | redware, urns, pots, plates / bottles | clay / glass | no | `impact.clay` / `.glass` |
| Objects | dwemer, silverware, iron | metal | no | `impact.metal` |
| Objects | `ex_*`, `in_*` architecture, rocks | stone, `structure` | no | `impact.stone` |
| `LTEX` | `tx_*grass*` and grass mixes / dirt, sand, rock, ash | grass (fuel) / inert | yes / no | step kinds |
| Groundcover | `flora_grass_*`, `flora_bc_*`, `flora_bm_grass_*` | grass, fuel by density | yes | none |
| Static flora | `flora_tree_*`, shrubs | ground-cell fuel, charred variant if any | via cell | none |

Bitter Coast swamp and Solstheim snow are often `Wet` through surface wetness (SU1): no special case.

**Ignition sources** (rule rows; Classic ignites nothing):

- Fire magic: any `FireDamage` effect (MGEF 14) on hit, touch, target or area (spells, enchantments, creatures);
  `FrostDamage` (MGEF 16) and water remove `Burning` and add `Wet`.
- Torches: an equipped `LIGH` with `FIRE` and `CAN_CARRY` that hits or is held against a flammable target.
- Placed fires (`LIGH` with `FIRE`: candles, braziers, fire pits) and lava (`*lava*` models, lava `LTEX` if any)
  ignite **by contact only** (a rug pushed into a brazier), never as radius heat, so a lamp beside a tapestry never
  burns a town at load.

**Settlements** (owner 2026-11-25: towns burn only through authored stages): zones are every interior cell and every
named exterior cell (`CELL` name set; later worldgen settlements give theirs, Magna Urbis data). Architecture (`ex_*`,
`in_*`, mod kits by the same table) is `structure`, never caught by spread in a zone. Furniture, crates, banners, hay and grass in towns burn.

**Lights** (`Light` slot, IN19):

- `LightDef` from `LIGH`: `radius_m` as `light_record` converts it (`mw_walkers_bevy/src/light_inputs.rs:164`;
  `NEGATIVE` and radius 0 give none), `intensity` = 1 (a relative weight: the AI copy scales it by its own
  `mw.ai.light.lamp_intensity`). An `OFF_BY_DEFAULT` light gets **no def** for now: OpenMW inserts its model unlit and
  without its loop sound (`light.cpp:45, 56`) and our spawner gives it no render light (`mw_world::light_info`), so a
  relight would light nothing; it joins once the host can spawn its render light. Every def'd light starts lit.
- Snuff and relight only for `FIRE` lights; glow and magic lights get no verb. `LightChanged` also toggles the loop
  sound (`mw_audio_bevy`).
- **AI light (MA16):** `write_light_inputs` (`light_inputs.rs:307`) today copies `PlacedLights` (`LightHook`, `on` =
  the record flag); after IN19 it copies the active space's `GameplayLights`, so a snuffed lamp darkens stealth sight.
  Equipped torches stay the host's; a dropped lit torch is a light-bearing placement.

**As built (IN19c, 2026-11-27).** `mw_interaction/src/light.rs`: `LightFacts` (radius, `FIRE`, `CAN_CARRY`, `NEGATIVE`,
`OFF_BY_DEFAULT`), `light_def`, `light_interactable` (slot 0 at the model bounds' centre, verb snuff `all: [Lit]`;
slotless relight `none: [Lit]`; a carryable's slotless `take` above them; switch off: no relight), rows Offered,
`mw.rules.interaction.snuff`. `mw_interaction_bevy/src/light.rs`: `LightHook` on the Light class (visuals under a
`LightAnchor` holding the saved state; R0 index, slot disabled with the switch off, `LightRest`), `follow_changes`
(anchor + overlay byte, owner `light`), `apply_anchors` (point lights `Visibility::Hidden`; glow surfaces = emissive or
additive/premultiplied materials swap to one shared dark copy, a flame fully transparent), verb-only prompts.
Host: `light::insert_records` (`mw_exterior_bevy`). Not yet: loop sound off (`mw_audio_bevy`), the AI copy
(`mw_walkers_bevy`, NPC AI lane), moves of a knocked carryable (no `IndexChange::Move`). Tests: 3 core + 7 shell.

**As built (IN19d, 2026-12-01, BG-102).** The flame particles were never hidden: `mw_assets` draws them as emitter
instances with `MeshMaterial3d<ParticleMaterial>`, which `apply_anchors` skipped (it knew point lights and
`StandardMaterial` glows). Now those entities hide with the point lights (hidden, `simulate_particles` also pauses
them), including an emitter that starts after the anchor (`Added`, a reload snuffed). Test `the_hook_hides_the_flame_particles_while_unlit`.

**Noise** (IN18): the host emitter (`mw_walkers_bevy/src/noise_emitters.rs`) maps `InteractionNoise` one to one onto
`NoiseEvent` (`maker` → `PerceptTarget`) and owns the `TagId` → `NoiseKindId` table, beside `KIND_NAMES` /
`PlayerNoiseKinds`: `impact.<material>`, `drop`, `throw`, `break.<material>`, `door`, `bash`, `fire` (pick, trap and forced-lock
noise: crime emits it, `sf_crime_bevy`, crime-locks.md).

## Breakables (IN38; bash IN37)

- **Set** (owner: everything breakable breaks, pottery too; records since 2026-12-23: `base/records/breakables.ron`, `mw_interaction` `break_class.rs`): `CONT` crates, barrels, clay urns and sacks
  by their model (`contain_crate*`, `contain_de_crate*`, `contain_barrel*`, `contain_urn*`, `contain_sack*`,
  `contain_com_sack*`; BG-42: the ids are `crate_01`, `CharGen_crate_01`, `com_sack_02`...), `MISC` pottery and glass (redware, pots,
  plates, bottles: baked shard sets), decorative `STAT` urns and pots (promoted on the break). A data table in
  `mw_interaction`, checked at cook (IN38 prints counts). Organic containers, chests, closets, desks, corpses, metal
  and stone do not break.
- **Damage** (`DestructionRules`): blunt weapons full, blades ×0.5, arrows ×0.25 (a barrel takes a few arrows), hand to
  hand ×0.25, fire on wood ×1.5; thrown and falling impacts by the physics threshold. `Guess` tunables.
- **On break**: the contents (resolved levelled lists, owner kept on each item) spill as placed items, damaged by the
  overkill (owner: a vaporised crate leaves little). A locked breakable breaks like any other, lock included.
- **Crime**: taking a spilled owned item is theft as today (items keep their owner). Breaking an owned object in view
  is the new **vandalism** offence (owner 2026-11-11): crime's row (MWR1), `arg` = the value destroyed (object and
  lost contents), bounty like theft. Built 2026-12-23 (C14): `Broke` -> `ObjectBroken` -> `OffenceAttempted`, once per break.
  A record without a value (a crate) counts nothing itself; the bounty's least is 1.
- **Doors and locks are bashed open, never destroyed** (IN37): the adapter turns Strength and weapon (or fists) into
  the blow force; crime settles `hp`, `Broken` and the offence.
- **Scripts**: anything with an `OnActivate` or `OnDeath`-like script, or named by any script (`mw_script` index) other
  than as the target of `->Disable` (the script wants it gone; BG-42), is
  unbreakable by default (quest containers must not vanish); the eligibility table reports them.
- Debris: generic wood planks, clay shards and cloth scraps (pack meshes, cosmetic).

**As built (IN38a, 2026-11-27).** `mw_interaction/src/breakable.rs`: `classify(BreakFacts)` -> `Not` /
`Refused(class, Organic | ActivateScript | NamedByScript)` / `Breakable { class, spills }`; `CONT` by model stem (BG-42 fix), `MISC`
and `STAT` by `_` tokens (a metal, wood, bone or stone token rules out first; `STAT` never `ex_*`/`in_*`); classes
Crate, Barrel (wood), Urn, Pottery (clay), Glass, Sack (cloth). `destructible_def`: one removing stage at 0, the
material's debris record (`mw_debris_*`), `SpillContents` for containers only; `damage_rules` -> 17 `(kind, material,
factor)` rows for the shell. Tunables `mw.rules.interaction.break` + `break_*_hp` / factor `Guess` rows
(`BreakParams`). The cook's counts and the script facts from the `mw_script` index are the shell's (IN38b1). 6 tests.

**As built (BG-42, 2026-11-29).** The `CONT` prefixes were model stems matched against ids, so no container was ever
listed (log `breakables: 64 records (Pottery 31, Glass 30)`). `BreakFacts` now carries the record's `model`; a `CONT`
is classed by its model's lowercase file stem (a Dwemer barrel, `contain_dwrv_barrel*`, stays out). The Seyda Neen dock
crates and barrels are chargen's (`CharGen_crate_01`...), named only by `CharGenClassNPC`'s `"..."->disable` lines:
`without_disable_calls` cuts `<target>->Disable` from every `SCPT` / `INFO` text before the names are taken
(`mw_interaction_bevy` `named_tokens`); `Enable`, item and state calls still refuse. Real install: 281 records (Crate
120, Barrel 45, Urn 22, Sack 30, Pottery 31, Glass 30), refused 12 (Organic 2, ActivateScript 2, NamedByScript 8). Known: a script that `Disable`s a broken placement must find
it gone without an error (the MWScript port's job; OpenMW aborts a script on a missing reference).

## Bashing (IN37c)

The game side of interaction-destruction.md "Bashing (IN37)": the shell (`sf_interaction_bevy/src/bash.rs`, IN37b)
queues and lands blows; this section says who fills its two inputs, which defs offer `bash`, and what each `Bashed`
does to the basher and the contents. Bevy, crate and industry checks are IN37-S's (that section's table and [1]-[2]);
nothing new is reused or invented here. Modern only: `mw.rules.interaction.bash` (bool, default on, Owner "modern
first"; the Classic preset turns it off: no `bash` verb on any def and `BashBlows` stays the default `None`, so nothing
runs). The two `activation::ROWS` bash rows (`CONT`/`DOOR`, `Condition::Locked`, `Switch::Bash`) become `Offered`.

**Who offers `bash`.** One verb `VerbDef { verb: bash, priority: BASH_PRIORITY = POSE_VERB_PRIORITY - 1, requires: all
[locked] }`: last on the hold list, below the class verb (`open`) and whatever priority crime gives `pick`/`probe`
(crime-locks.md "The gate"), so a locked door's press still says "Locked" and bash is a deliberate hold-list pick (no
escalation, crime-locks.md). `with_bash(def)` appends it; it goes on every non-organic `DOOR` and `CONT` placement in R0:
- swing doors (`door_def`, `mw_interaction_bevy/src/door.rs` activation), census containers (`FurnitureDefs` whose
  class is `CONT`) and breakable containers (`breakable.rs` `attach`: a locked crate is bashed *and* breaks, the shell's
  Land sends it `PropDamage` too, destruction "Shell");
- every other `DOOR` (travel doors) and `CONT` (chests, closets, desks) gets a slotless `bash_def(base, class)`: the
  class verb (`class_verb`: `open`) + `bash`, indexed on R0 activation by the hooks that already wrap those classes
  (review: a third wrapper would index the same placement twice): `DoorHook` (`door.rs`) in its non-swing branch,
  inserting on `activate` and removing on `deactivate`, and `FurnitureHook` (`index.rs` `activated`) for a `CONT` with
  neither a census nor a breakable def, kept in `ResidentFurniture` so `deactivated` removes it. Its prompt
  stays `activatable`'s ("Open", `input.rs` `prompt`: a def'd target whose best verb is its class's primary use), so a
  travel door travels as today (`UseApproved` `open`, IN32c2). Organic containers (the `CONT` record's
  `ContainerFlags::ORGANIC`, read from the record db as `breakable.rs:114` does; `mw_rpg_bevy::inventory::is_organic`
  reads the same flag but is out of this crate's reach) get none.
- Any door or container, not just refs with a CELL `lock_level`: MWScript `Lock` can lock any of them, and the
  `requires` hides the verb while unlocked. **`locked` is crime's tag** (`sf_crime_bevy` mirrors `LockState` into
  `InteractionStateTags`, crime-locks.md "The gate", LW6, not built): IN37c never sets it, its tests set it by hand,
  and live play waits for LW6 (destruction "Live play needs crime LW6"). No owner check until then.
- **Live play also needs two rows outside IN37c** (review): (1) the game's **hold-list choice**: `input.rs`
  `candidates` always sends `held: false` and `commands` calls `FocusState::command(.., None)`, so a player press is
  only ever the best verb (`open`) and `bash` is never chosen; the framework's hold list (`focus.rs`, IN31b2) is built,
  the game's input and prompt for it are not (no row yet: the next PLAN adds one). (2) **Combat prop hits** for the
  shell's Hits path: no game crate writes `PropDamage` today. IN37c's tests write `UseApproved` / `PropDamage` by hand.
- **Scripts** (review): every `Activated`, a `bash` one included, reaches the script slot (`sf_script_bevy`
  `update_slot`). MWScript `OnActivate` (`script_uses.rs` `classic_use`) hears no `bash`, nor another verb of ours
  (Morrowind has no bash; a quest door's script must not run on a blow). Scripting-adapter's row, noted here.
- **Material.** The shell's threshold reads `def.material`. `bash_def` and the door def take `material::classify(base)`
  only when it is `metal` or `stone` (no fuel row: a dwemer door clangs and resists, a wooden door never becomes fire
  fuel, material.rs "Doors and lights ... stay `None`"); wood stays `None`, whose threshold is wood's own 0.

**`InteractionBashRules`** (`bash_rules(&BashParams)`, refilled on a tunable change): `bare_kind = Some(kind::HAND)`;
`kind_factor` {blunt 1.0, blade 0.5, hand 1.0} (`mw.rules.interaction.bash_<kind>`, ratio 0-4); `threshold` {metal 10,
stone 15} (`bash_threshold_<m>`, force 0-100; wood, cloth, straw, clay, glass have no row = 0): a max-14 blunt weapon at
Strength 50 forces a dwemer door, a blade (x0.5 = 7) does not; `self_per_force` 0.25 (`bash_self_per_force`, health per
force 0-2: a Strength-50 punch costs 1 health); `wear_per_force` = GMST `fWeaponDamageMult` (content, not a tunable:
OpenMW `reduceWeaponCondition`, `apps/openmw/mwmechanics/combat.cpp`, commit `c5fbd66f`); `contents_risk_per_force`
0.005 and `contents_risk_max` 0.2 (`bash_contents_risk_*`, ratio: a 14 blow risks 7 % per fragile piece, eight blows to
force a level-50 lock keep about 56 % of the potions). All `Guess`, Gameplay; the numbers `Lifetime::Live`, the switch
`Lifetime::Respawn` (review: the verb is read when a placement is indexed, so a flip reaches placements indexed after
it, no `sync_sit`-style re-index; `BashBlows` follows the switch next frame, so blows stop at once).

**`BashBlows`** (`blow(&BlowFacts, &BashParams) -> Blow`, pure). The shell's closure cannot read the world, so a game
system in `mw_rpg_bevy/src/bash.rs` (`Update`, `.before(BashSystems::Press)`; review: the one game crate that sees the
sheet, the player's loadout and the GMSTs; it reads readiness through `sf_character_bevy`, so no new crate edge)
recomputes the host player's blow each frame and, when it differs from
the last, replaces `BashBlows` with a closure returning it for `PLAYER_USER` and `None` for anyone else (NPC bashing is
the AI lane's, later). `BlowFacts { strength, drawn, weapon: Option<(WeaponType, best_max, condition, max_condition)>,
str_base, str_mult }`:
- `str_term = str_base + strength x str_mult x 0.1` (GMSTs `fDamageStrengthBase`, `fDamageStrengthMult`, OpenMW
  `adjustWeaponDamage`, the same term as combat-adapter.md "Physical packet"; 1.0 at Strength 50 with 0.5 / 0.1, U:
  the vanilla values not read from Morrowind.esm here; `MwGmst` gains the two plus `fWeaponDamageMult`). Strength is
  the sheet's modified value (`Stats` view `modified`, `PlayerCharacter`).
- **Armed** when the `PlayerAvatar`'s `CharacterReadiness` (`sf_character_bevy` `held.rs:53`, written each frame
  from the body's `Stance` by `mw_player_bevy` `show_stance`) is `Drawn`, and the player's loadout slot
  `MwSlot::CarriedRight` (`rpg.state.pc.loadout.slot(MwSlot::CarriedRight.id())`, `mw_rpg_bevy::dialogue::Rpg`) holds
  a melee `WEAP` (not bow, crossbow, thrown, arrow, bolt) with condition > 0: `force = best_max x condition /
  max_condition x str_term`, `best_max` = max of chop / slash / thrust max (a bash is a full swing), condition =
  `mw_rpg::item_health(&stack.attrs, record.health)` (the `mw.health` attr, absent = full), max = the record's
  `health`; kind `blunt` for blunt 1H / 2H close / 2H wide, `blade` for short blade, long blades, axes and spears.
  Readiness is the shown one: mid-draw it flips at the clip's attach key, where `Stance` says `Changing` (a press in
  that window swings armed; accepted, `Stance` is out of `mw_rpg_bevy`'s reach).
- **Known gap** (review): the player's held weapon today is `mw_actors_bevy::held::EquippedHeld` (record ids, e.g. a
  level's `player_held`; "the player's equipment until an equip screen writes it"), not a loadout slot: nothing fills
  the player's `CarriedRight` (only merchant stores equip, `dialogue/services.rs:219`). Reading the loadout is right
  from the start (condition and wear live only on loadout stacks), so until an equip screen writes the slot, a live
  bash is fists even with a drawn level sword. IN37c's tests put a club in the slot by hand.
- **Fists** otherwise (sheathed, empty hand, a marksman weapon or a broken one: OpenMW unequips at 0): `force =
  bash_fist_force x str_term` (`Guess` 4, force 0-20: a level-10 lock, 20 hp, in five punches), kind `hand`. Never `None`
  while the switch is on, so the press always swings (departs from OpenMW, which has no bash: owner IN37 "by strength").

**Applying `Bashed`** (`mw_rpg_bevy/src/bash.rs`, `FixedUpdate` `.after(BashSystems::Land)`, the `apply_breaks`
precedent: the game's RPG state lives there; `mw_interaction_bevy` does not depend on `mw_rpg_bevy`, which would put
the heaviest game crate on its build path; review: no cycle forbids it). Only `culprit == PLAYER_USER` blows. For the
host player:
- `self_damage > 0`: the player `Stats` (on `PlayerCharacter`) `Stats::apply` one `StatOp::PoolAdjust { pool: health,
  delta: -min(self_damage, current), below_zero: false, above_max: false }` with a `CauseKind::Rules` cause, its
  events into `PendingStatEvents` (`sf_stats_bevy`): punching a door hurts and takes the last health too, a death as from
  a fall (owner 2026-12-26; it stopped at 1 before).
- `weapon_wear > 0`: the `CarriedRight` stack loses `wear_points(wear, condition) = min(max(1, floor(wear)), condition)`
  (OpenMW: `max(1, fWeaponDamageMult x damage)` truncated) through `RpgCommand::SetStackAttr` `mw.health`
  (`sf_rpg` `state.rs:43`, applied on `rpg.state.pc`); at 0 the slot is unequipped
  (`rpg.state.pc.loadout.unequip(MwSlot::CarriedRight.id())`, `sf_rpg` `equip.rs:296`, a pub method on the pub field).
- `contents_risk > 0` on a `CONT`: the store (`container_store`, seeded first if never opened, as the spill does): each
  fragile stack i keeps `breakable::kept_count(count, risk, spill_draw(seed, i, 0), false)` (`seed` = the `Bashed`'s
  `bash_seed(placement, culprit, tick)`; `kept_count` takes `floor(count x risk + u)`, so the risk is each piece's in
  expectation, exactly per piece for a stack of one), the rest removed
  (`RpgCommand::RemoveItem`); broken pieces vanish (no shards yet). `fragile(kind, id)`: every `ALCH`, and `MISC` whose
  `breakable::class_of(Misc, id)` is `Glass` or `Pottery`. One `debug!` line per blow with the losses.
- Lock hp, `Forced`, trespass and vandalism stay crime's (LW6 reads the same `Bashed`). Nothing is saved: health,
  condition and the store save with their owners.

**Rows:**

| Row | Deliverable | Claims | Test (exact) |
|---|---|---|---|
| IN37c1 | core: `mw_interaction::bash` (`BlowFacts`, `blow`, `weapon_kind`, `BashParams` + `bash_rules`, `fragile`, `wear_points`, `BASH_PRIORITY`, `with_bash`, `bash_def`), 10 tunables (`mw.rules.interaction.bash` + `bash_*`), the two `ROWS` bash rows `Offered` | `mw_interaction/src/{bash.rs,tunables.rs,activation.rs,lib.rs,tests_bash.rs}` (+ `tests_activation.rs`, `tests_defs.rs` if they list rows/names) | Str 50 + max-14 blunt full condition -> force 14, blunt, armed; half condition -> 7; Str 100 -> 21; sheathed, marksman, condition 0 -> fists 4.0 `hand` bare; `bash_rules` maps every tunable, wear = the GMST passed; `fragile`: potion, glass, redware yes, weapon and `misc_dwrv_*` no; `wear_points(1.4, 50) = 1`, `(0.2, 50) = 1`, `(5, 3) = 3`; `with_bash` appends one verb at `BASH_PRIORITY` requiring `locked` |
| IN37c2 | shell defs: `with_bash` on swing door, census `CONT` and breakable `CONT` defs; `bash_def` for the other `DOOR`/`CONT` in R0 through `DoorHook` (non-swing branch) and `FurnitureHook` (a `CONT` with no census or breakable def; switch on, non-organic by `ContainerFlags::ORGANIC`), metal/stone material; log line `interact: bash: N doors, M containers` | `mw_interaction_bevy/src/{bash.rs,door.rs,index.rs,breakable.rs,lib.rs,tests_bash.rs}` | headless: a travel door, a chest and a swing door each offer `bash` only with `locked` set by hand; an organic container none; switch off none; the travel door's prompt stays "Open" and an approved `open` on it still travels (`runs_default(TravelDoor, open)`), a `bash` does not; each placement indexed once and removed on deactivation; a metal-token chest's def has `metal`, a wooden one `None`; once IN47b is in, a locked chest's focus list holds `bash` last (IN47-REV) |
| IN37c3 | blows + rules fill: `MwGmst` + 3 GMSTs; `InteractionBashRules` bound from tunables; the `BashBlows` refresh system | `mw_stats/src/gmst.rs`, `mw_rpg_bevy/src/{bash.rs,lib.rs,tests_bash.rs}` | headless: Str 50 player, a max-14 club in the `CarriedRight` loadout slot at full condition, `CharacterReadiness(Drawn)` on the `PlayerAvatar` -> `BashBlows(PLAYER_USER)` = 14 blunt; sheathed, or a drawn empty slot -> 4 hand; the club at half `mw.health` -> 7; an actor key -> `None`; switch off -> `None`; rules after a tunable change carry it |
| IN37c4 | apply `Bashed`: self damage, weapon wear + unequip at 0, contents rolls | `mw_rpg_bevy/src/{bash.rs,tests_bash.rs}` | headless: a fist `Bashed` with `self_damage` 1 -> health -1, at 1 health stays 1; `weapon_wear` 1.4 on condition 3 -> 2, on 1 -> 0 and unequipped; a container with 3 potions, a glass and a sword at risk 1.0 -> the sword only, at risk 0 -> all, same seed same result; a `Bashed` whose culprit is an actor changes nothing |

**As built (IN37c1, 2026-11-29).** `mw_interaction/src/bash.rs`: `BlowFacts.weapon` is a named `HeldWeapon { kind:
WeaponType, best_max, condition: i32, max_condition: i32 }` (the `item_health` type) instead of the tuple; `bash_rules(&p,
weapon_damage_mult)` takes the GMST as its second argument; `wear_points` returns 0 for no wear or a broken weapon;
`bash_verb`, `bash_material` and `LOCKED` are public; tunables (`BashParams` in `tunables.rs`) after the break ones, the
two `ROWS` bash rows `Offered` (`runs_default(Bash, bash)` now true: the shell's bash runs on it). `tes3` (esp) joins the crate. 8 tests.

**As built (IN37c3, 2026-11-29).** `MwGmst` gains `fDamageStrengthBase` 0.5, `fDamageStrengthMult` 0.1 and
`fWeaponDamageMult` 0.1 (fallbacks, U as above). `mw_rpg_bevy/src/bash.rs` `add` (called by `mw_exterior_bevy` beside
`breakable::add`): binds the 10 tunables into `BashSettings` itself (new deps `sf_tunables_bevy`, `sf_character`, both
already in the graph), `sync_rules` on a settings change, `refresh_blow` each frame; no player sheet = `None`;
`held_weapon(pc, db)` is public for IN37c4. 5 tests (`tests_bash.rs`), the effects fixture + a synthetic club.

**As built (IN37c4, 2026-11-29).** `mw_rpg_bevy/src/bash.rs` `apply_bashed` (exclusive, `FixedUpdate` after
`BashSystems::Land`): the health loss goes through `Stats::apply` in the same step, not a `StatCommand` (which does
exist, correcting the review note above), so the clamp reads the current health it changes. The store is the live
`CONT` placement's (`ActivePlacements`, seeded if never opened) or an existing one; `fragile_losses(db, stacks, risk,
seed)` is public (record class from `ALCH`/`MISC` in the db). One `debug!` per blow. 4 tests (`tests_bash.rs`).

**As built (IN37c2, 2026-12-01).** `mw_interaction_bevy/src/bash.rs`: `BashSwitch`, `OrganicContainers` (filled by
`breakable::insert_records` from the same `CONT` records, so no new host call), `code_default` puts `bash` in the code
default *before* the data layers (a mod's `verbs: {"bash": None}` still removes it). Swing door `door_def` + `bash`;
travel door `bash_def` through `DoorHook`'s non-swing branch (`TravelDoors`, removed on deactivate); a `CONT` gets
`with_bash` on its census or breakable def, else `bash_def`. Sitting off keeps a bashable container's `open` + `bash`
(`bash::bare_of`: `bash_def` with the def's material and destructible; `breakable::bare_of` dropped them). Not done:
travel doors do not re-resolve on a dev data reload (swing doors and furniture do). 6 tests (`tests_bash.rs`); 4 older
tests now expect `bash` on doors and the breakable crate.

## Host fills (INHF: IN41a, IN14c, IN1d)

Three shell resources wait for the game (empty today: impacts use the reference reach, fire has no candidates,
every change is unowned, a break spawns no debris). Each fill is a pure table in `mw_interaction` plus a thin shell
step in `mw_interaction_bevy`; none is saved (rebuilt from records and tunables at load).

**1. Materials (IN41a).** `mw_interaction::material`: tags `wood`, `cloth`, `straw`, `clay`, `glass`, `metal`,
`stone`, `grass` (the four breakable ones stay `breakable::material`'s constants, re-exported). `material_defs(&MaterialParams)
-> Vec<MaterialDef>`, one per tag: `noise = noise.impact.<m>` (the `noise.` prefix of the shell's kinds; the
"Material rows" column's short names mean these), `impact_reach_m`, and `flammable` for wood, cloth, straw and grass
(`spread: true`, `structure: false`, `burnt_stage: None`: the fire core's "last destruction stage"); clay, glass,
metal and stone have none. Tunables `mw.interact.material.<m>.impact_reach_m`, `.ignite_heat`, `.fuel_s` (`Guess`,
against `interact.fire.heat_per_s` 0.5/s at contact and `interact.noise.material_ref_m` 10 m):

| m | reach m | ignite | fuel s | m | reach m |
|---|---|---|---|---|---|
| wood | 10 | 3.0 | 120 | clay | 12 |
| cloth | 4 | 1.0 | 40 | glass | 14 |
| straw | 3 | 0.5 | 20 | metal | 16 |
| grass | 0 (silent) | 0.75 | 15 | stone | 10 |

`classify(id) -> Option<TagId>` for a furniture def's base id (IN32 defs are `STAT`/`ACTI`/`CONT` `furn_*` /
`active_*` beds, seats, tables, counters, shelves), `breakable::class_of`'s token style (split on `_`, lowercase):
tokens `rug`, `carpet`, `tapestry`, `banner`, `curtain`, `bedroll`, `hammock`, `pillow`, `sack` -> cloth; `hay`,
`straw`, `basket` -> straw; `metal`, `iron`, `steel`, `silver`, `gold`, `brass`, `dwrv`, `dwemer` -> metal; `stone`,
`rock` -> stone; `bone`, `ebony`, `daedric` -> `None` (no row: the reference reach, never fuel); any other id -> wood
(every IN32 kind is joinery). A breakable's class material (`breakable::attach`, `mw_interaction_bevy/src/
breakable.rs:207`) still overrides it, as today. **Defs carry it, set once at load**: `FurnitureDefs` is the baked
`mw.interact.defs` product (`lib.rs:111`, inserted by `add` before the records), so `material::insert_records(app,
db)` (beside `light::` / `breakable::insert_records`, `mw_exterior_bevy/src/exterior.rs:800`) tags every def whose
`material` is `None` with `Arc::make_mut`, before any activation; no re-bake, the index hook is unchanged. Doors
(`door.rs:209`) and lights (`light.rs:135`) build their own defs and stay `None` here: a wooden door must not become
fuel (`structure` doors and their bash materials are IN37c's), lamps are not fuel. Promoting static flammables
(rugs, banners, hay `STAT`s, grass) to slotless defs is IN41's (it has the per-cell count question), not this fill.
Shell: `material::sync` writes every def into `InteractionMaterials` at startup and on a material tunable change
(the fire candidates rebuild on `is_changed`, `sf_interaction_bevy/src/fire.rs:253`), and `register`s each `noise`
tag in `InteractionNoiseKinds` (`mw_interaction_bevy/src/noise.rs:72`; the three built-in kinds take `KIND_BASE ..
KIND_BASE + 2`, so the materials get `KIND_BASE + 3 ..` in tag order, stable per run). The heat model is linear
(`sf_interaction/src/fire.rs` "Heat": `heat_per_s x (1 - d / r)`, no cap), so wood's 3.0 is 6 s touching a fire,
12 s at half the spread radius.

**2. Ownership (IN14c).** CELL refs carry owner `ANAM` (NPC id), faction `CNAM`, rank `INDX`, global `BNAM`
(crime-adapter.md "Ownership (A1)"; the `RefOwners` doc at `mw_rpg_bevy/src/inventory.rs:162` swaps the two letters,
the code reads the parsed `owner` / `owner_faction` fields and is right). `mw_interaction::owner`:

- `change_owner(owner, faction, npc_placement) -> Option<ChangeOwner>`: owner (trimmed, `\0` stripped,
  case-insensitive) empty or `player` -> look at the faction; an NPC id whose base has a placement ->
  `Actor(ActorKey(placement.0))`, the game's NPC key (`mw_rpg_bevy` `dialogue::key`, `stats.rs:15`); an NPC never
  placed -> the faction if any, else `None` (OpenMW finds no victim either, `isOwned` MM 78-106; crime's own
  `Ownership` still sees the record owner). Faction -> `Group(TagId::of(lowercase id))`. Both set: the NPC wins
  (the change has one owner; crime keeps both).
- `OwnerTable::build(refs)` over plain rows `OwnerRef { placement, base, is_npc, owner, faction }` (the core reads
  no records: the shell walks the merged CELL refs as `RefOwners::from_records` does, last plugin wins, placement =
  `mw_world::ids::placement_id(file, refr_index)`, `is_npc` = the base is an `NPC_` record): NPC base id (lowercase)
  -> its first placement in `(source, refr_index)` order (a non-unique NPC base: the first; counted in the log line),
  then placement -> `ChangeOwner` for every owned ref. Rank and the lifting global are not mapped: `ChangeOwner`
  has neither by design (`sf_interaction/src/world_change.rs:116`, they stay crime's, which reads them when it
  judges the change). Manifest: `mw_interaction` gains `sf_world` (`PlacementId`) and `sf_ids` (`ActorKey`), both
  Bevy-free and already in its closure through `sf_interaction` (`cargo deny`, `hakari generate --diff`).
- `home`: `None` in Morrowind. A vanilla interior has no building placement (an exterior door links to it, the
  shell is a separate `STAT`), and the concern board keys its rooms by cell (world-reactions.md "Pipeline" 3);
  worldgen buildings (Magna Urbis data) fill it when they exist.

Shell: `owner::insert_records(app, db)` builds the table once and inserts **every** owned ref into `ChangeOwners`
at load (log `interact: owners: N refs (A actor, F faction, U unplaced owner, D duplicate NPC bases)`); no
activation sync. Bethesda keeps the owner on the REFR for its whole life, and a resident-only fill would drop it
for a break the queue releases after its cell left R0 (`mw_rpg_bevy/src/breakable.rs` "Unloaded") or a door, light
or crate indexed by another module (`door.rs`, `light.rs`, `index.rs` each write their own `IndexChange`). Cost: one
`BTreeMap` entry (16 B key, a `ChangeOwnership` of two options) per owned ref, under 100 B with the node overhead,
about 2 MB at 20k refs, built once (IN14c2's log line prints the real count). Host only (world changes
are host's, net-ready rule).

**3. Debris (IN1d).** Vanilla ships no debris models, so the game's sets are cut from the broken object itself, the
Source engine's way (generic per-material gibs when a model has none of its own, `propdata.txt` `breakable_model`),
sized to the object instead of one generic set per material:

- **Record per base**: `destructible_def(base, b, p)` (today `(b, p)`, `breakable.rs:217`) names
  `mw_debris:<base id lowercase>` (was the per-class `BreakClass::debris()` `mw_debris_*`), so each model gets
  pieces of its own size; a pack's authored chunk set (a later `sf.interact.debris` record) would win.
- **Cut** (`mw_interaction::debris::shell_pieces(half, class, &DebrisParams) -> Vec<ShellPiece { half, local,
  mass }>`, pure; the class gives the material and the lid): breakables are hollow, so pieces come from the bounds'
  shell, not its volume: faces in fixed order (-x, +x, -z, +z, -y, then +y for `Crate` and `Barrel`), each cut
  into strips along its longer side, `k = max(1, round(long / piece_m))`; past `pieces_max` the face with most
  strips loses one (ties: face order). Walls are `wall_m` thick (at most half the face's depth) and tile the
  shell without overlap, box-joint style: x walls span the full y and z extents, z walls span between the x walls
  (x extent minus `2 wall_m`), y walls between both; each strip is then inset by `gap_m` on its cut sides, so no two
  boxes touch at spawn (rapier pushes overlapping bodies apart violently). `mass = density x volume` (the shell
  clamps it by the physics params). Cloth keeps whole faces (scraps).
  Tunables `mw.interact.debris.piece_m` 0.25, `.pieces_max` 8, `.gap_m` 0.005 (`Guess`); per breakable material
  `mw.interact.material.<m>.wall_m` (wood 0.03, clay 0.012, glass 0.005, cloth 0.004, `Guess`) and
  `.density_kg_m3` (wood 500, clay 2000, glass 2500: Engineering ToolBox solid densities, `Source`; cloth 300,
  `Guess`: woven fabric with its air, not the fibre's ~1500). Each piece is a `ShapeRef::Box(half)` body
  (`sf_physics/src/shape.rs:158`) at `local` in the object frame, a `DebrisPieceDef`.
  **Round things** (BG-526, 2026-12-23): `round: (sides, ends, hoops: (count, of, width_m, parts))` in a class's `pieces`
  cuts upright convex prisms instead (`round.rs`): staves mitred on the outline's polygon, the ends sawn into boards,
  hoops as bent arcs outside them in a material of their own (`metal`, flat colour). Bodies are compounds of hulls
  (`fit_authored`); the record's counts stand, `pieces_max` trims only a box's strips.
- **Set key**: the destructible's stage names `mw_debris:<base>`, so the shell's debris spawn (which looks the set up
  from the registered def's crossed stage, `sf_interaction_bevy/src/debris.rs` "Pieces") finds it with no base id in
  `Destroyed`. Sets are in **model space** (the placement's scale divided out), so every client builds the same set
  for a base whatever instance broke first; a reference at scale != 1 reuses it (97 % of IN32 placements are at
  scale 1.00; IN1d2 logs the scaled breaks it sees).
- **Capture** (`mw_interaction_bevy::debris`, `physics` feature): on `Destroyed`, `.after(DestroySystems::Release)
  .before(DebrisSystems::Spawn)`: if `DebrisSets` lacks the set, it builds it from the merged Bevy `Aabb`s
  (`bevy_camera::primitives::Aabb`, the entity's local mesh bounds) of the placement's `LiveRoot` subtree, each
  through its transform relative to the `LiveRoot` (which carries the pose, not the scale) and divided by the
  placement scale; it remembers the subtree's first opaque `MeshMaterial3d<StandardMaterial>` per base (the NIF meshes'
  material, `mw_assets/src/lib.rs:492`). The `mw_rpg_bevy` stage hook that despawns the `LiveRoot` (`apply_breaks`,
  `breakable.rs:82`, today only `.after(Release)` and in no set) gains `.after(DebrisSystems::Spawn)`, so capture <
  Spawn < despawn with no new set (neither game crate depends on the other); it moves no gameplay (the collider it
  removes goes before the next physics step either way, and new debris bodies first move in that step).
  `mw_interaction_bevy` gains `mw_scripts_bevy` (`LiveRoot`; no cycle: `mw_scripts_bevy`'s dependents are
  `mw_exterior_bevy` and `mw_rpg_bevy`). No `LiveRoot` (a `STAT` drawn by the static scene, a headless host) or no
  `Aabb` yet: a cube whose half diagonal is the placement's index `radius` (`sf_world` `IndexedPlacement::radius`,
  the scaled half diagonal, kept on `Resident` at activation and divided by the scale), on the placement origin,
  and the material's flat colour (`mw.interact.material.<m>.debris_rgb`, `Guess`).
- **Mesh hook** on `Added<DebrisPiece>`: `Mesh3d` of a `Cuboid` of the piece's box (handles cached per
  `(set, piece)`) and the captured material, else the flat one, and `ChildOf` the `WorldspaceRoot` whose id is the
  piece's `PhysicsBody::worldspace` (the shell gives it a `CellCoord` + `Transform`; big_space draws it only under
  its `Grid`), with that worldspace's dynamic content layers (`WorldspaceLayers::content`,
  `sf_world_bevy/src/worldspace.rs:62`; a moving piece is dynamic, as items are). The `Transform` stays the shell's (it scales it to zero when fading). Cosmetic, every client, never
  saved, as the shell.

**Reuse check.** Bevy 0.20: no material, ownership or debris concept; it gives `Aabb` (computed per mesh entity), the
`Cuboid` primitive mesh and `MeshMaterial3d` handles, all used as-is. Crates: no Bevy crate fills physical materials
or ownership from data; runtime fracture crates stay rejected (interaction-destruction.md, tier 1 needs none).
**Industry comparison.** Materials = UE Physical Materials / Source `surfaceproperties` (impact sound per surface)
plus BotW / Far Cry 2 flammable classes; ownership = Bethesda REFR owner (NPC or faction + rank + global), OpenMW
`CellRef` owner fields; debris = Bethesda `DEST` stages naming `DEBR` models and Source generic gibs. Gap kept: our
cut boxes are cruder than authored chunks; the owner judges the look (IN1d2 visual check), packs may add chunk sets.

**Reviewed (INHF-REV, 2026-11-27)** against the code: materials are tagged once on `FurnitureDefs` at load (the
index hook builds no furniture def, and doors and lights index from their own modules); ownership is filled whole at
load (a resident-only sync lost queued breaks after unload); `classify` covers `active_*` and leaves bone, ebony,
daedric unmapped; debris sets are model space, walls tile without overlap, the capture's order against
`apply_breaks` is named and pieces get the worldspace parent and layers. Unverified here (U): OpenMW `isOwned`
line range, Source `propdata.txt` key names (from memory of the SDK, not re-read).

**As built (IN41a1, 2026-11-27).** `mw_interaction/src/material.rs`: `Material` (8 variants, table order: `tag`,
`noise`, `flammable`, `of_tag`), `MaterialParams { reach_m, burn }` with `set(MaterialField, v)` (burn values of a
non-flammable material are ignored), `material_defs`, `classify` (unmapped tokens checked first, then cloth, straw,
metal, stone, else wood). 16 `Live` tunables in `tunables.rs` plus `MATERIAL_FIELDS` (def -> field) for the shell's
bind loop; `MaterialParams::default` reads the declarations through it. 4 exact tests `tests_material.rs`.

**As built (IN41a2, 2026-11-27).** `mw_interaction_bevy/src/material.rs`: one `material::add(app)` (named `add`,
not `insert_records(app, db)`: it reads no records), called after `mw_interaction_bevy::add` in `exterior.rs`, tags
the `FurnitureDefs` (`tag_defs`, `Arc::make_mut`, log `interact: materials: N defs tagged (...), U unmapped`), binds
the 16 tunables into `MaterialSettings` and adds `sync` (`PreUpdate` after `TunableSystems::Bind`, on change: defs
into `InteractionMaterials`, noise tags registered). 3 headless exact tests `tests_material.rs` (pot class clay wins
over its id's wood; chair fuel, pot not; a wood ignite change rewrites wood only).

**As built (IN14c1, 2026-11-27).** `mw_interaction/src/owner.rs`: `change_owner(owner, faction, npc_placement)` (ids
trimmed of whitespace and `\0`, lowercased; `player` = no owner), `OwnerRef<'a>` (borrowed ids), `OwnerTable { owners:
BTreeMap<PlacementId, ChangeOwner>, counts: OwnerCounts { actor, faction, unplaced, duplicate_npc_bases } }`. `build`
merges a repeated placement in place (last row wins, first position kept), so "first placement" = first in load order;
`unplaced` counts refs whose owner NPC has no placement, faction fallback or not. Manifest `+ sf_ids, sf_world`
(deny ok, hakari no diff). 2 exact tests `tests_owner.rs`.

**As built (IN14c2, 2026-11-27).** `mw_interaction_bevy/src/owner.rs`: `table(db)` walks every merged CELL ref into
`OwnerRef` rows sorted by `(source, refr_index)` (placement `placement_id(file, refr_index)`, `is_npc` = an `NPC_`
record), `insert_records(app, db) -> OwnerCounts` logs the line and inserts every owned ref (`home: None`) into
`ChangeOwners`; one call in `exterior.rs` after the breakables. 1 headless exact test `tests_owner.rs` (door opened,
faction crate broken, candle snuffed, a pot's break released with no registered placement; ghost owner owns nothing).

**As built (IN1d1, 2026-11-27).** `mw_interaction/src/debris.rs`: `debris_set(base)` (`mw_debris:<base>`, now the
removing stage's set: `destructible_def(base, b, p)`; the per-class `mw_debris_*` ids and `BreakClass::debris` are
gone), `shell_pieces(half, class, &DebrisParams) -> Vec<ShellPiece>` as above; joint sides are inset too, never the
thickness; long-axis ties go to the first of x, y, z. 11 tunables (`DebrisParams` + `ShellMaterial`, `Respawn`,
`Presentation`; densities `Reference`). 5 exact tests `tests_debris.rs` (crate 8 by face, pot 5, sack 5, masses, names).

**As built (IN1d2, 2026-11-27).** `mw_interaction_bevy/src/debris.rs`, added by `add_with_defs` (no host call):
`DebrisSettings` (the 11 cut tunables + 4 new `mw.interact.material.<m>.debris_rgb` float3, `Guess`), `capture` as
above (Aabb corners folded through each child's composed `Transform` below the `LiveRoot`, so no `GlobalTransform`
propagation is needed; centre offset kept; first `AlphaMode::Opaque` surface), `dress` (`Update`). `ResidentFurniture`
keeps an `Extent { scale, radius_m }` per placement. No feature gate: the root entry always enables `physics`.
`mw_rpg_bevy` `apply_breaks` `.after(DebrisSystems::Spawn)`. 2 headless exact tests `tests_debris.rs`.

Rows (one deliverable + test each, in order):

- **IN41a1** core `material.rs` + tunables: exact table (each tag's def from defaults, a changed tunable reaches its
  def), `classify` rows (`furn_de_rug_01` cloth, `active_de_bedroll` cloth, `furn_hay` straw, `furn_dwrv_chair` metal,
  `furn_de_bench_01` wood, `furn_bone_chair` none). Claims `mw_interaction/src/{material.rs,tunables.rs,lib.rs,
  tests_material.rs}`.
- **IN41a2** shell `material::insert_records` + `material::sync`: headless, 8 defs in `InteractionMaterials`, 8
  distinct ids registered from `KIND_BASE + 3`; a `FurnitureDefs` bench is `wood` after `insert_records` and its
  activation makes it a fire candidate; a breakable crate keeps its class material; a tunable change rewrites the
  def. Claims `mw_interaction_bevy/src/{material.rs,lib.rs,tests_material.rs}`, `mw_exterior_bevy/src/exterior.rs`
  (one call).
- **IN14c1** core `owner.rs`: exact `change_owner` rows (NPC placed, `player`, unplaced + faction, faction case
  folded, both set, `\0`-padded) and `OwnerTable::build` (first placement wins, last plugin wins, counts). Manifest
  `mw_interaction` + `sf_world`, `sf_ids`.
- **IN14c2** shell `owner::insert_records`: headless, an owned door's toggle writes `WorldChanged` with
  `Actor(npc key)`, a faction crate's break `Group`, an unowned light none; a break released after its cell
  unloaded keeps its owner. Claims `mw_interaction_bevy/src/{owner.rs,lib.rs,tests_owner.rs}`, `exterior.rs` (one call).
- **IN1d1** core `debris.rs` + per-base debris record: exact, a crate of half (0.5, 0.5, 0.5) gives 8 pieces
  (`-x +x -z +z` one strip, `-y +y` two), pairwise disjoint and inside the bounds, 0.03 thick; a pot of half
  (0.1, 0.15, 0.1) gives 5 (no lid); masses = density x volume; same input same output; `destructible_def` names
  `mw_debris:<base>`.
- **IN1d2** shell capture + mesh hook (+ `mw_rpg_bevy` `apply_breaks` order, manifest + `mw_scripts_bevy`):
  headless, a break of a `LiveRoot` with a mesh child (with an `Aabb`) fills its set in model space and gives every
  piece a `Mesh3d` + the captured material under the worldspace root; no `LiveRoot` -> radius cube + flat colour;
  then the owner's look check (visual-checks `interaction.md`).

## Switches (IN34)

- Every working vanilla lever, button or pull chain is an `ACTI` whose script does the work (`OnActivate` then
  `Lock`/`Unlock`, `SetAngle`, `PlayGroup`, `Enable`): **scripts win** (DQ-6), no `Lever` def. An unscripted
  lever-like `ACTI` is decoration (nothing to link): none either.
- Plain levers are data: a def and outcomes for the lever, an `sf.interact.link` for its targets (superfargoth
  `interaction-outcomes.md`, IN34), for mods and worldgen. IN32 prints `ACTI` counts (scripted / lever-like unscripted).

## Beds and resting

Framework contract: interaction.md "Beds, lean spots and rest (IN3)". Rules from OpenMW `ca5e2576`
(`mwscript/guiextensions.cpp:50-59`, `mwmechanics/mechanicsmanagerimp.cpp:902, 927-952`, `mwgui/waitdialog.cpp:88-117`).

- **Scripted beds** (`ACTI` whose script calls `ShowRestMenu`, vanilla `BedStandard` / `CharGenBed`; the census
  classifies `active_*` beds as `Kind::Bed`): the class verb `use` stays first and runs the script, which owns the
  sleep (no separate `sleep` verb: one path, no second menu). `ShowRestMenu` is scripting's (`functions.txt` `later`):
  it opens the rest UI with this bed, so OpenMW's bed rules apply there: `sleepInBed` first (werewolf
  `sWerewolfRefusal`, enemies near `sNotifyMessage2`, owned or faction-owned: `commitCrime(SleepingInOwnedBed)`, seen
  -> `sNotifyMessage64` and no sleep, unseen -> sleep; crime-adapter.md A3), then the UI with the bed: in the air and
  the cell's no-sleep flag do not refuse, underwater and enemies do. Classic: the same (vanilla behaviour).
- **Static beds** (`furn_*`, inert in vanilla; modern only): a slotless `sleep` (`VERB_SLEEP`) beside `lie` and the
  edge `sit`s; its approval is a `RestRequested` and the rest UI opens **without** the bed override (the rest key's
  rules: where the cell forbids sleep, Wait only), owner Q (IN3) below. The A3 owned-bed gate runs in
  `ActivationSystems::Gates` on an owned placement (refusal reason = `sNotifyMessage64`) once crime A3 exists.
  Classic: no def (furniture inert); the row's `Classic::RestMenu` only records that vanilla rests by the rest key and
  the scripted beds' `ShowRestMenu`, nothing is offered on a static.
- **Where `sleep` is added (IN3-REV):** `def_for` knows only the census kind, so the bake adds it beside the class
  verb (`mw_bake/src/interact.rs:154-163`): a pure `mw_interaction::bed_verb(kind, class)` gives the slotless `sleep`
  at `CLASS_VERB_PRIORITY` when the kind is `Bed` and `class_verb` is `None` (a `STAT`); an `ACTI` / `CONT` bed keeps
  its class verb only. The defs product changes, so `InteractDefsStep::VERSION` goes 2 -> 3. Known gap: an `ACTI` bed
  with no script gets `use` that does nothing and no `sleep` (none in vanilla; logged, not fixed in IN3a).
- **Lie first** (IN3b): the host chains the bed's `lie` use before the UI when lie clips exist (AN30c).
- **NPCs**: `AIWander` idles become slot activities when slots are near (ai-adapter.md mapping table); the `home` anchor
  is an owned bed (AI14); NPCs sleep in their own or their faction's beds (ownership on the placement); never a
  `RestRequested` (players only).
- **Sleep interruption and level-up** (`waitdialog.cpp:197-217, 279`) belong to the rest UI, not the bed.
- Owner Q (IN3): should a static bed count as a bed (sleep where the cell only allows Wait, like Skyrim / KCD2)?
  Recommended: no, keep vanilla's rest rules for statics; only scripted beds override.

## Moving furniture (IN9, IN6)

- **Pull-out** (IN9; IN5 folded in, owner 2026-11-11): chairs and stools (not benches, thrones, prayer stools) get
  `pre_move: Slide` along their forward axis (`mw.interact.pull_out_m`, `Guess` 0.35 m) when the entrance is behind a
  table edge (table found by the cook's neighbour search).
- **Player grab**: chairs, stools, small tables and barrels are `carry` objects; benches, beds, counters and shelves are
  drag-only or fixed (mass from the physics adapter's weight rule; fixed for anything built into walls). Moving is not
  theft (physics-adapter.md "Pick up vs grab").
- **Static-scene eligibility**: a moved or broken `STAT` placement must load as an entity after a save (the overlay
  names it): `mw`'s eligibility hook reads the overlay (static-scene.md §1, "no record or script names it"); confirm
  the hook sees the overlay with scene-coord before IN6.

## Mounts (IN10)

- **The guar** is the first mount (Morrowind's beast of burden; no horses in Vvardenfell). Mount base: a new pack
  creature record (`mw_guar_mount`) on the vanilla guar mesh and skeleton with its own walk/run/idle clips; saddle
  slot frame measured on the guar skeleton's spine bones at cook; rider clips generated (Kimodo, seated astride,
  bands from the saddle height), legs by IK to the flanks.
- Acquisition: bought from a guar herder (a new service on the travel/merchant path) or a quest; whistle summon within
  a radius; follows when unridden (`sf_ai` `Follow`); can carry cargo (pack-guar inventory) later. Owner questions.
- Mounted combat: not in the first slice.

## Travel vehicles (IN7, IN11)

- **Silt striders, boats, gondolas** stay services (services-adapter.md: `DODT` destinations, prices, time). Modern
  option **ride-along**: the player sits in a seat on the vehicle (strider howdah, deck bench, gondola seat) and the
  vehicle follows a route spline at travel speed through the loaded world, skippable at any time (fade to the classic
  arrival, same time cost). Ride-along is on in the modern preset (owner 2026-11-11) once the moving-deck and seat
  slices land (travel.md Stage 3-4); until then every preset is an instant teleport (fade, game time spent; owner
  2026-11-25); Classic: fade only.
- Routes: authored splines per destination pair (pack data, `mw.travel.route` records), a straight fallback only over
  water; no route = fade. Silt strider placements are animated statics (`a_siltstrider`-style meshes; check NIF
  controllers at IN7); the ride moves a promoted copy, the docked one is hidden for the trip.
- Walking on a boat's deck during a ride needs moving platforms (IN11, with 3.7 buoyancy).

## Saves and co-op

Nothing adapter-specific beyond the framework (`interaction` overlay blob: stage, health, door, lever, `Lit`, route
progress; seats in `CharacterSave`/`sf/ai`). Co-op: a mount belongs to its buyer's `PlayerKey`; ride-along travel is
party-wide (all players in the party board, host decides; net.md "Time, pause and rest" for the time skip).

## Owner questions (adapter)

1. Breakables: only crates, barrels, urns and sacks, or also pottery items (redware, `misc_com_*` plates) and doors?
2. Breaking owned containers: `OT_Trespassing` (like picking an owned lock) or a new vandalism offence?
3. Guar mounts: buy from herders, quest reward, or both? Pack-guar cargo in the first mount slice?
4. Ride-along travel for striders and boats on by default in the modern preset, or opt-in?
5. Show a "Sit" prompt on furniture statics (vanilla has no tooltip for statics)?

Answers (DECISIONS 2026-11-11, 2026-11-25): (1) everything breakable breaks, pottery included; doors are bashed
open, never destroyed. (2) A new vandalism offence. (3) Open.
(4) On in the modern preset, fade in Classic. (5) Yes. Mount first slice: climb on, then drive (IN10).
