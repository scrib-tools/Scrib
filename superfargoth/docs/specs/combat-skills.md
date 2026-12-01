# Combat: weapon skills and focus (C24)

Status: spec (C24-S, reviewed C24-R, 2026-12-01). Lane roadmap `docs/roadmaps/combat.md` decision 21 and row C24 (build gated on owner
check CB-1r, decision 6); review row "Weapon skills / arts" and question 1 in
`docs/research/gameplay-2026-11-30/combat-review.md`. Replaces the combat.md non-goal "weapon skills (later data)".

## Goal

One skill button. The skill comes from the weapon (its sheet's own skill) or from what is socketed in it, and costs
**focus**, a pool beside stamina in `Vitals`. A skill is a sheet move of class `Skill`, defined by content packs as data:
a new skill is a new sheet entry or a new socket sheet, never new code. Both views play the same move (combat.md "Views").

Non-goals: NPCs using skills (C6 decides how an engaged NPC fights; a fighter without a focus pool is refused the class),
socket items and their inventory UI (content: the host names the socketed sheet), skill cooldowns (no reference below uses
them; the pool is the limit), Classic rules (no skills: C5 refuses the class), saving focus (below, "Open questions").

## Canonical technique

An action costs a shared resource pool: the start is refused while the pool cannot pay, the cost is spent when the
action starts (a miss still pays), and the pool refills by a rule. Leafwing's ability suite names the split this spec
uses: "a reservoir of resources that can be used to pay for abilities" shared across abilities, unlike per-ability
charges (docs.rs/leafwing_abilities, crate docs, search text). Elden Ring binds one skill per weapon to one button,
paid from FP, unusable at zero until refilled, and an Ash of War replaces the weapon's default skill (gamesradar.com
"Elden Ring Ashes of War explained", game8.co Elden Ring skills, search text: U for exact costs).

## Reuse check

- **Bevy 0.20**: no ability, resource-pool or cooldown layer (same finding as C32's reuse check, combat.md
  "Consumables mid-fight"). The action layer (`sf_action` classes, buffer, chooser ranks), the sheet loader, the rules
  seam (`CombatRules::can_start`, `Outcome.attacker`) and the refusal flash (`Combatant::withheld` / `ActionGate`) are
  ours and reused as they are.
- **Crates**: `leafwing_abilities` (Leafwing Studios; pools, charges, cooldowns as Bevy components; latest listed 0.10.0,
  2024-12-15 on lib.rs; its Bevy version not read: U, but it predates Bevy 0.20 by over a year). Not adopted: our pools
  live in the Bevy-free `sf_combat` core on the fixed 60 Hz tick (net-ready, deterministic), its pools tick on the frame
  clock inside Bevy, and our only need is one more `Pool` field. Its pool-vs-charge model is adopted (above).
- **Our own**: `sf_combat::Pool` (`add` clamps at 0..max) already is the pool; `MoveDef.cost` already is a start cost.

## Industry comparison

| Game | Skill source | Resource and refill | Source |
|---|---|---|---|
| Elden Ring | one per weapon, replaceable by an Ash of War; L2/LT, PC Shift + right mouse | FP; skill unusable at 0 FP; costs vary per skill (Spinning Slash 6, follow-up 12) | gamesradar Ashes of War; game8 Spinning Slash; gamenguides / thatvideogameblog PC controls (search text: U) |
| Black Myth: Wukong | heavy attacks and stances | focus points built by landing light attacks, charging the heavy, perfect dodges; spent by heavy attacks; a miss still spends; more points unlocked by progression | dotesports "focus points explained", dexerto "how to get more Focus Points" (search text: U) |
| Lies of P | Fable Arts of the equipped weapon (handle) | Fable slots fill by attacking enemies (one guide adds perfect guards); each art costs a number of slots; a Fable Catalyst item refills slots | samurai-gamers Fable Arts guide, gamesradar "Fable Arts explained" (search text: U) |
| Morrowind / OpenMW | none | none | Classic rules (C5) refuse the class |

Not covered (not searched this run): Cyberpunk 2077, RDR2, KCD2 (none has a per-weapon skill button to compare).

**Choices from it** (no owner question: resource rules and bindings are decided from the references, CONTRIBUTING):

