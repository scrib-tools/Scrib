# Combat hit feel (C29): hit-stop, shake, first-person kick, sound, VFX and rumble as data

Status: spec 2026-12-01 (loop-combat, C29-S). Build row: C29 in the [combat roadmap](../../../docs/roadmaps/combat.md). Parent spec:
[combat.md](combat.md) "The per-tick pipeline" step 8 (Apply). Morrowind mapping: [combat-adapter.md](../../../bevyrrowind/docs/specs/combat-adapter.md)
"Hit feel (C29)".

## Goal

Every landed hit reads at once in both views: the two bodies freeze for a beat that grows with the weapon's weight and the
hit's tier, the camera shakes, a first-person attacker feels the blade bite (a small view kick), the right sound plays for
what was struck (armour, flesh, a shield), and a gamepad rumbles. All of it is one lookup per hit in a content table keyed by
`(weapon class, tier, material)`. The hit-stop half is gameplay timing (it already freezes the action clock on both sides,
combat.md "Hit-stop"); everything else is presentation and never feeds gameplay.

## What exists (V = read in code 2026-12-01)

- Hit-stop (V): `sf_combat::HitStop` (`hitstop.rs`), clock rate 0 for `hold` then `1 - (1 - u)^2` over `ease`, both sides;
  started in `step.rs:421-422` from the hit row's `stop` (`HitDef.stop`, default the sheet's `defaults.hit_stop.hold` 0.06 s (before C29),
  `ease` 0.10 s, `sheet.rs:176-199`). Owner-confirmed on the light chain (CB-1, combat.md "Owner checks").
- Presentation event (V): `sf_combat_bevy::HitLanded { attacker, defender, hit, point, kind, tier, side, guard }`
  (`lib.rs:126-140`), written in `CombatSystems::Apply`. No reader plays a sound, a shake or a VFX for it today.
- Camera shake (V): `sf_camera::comfort` trauma shake (trauma decays linearly, shake = trauma² x smooth noise, rotation
  only, scaled by the comfort switch) fed by `sf_camera_bevy::CameraShake { trauma }` messages (camera.md "Comfort"); no
  combat writer yet. The defender's flinch kick (Source `ViewPunch`) is specced in camera.md "Hit reactions", not built.
- Sound (V): `sf_audio_bevy::PlaySound { cue: RecordId, at: SoundAt }` plays any sound record once, any caller.
- VFX (V): no hit-effect player exists (`sf_effects` is magic effects). Rumble: nothing yet.

## Canonical technique and sources

- **Hit-stop (hitlag) on both sides, scaled by the hit's weight** is the fighting-game standard: Smash Bros freezes attacker
  and victim for `floor(d x 0.65 + 6)` frames in Ultimate (Brawl/Smash 4: `d x 0.385 + 5`; `d` = damage), times a per-move
  multiplier since Brawl, capped at 30 frames (0.5 s); a shielded hit with a multiplier above 1 is scaled by 0.8 (Smash 4
  1.1.0); particle effects keep running through it (ssbwiki "Hitlag", raw wikitext read 2026-12-01). Avowed (Obsidian, 2025)
  tunes hit-stop per animation and each weapon by hand (its senior combat designer "has taken a week for a weapon"); a weapon below the enemy's tier "boinks off", with
  "the animations and VFX reflect[ing] that" (PC Gamer, interview with Obsidian VFX lead Ash Kumar, read 2026-12-01).
- **Camera shake = trauma model**: trauma 0..1 added per event, decays linearly, shake = trauma^2 x continuous noise, capped
  angle; the transform change is render-only (Bevy 0.20 `examples/camera/2d_screen_shake.rs`, after Eiserloh's GDC 2016
  talk "Juicing Your Cameras With Math"; decay 0.5/s, exponent 2, 0.4 trauma per event in the example). Ours is built
  rotation-only (comfort).
- **Sound by what was struck**: Morrowind/OpenMW plays the armour class of one randomly picked armour slot of the struck
  actor (`Light|Medium|Heavy Armor Hit`, else `Hand To Hand Hit`), then `Health Damage` and a blood effect at the hit point
  when health damage remains; a blocked hit plays the shield's armour class (OpenMW `files/data-mw/scripts/omw/combat/local.lua`
  20-47 and 100-122, `apps/openmw/mwmechanics/combat.cpp` blocker sound, @ `388d36c`).
- **Rumble**: Bevy 0.20 native `GamepadRumbleRequest::Add { gamepad, duration, intensity: GamepadRumbleIntensity { strong,
  weak } }` (`bevy_input-0.20.1/src/gamepad.rs:1696-1790`); simultaneous rumbles add up.

