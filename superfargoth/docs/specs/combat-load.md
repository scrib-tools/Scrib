# Combat load (C27): the roll by equipment load

Status: spec 2026-12-01 (loop-combat, C27-S), reviewed 2026-12-01 (C27-R: claims checked against the code, vanilla
weights from UESP); next the build rows C27a (framework), C27b (game), C27c (owner check).
Build row: C27 in the [combat roadmap](../../../docs/roadmaps/combat.md). Parent spec: [combat.md](combat.md) "Moveset
sheet" (move entry) and "Poise" (the armour it trades against). Morrowind mapping:
[combat-adapter.md](../../../bevyrrowind/docs/specs/combat-adapter.md) "Roll by load (C27)".

## Goal

What a fighter wears changes how it dodges. Light gear rolls far and recovers fast; heavier gear rolls shorter and
recovers later; past the cap it gets the fat roll (owner, BG-169: no armour forbids the roll). So heavy armour's poise (C3a: it shrugs off light
hits) has a price in the fight, and a player picks a trade-off rather than "always the heaviest". It applies to every
fighter alike (player, NPCs, a remote player), in both views (one dodge `MoveSpec`, combat.md "Views").

## What exists (V = read in code 2026-12-01)

- One roll per sheet (V): the 1H sword sheet's `roll` (`mw_combat/data/movesets/sword_1h.ron` 117-132: rate 1.6,
  `root_scale` 0.75, i-frames 0.02-0.40 s, cost 12, `Cancel(Dodge)` at 0.58 s) and `backstep` (`still: true`, rank 20).
- Move choice (V): a sheet move compiles to an `sf_action::MoveRule` whose `Entry` predicates all must pass
  (`sf_action/src/rule.rs` `Entry`; checked in `step.rs` `entry()` ~330-375, each failure a `Refused` reason); rules
  are tried by category, then highest rank (`rule.rs` 661). `still` (C2c) is the precedent for a sheet-authored
  predicate (`sf_combat/src/sheet.rs` 190 `MoveDef.still` -> 837 `Entry { still, .. }`).
- Per-character inputs to the step (V): the shell writes components before `ActionSystems::Step` (`ActionGate`,
  `LockAim`, `PhysicsHandBack` in `sf_action_bevy/src/lib.rs` 160-175) that become `Sense` fields.
- No load anywhere in `sf_combat` or `sf_action` (V, grep). Saves store `sf_action::ActionState` (V:
  `sf_save_bevy/src/sections/character.rs`), which holds no `Entry`, `Sense` or `Fighter`: no save format change.
- Sheet load warnings (V): `CompiledSheet.warnings: Vec<String>` (`sheet.rs` 457, pushed at 650-716); `sf_combat` has
  no logging dependency, so the load lint is one more warning there.

## Canonical technique and sources