1. **Focus fills by fighting** (Wukong, Lies of P), not by time or by items: it rewards landing hits, and Morrowind's
   magicka already plays the ER-FP role (review question 1's recommendation: "no change to Morrowind's magic").
   Passive regen is a tunable at 0; refills by items are content (an effect on the pool, later).
2. **Spend at start, a miss pays** (Wukong; ER pays on use).
3. **Refused below the cost** (ER at 0 FP, Lies of P's slot count, Wukong's full point): a skill never plays weakened.
4. **A socket replaces the built-in skill** (ER Ash of War).
5. **Bindings**: pad `LeftTrigger2` (ER L2/LT; free in our map, guard is `LeftTrigger`). Keyboard `G`: ER's Shift +
   right mouse is a chord on our hold-Shift sprint and right-mouse guard, so it would start a sprint and a guard; `G` is
   free in the game keymap and sits under the left hand beside heavy (`R`). Rebindable like every control.

## Design

### Class and socket (`sf_action`)

- `ActionClass::Skill`, appended after `Sneak` (index 13: every saved `ClassSet` keeps its bits; `CLASSES` 14, the u16
  set and the 16-entry early buffer still fit). Latchable, not a hold class (a hold-to-charge skill is a sheet chain with
  `from`, as charged heavies).
- `Sense.skill: Option<MovesetKey>`: the socketed skill sheet, filled each tick by the host from equipment (as
  `Sense::load`). Per-tick input, not saved: `ActionState` and its save section are unchanged.
- `Entry.skill: Option<String>` (compiled `Option<MovesetKey>`): the rule starts only while `Sense.skill` is this key.
  The loader gives a socket sheet's moves a rank above every weapon sheet rank (`SOCKET_RANK` offset, a layout constant),
  so while a socket is set its opener outranks the weapon's built-in `Skill` move, and without one only the built-in
  matches (choice 4). No rule with `skill: None` checks the socket. Rank only orders rules inside one category (the
  priority list sorts by `(category, -rank, index)`, `rule.rs` `RuleSet` load), so every `Skill` move, built-in or
  socketed, is category `Attack` (load error otherwise), and `SOCKET_RANK` sits above the chain ranks `chain_ranks`
  gives (they climb above the sheet's openers).
- `Command.hold_ticks` is `[u16; CLASSES]` and `Command` is serde (net): the new class lengthens it. Not saved; no net
  format ships yet, so nothing to migrate.

### Focus pool and costs (`sf_combat`)

- `Vitals.focus: Option<Pool>` (`#[serde(default)]`; `None` = this fighter has no skills). `PoolDelta.focus`;
  `Vitals::apply` adds it like poise. Both are built by struct literal in 8 (`Vitals {`) and ~24 (`PoolDelta {` without
  `..ZERO`) places across `sf_combat`, `sf_combat_bevy` and the game crates: C24b adds the field to each (mechanical).
  Neither is in a save section (`sf_save_bevy` stores no combat state), so no golden changes.
- **Socket lookup**: the step finds a move's data by the fighter's weapon sheet, `Movesets::spec(fighter.moveset, mov)`
  (`step.rs` start costs; 5 non-test call sites in `sf_combat` / `sf_combat_bevy`): a socketed move is in another
  sheet and would get no costs, hits or windows. C24b adds `Movesets::spec_for(fighter, mov)` (the weapon sheet, else
  the `Fighter.skill` socket sheet) and moves every caller to it.
- Sheet: `MoveDef.focus: f32` (start cost, default 0) → `MoveSpec.focus`. A socket sheet is a `SheetDef` with
  `socket: true`: its moves compile with `skill: Some(<sheet id>)` and no `moveset` predicate (any weapon), and must all
  be class `Skill`. Load errors: `focus < 0`; a `Skill` move without a `focus` cost above 0 (a free skill is a light
  attack); a socket sheet move of another class.
- `Fighter.skill: Option<MovesetKey>` (host state, the same value as `Sense.skill`) and the gate. The rules seam sees
  no sheet, so the cost comes in: `Movesets::skill_need(fighter, running move) -> Option<f32>` = the focus of the
  cheapest `Skill` move the fighter could start now (the socket sheet if set, else its moveset; openers when idle, a
  chain follow-up whose `from` admits the running move otherwise; precomputed per sheet at load as
  `CompiledSheet.skills: SmallVec<(from, focus)>`), and `gate(rules, who, fight, skill_need)` refuses `Skill` when
  `!rules.can_start(who, Skill)`, `skill_need` is `None` or `focus.cur < need`. `StandardRules::can_start(Skill)` = the
  fighter has a focus pool; Classic: false.
- Spend: on the move start tick, beside the stamina start cost (`step.rs`, `if spec.cost > 0.0 { rules.cost(..) }`),
  the step applies `PoolDelta { focus: -spec.focus }` directly: `CombatRules::cost` returns stamina only and stays so.
  The move also pays its `cost` stamina as any move (choice 2). If the chooser starts a dearer skill than the gate's
  cheapest (two startable skill moves of different costs), `Pool::add` clamps the overdraw at 0, as stamina's last
  action does.
- Gain (choice 1): `StandardRules::resolve_contact` sets `Outcome.attacker.focus = gain_per_mv × mv × strength`
  (× `gain_guarded` when guarded) for a landed contact of a move that is not `Skill` (a skill never refills itself;
  `Contact.skill` carries it from `MoveSpec.classes`). Parry (C2d) and perfect dodge (C26) add their own gains in their
  rows' specs. Passive: `regen` adds `regen_per_s / 60` per tick while regen is open (default 0).

Tunables (`def!` consts in `sf_combat::skills`, as `difficulty.rs` declares `combat.assist.*`; tunables.md; all
`Guess`; their values fill the `StandardRules` fields below):

| Key | Unit | Range | Default | Source |
|---|---|---|---|---|
| `combat.focus.gain_per_mv` | focus per motion value | 0-50 | 6 | Guess: with the sword's light mv 1.0, ~5 light hits fill a 30-focus skill (Wukong builds a point over a light combo, dotesports, U) |
| `combat.focus.gain_guarded` | share | 0-1 | 0.5 | Guess (Lies of P counts attacking, guards unspecified) |
| `combat.focus.regen_per_s` | focus/s | 0-20 | 0 | Guess (choice 1: built by fighting) |
| `combat.focus.start_share` | share of max | 0-1 | 0 | Guess: a fresh fighter starts empty (Wukong / Lies of P fill in the fight) |

Focus max is content (the fighter's `Vitals.focus.max`).

### Host and game (`sf_combat_bevy`, Morrowind adapter)

- `sf_combat_bevy`: `Combatant.fighter.skill` → `Sense.skill` before the action step; the refusal flash already covers
  a refused `Skill` press. `sf_combat::CombatEvent::SkillStarted { who, move_key }` (the Bevy-free enum in `step.rs`,
  beside `ItemUse`), forwarded by `sf_combat_bevy` like `ItemUse`, for the HUD, audio and AI (presentation only).
- Morrowind (`combat-adapter.md` "Weapon skills (C24)"): the player gets `focus: Some(Pool { max: 100 })` (Guess,
  content), NPCs `None`; each weapon sheet carries one `Skill` move (the sword's: a lunging thrust, Morrowind's own thrust
  clip retimed with AN34 `phases`, forward root motion, `Thrust`, `mv` 2.4, `poise` ×2, `focus` 30; key-pose fallback
  AN37 when the clip reads wrong). Binding `Control::WeaponSkill` (`key:KeyG`, `pad:LeftTrigger2`) in
  `mw_controls_bevy`; the HUD gets a fourth bar "Focus" in `mw_player_bevy::hud` from `Combatant` (not a stat role).
  Other weapon classes get their skill with their sheet (C11).

## Interfaces

`sf_action`: `ActionClass::Skill`, `Sense.skill`, `Entry.skill`. `sf_combat`: `Vitals.focus`, `PoolDelta.focus`,
`MoveDef.focus` / `MoveSpec.focus`, `SheetDef.socket`, `CompiledSheet.skills`, `Movesets::skill_need`, `gate(..,
skill_need)`, `Fighter.skill`, `Contact.skill`,
`StandardRules { focus_gain_per_mv, focus_gain_guarded, focus_regen_per_s }`, `Movesets::spec_for`,
`CombatEvent::SkillStarted`.

## Tests

- `sf_action` (C24a): `Skill` latches and starts a `Skill` rule; a rule with `skill: Some(k)` starts only while
  `Sense.skill == k` and then outranks the built-in; without a socket the built-in starts; `test -p sf_save_bevy` passes
  unchanged (old `ClassSet` bits).
- `sf_combat` (C24b), exact: focus `cur - 30` on the start tick and stamina `cost` too; a miss still spends; `gate`
  holds `Skill` at `cur = 29.9` with a 30 skill, not at 30; no pool = refused; a chain follow-up's own cost decides
  while its opener runs; a landed light hit (mv 1, strength 1) adds exactly `gain_per_mv`, guarded half, a skill hit 0;
  regen 0 adds nothing, regen 6/s adds 0.1 per open tick; sheet-driven: a socket sheet in the test data replaces the
  built-in with no code change, pays its stamina and focus and lands its hit (`spec_for`); load errors (negative
  focus, free skill, non-skill socket move, a `Skill` move outside category `Attack`).
- Game (C24c): the sword sheet's skill loads from the real record db and the `level-sparring` player has a focus pool
  and the `G` binding (reachability for the owner check); the HUD bar node follows `Vitals.focus` (sanity).

## Owner check (CB-20)

`level-sparring` (the sparring partner, fixed hour and weather), keys: `G` skill, the lab's view key, one key line on
screen, the bar and the refusal flash as the confirmations. (The roadmap row named CB-16, already C21's
finish-or-spare check; CB-19 is C27's roll by armour weight.) Questions, asked in third AND first person:
1. Does the skill key play a move that reads as special, clearly unlike the light and heavy attacks?
2. Does the focus bar fill as your hits land and empty when you use the skill?
3. With too little focus, is the refused press visible and does nothing else start?

## Review (C24-R, 2026-12-01)

Checked against `sf_action` command.rs (`ActionClass`, `ClassSet`, `CLASSES`, `Command.hold_ticks`), step.rs (`Sense`
is not serde; the `moveset` check at the chooser), rule.rs (`Entry`, the `(category, -rank, index)` order),
state.rs (`InputBuffer.early` 16), `sf_save_bevy` sections/character.rs (`ActionState` saved, no combat section),
`sf_combat` fighter.rs (`Vitals`, `Pool::add`), rules.rs (`CombatRules::cost` stamina-only, `Outcome.attacker` applied
in step.rs), step.rs (`CombatEvent`, `gate`, start costs, `Movesets::spec` by the weapon sheet), sheet.rs
(`MoveDef`, `chain_ranks`, `Movesets`), difficulty.rs (tunables pattern), `mw_controls_bevy` keymap (`G` and
`pad:LeftTrigger2` free; `RightTrigger2` proves the pad name), the `level-sparring` and player keys (`G` unused),
`mw_player_bevy::hud` (`BARS` from stat roles). Fixed: the focus spend no longer goes through `CombatRules::cost`
(stamina-only); a socketed move needs `Movesets::spec_for` (the step looked it up in the weapon sheet only); rank
overrides only inside a category, so `Skill` moves are `Attack`; `CombatEvent` lives in `sf_combat`; tunables are
`def!` consts; the struct-literal sites and the `Command` wire length are named. Risk kept for CB-20 question 1: the
sword's lunge reuses the light thrust's clip (retimed, with root motion), so it may not read as special; the key-pose
fallback (AN37) is the remedy. Sources unchanged (search text: U).

## Build plan (all gated on CB-1r, decision 6)

- **C24a** `sf_action`: class, `Sense.skill`, `Entry.skill`, socket rank. Test above; `test -p sf_save_bevy`.
- **C24b** `sf_combat`: pool, costs, gate, gain, tunables, socket sheets, load errors. Tests above.
- **C24c** `sf_combat_bevy` bridge + event, Morrowind data (sword skill), binding, HUD bar, CB-20 with its reachability
  test.

## Open questions

- Focus is not saved (combat state has no save section yet): a load starts it at `start_share`. A combat save section,
  when one exists, carries it.