## Reuse check

1. **Bevy**: the trauma shake is the Bevy example's model (already ported into `sf_camera`); rumble is
   `GamepadRumbleRequest`; sound goes through our `sf_audio_bevy` on Bevy audio. No hit-feel or hit-stop feature in Bevy.
2. **Crates**: `bevy_trauma_shake` is 2D-only (docs.rs 0.6, Bevy 0.17); `bevy_camera_shake` supports 3D but its table stops at
   Bevy 0.15 (docs.rs 6.0.0). Neither adds a table or hit-stop; our shake already exists. Nothing to adopt.
3. **Own**: the lookup table (a few dozen rows, Bevy-free in `sf_combat`) and the cue writer (thin, `sf_combat_bevy`).

## Industry comparison

| | Smash (ssbwiki) | Avowed (PC Gamer) | OpenMW/Morrowind | Ours |
|---|---|---|---|---|
| Hit-stop | both sides, by damage, per-move multiplier, cap 0.5 s | per weapon, hand-tuned | none | both sides, by class weight x tier, row override, cap |
| Guarded | x0.8 above-1 multipliers | weak weapon "boinks off" | shield sound | `guarded` scale + guard material |
| Sound | per move | per weapon | armour class of a random slot, `Health Damage` | `(class, tier, material)` tag -> adapter cue |
| Shake / kick | n/a | U | none | trauma per view; 1P attacker kick |
| VFX | particles run through hitlag | "VFX reflect" the hit | blood at hit point | tag; player not built (Proposed next) |

## Data model

`sf_combat::HitFeelTable` (Bevy-free, serde RON, content-loaded like sheets): rows `HitFeelRow { class, tier, material }`
-> `HitFeel`, each key a `TagId` or `*`. **Lookup order** (first match wins): `(class, tier, material)`, `(class, tier, *)`,
`(*, tier, material)`, `(*, tier, *)`, then the built-in default row of the tier. Tiers: `combat.md` "Poise" (`Additive`,
`Small`, `Medium`, `Large`). Inputs:

- **class**: a weight class tag (`light`, `medium`, `heavy`, `unarmed`), not a weapon id. Per weapon, so it comes from the
  rules (the framework never reads stats, combat.md "The rules seam"): `Outcome.feel: Option<TagId>` from `resolve_contact`
  (the adapter fills it from the equipped weapon's record), else the attacker sheet's `defaults.feel` (new `Defaults` field,
  default `"medium"`). Rules are host-authoritative and deterministic, so the gameplay half stays identical on every peer.
- **tier**: the reaction tier the Outcome picked (guarded = `Additive`); `Additive` reads the `Small` values, `Knockdown` and `Death` the `Large` ones. The compiled `HitRow.stop` becomes `Option` (today the compile fills the sheet default, `sheet.rs:593`), so only an authored `stop` overrides the table.
- **material**: presentation only. A `HitMaterial(TagId)` component on the defender's entity (shell side, never in `Fighter`,
  never saved; default `"flesh"`); a guarded hit uses the guard item's material when the adapter sets one (`GuardFeel`).

`HitFeel` fields:

| Field | Half | Meaning |
|---|---|---|
| `stop_s` | gameplay | hit-stop hold, both sides (the row's `stop` overrides; the tier/class value replaces today's flat default) |
| `trauma_attacker` / `trauma_defender` | presentation | trauma added to that character's player camera (`CameraShake`) |
| `kick_deg`, `kick_s` | presentation | first-person attacker only: pitch-up view kick and its return time |
| `sound` | presentation | sound tag; the adapter resolves `(sound tag, material)` to a sound record |
| `vfx` | presentation | effect tag at the hit point (no player yet) |
| `rumble` | presentation | `(strong, weak, s)` for the player's gamepad, attacker or defender |

**Gameplay half (net-ready)**: `stop_s` depends on the attacker's class and the tier only, never on `material` (a
presentation component). `stop = row.stop.unwrap_or(table.stop(class, tier)) x (guarded ? .guarded_scale : 1)`, clamped to
`.stop_max_s`, in `step.rs` where `HitStop::new` runs: integer ticks, identical on every peer. A sheet row's explicit `stop`
still wins (authored moves keep their beat).

