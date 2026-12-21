# Magic as a mod: how engines make abilities moddable, and what `sf_effects` lacks (2026-12-20)

Research for the owner's magic brainstorm. Options and trade-offs only, no decision. Every claim cites a page read in this
run; things that failed to load are marked **unconfirmed**. Our spec: `superfargoth/docs/specs/effects.md` (cited `effects.md:<line>`).

Owner requirement: a modder can replace the whole magic system (runes, wand + modifiers, element combination, player-written
spell grammar) as data through the mod system plus the fewest engine verbs. Lua is parked, so data first; script hooks are flagged.

## 1. Survey

### Unreal Gameplay Ability System (GAS)
- Parts: Ability System Component, Gameplay Abilities, Attribute Sets, Gameplay Effects, Ability Tasks (async work inside an ability)
  ([Epic overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/gameplay-ability-system-for-unreal-engine)).
- Effects: Instant (never enters the active container), Infinite, Has Duration; non-instant ones can be periodic; modifiers change
  attributes mathematically and can require tags; **executions** (`UGameplayEffectExecutionCalculation`) hold logic modifiers
  cannot express; stacking policies; cues are cosmetic and network-cheap, tags must start `GameplayCue`
  ([Epic: Gameplay Effects](https://dev.epicgames.com/documentation/en-us/unreal-engine/gameplay-effects-for-the-gameplay-ability-system-in-unreal-engine)).
- Since 5.3 an effect is a bag of **components**: AssetTags, TargetTags (granted), TargetTagRequirements (apply / stay active /
  remove), BlockAbilityTags, CancelAbilityTags, Abilities (grants abilities while active), AdditionalEffects (chain on apply or
  end), ChanceToApply, CustomCanApply, Immunity (blocks incoming effects matching a query), RemoveOther
  ([GAS reference, third-party](https://gas-reference.pages.dev/gameplay-effects/ge-components/)). Epic's page adds that custom components must be native code.
- Magnitude types: Scalable Float (data-table per level), Attribute Based, Custom Calculation Class, Set By Caller (looked up by tag).
  Modifier ops: Add, Multiply, Divide, Override; `((Base + Add) * Mult) / Div`
  ([tranek GASDocumentation](https://raw.githubusercontent.com/tranek/GASDocumentation/master/README.md), sections 4.5.1-4.5.7, truncated at 4.5.9).
- Prediction: only attribute modifiers are predicted; periodic effects and effect removal are not; percentage changes have known issues (same source).
- Modder reach: designers author effects as data-only Blueprint subclasses; anything beyond modifiers/components needs C++ or Blueprint (same source; Epic page).

### Bethesda Creation Kit (Skyrim MGEF)
- Page fetches of ck.uesp.net returned 403; evidence is a search snippet from [Base Effect](https://ck.uesp.net/wiki/Base_Effect) and its talk page:
  archetypes such as Value Modifier (stacking), Peak Value Modifier (non-stacking, second field a keyword that defines what it
  does not stack with), Dual Value Modifier (2nd actor value with a weight); "Recover" reverses at end, otherwise reapplied every
  second. A Papyrus `MagicEffect`/`ActiveMagicEffect` script can attach to an effect. The archetype set is closed in the engine;
  new behaviour = script. Perk entry points, conditions, casting type: **unconfirmed this run** (pages blocked). Our spec's own
  comparison row cites conditions, casting type and delivery as MGEF fields (`effects.md:313`).

### OpenMW
- `core.magic` exposes `Effects.records`, `Spells.records`, `Enchantments.records`, constants for effect, range, spell, enchantment
  types; `Spells.createRecordDraft` / `Enchantments.createRecordDraft` make records, added to the world with `world.createRecord`.
  The docs do not show a way to define a new *effect type* or a spell-cast hook
  ([openmw_core](https://openmw.readthedocs.io/en/latest/reference/lua-scripting/openmw_core.html)).
- Actor access: `types.Actor.activeSpells`, `activeEffects`, `ActorSpells:add` (global scripts or self only), `ActorActiveSpells:remove(id)`
  ([openmw-improved-docs types_actor](https://openmw-improved-docs.readthedocs.io/en/latest/reference/lua-scripting/openmw-types/types_actor.html) via search snippet;
  early design in [MR 2765](https://gitlab.com/OpenMW/openmw/-/merge_requests/2765): `MagicEffect.record(id)` is a read accessor, definitions tied to ESM3 structs an open concern).
- Consequence: OpenMW mods add spells and enchantments (lists of existing effects) and add or remove them on actors; they do not add archetypes.

### Noita
- A spell is a Lua table appended to the `actions` list via `ModLuaFileAppend("data/scripts/gun/gun_actions.lua", ...)`: `id`, `name`,
  `type` (`ACTION_TYPE_PROJECTILE`, `ACTION_TYPE_MODIFIER`...), `mana`, `max_uses`, spawn level/probability, and an **`action` function**
  that runs on cast and can call `add_projectile()` and register triggers (`add_projectile_trigger_hit_world`, `_timer`, `_death`)
  ([Making a custom spell](https://noita.wiki.gg/wiki/Modding:_Making_a_custom_spell)).
- Composition is a **shot state** (`c`): fields include fire_rate_wait, speed_multiplier, spread, lifetime_add, damage_*_add per damage
  type, extra_entities, game_effect_entities, projectile_file ([ConfigGunActionInfo](https://noita.wiki.gg/wiki/Documentation:_ConfigGunActionInfo)).
  Modifiers earlier in the wand edit the state of spells to their right; Trigger/Timer spells carry a payload of further spells; multicast, shuffle,
  always-cast ([Modifier](https://noita.wiki.gg/wiki/Modifier)).
- Lesson: a wand is a small program (ordered list + shot-state accumulator); the whole thing is moddable because the action is code, i.e. Lua is the escape hatch.

### Dota 2 data-driven abilities
- KeyValues files in `scripts/npc/abilities/custom/`, pulled in with `#base`; `BaseClass ability_datadriven` ties an ability to the
  system; a `Modifiers` block defines buffs/debuffs unique to the ability; a Lua route reads the same KV file for targeting, cost, flags
  ([Valve wiki search snippets](https://developer.valvesoftware.com/wiki/Dota_2_Workshop_Tools/Scripting/Abilities_Data_Driven), page body returned 403).
  Event/action list (OnSpellStart, ApplyModifier, RunScript): **unconfirmed**. Deadlock KeyValues: not found.

### Path of Exile
- Data lives in `.dat64` files inside Content.ggpk; community schema is the source of truth; RePoE dumps `gems.json`, `gem_tags.json`, `active_skill_types.json`
  ([RePoE fork](https://github.com/lvlvllvlvllvlvl/RePoE), deprecated in favour of repoe-fork; formats "not final").
- PoE 1 wiki: gem tags do **not** by themselves decide supportability; a support's own restriction does ([Gem tag / support gem snippets](https://pathofexile.fandom.com/wiki/Gem_tag)). A secondary guide claims PoE 2 gates by required tags and tags added by the support
  ([lootlore](https://lootlore-d2ce2.web.app/en/path-of-exile-2/mechanics/support-gem-tag-matching-guide), weak source). Stat-description format: **unconfirmed**.
- Lesson (partly unconfirmed): skill = base stats + tags; support = predicate over tags + stat modifiers; the combination is computed, not authored per pair.

### Divinity: Original Sin 2
- Stats Editor shows items and skills; mods copy a base skill into the add-on and edit it; Norbyte's Script Extender is the community reach beyond
  ([PC Gamer](https://www.pcgamer.com/how-to-set-up-divinity-original-sin-2s-mod-tools), Steam discussion via search). Surface interaction file formats: **unconfirmed**.

### Ars Nouveau (Minecraft)
- Spell = form + effects + augments of **glyphs**; each glyph is a Java class `AbstractSpellPart` with `registryName`, schools, `getCompatibleAugments()`,
  `getDefaultManaCost()`, per-part config (`enabled`, `cost`, `starter`, `per_spell_limit`, `glyph_tier`), augment limits, cost overrides, invalid combos, `contextCanceled`
  hook; serialized by registry name ([source](https://raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/src/main/java/com/hollingsworth/arsnouveau/api/spell/AbstractSpellPart.java)).
  New glyph = code via the addon API ([repo](https://github.com/baileyholl/Ars-Nouveau), example addon; licence All Rights Reserved). A datapack route: not found.
- Lesson: a player-built spell is a saved ordered list of part ids; balance (cost, limits, banned combos) is data per part, behaviour is code.

### Hex Casting (Minecraft)
- Player draws **patterns** on a hex grid; each pattern runs an action on an **iota stack** (numbers, vectors, entities, lists, patterns); invalid pattern pushes Garbage; media is paid when an action runs
  ([Hex book](https://hexcasting.hexxy.media/v/0.11.1-7/1.0/en_us)). Patterns can be stored as lists and executed (Hermes' Gambit), so a hex is a program; stack limit 1024 iotas, eval depth limited ("Delve Too Deep"), 512-element list limits
  ([community FAQ via search](https://forum.petra-k.at/viewtopic.php?p=74), 0.10.x).
- Extension: Java addons register patterns and iota types (Hexal, MoreIotas); KubeJS addon registers a pattern (id, angle signature) then handles it in a cast event
  ([KubeJS Hex page](https://kubejs.com/wiki/addons/hex-casting), snippet); API only in `at.petrak.hexcasting.api`, not stable ([HexMod README](https://raw.githubusercontent.com/FallingColors/HexMod/main/README.md)).
- Lesson: the strongest "player-built spell" is a tiny VM; cost = per action, bounds = stack/step limits.

### Rust / Bevy crates (versions from docs.rs, read this run)
| Crate | Version / Bevy | Licence | What | Fit |
|---|---|---|---|---|
| [bevy_diesel](https://github.com/DEMIURGE-studio/bevy_diesel) | 0.3 for Bevy 0.20 (0.2 for 0.19; 0.1.0 released 2026-03-28) | MIT OR Apache-2.0 | GAS-like ability engine: templates, targeting pipeline (`TargetGenerator`: invoker, target, root, spawn, position, gatherer, filter), effect tree (`SubEffects`, `GoOff` messages), cooldowns, repeater volleys; built on bevy_gearbox + bevy_gauge | Abilities authored in **Rust** `fn() -> impl Scene` via `bsn!`; no file reader (see section 4, source read at d29cee1). Reference for the targeting pipeline, not a mod format |
| [bevy_gauge](https://docs.rs/crate/bevy_gauge/0.5.1) | 0.5.1 (2026-07-06), Bevy 0.19 | MIT OR Apache-2.0 | attributes with expression modifiers, tags, cross-entity deps | overlaps `sf_stats`; reference for tagged modifiers |
| [bevy_alchemy](https://docs.rs/crate/bevy_alchemy/0.5.0) | 0.5.0 (2026-04-04), Bevy 0.18 | unconfirmed | experimental status effects as entities | entity-per-effect contradicts our host-owned plain data |
| [leafwing_abilities](https://docs.rs/leafwing_abilities) | 0.6.0 docs.rs; lib.rs lists 0.10.0 (2024-12-15) | unconfirmed | cooldowns/charges/mana tied to leafwing-input-manager | input-side; no effect model |
| bevy_attr | 0.1.0 | unconfirmed | small attribute crate | n/a |
`bevy_gauntlet`: no such crate found. None reads abilities from mod data files and none is seeded or saveable (matches `effects.md:28`).

## 2. What `effects.md` cannot express today

Reading (`effects.md:1-31, 45-135, 140-256, 292-316`):
- **Closed archetype set in Rust** (`Archetype` table, `effects.md:56-71`). A new kind of consequence is either a stat op, or `Request { kind: TagId }` whose handler is game code
  ("the runtime emits data, the game's handler acts", `effects.md:70-79`). So a mod cannot add a verb (say "transmute surface") without Rust. This is the same wall as OpenMW's and CK's archetypes.
- **Delivery is fixed to three ranges**: `Range = Self_ | Touch | Target` plus a radius `area` (`effects.md:83-86`). Projectile flight is out of scope and owned by combat (`effects.md:15, 239`). No cone, beam, chain, orbit, wall, trap, summoned entity as carrier, no delivery chosen by data.
- **No composition of spells**: a source is a flat `EffectList` (`effects.md:83-86`); no spell-with-modifiers, no payload spells on hit/timer/death (Noita triggers), no "supports" over a skill (PoE), no combining two elements into a third.
- **No spell as program / no player-built grammar**: a spell is a record in the book (`SpellBook.known: Vec<RecordId>`, `effects.md:132-138`); creating one at runtime is only "runtime-created records" in Reuse (`effects.md:29`), no spec for a stored, validated recipe.
- **Cost and cast rules are Rust traits**: `CastModel`, `LandModel`, `ItemModel` (`effects.md:200-215`); the id lives in a fn's doc and no `sf_rules` registry exists (`effects.md:222-224`). Non-magicka costs (health, a rune item, a reagent, a cooldown pool, a ritual condition) need a new `CastModel` in Rust. Cost is one number from the spell's `Mana` role (`effects.md:231-240`).
- **No tags on effects or characters, no immunity** (stated gap, medium: `effects.md:312`). So no "fire effect puts out wet", "silenced blocks all `school: verbal`", no tag-gated apply, no tag-driven resist, no granted-tags state.
- **No conditions** per effect (stated gap, low: `effects.md:313`): nothing like "only if target is undead / in water / HP < 30 %".
- **No triggers on events**: effects are inflicted by ops and ticks; there is an event stream out (`EffectEvent`, `effects.md:249-256`), but no data rule "when X happens, apply Y" (on hit, on kill, on cast, on being struck: GAS AdditionalEffects, Noita triggers, perk entry points).
- **No concentration/channel, charge-up or sustained casting** (stated gap, medium: `effects.md:313`).
- **No world / surface interaction**: effects target actors (`ActorRef`); `Request` can emit "spawn", but there is no surface/field/terrain layer verb (Divinity-style fire on oil, ice on water). Cross-link: the one-water-surface rule treats sims as data layers, which an effect could write to, but nothing in the spec does.
- **Magnitude is a number from a rule**: `magnitude: (f32, f32)` rolled by `LandModel::magnitude` (`effects.md:84, 206-208`); no Set-By-Caller or attribute-based/formula magnitudes as data (GAS), so "scales with Intelligence x 0.5 and the wet tag" is Rust.
- **Stacking by source key only** (`effects.md:100-104`); no tag-keyed stacking or exclusion groups (CK Peak Value keyword).
- **Cue/presentation** is `PresentationKeys` read from events (`effects.md:52, 249-259`): adequate, close to GAS cues; no tag-addressed cue mapping.
- **Prediction**: host-owned, not predicted (`effects.md:296`); acceptable for small co-op, same as GAS predicting only attribute changes (tranek).
- Positives that already help: content may synthesise defs (`effects.md:54`), effect definitions are records, rolls are seeded (`effects.md:158-160`), `Delivery` is a serialisable struct (`effects.md:239`).

## 3. Synthesis

### Building blocks the surveyed systems converge on
1. **Effect = definition + spec + instance, with modifier aggregation and removal by handle** (GAS; OpenMW; CK; ours has it).
2. **Tags** on effects, actors and sources, used for apply requirements, grants, blocking, immunity, removal queries, cue lookup, support/compatibility (GAS components; PoE gem tags; Ars schools; ours lacks).
3. **Modifier/shot-state accumulation**: ordered parts edit a context before delivery (Noita `c`; Ars augments; PoE supports; GAS modifiers and SetByCaller).
4. **Delivery / targeting as data**: shape, gatherer, filter, fan-out (bevy_diesel `TargetGenerator`; Ars forms; Noita projectile files; ours: 3 ranges + radius).
5. **Triggers / payload**: effect-on-event and spell-in-spell (GAS AdditionalEffects and Ability triggers; Noita Trigger/Timer; Dota event blocks; Ars resolve chains).
6. **Cost and cooldown as a rule over resources**, not a single magicka number (Noita mana + uses + recharge; Hex media; Ars per-part cost config).
7. **Conditions** as a small predicate language over tags/attributes (GAS tag requirements, CK conditions).
8. **A validator/limits layer** for player-built compositions (Ars `per_spell_limit`, invalid combos; Hex stack and eval-depth caps).
9. **Presentation cues keyed by id/tag**, never feeding gameplay (GAS cues; ours has it).
10. **An escape hatch**: GAS executions and custom components (native), Noita `action` (Lua), CK Papyrus, Dota RunScript/Lua, OpenMW Lua, Hex addon API / KubeJS. Every surveyed system that is fully moddable has one; the data-only ones (OpenMW records, CK archetypes) are moddable only up to their fixed verbs.

Where a script hook is unavoidable under "data only": (a) a genuinely new *verb* (a new way to change the world); (b) free-form magnitude formulas beyond a small expression language; (c) a new targeting algorithm. Everything else (new spells, new costs, new combos, triggers, conditions, tag rules) can be data if the verbs below exist.

### Candidate architectures

**A. Extend the effect layer (GAS-style, data-driven effects).** Keep `EffectDef/SourceDef`; make archetypes a *generic verb list* (stat op, add tag, remove source, spawn record, emit request, write field) and add: tags + requirements/immunity components, a condition expression type, data-defined delivery (shape/gatherer/filter), triggers (`on: <EffectEvent kind>` -> apply source), magnitude expressions over sheet + tags + SetByCaller, cost as a list of `{resource, amount}`.
- Expressiveness: high for "spells are effect lists" systems (element reactions, runes as sources, tag combos); player-built spell = a new `SourceDef` record (or a recipe that compiles to one).
- Perf/determinism: best; plain host-owned data, existing pure `apply`/`tick`, same seeded rolls (`effects.md:158-160`).
- Save: unchanged shape (`ActiveSource` copies rolled entries, `effects.md:111-124`); runtime-made records stored as data.
- Weak: composition (supports, wand ordering) is awkward as flat lists; program-like spells are not natural; a new verb still needs Rust.

**B. Composition layer on top: parts + shot state + a tiny interpreter (Noita / Ars / PoE).** A "spell" is a recipe: ordered list of part ids (+ args) from part records. Each part has a kind (form, modifier, payload, effect), tags, cost, limits, and a **pure fold** over a `CastContext` (the shot state: delivery, magnitudes, cost, added effects, trigger payloads). The fold output is an `EffectList` + `Delivery` handed to layer A. Systems = a data set of part records plus a "casting model" record (how parts are drawn and ordered: sequence, wand deck, glyph chain).
- Expressiveness: covers wand-and-modifier, glyph chains, element combination (parts with tag rules), player spell grammar; a mod swaps Morrowind's spellmaking by shipping part and casting-model records.
- Perf: fold runs once at cast (or once at save/compile), then ordinary effects; cheap. Deterministic if the fold is pure and seeded (shuffle needs a seed, per Noita's shuffle wand).
- Save: store the recipe (ids + args) and optionally the compiled result; part ids must resolve on load (mod removed = handled like missing records).
- Weak: the part fold language (what operations a part may do on the context) is the real design; too weak and mods need Rust, too strong and it is a language. Needs validator rules (limits, invalid combos).

**C. Spells as programs: a stack VM (Hex Casting / Noita action code).** Spell = a sequence of verbs executed on a stack with step, depth and cost limits; effects are emitted as `EffectOp`s/requests; verbs registered by id (Rust registry), programs are data lists, patterns/glyph gestures map to verb ids by a data table.
- Expressiveness: maximal (loops, conditions, stored sub-spells, player-written spells); naturally open-ended.
- Perf: a budget per cast needed (Hex caps stack 1024, eval depth); cheap with caps; determinism fine if verbs are pure and sources of randomness seeded; co-op: host runs the VM, clients send the program or pattern as an intent (matches net rule 2, `effects.md:293`).
- Save: program = list of ids + literals; versioning of verb semantics is the risk (a verb change alters old spells).
- Weak: heavy for ordinary content (a fireball becomes a program); the verb set (the new Rust surface) is wider; player-facing UX and debugging are costly; mishap rules needed.

Hybrids are possible (A as the common runtime; B for composition; C only as one casting model among B's data), but the choice of which to build first is the owner's.

### Cross-cutting trade-offs
- **Where logic lives**: A keeps all logic in Rust verbs + data; B adds a pure fold; C adds an interpreter. Each step right widens the Rust surface and the format-versioning burden.
- **Co-op**: all three can be host-authoritative with intents carrying a recipe/program id (client sends data, host validates). GAS's own lesson: removal and periodic effects are not predicted (tranek); our host-only model has no such seams.
- **Player-built spell storage**: A = a record; B = recipe (ordered part ids + args), compiled lazily; C = program list. Missing-part-on-load behaviour must be defined in every case.
- **Escape hatch**: if Lua stays parked, (a) new verbs are Rust only; (b) expressions need a small non-Turing language (conditions and magnitudes) as data; (c) a later script hook slots in where Noita's `action` and GAS executions sit: one "custom verb" call, never the whole cast path.

## 4. Follow-up (2026-12-20): bevy_diesel source read, gaps retried

### bevy_diesel, read from a shallow clone (commit d29cee1, 2026-12-12; `Cargo.toml` v0.3.0)
- Licence: `Cargo.toml:6` says `MIT OR Apache-2.0` (GPL-3.0-or-later compatible by our `deny.toml` policy). The clone has **no LICENSE file** (only `Cargo.toml`, `README.md`, `src`, `crates`, `backends`, `examples`); the grant rests on the manifest field. Its deps `bevy_gauge 0.6` and `bevy_gearbox 0.10` (`Cargo.toml:20-21`): gauge is MIT OR Apache-2.0 at 0.5.1 (docs.rs, above); gearbox licence **unconfirmed**. Targets `bevy 0.20.1` (`Cargo.toml:16`), same as ours.
- Definition model: an ability is a Bevy **scene** built with `bsn!` in Rust (`src/scenes.rs:5,63,124,159`; `invoked(name, cooldown_secs, make_inner)` returns `impl Scene`, `src/scenes.rs:21-30`), a **gearbox state machine** (Ready/Invoking/Cooldown shell, `src/scenes.rs:15-18`) whose states carry `GoOffConfig` and `SubEffectOf` children. Registered by string id in `TemplateRegistry::register(id, factory)` where the factory is `Fn() -> Box<dyn Scene>` (`src/spawn.rs:60-70`): code, not a file.
- Targeting: `TargetGenerator<B>` is plain data (`target_type`, `offset`, `gatherer: Option<B::Gatherer>`, `filter: B::Filter`, `src/target.rs:116-126`), but `Gatherer` and `Filter` are **associated types of the physics backend** (`src/backend.rs:38,41`), so the shapes live in a backend crate (`backends/diesel_avian3d`, excluded from the workspace, `Cargo.toml:14`), not in diesel.
- "Data-driven" means attributes and expressions: damage and radius are strings evaluated by bevy_gauge (`"Health.current" -= "Damage@ability"`, `"TargetMutator.gatherer" => "Area@ability"`, `README.md:120-126`). No serde and no file reader anywhere in `src` (grep for `serde`, `.ron`, `.scn` found none outside `bsn!` docs); components derive `Reflect` (e.g. `src/ability_pool.rs:9,15`, `src/dot.rs:7`), which is the hook a reflection-based loader would use.
- Verdict (facts, no decision): the **core** (propagation of `GoOff` over a `SubEffects` tree, target pipeline, gearbox shell) is Reflect-based components plus string expressions, so a reader that builds the same entity tree from a text file is possible in principle (components as reflected data, `bsn!` is only the Rust authoring front end); but diesel as a whole is not a data format, it brings its own stats (bevy_gauge) and state machine (bevy_gearbox) that would duplicate `sf_stats` and `sf_effects`, has no saves story in `src`, and is small and young (69 commits, 9 stars, per README page). It is a reference for the targeting pipeline and tree-of-effects propagation, more than a dependency for the effect layer.

### Gaps retried
- **CK perk entry points**: confirmed the existence of entry points that modify spell numbers: "Mod Spell Magnitude" (affects the magnitude of spells and spell-like effects), "Mod Spell Duration", and "Mod Spell Cost" with perk owner, spell and target as parameters ([Perk Entry Point](https://ck.uesp.net/wiki/Perk_Entry_Point) and [PERK format](https://en.uesp.net/wiki/Tes5Mod:Mod_File_Format/PERK), via search snippets; the pages themselves returned 403). A talk-page note says several perks on the same "Apply ... Spell" entry point apply only one spell ([Talk](https://ck.uesp.net/wiki/Talk:Perk_Entry_Point)). Lesson: a closed list of named hook points on the cast pipeline (magnitude, duration, cost, apply) lets data modify spells without scripts; it is the data form of trigger/modifier block 3 and 5. Condition functions page: still unconfirmed (403).
- **PoE**: RePoE data files confirmed: `gems.json`, `stat_translations.json` (stat ids and values to display text), `mods.json`, `cost_types.json`, `active_skill_types.json`, `gem_tags.json` ([RePoE README](https://raw.githubusercontent.com/brather1ng/RePoE/master/README.md), search snippets). Support-gem constraint field names: still unconfirmed.
- **Ars Nouveau**: glyphs are registered **in code** (`GlyphRegistry.registerSpell(AbstractSpellPart)` builds a per-part TOML server config and stores the part); no datapack or JSON registration in that file ([GlyphRegistry.java](https://raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/src/main/java/com/hollingsworth/arsnouveau/api/registry/GlyphRegistry.java)). So a new verb needs Java; only balance (cost, limits) is file data.
- **Hex Casting**: registration source not found (the raw path 404); the earlier statement that addons register patterns in Java and KubeJS stays sourced to snippets only.
- **Dota** event/action list, **Divinity** stats format, **CK conditions**: still unconfirmed (403/404). LSLib's repo has a `StatParser` folder and `StatProperty.lst`, contents unread ([LSLib](https://github.com/Norbyte/lslib)): the stats formats are text files read by a parser, nothing more is confirmed.

## Open questions (remaining)
- Still unconfirmed: CK condition functions, Dota ability events/actions, PoE support constraint fields, Divinity stats and surface formats, Hex pattern registration source, bevy_gearbox licence.
- Whether any Rust crate offers a data-file ability format: none found (bevy_diesel authors in Rust/`bsn!`).
- Whether Morrowind's own effect set maps onto a verb list; out of scope here.