**Equip-load tiers** (FromSoftware, Dark Souls 3 and Elden Ring): equip load % = worn weight / equip-load capacity
(capacity from a stat); under 30 % a light (fast) roll, 30-70 % medium, 70-100 % heavy ("fat") roll, over 100 % no roll and
no backstep, slow walk. The medium roll travels less and recovers later than the light one; the heavy roll is slower again.
I-frames barely change (DS3: 13 frames light and medium, 12 heavy); the cost is distance and recovery.
Sources (search-result text, pages not read in full: U): Sportskeeda "How to dodge faster in Elden Ring"
(https://sportskeeda.com/esports/how-dodge-faster-elden-ring); Fextralife "Equip Load"
(https://eldenring.wiki.fextralife.com/Equip+Load: "≥ 100 % Overloaded, unable to perform rolls or backsteps"); GameSkinny
"Elden Ring equip load explained" (same tiers as DS3); Fextralife DS3 "Equip Load"
(https://darksouls3.wiki.fextralife.com/Equip+Load); Attack of the Fanboy (heavy from 71 %: boundary sources disagree by
1 %); i-frame counts from the DS3 wiki and Steam threads (U, sources disagree, as `combat-review.md` row "Dodge tiers by
load" already noted). C27-R tried to read the wiki pages in full: Fextralife refused the fetch and wiki.gg served a bot
challenge, so they stay U; four independent pages agree on 30 / 70 / 100. Also No Rest for the Wicked (gamerguides "Equip load and dodging", U): the same tiered-dodge model.

## Reuse check

- **Bevy:** nothing (gameplay rules, not engine).
- **Crates:** none: this is one predicate on the existing move chooser and one classifier.
- **Ours:** the `Entry` predicate path (`still` precedent), the shell's per-character `Sense` components, the sheet loader.
  No new system, no new crate.

## Industry comparison

| | FromSoftware (DS3, ER) | This spec |
|---|---|---|
| Load measure | worn weight / capacity (Endurance) | a ratio the game supplies per fighter (`EquipLoad`) |
| Tiers | 30 / 70 / 100 % | tunables `combat.load.{medium, heavy, over}` = 0.30 / 0.70 / 1.0 |
| Variants | three roll animations, fewer i-frames heavy | sheet moves per class: any timing, travel, i-frames, cost |
| Over cap | no roll, no backstep, slow walk | `roll_fat` and `backstep_fat` (owner): short, late, few i-frames, dearer. A sheet without an `Over` move still refuses (`Refused::Load`); walk speed is the game's own rule |
| NPCs | same rule | same rule (the AI asks for `Dodge`, the chooser picks) |

## Data model

- **`sf_action::LoadClass`** `{ Light, Medium, Heavy, Over }` (default `Light`): rule vocabulary like `Mode`, not combat
  specific (a heavy body could also gate a mantle later; not in this row).
- **`Entry.load: Vec<LoadClass>`** (`#[serde(default)]`, empty = any): the move starts only in one of these classes;
  failing it is `Refused::Load`. `Sense.load: LoadClass`, filled by the shell from the component below.
- **`sf_action_bevy::ActionLoad(LoadClass)`**: written before `ActionSystems::Step` like `ActionGate`; absent = `Light`
  (a fighter with no load data rolls as today).
- **`sf_combat::load`**: `LoadTiers { medium, heavy, over }` from the tunables, `classify(ratio) -> LoadClass`:
  `< medium` Light, `< heavy` Medium, `<= over` Heavy, `> over` Over (strictly over, as Sportskeeda and OpenMW's
  overburden `> 1.0`). Non-finite or negative ratio = Light (no logging in the Bevy-free crate; the content clamps).
- **`sf_combat_bevy::EquipLoad(f32)`**: the fighter's ratio, written by content at its stat refresh (equip change,
  attribute change); the combat shell classifies it each tick into `ActionLoad` (`set_if_neq`). Presentation never
  writes it (net: the host computes it; a remote player is another fighter).
- **Sheet**: `MoveDef.load: Vec<LoadClass>` copied into `Entry.load` (as `still`). A sheet gives each roll variant its own slot (windows live on the slot: BG-121) and
  move (`roll` `[Light]`, `roll_mid` `[Medium]`, `roll_heavy` `[Heavy]`) and its backstep `[Light, Medium, Heavy]`. Load
  lint (a `CompiledSheet.warnings` line): when any Dodge move names a `load`, every class but Over needs a directed
  (`still: false`) Dodge move that admits it, else "no roll at <class>". Sheets with no `load` anywhere behave exactly as
  before and raise no warning. The variants are separate moves, so openers that chain from a roll (`from: [...]`) list
  every variant; the sword sheet has none today (all its `from` are `[Any]`).

## Tunables

`combat.load.medium` (ratio, 0-2, 0.30), `combat.load.heavy` (0-2, 0.70), `combat.load.over` (0-3, 1.0), net `Gameplay`,
source `Industry` (ER/DS3 tiers above); load-checked `medium <= heavy <= over`. The variants' timing is sheet data.

## Tests (C27a framework, C27b game)

- C27a: `classify` at 0, 0.29, 0.30, 0.69, 0.70, 1.0, 1.01, NaN (exact classes); a Dodge press in each class starts the
  matching variant (exact rule key) and in `Over` starts nothing with `Refused::Load`; a still Dodge backsteps in Light,
  Medium, Heavy and is refused in Over; a sheet without `load` rolls in every class (old behaviour); the load warning;
  `ActionLoad` absent = Light; the shell writes `ActionLoad` from `EquipLoad`.
- C27b: the Morrowind ratio for synthetic outfits (exact), the sword sheet's three rolls by class through `sf_action::step`
  (`tests_roll.rs` style), real install: the sparring dummy and the avatar get an `EquipLoad` and their class.

## Owner check

CB-19 in `level-sparring` (C27c): a key cycles the player's armour through real sets (load needs real weights: the
dummy's L key dresses a synthetic `full_set` with weight classes only), the overlay shows the set, the load class and a
confirmation; mash the roll in each and compare distance and recovery, and that heavy shrugs off a light hit but rolls
short. Asked in third and first person (decision 19).

## Open

- Weapons count toward load in ER; in Bevyrrowind they join when a fighter's held weapon has a gameplay source (C29w's
  blocker). Carried (not worn) weight: the game's own overburden rule (adapter section).

## As built (Over tier and thuds, 2026-12-17)

- Over the cap: `roll_fat` (slot `dodge.roll.fat`, UAL1 `Roll` with `phases`: falls flat on its back at 0.53 s, lies, heaves up; free at
  1.09 s, i-frames 0.02-0.24 s, cost 18) and `backstep_fat`. All Guess. Looked at: UAL2 `LayToIdle` fits the lying pose but lies 0.37 m behind
  the roll's root, so it would slide.
- `MoveDef.thuds` `(when, how hard)`: the player's pads rumble then (`combat.feel.thud.*`; heavy 0.4, fat 1.0) and on a landing from
  `combat.feel.thud.fall_mps`. One switch for all rumble: `combat.feel.rumble.enabled`, in the options.
- Worn gear (BG-308): `poise::redress_on_change` dresses a combatant anew when its character's `worn` changes. A shield in hand is not in `worn`.

## As built (C27a, 2026-12-01)

- `sf_action`: `LoadClass` (rule.rs), `Entry.load`, `Sense.load`, `Refused::Load` (checked after `still` in `entry()`).
  `sf_action_bevy::ActionLoad` read into the sense (absent = Light). `sf_combat::load::{LoadTiers, MEDIUM, HEAVY, OVER,
  TUNABLES}` (`from_values` sorts the tiers up so a live edit never inverts them); sheet `MoveDef.load` + `lint_load`
  (lock-on variants don't count as rolls). `sf_combat_bevy::{EquipLoad, CombatLoadTiers}`; `Combatant` requires
  `ActionLoad`; the gate system writes it. Tests: `load.rs` edges, `tests/combat.rs` "Roll by load", shell classify test.

## As built (C27c, 2026-12-01)

- CB-19 in `level-sparring`: **M** cycles `mw_player_bevy::poise::PlayerArmour` (own / bare / glass / bonemold / ebony /
  daedric, real record ids; `PoiseOverride.player`), dressed by `dress_poise` from the records (`set_outfit_and_weight`: pieces,
  classes, summed weight) so the refresh sets the player's `EquipLoad`; a set change refills only the player. The line shows the
  set, worn weight and class (`PlayerLoad`). Numbers only: the body keeps its look. Tests: `mw_player_bevy`
  `the_player_armour_override_dresses_the_player_and_sets_its_load`, `mw_exterior_bevy` lab key + real-install sets test.
