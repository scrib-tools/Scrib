# Combat: difficulty and assists (C28)

Status: spec 2026-12-01 (C28-S, combat loop). Decision 16 of `docs/roadmaps/combat.md` is the brief; this file only says
how it is built. Research: `docs/research/gameplay-2026-11-30/combat-review.md` (rows "Difficulty / assist settings" and
"Accessibility inputs", sources there; never redone here).

## Goal

The player picks how hard fights are and can change it at any time, mid-fight included, with assists that make the
reading and timing parts easier without turning the fight off:
- **Difficulty profile** (Doom shape, decision 16): how many enemies attack at once (token counts), how well they fight
  (skill), how long their windups are, how much damage goes each way. No rubber-banding: a profile is fixed numbers that
  never react to how the player is doing. Enemy health is the last lever: no shipped profile scales it.
- **Assists** (Stellar Blade Action Assist, Lies of P tiers): slower enemy windups, wider parry and perfect-dodge
  windows, a longer input buffer. Each is a toggle; their strengths are tunables.
- **Classic** keeps Morrowind's difficulty slider (damage scale only), through the same two damage scales.

Non-goals: aim assist (decision 16 doesn't list it; soft aim has its own tunables, `aim.rs`), auto-guard, a health scale
in the shipped profiles, per-enemy-type rows (content can add them later as more profiles, not as code).

## Model

### Profile (host-wide, `DifficultyRow`)

One row is active for the whole world (host state in co-op: every player fights the same enemies).

| Field | Meaning | Applied by |
|---|---|---|
| `id` | `"story"`, `"normal"`, `"hard"`, or a content id | settings choice |
| `tokens: (melee, ranged, charged)` | offsets (i8) added to the `combat.npc.tokens.*` counts (the Normal counts), floored at 0 | `TokenTuning` caps (C6a pools) |
| `skill_scale` | × the table's skill, clamped 0..1 (`npc_react::effective_skill`) | C6c reactions, C6b picks |
| `startup_rate` | ≤ 1: the action clock rate of an NPC move inside its startup ticks (start to first hit) | C6e glue (`ActionClock.rate`, × hit-stop's) |
| `damage_to_player` | × health damage a player character takes from a non-player | the combat step, after `resolve_contact` |
| `damage_by_player` | × health damage a player character deals to a non-player | the combat step |

Player-vs-player and NPC-vs-NPC damage is never scaled. Stamina and poise damage are not scaled (the windows they feed
stay symmetric; HP-like pools are "HP last").

Shipped table (framework default, `sf_combat/data/difficulty.ron`, data not code; content replaces or adds rows through
`sf_records` like a `Moveset`). All Guess (no shipped game's numbers were sourced: combat-review.md "Not covered"):

| id | tokens | skill_scale | startup_rate | damage_to_player | damage_by_player |
|---|---|---|---|---|---|
| story | (-1, -1, 0) → 1/1/1 | 0.5 | 0.85 | 0.5 | 1.5 |
| normal (default) | (0, 0, 0) → 2/2/1 | 1.0 | 1.0 | 1.0 | 1.0 |
| hard | (+1, +1, +1) → 3/3/2 | 1.25 | 1.0 | 1.5 | 1.0 |

A game puts its own file at the same path (`framework/combat/difficulty.ron`), read through the VFS before the options rows are built.

Default `normal`: the full-challenge setting is the default (research recommendation, decision 16).

### Assists (per player, `Assists`)

Each player character carries its own toggles (co-op: one player's assists never change another's fight).

| Toggle | Effect | Strength tunable |
|---|---|---|
| `slow_windups` | an NPC move whose token target (C6a) is this player runs its startup at `min(profile.startup_rate, assist.windup_rate)` | `combat.assist.windup_rate` (ratio, 0.5-1, Guess 0.7) |
| `wide_parry` | this player's guard: `parry_ticks × assist.parry_scale` (rounded, the item's window stays the base, decision 3) | `combat.assist.parry_scale` (ratio, 1-3, Guess 1.5) |
| `wide_dodge` | this player's perfect-dodge window (C26) × `assist.perfect_dodge_scale` | `combat.assist.perfect_dodge_scale` (ratio, 1-3, Guess 1.5) |
| `early_buffer` | a press up to `assist.buffer_early_s` before an `accept(class)` window opens is latched when it opens (default model: earlier presses are dropped, action.md "two-stage buffer"); `combat.assist.early_buffer.enabled` (off) gives it to every player whatever the option says, for test scenes | `combat.assist.buffer_early_s` (s, 0-0.3, Guess 0.15) |

The windup slow is keyed on the move's target, known at its press (the token request names it), so it is deterministic
and the same on every peer. Parry and perfect-dodge widening only exist once C2d / C26 are built (gated); C28 provides
the functions they call.

### Changing at any time

- Profile and assists are read every fixed tick from their resources/components; nothing is cached in fight state.
- A switch changes no state but the numbers: token holders over a lowered cap keep their holds until their normal
  release (no revocation; new grants obey the new cap); a running windup changes speed from the next tick; a parry or
  latch window already open keeps the length it opened with.
- Stored in the player's settings profile (`UiSettingsStore`, saved by `sf_ui_bevy`), not in the save game: no save
  format change, and a save loads at whatever the player currently picked.

### Classic

`mw_combat`'s classic profile maps Morrowind's slider to `damage_to_player` / `damage_by_player` with OpenMW's
`scaleDamage` (`apps/openmw/mwmechanics/difficultyscaling.cpp` 10-37, `fDifficultyMult`; combat-adapter.md "Difficulty"):
the slider is a damage scale each way, which is exactly the two fields. Other fields stay at `normal`.

## Settings (options screen)

Data only, no screen code: `ui.setting` records on a "Gameplay" page (menus.md §4 "Settings v2"; `sf_ui_screens::options` builds
rows from them): `sf.combat_difficulty` (choice over the table's ids, default `normal`), `sf.combat_assist_slow_windups`,
`sf.combat_assist_wide_parry`, `sf.combat_assist_wide_dodge` (`visible_if` C26 built: left out until then),
`sf.combat_assist_early_buffer` (toggles, default off). A bridge in `sf_combat_bevy` (like `sf_audio_bevy::settings`)
turns store changes into the `CombatDifficulty` resource and the player's `Assists` the same frame.

## Interfaces

`sf_combat::difficulty` (Bevy-free):
- `DifficultyRow { id, tokens: (i8, i8, i8), skill_scale, startup_rate, damage_to_player, damage_by_player }`,
  `DifficultyTable { default, rows }` (`from_ron`, `builtin()` = the shipped file, `row(id)` falling back to `default`).
- `Assists { slow_windups, wide_parry, wide_dodge, early_buffer }` (serde, Copy), `AssistTuning` (tunables above).
- `token_caps(&DifficultyRow, &TokenTuning) -> TokenTuning`; `skill(table_skill, &DifficultyRow, &ReactTuning) -> f32`;
  `startup_rate(&DifficultyRow, target: Option<Assists>, &AssistTuning) -> u16` (thousandths, `RATE_ONE` = 1000);
  `damage_scale(&DifficultyRow, attacker_player, defender_player) -> f32`; `parry_ticks(base, Assists, &AssistTuning)`;
  `perfect_dodge_ticks(base, ..)`; `buffer_early_ticks(Assists, &AssistTuning) -> u8`.

Callers: the combat step multiplies the outcome's health damage by `damage_scale` after `resolve_contact` (every rules
impl gets it, classic included); `sf_action` gains `ActionParams.accept_early_ticks` (0 = today's model) and a per-class
last-press tick in `#[serde(skip)]` memory (a few ticks of input: not saved, no save-format change); C6e feeds caps, skill
and the startup rate; C2d / C26 call the window functions.

## Tests

Exact (`sf_combat`, Bevy-free):
- Each shipped profile's values; `token_caps` = 1/1/1, 2/2/1, 3/3/2 at default tunables, floored at 0 for a large negative
  offset; `skill` clamps (`hard` × 0.8 = 1.0); unknown id falls back to the default row.
- `damage_scale`: player ← NPC = `damage_to_player`, player → NPC = `damage_by_player`, PvP and NPC-NPC = 1.
- `startup_rate`: no assists = profile rate; `slow_windups` = `min(profile, windup_rate)`; `story` + assist = 700.
- `parry_ticks(8, wide)` = 12; `buffer_early_ticks` = 9 with the toggle (0.15 s), 0 without.
- **Switch mid-fight**: a `TokenBook` with two melee holders, switch `normal → story` (cap 1): both keep their holds, a
  third request is denied, after one release the next request is still denied (1 held = cap), after both releases one is
  granted. Nothing else in the book changed.
- `sf_action` (C28b): a press 6 ticks before `accept` opens is dropped at 0, latched at 9 early ticks; serde of the state
  unchanged (`sf_save_bevy` goldens pass).

## Reuse check

Bevy 0.20: no difficulty or assist layer (settings storage is ours, `sf_ui`). Crates: none that does gameplay difficulty;
it is data plus five functions. OpenMW: the classic slider formula (`difficultyscaling.cpp`, cited above). So: our own
module in `sf_combat`, its data in RON.

## Industry comparison

| Technique | Industry | Ours |
|---|---|---|
| Fewer simultaneous attackers on easy | Doom 2016: token counts per difficulty [V GDC, combat-npc.md] | match (token offsets) |
| Difficulty changeable during play | Stellar Blade [S: pushsquare]; Lies of P added tiers after launch [R: gamesradar, pcgamer] | match (settings, read per tick) |
| Slower enemy windups as an assist | Stellar Blade Action Assist slows enemies before attacks [R: samurai-gamers] | match (`slow_windups`, NPC startup only) |
| Wider timing windows | KCD2 window widens with skill [R: KCD wiki]; Sekiro-style generous deflect [R: superjump/gamesradar] | match (`wide_parry`, `wide_dodge`) |
| No difficulty | Elden Ring, Sekiro [S: mein-mmo poll]; ER assisted first boss only [S: thefpsreview] | the default (`normal`) is the full challenge |
| Rubber-banding | avoided by Doom's fixed rows (decision 16) | none |

Gaps: no sourced numbers for any shipped game's profile values (all Guess, calibrated in play); an "input buffer"
assist is ours (Stellar Blade's 0.5 s press-to-skill note in the research is about feel, not an assist).

## Build plan

- **C28a** `sf_combat::difficulty`: rows, table + shipped RON, assists, the five functions, tunables
  `combat.assist.*`. Tests above (all but `sf_action`).
- **C28b** callers that exist now: damage scale in the combat step; `sf_action` early buffer (`accept_early_ticks`,
  serde-skip memory). Tests: damage exact per pair; buffer latch at 0 / 9; `sf_save_bevy` passes.
- **C28c** settings: `ui.setting` records + the `sf_combat_bevy` bridge into `CombatDifficulty` and the player's
  `Assists`. Test: a store change gives the resource and component the same frame (headless app).
- C6e, C2d, C26 call the rest when they land (their rows, not C28's).

## As built (C28a, 2026-12-01)

- `sf_combat::difficulty`: `DifficultyRow` (unset fields neutral), `DifficultyTable::{from_ron, builtin, row}` (`from_ron` refuses
  a missing default row, non-finite or negative scales, `startup_rate` outside `(0, 1]`; errors as text), shipped
  `sf_combat/data/difficulty.ron`, `Assists`, `AssistTuning` (`combat.assist.*`), and the seven functions. A lowered cap shows
  in the pool's `cap` only: holders are kept (`tokens::step` already reads caps per tick). Tests: `difficulty_tests.rs`.

## As built (C28b, 2026-12-01)

- `CombatCtx.difficulty: Option<&DifficultyRow>` and `Unit.player`; `step::scale_by_difficulty` multiplies the outcome's
  `defender.health` and its damage packet (so the hit event reports what was dealt) right after `resolve_contact`. Bevy:
  `CombatData.difficulty` (`None` until the C28c bridge sets it), player = `Has<PlayerControls>` (local players; a remote
  player gets the same marker when co-op lands). The early buffer is its own slice, C28b2. Test: `tests/combat.rs`
  `difficulty_scales_damage_between_players_and_npcs_only`.

## As built (C28b2, 2026-12-01)

- `CharacterParams.accept_early_ticks` (0 = the two-stage model as is; the C28c bridge sets it from `buffer_early_ticks`).
  A press while its `accept` is shut records its tick in `InputBuffer.early` (`#[serde(skip)]`, per class); on a tick whose
  `accept` holds that class, a record at most that many ticks old latches, older ones are forgotten; before the hold pass,
  so an early Guard still needs holding. Starting a move clears it. Test: `sf_action` `tests.rs`
  `early_buffer_latches_a_press_just_before_accept_only_when_on` (6 early: dropped at 0, fired at 9; 10 early: dropped).

## As built (slower windups, 2026-12-25)

`sf_combat::step` `windup_rate` runs a non-player's swing at `startup_rate` from its start to its first hit row, through `ActionClock.rate`
(as the hit stop does; the lower of the two holds), so its motion and lunge slow down with it. The target is `Unit.foe`, the AI's
(`NpcBrain.target`); the assists are the player's `CombatAssists`, the strengths `CombatData.assist` (live from `combat.assist.*`). A move
without a hit row (a bow's draw) keeps its speed. Still without effect: `wide_parry` (no parry is built).

## As built (C28c, 2026-12-01)

- `sf_combat_bevy::settings`: `records(table)` = `ui.setting` TOML on page `gameplay` (`sf.combat_difficulty`, a choice over
  the table's ids, default its default; `sf.combat_assist_{slow_windups,wide_parry,early_buffer}`, off; wide dodge waits for
  C26), source `sf` so values sit in `[settings.sf]`. `CombatSettingsPlugin` (added by `mw_player_bevy::combat`) extends the
  registry and `SettingsStore::add_settings` in `cleanup`; `difficulty_from_settings` (PostUpdate, on a store or table change
  or a new player) sets `CombatData.difficulty`, each `PlayerControls` entity's `CombatAssists` and its
  `CharacterParams.accept_early_ticks`. `CombatDifficulty { table, assist }` holds the table and the tunables' defaults (no
  live tunables bridge yet). Labels `set-combat-*` have no Fluent strings yet (they read as the id): `docs/bugs.md`.
  Tests: `tests_settings.rs` (rows, same-frame change, saved profile values on the first frame).
