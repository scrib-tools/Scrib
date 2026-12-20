# Swappable minigame seam (lockpicking, later pickpocket, trap disarm, hacking)

Research only, 2026-12-20. Every claim cites a page read in this run; what could not be read is under "Not verified".
Our current design (read): `superfargoth/docs/specs/crime-locks.md`, "The pick seam (decision 9)", lines 125-144: closed
`LockInteraction { Roll | Minigame }`, one `LockOutcome`, `PickSession { object, tool, seed, window }`, `PickInput { tick,
angle, turning }` stream, host re-simulates with `simulate(&PickSession, &[PickInput]) -> LockOutcome`, result final.
The spec header says "nothing built" (line 3-4), and the crime-locks.md co-op section (lines 173-177) says clients send
requests and input streams, never state. Pickpocket "reuses this shape" (line 144). A grep over `superfargoth` and
`bevyrrowind` `*.rs` found no `PickSession` or `LockInteraction` in code, so the seam is still free to change.

## 1. How shipped games and mods replace lockpicking

Search results are Nexus and docs pages; several Nexus pages returned 403, so mod-internals claims rest on search
snippets and are marked as such.

- **Skyrim.** Mods exist at three depths. (a) Menu rework: "Skyblivion Lockpick Menu" is a full minigame rework with an
  overhauled lock menu UI (search snippet of nexusmods.com/skyrimspecialedition/mods/117184; page itself 403). (b) Logic
  hooks, menu untouched: "Requiem - Lockpicking SKSE" moves heavy Papyrus lockpicking functions into SKSE and does not
  change the menu (https://www.nexusmods.com/skyrimspecialedition/mods/172898, snippet); "Security Overhaul SKSE - Lock
  Variations" swaps lockpick model and durability by pick type in inventory (https://nexusmods.com/skyrimspecialedition/mods/108832,
  snippet). (c) Replace by a roll: "Randomized Lockpicking" replaces the minigame with a skill-based chance roll, configured
  by MCM (https://steamcommunity.com/sharedfiles/filedetails/?id=16765, snippet). What broke: one Nexus page warns of
  conflicts when a mod acts on activating a locked object or alters the lockpicking menu SWF (search snippet). The hook is
  therefore "replace the menu file" or "intercept in native code", both exclusive: only one wins.
- **Fallout 4.** Same shape. One mod swaps lockpicking and hacking for dice rolls, still costing perks and bobby pins, and
  needs F4SE and Address Library; another adds time-based and count-based auto options and needs F4SE, Robco Patcher, MCM;
  one is incompatible with any other mod editing `Interface\LockpickingMenu.SWF` (search snippets of
  https://www.nexusmods.com/fallout4/mods/45145 and neighbours; Deft Hands was not confirmed). Lesson: a single shared
  asset path (one SWF) means one replacer wins.
- **Starfield.** Mods are an auto-unlock SFSE plugin configured by INI that auto-unlocks using one digipick when you have
  the required perk (https://www.nexusmods.com/starfield/mods/5571), and a Console Command Runner mod that eases the
  minigame; the latter disables achievements and needs SFSE (search snippet). Note both keep the perk gate: the rules
  stay, the front end changes.
- **Cyberpunk 2077.** Auto-breach exists: Breach Takedown exposes an Auto Breach setting solving a configurable number of
  daemons, default 4 (https://www.nexusmods.com/cyberpunk2077/mods/24318, snippet). A gist adjusts the minigame through its
  TweakDB record `minigame_v2.DefaultMinigame` (https://Gist.github.com/devdave/047bc4baafa5df384eb3909ddfdd203a, snippet),
  so difficulty is a data record there. The hook is redscript `wrapMethod` (https://wiki.redmodding.org/redscript/language/intro/how-to-create-a-hook).
  Exact breach methods: not found.
- **Morrowind and OpenMW.** MWSE exposes a `lockPick` event with modifiable `chance`; `e.block = true` or returning false
  blocks vanilla behaviour, `e.claim` stops lower-priority handlers; read-only `picker`, `reference`, `tool`, `lockData`
  (https://mwse.github.io/MWSE/events/lockPick). That is an event-in, outcome-out hook with a claim rule. For OpenMW,
  "Oblivion-Style Lockpicking" (built for 0.49) and "Skyrim-style lockpicking for Morrowind" (0.50+, controller support
  added later) replace the minigame, and one logic file is a global Lua script `lockpicking_g.lua`
  (https://nexusmods.com/morrowind/mods/56355 and /58747, snippets). OpenMW's Lua `Activation` interface registers
  `onActivate(object, actor)` handlers per object or type (search snippet of
  https://sources.debian.org/src/openmw/0.49.0-1/files/data/scripts/omw/activationhandlers.lua; the file fetch 404'd).
  The Lua docs say a lock level can only be set from a global script (search snippet, openmw-improved-docs). A 2022 merge
  request "Lua API for Lockpick and Probe records" exists but its page was removed; contents unverified. Mods therefore
  intercept activation, run their own UI, and write the lock state from a global script.
- **KCD2.** Mods: a dial that helps hold a hotspot (Nexus 143), "The Master Lockpicker" (Nexus 157), "Easy Lockpicking";
  Theft skill already eases the minigame automatically; Warhorse announced official mod support via Steamworks (GamePro,
  https://www.gamepro.de/artikel/kingdom-come-deliverance-2-spannendste-mods,3427520.html). No documented hook found.
- **Pattern across all six:** (1) the rules (skill, perk, key, wear) live apart from the front end in good cases; (2) mods
  that replace the front end collide when the front end is one asset; (3) "auto" and "roll" variants are the most common
  mods, so they must be first class (we already have this); (4) the only documented clean hook with claim semantics is
  MWSE's event with priority.

## 2. Engine patterns for pluggable minigames

- **Unreal GAS.** Ability Tasks "perform asynchronous work during a Gameplay Ability's execution", steer flow through
  delegates in C++ or output pins in Blueprint, and games write their own for game-specific features
  (https://dev.epicgames.com/documentation/en-us/unreal-engine/gameplay-ability-system-for-unreal-engine). Fit: a minigame
  is "a task the rule waits on, with a typed result". The page does not mention client prediction.
- **Unreal Game Features (Lyra).** Plugins add components to actor classes through `UGameFeatureAction_AddComponents`;
  receivers must opt in by registering with the Game Framework Component Manager; Lyra's ShooterCore is the reference
  (https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/GameFeatures/UGameFeatureAction_AddComponents,
  https://dev.epicgames.com/documentation/unreal-engine/game-framework-component-manager-in-unreal-engine). Fit: the
  extensible thing declares an opt-in receiver; plugins add by data action. Common UI page fetch returned nothing: unverified.
- **Foundry VTT "Lock Picking" module.** Closest shipped analogue of our goal: six minigame types (Sweet Spot, Double
  Rotation, Tumbler Spin, Skill Check, Tension, Path Tracing) and "each lock can have its own dedicated minigame type or
  follow global default settings" (https://foundryvtt.com/packages/lock-picking). It lists no extension API.
  This validates "kind chosen per lock, with a global default".
- **Open-source minigames on GitHub (search only, code not read).** Unity: github.com/furkankambay/lockpicking (MIT,
  rigidbody, stale since 2021) and a GPL-3.0 Fallout 4 recreation whose difficulty is read through manager calls; Godot:
  thestefan "SkyLock". None was found with a pluggable interface (search results above), so we cannot cite file:line
  for a pluggable layer. Honest finding: no open-source RPG with a swappable challenge layer was found.
- **Unity, Godot generic patterns:** not researched to a source; see Not verified.

## 3. Bevy 0.20 idioms (docs.rs, bevy 0.20.1)

- `World::register_system` returns a `SystemId`; calling it twice registers two copies. `run_system_cached` identifies a
  system by its type and accepts only zero-sized system types (closures that capture and fn pointers are rejected), and
  stores the id in `CachedSystemId`; `run_system_with` runs a registered system by id with an input
  (https://docs.rs/bevy/latest/bevy/ecs/world/struct.World.html). Consequence: a registry keyed by a data string cannot
  use the cached form; it must keep `HashMap<KindId, SystemId<In<..>, Out>>` from `register_system`. `SystemId` is an
  entity-backed id tied to one `World` (https://docs.rs/bevy/latest/bevy/ecs/system/struct.SystemId.html).
- `World::add_observer` spawns a global observer on an event; first param `On`; panics on exclusive systems (same page).
  Fits start/result as events (`ChallengeStarted`, `ChallengeFinished`).
- `SubStates` exist only while a source state matches; created by `should_exist`, removed when `None`, and can be changed
  with `NextState` (https://docs.rs/bevy/latest/bevy/state/state/trait.SubStates.html). Fits a client-only modal
  `ChallengeUi` substate of in-game. Inference (mine, not a source claim): the host must not enter a modal state, because
  other players keep playing; the host holds a session entity and runs sims headless.
- Our wiki `docs/wiki/bevy/` has no page on one-shot systems or states (index lines 60-66 list five render, skinning,
  schedule and light pages); the above is from docs.rs only. `sf_action_bevy/src/input.rs` is the one framework file that
  uses `register_system` or `SystemId` per a grep; not read further.
- Mod-added kinds: Rust plugin registers `ChallengeKind` into the registry resource at startup (compile-time mods), or a
  data file names a built-in *family* and its parameters (hot-reloaded). Loading foreign code at runtime is out of reach
  (Lua is parked by the owner; WASM unresearched).

## 4. Determinism and co-op

- Seeded replay is the established way: the server issues a one-time seed, rules version and expiry, receives the input
  transcript with tick stamps and a hash, replays the same seeded logic and computes the result itself; flagged runs
  fail eligibility. Writer's hardest part was getting both sides to produce identical sequences
  (https://dev.to/gowtham_r_2002/dont-trust-the-score-building-server-authoritative-validation-for-a-prize-based-mobile-game-246i).
  This is exactly decision 9's design. The same search surfaced the weaker option for non-deterministic UI minigames:
  server-side minimum-duration checks, which a Roblox thread concedes cannot stop script automation
  (https://devforum.roblox.com/t/how-to-validate-client-sided-minigames/3912524). Unreal Server RPC `_Validate` and Mirror
  Command validation were named as the generic hook for rejecting client input (search summary, accelbyte.io, Mirror docs;
  not fetched).
- Implications for our seam: (a) every kind's sim must be a pure function of (session, inputs, kind params), integer or
  fixed-step, no wall clock, no float-order dependence across platforms; (b) a rules version is part of the session so a
  mod changing a kind invalidates stale sessions; (c) the client may predict and show the result at once, the host's
  result wins. GDC or dev talk on this: none found (Not verified).

## 5. Seam shapes

Common ground (all shapes): the *rules* (who may try, tool wear, noise, offence, outcome mapping) stay in crime rules; the
minigame produces only a challenge result; `Roll` stays as a kind and is the `auto` path.

### A. Open registry of challenge kinds, generic contract (recommended)

- Data: each lock, tool or preset names `challenge: "sweet_spot"` plus a parameter bag; presets can set a default and an
  `auto: roll` fallback. Kinds are records: `kind`, `family`, `params`, `input_schema`, `ui`.
- Contract: `ChallengeSession { kind, seed, rules_version, params, subject }` created by the host. Client sends
  `ChallengeInput { tick, axes: [i16; N], buttons: u8 }` (generic; a kind says what axes mean). Host runs
  `kind.simulate(&Session, &[Input]) -> ChallengeResult` where the result set is fixed by the rules: `Success`,
  `Fail { severity }`, `Abort`, `Jam(n)`; crime maps these to `LockOutcome`, pickpocket to `PickpocketOutcome`, traps to
  `TrapOutcome`. Result vocabulary is small and closed; kinds are open.
- Two halves per kind: **sim** (pure, host, registered as trait object or fn pointer, testable headless) and **view**
  (client only, a UI plugin keyed by the same id, may be a `SystemId` run on start). A kind without a view falls back to `auto`.
- Modders: add a data record to reuse a built-in family with new parameters (hot-reload, "one more by saving a file");
  new mechanics need a Rust plugin registering sim + view. Honest limit.
- Co-op: sim is a pure function, so replay works unchanged; session per object (`Busy`) as in the spec.
- Auto/accessibility: `auto` is a kind (`roll`), a per-player setting maps any kind to it; also "assist" parameters
  (wider window) are params, not code.
- Controller vs mouse: inputs are axes + buttons, so a stick and a mouse produce the same stream; the view maps devices.
- Reuse: pickpocket, trap disarm, hacking become kinds with a different subject and outcome map; one contract.
- Cost: more upfront (schema, versioning); a bad generic input schema is the main design risk.

### B. Closed enum plus parameterised built-ins (today's spec, extended)

`LockInteraction { Roll | SweetSpot | Tumbler | ... }`, each variant with data params. Simple, fully deterministic,
easy to test, nothing to register. But a mod cannot add a mechanic without editing the engine enum; every game's new
minigame is an engine change; pickpocket and hacking would add parallel enums. Fails "a modder adds one more".

### C. Event in, result out (MWSE / OpenMW style claim)

Engine emits `LockPickRequested`; a handler claims it, runs any UI, writes the result (MWSE `lockPick` with `block` and
`claim`; OpenMW `onActivate` handlers). Maximum freedom and the smallest engine surface. But under host authority the
host has nothing to re-simulate: either it trusts the client's claimed result (cheatable, in tension with decision 9) or
it only works solo. Priority and claim rules are needed so two mods do not collide, which is the Skyrim and Fallout failure
(single SWF). Usable as an escape hatch for solo or Classic, not as the main seam.

## 6. Recommendation

Choose **A**, with C's claim idea kept as a priority rule on which kind a lock resolves to (preset default, tool override,
lock override, mod override by priority), and `roll` shipped as the first kind so `auto` and Classic are the same path.

Why: it is the only one that satisfies both "a modder adds one" and "host re-simulates the input stream". The data-keyed
per-lock choice has a shipped precedent (Foundry module); seeded input-replay is the documented verification approach
(dev.to above) and is what decision 9 already specifies, so A generalises it rather than replacing it; the failure modes of
mods in Skyrim and Fallout come from one shared menu asset and exclusive replacement, which a registry plus per-lock choice
avoids; Starfield and Fallout mods keep the rules and change only the front end, which is the split A formalises.

Build order, smallest first: rename `PickSession` and `PickInput` to the generic contract only when a second consumer
(pickpocket) is built; until then keep decision 9's types but key the registry by id and make the outcome set closed.
That keeps this "the smallest piece" per CONTRIBUTING.

Main risk: the generic input schema. If `axes` and `buttons` do not fit a later kind (a hacking grid wants discrete
selections, a tumbler wants timing on several inputs), kinds will smuggle state in `params` or the schema changes after
mods exist. Mitigate with `rules_version` in the session and a small "kind needs a Rust plugin" honesty: data-only mods
cover parameter variations of built-in families only.

## Not verified

- Skyrim `LockpickingMenu` internals (SWF, Scaleform, SKSE menu hooks): Nexus pages returned 403; only search snippets.
- Fallout 4 Deft Hands and the KCD2 hooks; Cyberpunk breach method names; Starfield internal hooks.
- OpenMW Lua UI and Lockable API detail; the "Lua API for Lockpick and Probe records" MR.
- Unreal Common UI activatable widgets (page fetch empty); Unity and Godot generic minigame patterns; any open-source
  pluggable challenge layer with file:line (none found); any GDC talk on minigame authority.
- Whether WASM or Lua could carry mod sims deterministically (not researched; Lua parked by the owner).

## Sources

- https://github.com/ (none opened); local: `superfargoth/docs/specs/crime-locks.md` lines 3-4, 125-144, 173-177, 223-233
- https://mwse.github.io/MWSE/events/lockPick
- https://foundryvtt.com/packages/lock-picking
- https://dev.to/gowtham_r_2002/dont-trust-the-score-building-server-authoritative-validation-for-a-prize-based-mobile-game-246i
- https://devforum.roblox.com/t/how-to-validate-client-sided-minigames/3912524
- https://docs.rs/bevy/latest/bevy/ecs/world/struct.World.html
- https://docs.rs/bevy/latest/bevy/ecs/system/struct.SystemId.html
- https://docs.rs/bevy/latest/bevy/state/state/trait.SubStates.html
- https://dev.epicgames.com/documentation/en-us/unreal-engine/gameplay-ability-system-for-unreal-engine
- https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/GameFeatures/UGameFeatureAction_AddComponents
- https://www.nexusmods.com/skyrimspecialedition/mods/172898 , /108832 , /117184 ; https://steamcommunity.com/sharedfiles/filedetails/?id=16765
- https://www.nexusmods.com/fallout4/mods/45145 ; https://www.nexusmods.com/starfield/mods/5571
- https://www.nexusmods.com/cyberpunk2077/mods/24318 ; https://wiki.redmodding.org/redscript/language/intro/how-to-create-a-hook
- https://nexusmods.com/morrowind/mods/56355 , /58747 ; https://www.gamepro.de/artikel/kingdom-come-deliverance-2-spannendste-mods,3427520.html