**Presentation half**: `sf_combat_bevy` reads the frame's `HitLanded`, looks up the row and writes `HitFeelCue { attacker,
defender, point, feel: HitFeel, material }`; readers: the player camera (`CameraShake { trauma }` for the player as attacker or
defender; in first person the attacker's kick, a new deterministic `kick` on the shake path, after the look, never into
`Command.view`, camera.md "Hit reactions"), audio (adapter: `PlaySound`), rumble (`GamepadRumbleRequest::Add` for the
player's gamepad). A `HitFeelSettings { enabled }` resource gates the whole presentation half (the C-G toggle and the test
below). Hit-stop never freezes the cues (Smash: effects run through hitlag).

## Tunables

`.` = `combat.feel.`; `stop` values `Net::Gameplay`, the rest `Net::Presentation`; all `Guess` unless a source is named.

| Tunable | Unit | Range | Default | Source |
|---|---|---|---|---|
| `.stop.small` / `.medium` / `.large` (class `medium`) | s | 0-0.3 | 0.045 / 0.06 / 0.09 | medium = today's owner-confirmed 0.06 (CB-1); spread Guess, Smash: grows with damage |
| `.weight.light` / `.heavy` / `.unarmed` | x | 0.5-2 | 0.8 / 1.3 / 0.7 | Guess (Avowed per-weapon tuning) |
| `.guarded_scale` | x | 0-1 | 0.8 | Reference: Smash 4 1.1.0 shield x0.8 |
| `.stop_max_s` | s | 0-0.5 | 0.15 | Smash cap 0.5 s is fighting-game scale; ours Guess |
| `.trauma.small` / `.medium` / `.large` (attacker) | 0-1 | 0-1 | 0.16 / 0.18 / 0.30 | Bevy example adds 0.4 per event; Guess. Peak = trauma² x 2 deg yaw and pitch, 3 deg roll: 0.051 / 0.065 / 0.18 deg (small was 0.10, 0.02 deg, under a pixel, until 2026-12-24). Kick and rumble of a tier scale with it |
| `.trauma.defender_scale` | x | 0-3 | 1.5 | Guess (being hit reads stronger) |
| `.kick.deg` / `.kick.s` (1P attacker, Medium; tier scales as trauma) | deg; s | 0-5; 0-0.5 | 1.2 / 0.12 | Guess |
| `.rumble.strong` / `.weak` / `.s` (Medium) | 0-1; s | 0-1; 0-0.5 | 0.4 / 0.25 / 0.12 | Guess |

The table's rows multiply these defaults (`HitFeel` = tier defaults x class weight for `stop_s`); content rows override any
field. 19 values (with the `.enabled` switch): 16 Guess, one Owner, one Reference, one Industry.

## Tests (C29 build)

- Exact lookup: each fallback level hit by a synthetic table (exact, class wildcard, material wildcard, both, built-in).
- Exact stop: row `stop` wins; otherwise tier x weight x guarded scale, clamped, in ticks (`HitStop::new`).
- Presentation never feeds gameplay: one headless fight (scripted inputs, `level-sparring`-like duel) run with
  `HitFeelSettings { enabled: true }` and `false`: identical `FightState`, vitals and event order every tick; cues only in the
  first run.
- Cue routing exact: the player as attacker gets `trauma_attacker` (+ `kick` only in first person), as defender
  `trauma_attacker x defender_scale`; an NPC-vs-NPC hit writes no camera message; rumble only with a gamepad.

## Owner check

Rides CB-1r (`level-sparring`, C-G): a hit-feel on/off key (one line, a confirmation on press), questions asked in third and
first person: does a landed hit freeze for a readable beat without feeling sticky; does a heavy hit feel heavier than a
light one; does the camera shake support the hit without blurring the target.

## Open

- VFX tags play since CHAIN-2b slice 4 ([particles](particles.md) "Who asks"). Rows are `sf.combat.hit_feel` records; one without a `tier`
  counts for all, field by field under the rows that name one.
- Morrowind's blood type per creature: built 2026-12-22, a struck material of its own (`combat-adapter.md` "Material").

## As built (C29, 2026-12-01)

- `sf_combat::feel` (`feel.rs`): `HitFeelTable` (RON `HitFeelDef { tuning, rows }`, lives in `Movesets::feel`), the lookup
  above, `hit_stop(row_stop, class, tier, guarded)`; every value a `combat.feel.*` `Def` (`ENABLED` too). `HitRow.stop` is
  `Option`; `HitStopDef` keeps only `ease` (the dead `hold` was removed from every sheet); `Defaults.feel` (default
  `"medium"`); `Outcome.feel`; `CombatEvent::HitLanded.feel`. A material row may not set `stop_s` (compile error).
- `sf_combat_bevy::feel`: `HitFeelSettings`, `HitMaterial { body: Vec, guard }` (one component instead of a separate
  `GuardFeel`; C29m: one material per covered part, one picked per hit by `sf_combat::roll` over (tick, attacker, hit row,
  defender)),
  `HitFeelCue`; trauma and kick go per camera through `PlayerCamera::add_trauma` / `add_kick` (not the global
  `CameraShake`, so an NPC-vs-NPC hit touches no camera); the kick only for a first-person attacker; rumble
  (`GamepadRumbleRequest::Add`) on every connected gamepad when a player camera follows either side.
- `sf_camera::ViewKick` (`(1 - u)^2` return, a weaker kick never cuts a stronger one, muted by the shake switch), composed
  after the shake in first person only. Tests: the four above (`feel.rs` units, `combat.rs`
  `unauthored_stop_comes_from_the_hit_feel_table_by_weight_class`, `sf_combat_bevy` `hit_feel_on_or_off_never_changes_the_fight`
  and `hit_feel_cues_route_to_the_player_camera_and_gamepad`), plus `sf_camera` `view_kick_returns_on_its_curve...`.
- Not yet: the Morrowind half (weight class from the weapon record, `HitMaterial` from armour, cue -> `PlaySound`) is row
  C29m; the game sheet authors every row's `stop`, so its owner-confirmed beats are unchanged.

## Sounds (2026-12-24)

Owner: a player must know when a blow hit. Layers, as shipped audio middleware does an impact (the surface, the weapon):

- **Struck**: `sound` of a `sf.combat.hit_feel` row is a list of cues, all played on the struck body (`HitFeelTable::sound_names`).
- **Weapon**: `sf.combat.weapon_sound` (`sf_combat/src/sounds.rs`), a row per word the host has for a weapon: `swing`, and `hit` on top of
  what was struck. A field left out is the row's without a weapon.
- **Swing**: `SwingCue` (`sf_combat_bevy/src/sounds.rs`), one per blade, `combat.sound.swing.lead_s` before it can hit, landing or not. A miss
  is the swing alone. A shot has no `SwingCue` (its clip sounds).
- **Repeats differ**: `sf.audio.cue` (`sf_audio/src/cue_records.rs`): sounds, a range of pitch and of volume.

`combat.sound.enabled`, `combat.sound.swing.enabled` (both on). The game: `mw_player_bevy/src/blow_sounds.rs`, rows in
`base/records/{hit_feel,blow_sounds}.ron`; a guarded blow plays the row of the weapon it met, bare hands `guard`, never the wound. Ranges and
the choice of sounds are Guesses, not heard yet.

- **Wall**: `sf.combat.surface_sound`, a row per surface name, `default` for the rest; once a swing, on whoever swung
  (`mw_player_bevy/src/surface_fx.rs`). A breakable sounds by its own material instead (`mw_audio_bevy/src/impacts.rs`).

**Seen** (2026-12-24): the bursts of blows are on, `fx.hits.enabled` ([particles](particles.md)).

## Flinch (BG-195, 2026-12-24)

A light hit that poise holds against had no answer on the body. It now has one, behind `combat.flinch.enabled` (on since 2026-12-24,
owner: a player must know when a blow hit). How it looks was decided by the agents, owner to confirm.

- **When:** `Tier::Additive` and unguarded, on player and NPC alike. A guard has its own answer. A second blow goes on from what shows.
- **What:** an additive pose over whatever plays, upper body only, by the side the blow came from. It is no move: the swing, its clock and
  hit window, the feet and the root never know of it. The content's graph names the clip; a graph without the parameters shows none.
- **How much:** `combat.flinch.in_s` 0.05, `out_s` 0.25, `strength` 1, `swing_share` 0.4 (in an own swing the drawn blade leaves the one
  that hits, so less of it), `view_deg` 1.5. All `Guess`.
- **First person:** the arms' graph has the same poses; the view tilts away from the blow for its frame, scaled by the shake setting.
  Neither the look, the command's view nor `CameraPose::aim` (bows aim along it) has the tilt.
- **Cost:** nothing runs without a struck body; four additive nodes at weight 0 in the graph otherwise (not measured).
- **Creatures** move with and without the tint seam: refused there (nobody provides for them), the fallback is the same kick
  (`a_struck_creature_moves_with_and_without_the_tint_seam`).
- **Open:** creatures only get the `HitReact` kick, a clip later; where a physics reaction runs too, two layers show.
