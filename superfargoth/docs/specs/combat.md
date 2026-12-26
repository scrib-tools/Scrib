# Combat: feel layer, moveset sheets, rules seam

Status (2026-11-26): C1a-C1c (lock-on parts 1-4), C4 soft aim, C4b, C2a, C2b built; design updated to `docs/roadmaps/combat.md` (C0a); NPC combat in [combat-npc.md](combat-npc.md) (C0b); delivery in [combat-delivery.md](combat-delivery.md) (C0c); C0d-e pending. ROADMAP 3.5. Game side:
`../../../bevyrrowind/docs/specs/combat-adapter.md`. Built on [action.md](action.md) (commands, windows, chooser, motion
owners, co-op rules: referenced, not repeated); owns its build-plan row E1-E3. Slices **combat C1..C7** are not action.md's
C1 (interactions).

## Goal

Third person feels like Elden Ring, first person like Dark Messiah, on one fighter, one sheet set and one rules core for
every view and actor ("Views"): committed attacks with clip windows, stamina, a spammable roll with i-frames, weapon sweeps
with hit-stop, symmetric poise, parry and riposte, warped finishers, a typed damage packet, kicks into hazards, lock-on in
third person. Game-agnostic: content supplies sheets, clips and rules; classic rules (roll to hit, fatigue, no i-frames,
lock-on or hit-stop) sit behind one seam (ARCHITECTURE §1b). Order and slices: [combat roadmap](../../../docs/roadmaps/combat.md).

Non-goals: *whether* and *whom* to fight (`sf_ai`, AI15; C6 only decides how an engaged fighter fights, C0b), view-aware
AI, paired clips and cutscene kills, damage numbers, dismemberment and mounted combat (parked).
Ranged and magic are in scope, designed in [combat-delivery.md](combat-delivery.md) (C0c); weapon skills and focus in [combat-skills.md](combat-skills.md) (C24, decision 21).

Owner direction: Elden Ring in third person (2026-10-27); first person after Dark Messiah / Faithkeeper (kicks, directional
and charged attacks, parries, environmental kills, finishers; 2026-11-15); the attack comes from the button and the situation, never the
movement keys (2026-11-30, replaces 2026-11-12; roadmap decision 7); both views first-class (2026-11-30); one button, tap = roll, hold = sprint (2026-10-27). Clips are Morrowind's own, retimed (roadmap decision 6); the
roll stays UAL `Roll`. Reference:
[Brutal Morrowind](https://github.com/incident201/brutal-morrowind) (GPL-3.0 OpenMW 0.51.0 fork; diff before porting).

## Canonical technique

**FromSoftware's split: a fixed-tick decider with per-clip windows, weapon sweeps against hurt volumes, a per-character
hit-stop clock, and a rules layer behind the hit event.** Sources: R1 `../research/combat/01-elden-ring-reference.md` (ER
Combat-Rewrite, MIT), R6 `../research/animation/06-souls-combat-feel.md`, R8 `../research/animation/08-industry-combat-responsiveness.md`,
classic `../../../bevyrrowind/docs/research/combat-classic-openmw.md`. UE GAS keeps attributes apart from notifies, as our rules seam does.

C1 reuse rationale (segment-capsule hits on baked socket tracks, not physics casts; the ER rewrite as reference, not
dependency; reused lock-on math and camera): [history](archive/combat-history.md) "Canonical technique: C1 reuse (moved 2026-11-26)".

Numbers adopted (R1, R6, R8; roll 12 stamina, regen 45/s, hit-stop ~60 ms + ~0.1 s ease, guard 4 ticks and 80 deg, lock 15 m /
break 20 m): [history](archive/combat-history.md) "Canonical technique: sources and adopted numbers"; live values in the sheet.

## Reuse check

C0a parts (2026-11-26): Bevy 0.20 has no combat layer; no maintained crate does (survey 2026-11-25, roadmap decision 1); the
ER Combat-Rewrite (MIT, Bevy 0.19) has no parry, poise or AI: timing reference only. So: our own code in `sf_combat`, each
part a field on `Contact`, `Outcome` or `MoveSpec` or a new `source`, never a second pipeline. Reused: the `Warp` owner
(action.md), `PhysicsTakeover` + the content's ragdoll, `sf_interaction` volumes, `sf_effects` status ticks, `sf_camera_bevy`.

## Industry comparison

| Part | Industry | Ours |
|---|---|---|
| Poise | ER stance (hidden pool, break = stagger, bosses kneel) + hyper-armour windows [V eldenring.wiki.gg] | one pool for all; `Armor` windows |
| Parry | Lies of P perfect guard (first frames of the raise) [M]; Mordhau parry + riposte [V pcgamer]; Sekiro payoff = posture break | window on raise, attacker poise damage, no HUD bar |
| Criticals | ER backstab/riposte x2-3.5, paired clips [M]; UE Motion Warping aligns a montage to a target | rules multiplier; two ordinary clips aligned by `Warp` |
| Damage | ER types, per-type defence, status buildup [M]; UE GAS attributes apart from notifies | packet ≤ 3 types + ≤ 2 buildups, ids only |
| Step-in | UE Motion Warping window to the strike [V docs]; Sekiro-like clamped lunge, falls short, tracking stops pre-strike [R6 §5] | additive `Step` window along the facing, clamped, stateless (C4w) |
| Push | Dark Messiah kick, hazard kills [M] | `Kick` class, `Environment` contacts with credit |
| Views | Avowed one timing in both views [V gamedeveloper]; Chivalry 2, Mordhau: 3P is a camera option, feint/morph for all [V gamepressure] | one rules core, per-view profile |
| Unseen hits | Doom/Arkham token caps, Arkham attacker icon [V Sulman]; Dead Island 2 cuts unseen damage | tokens + cues; no view-aware rule (owner Q9) |
| Non-lethal | CP2077 blunt/fists knock out at 0, more damage kills, no surrender [V guides; official docs, waking unverified]; Dishonored per-action takedown [V]; M&B blunt wounds [unverified] | match CP2077 (tag at 0 + per-attack override); ahead: timed waking |
| Yield, mercy | KCD/KCD2 yield, not bandits [V wiki]; Skyrim essential bleedout [V UESP], yield only in mods; RDR2 knockouts wake, witness bounty [V; honor unverified] | match KCD (AI37, humans); Finish prompt, leave = spare; witnessed finish = murder |

## Architecture

Three layers, each testable alone: **feel** (framework, fixed tick: windows, motion, vitals, sweeps, contact order,
reactions, hit-stop, lock-on; owns timing, never computes damage), **rules** (the `CombatRules` seam: damage, costs, hit or
miss, regen; modern `StandardRules` in `sf_combat`, classic in the content pack, C5), **content** (sheets, clips, weapon
mapping, stats).

### Crates: new `sf_combat` (Bevy-free) + `sf_combat_bevy` (thin), not inside `sf_action`

Why a leaf crate (rebuild cost): [history](archive/combat-history.md) "Crate split rationale".

- **`sf_action` gets only the vocabulary its chooser must evaluate**: window kinds `Turn(rate)`, `NoTurn`, `Hit(n)`,
  `IFrames(mask)` (C1; `Charge`, `Armor`, `Lunge`, `KbScale`, `Deflect` later); the `Clip` motion owner; entry predicates
  `moveset` and `from`; a forced-move request; a start gate (`Sense::refused`); tap/hold sampling. All generic (action.md
  "Windows" already names them).
- **`sf_combat`** (deps `sf_action`, `sf_anim`, `sf_ids`, glam, serde, ron, thiserror; Bevy-free, in hakari's
  `final-excludes`): sheet loading and compilation, `Fighter` and vitals, hit/hurt shapes, sweeps, contact order,
  `CombatRules` + `StandardRules`, reaction pick, hit-stop curve, the combat step.
- **`sf_combat_bevy`**: components, `CombatSystems` sets in `FixedUpdate` after `ActionSystems::Move`, socket-track build at
  load, lock-on shell (`sf_camera::lockon` + `sf_camera_bevy::LockOn`), gizmos, presentation messages. Plugin
  `SfCombatPlugin<R: CombatRules + Resource>` (one monomorphization, in the game).
- **NPC fighters** (C6a-f, C19): [combat-npc.md](combat-npc.md): tokens, move picker, skill reactions, telegraph lint, threat
  cues, duelist, creatures, the AI15 boundary and the `unaware` feed (`UnawareOf`).

## Data model

### Moveset sheet (RON, record kind `Moveset`)

One file per weapon class and rig. Patchable like `MoveRule` (mods.md); C1 may load the builtin file the way
`TRAVERSAL_RULES` loads. The loader compiles each move into a generated `MoveRule` (id `<sheet>.<move>`, category, entry
classes, `moveset` and `from` predicates, `owner: Clip`, exits), the slot windows (`SlotInfo`) and a combat `MoveTable` entry
(costs, hits, i-frames). A second weapon class is a second file; nothing else changes. Windows (cancels, i-frames, hits)
live on the slot, not the move: moves may share a slot only with the same timing there (length and windows; the sword's
light and heavy windups do), and different timing on one slot is a load error naming the later move (BG-121).
Live sheet: `bevyrrowind/crates/mw_combat/data/movesets/sword_1h.ron`; the C1 shape: [history](archive/combat-history.md) "Moveset sheet example (the C1 shape)".

- **Chains**: `next` per class becomes `from: ["<sheet>.<this>"]` on the target move at a higher rank than the opener, so the
  chooser's priority list picks it (no combo timer; leaving the move resets the chain, R6 §4). Past the last light, `next`
  wraps to `light1`. Openers (run, roll, backstep attacks) are moves with `from: [...]` states (C3).
- **Windows** are authored on the slot's first candidate clip; others bring their own (manifest `events`, text-key
  synthesis) or get the sheet windows scaled by length, with a warning. Startup/active/recovery derive from hit and cancel
  windows (R6 §12).
- **Per-phase rate**: a move may carry phases (clip s, rate); the loader builds a piecewise `TimeWarp` (move time ↔
  clip time) that root motion, slot progress and sweeps share (AN34; a content use: the Bevyrrowind adapter's
  `combat-clips.md`). As built 2026-12-01: `sf_action::TimeWarp` (`Copy`, at most 8 phases, authored `[(clip s,
  rate)]`) replaces `Owner::Clip.rate` and `MoveSpec.rate`; `MoveDef.phases` makes the move's times clip time,
  converted at load (slot ends at their clip end's move time); no phases = one rate, times move time, bit for bit as before.
- **Hit row**: window, `mv` (motion value), `stamina` (charged when the window opens), `kind` (content tag), `tier` (reaction
  on a poise break, or always without a pool), `stop` (hit-stop hold, s), `guard_damage` (default `stamina`), `poise`,
  `damage` (typed split), `push`; flags `Unblockable | NoParry | Critical | Sweep | Thrust | Grab`; `source: Sweep | Cone`
  (classic resolves by reach cone).
- **Guard** (C2b; parry C2d): a move with `classes: [Guard]` is a hold move (it lasts while held; its last slot loops);
  `guard: (raise, arc, parry)` makes it guard (raise and parry window s, rounded to ticks; half-arc deg). Optional slots
  `guard_hit`, `guard_break`, `guard_parry` (defender) and `parried` (attacker).
- **Load errors**: unknown slot, class, tier or `next` target; overlapping hit windows with one index; `Hit(n)` with no row; a
  `guard` on a non-hold move, a guard arc outside (0, 180].

### Fighter and vitals

`sf_combat::Fighter` (component `Combatant` wraps it): `id: CharacterId`, `moveset`, `vitals`, `weapon: WeaponShape`,
`hurt: HurtShape`, `offense { attack }`, `defense { absorb, guard_absorb, guard_stability }` (numbers the content fills;
classic ignores them), `poise: Option<PoiseSpec>`, `hostile`, `min_tier` (reaction floor, default `Small`). `Vitals {
health, stamina, poise: Option<_> }` of `Pool { cur, max }`; other pools stay content-side (`Outcome::events`). `FightState`
(serde, beside `ActionState`): the swing (move, start tick, landed `(hit, defender)` pairs, hits charged), hit-stop timer,
regen open, last poise damage tick, `poise_broken_until`, last guard raise, `riposte_until`, `pushed_by: (CharacterId, until)`.

### Hit and hurt volumes

- **Weapon**: a segment and radius in socket space (sheet default or content), composed with the playing slot's **baked
  socket track** (`sf_anim::SocketTrack`, root space, 60 Hz, built at load). Gameplay never reads the evaluated pose (action.md).
- **Weapon per item** (BG-136, built 2026-12-01): the content refits the sheet's segment to the held item's mesh
  (`WeaponShape::fit`: near end, axis and radius kept, far end a radius short of the farthest vertex along the axis).
- **Hurt**: per limb where the rig has a cooked ragdoll (character-shapes.md S1/S2/S5, built 2026-12-01: `HurtSet` posed
  from the playing slot's baked joint tracks, broad phase an upright bounding capsule, region in the contact); else one
  capsule from the character's mover capsule, radius x0.8, plus a head sphere (r 0.12 m at 0.93 x height). Hit and hurt
  sizes are tuned as a pair (R6 §6, ER `88714a9`).
- **Whiffs** (built 2026-12-01): a hit row that opened and landed on no one while a fighter was within 1.5 m of the blade
  or its reach is `CombatEvent::Whiff` (nearest fighter, reason: out of reach / outside the window / gap and limb);
  the shell logs one line. `CombatCtx.trace` records the sub-step blades for the gizmos.

## The per-tick pipeline (fixed tick, 60 Hz)

In `FixedUpdate`, `CombatSystems::Gate` runs before `ActionSystems::Step`; the other sets after `ActionSystems::Move`.

1. **Gate**: classes with `rules.can_start(fighter, class) == false` go into `Sense::refused` (`sf_action_bevy::ActionGate`);
   a refused press is dropped (`Refused::Gate`, a `StaminaFlash` message).
2. **Chooser** (`sf_action::step`): the forced reaction first, then the priority list; combat moves are ordinary rules.
   Clip owner: yaw turns toward the lock target, else the stick, at the open `Turn` rate, never in `NoTurn`; translation is
   the slot root track's delta over the clock interval x `root_scale`, rotated by the current yaw. `ActionOutput` gains
   `clip: Option<ClipOutput { delta, yaw, progress }>` and the clock interval `(t0, t1)`.
3. **Move**: the shell applies the Clip delta through the mover's collide-and-slide, gravity on.
4. **Vitals**: a combat move start calls `rules.begin_swing` and charges its start cost; a hit window opening charges its
   row's stamina; `rules.regen` while regen is open (in `Loco`, or past the move's first `Cancel(Move)`; `Guarding` throughout
   a guard move).
5. **Sweep**: each open `Hit(n)` in `(t0, t1]`: the weapon segment at 5 sub-steps or more between the track samples at `t0`
   and `t1` (as many as keep each blade end within the blade's radius of the last sub-step, capacity 64: BG-124, a fast
   blade grazed past a body between five; `sf_combat` `sweep_steps`), then, for a defender none of them touched, a ternary
   search for the gap's minimum around its closest sub-step (`refine_min`, 12 steps: a tip dipping a few mm in and out
   between two samples), on the two ticks' root poses, against hurt shapes within the move's reach (segment-capsule distance). A first touch of
   `(n, defender)` is a `Contact`. Positions are relative to the attacker (WorldPos deltas, never `Entity`).
6. **Contact order** (SK, R6 §7), the same for every `source`: dead → skip; defender `IFrames` open for the row's flags → no
   landing, pair unspent; guard move running, attacker within its arc, row not `Unblockable`: parry window open and row not
   `NoParry` → `defender_state.parry` ("Parry"), else raised (clock before this tick >= `raise`) → `defender_state.guarded`
   (C2b); critical eligibility → `Contact.critical`; then `rules.resolve_contact`.
7. **Outcome**: pool deltas on both sides; side from the hit direction in the defender's frame; death at health 0.
   `parried`: the defender's `guard_parry`, the attacker's `parried`. `guarded`: tier `Additive` and `guard_hit` (none: the
   guard holds); `guard_break`: tier `Large` and `guard_break` (else the Large reaction). Otherwise poise picks the tier
   ("Poise"); no pool: `max(rules hint or row tier, defender.min_tier)`.
8. **Apply**: the reaction becomes `ActionState::forced` for the next `Step`; hit-stop starts on both sides; presentation
   messages (`HitLanded { point, kind, tier }`, `CameraShake`, sound tag); stop length and every cue come from the hit-feel table
   ([combat-hit-feel.md](combat-hit-feel.md), C29).

Hit-stop: `ActionClock::rate` follows the curve (0 for `hold`, then `1 - (1 - u)^2` over `ease`), so windows, root motion,
slot progress and sweeps freeze together while input still latches. A new stop replaces a running one; Sim-owned
characters scale their intent by the rate; crowds shorten it later (R8 adopt 5).

## The rules seam

```rust
pub trait CombatRules: Send + Sync {
    /// Before the move's first hit window (classic decides hit or miss here). Modern: connects, strength 1.
    fn begin_swing(&self, swing: &Swing) -> SwingPlan;
    /// A sweep (or cone) met a defender, after the i-frame and guard tests.
    fn resolve_contact(&self, contact: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome;
    /// May `who` start a move of `class` now? Modern: stamina > 0 for costed classes. Classic: always.
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool;
    /// Pool cost of a move start or a hit window opening (`base` from the sheet, `strength` 0..1).
    fn cost(&self, who: &Fighter, base: f32, strength: f32) -> PoolDelta;
    /// Per-tick regeneration while regen is open.
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta;
}
```

- `Swing { attacker, move_key, strength, candidates: &[CharacterId] }` (candidates: a cone query for `source: Cone`, else
  empty); `SwingPlan { connects, strength, target: Option<CharacterId> }`.
- `Contact { attacker, defender, source, credit: Option<CharacterId>, move_key, hit: u8, strength, kind: TagId, mv, flags,
  guard_damage, poise, damage, push, critical: Option<CritKind>, point, direction, side, defender_state { guarded, parry,
  down, unaware, in_reaction, poise_broken } }`; `source: Sweep | Cone | Projectile | Beam | Area | Environment`
  (Projectile, Beam, Area: [combat-delivery.md](combat-delivery.md), C0c).
- `Outcome { landed: bool, defender: PoolDelta, attacker: PoolDelta, guarded: bool, guard_break: bool, parried: bool,
  critical: Option<CritKind>, damage: SmallVec<[(DamageType, f32); 3]>, buildup: SmallVec<[(StatusId, f32); 2]>, tier_hint:
  Option<Tier>, events: SmallVec<[TagId; 2]> }`; `PoolDelta { health, stamina, poise }`. `guarded` and `parried` are the
  rules' answers (their reactions play), so a classic rule can block with no guard move.
- Stats are the implementor's: the content's rules resource keeps its own per-character table keyed by `CharacterId`,
  refreshed in `CombatSystems::Stats` before resolve. The framework never reads stats. Random picks hash (seed, character,
  tick) (`sf_combat::roll`).
- **`StandardRules`** (modern, `sf_combat`): no hit roll; damage `attack x mv x strength x (1 - absorb)`; guarded: `x (1 -
  guard_absorb)` and stamina damage `guard_damage x 0.55 / guard_stability` (stability floor 0.1), guard break when that
  reaches 0 (C2b); `can_start` = stamina
  > 0 for Light/Heavy/Offhand/Dodge (the last action may overdraw, ER); costs = base; regen 45/s, x0.5 guarding. Content
  wraps or replaces it (stat bands, C5).
- `StandardRules` (C0a parts): poise damage = row `poise` x `Armor` scale; parry granted when offered; `combat.crit.*`
  multipliers; one damage entry of the content's default type, no buildup.
- `outcome_at_zero` and `lethality` on `Contact` / `Outcome` (C20): "Non-lethal and mercy".

## Stamina economy

Spend per hit at window open (attacks), at start (roll, backstep, jump while a hostile is near), sprint per second while a
hostile fighter is within 20 m (calm-world sprinting is free, ER). Start only while stamina > 0. Regen has no delay timer:
it opens at `Loco` or the move's first `Cancel(Move)`, so long recoveries also delay it (ER). Guard (C2b): regen x0.5,
blocked hits take stamina, 0 = guard break; raising a guard costs nothing and works at 0 (the next block breaks it, ER). Numbers come from content and rules; behaviour at 0 is the framework's.
Classic: `can_start` always true; fatigue scales effectiveness inside its rules.

## Poise

C3a, decision 2, owner Q2 (heavy armour shrugs off light hits). One system for player, NPCs, creatures and bosses; it
replaces "every unguarded hit staggers".
- **Data**: `PoiseSpec { break_tier: Option<Tier>, regen_delay, regen_per_s }`; pool `Vitals.poise` (max from content, C0d);
  row `poise` (default `mv x combat.poise.per_mv`); window `Armor(scale)`: poise damage x `scale` (hyper-armour, cast armour).
- **Unguarded contact**: the rules return `defender.poise`. Holds (cur > 0): tier `Additive`. Breaks: `break_tier`, else
  `max(row tier, min_tier)` one step up, `Knockdown` past `combat.poise.knockdown_overflow` x max; refill to max;
  `poise_broken` for `combat.poise.broken_s` (riposte-eligible). No pool (dummy, classic): row tier, as built.
- **Regen** after `regen_delay` from the last poise damage, at `regen_per_s`, through `rules.regen`.
- Bosses: large max, `break_tier: Knockdown` (ER stance break). Guarded hits cost stamina, not poise. A break inside a
  cast's `Armor` window cancels the cast (C8d, [combat-delivery.md](combat-delivery.md)).
- Tunables: `combat.poise.per_mv` (poise/mv, 0-100), `.regen_delay_s` (s, 0.5-5), `.regen_per_s` (max/s, 0.05-1),
  `.broken_s` (s, 0.3-3), `.knockdown_overflow` (x max, 0-2); all Guess.
- As built 2026-12-01 (C3a): `sf_combat/src/poise.rs` (`escalate`, `PoiseSpec` on `Fighter`, `PoiseTuning` in `Movesets`;
  defaults 10/mv, 2 s, 0.25 max/s, 1 s, 0.5), `Tier::raise` (caps at `Knockdown`); armour is a move field
  `armor: [(from, to, scale)]` beside `iframes` (lowest open scale wins), not a `WindowDef`; `Contact.{poise, armor}`,
  `DefenderState.poise_broken`, `FightState.{poise_hit, poise_broken_until}`, `RegenState::Poise`. A rules `tier_hint`
  still wins over the poise tier. Content pools (Morrowind armour → poise) are not set yet: every fighter has `poise: None`.

## Parry

C2d, decision 3, owner Q1 (a tight window on raising the guard, riposte, both views). No posture bar.
- **Data**: `GuardSpec { raise, arc_cos, parry_ticks }` (default `combat.parry.window_s`); row flag `NoParry`; slots
  `guard_parry` (defender, its windows hold `Accept([Riposte], ..)`) and `parried` (attacker).
- **Window**: guard clock `[0, parry_ticks)` from the press, overlapping the raise (Lies of P); none if the last raise was
  under `combat.parry.rearm_s` ago (no mashing). Tested before guarded (step 6).
- **Parried**: no damage of any kind to the defender; the attacker takes `combat.parry.poise` x its max poise, plays
  `parried` (a break escalates it) and is riposte-eligible for `combat.parry.riposte_s`. Classic: no window, never `parried`.
- Tunables: `combat.parry.window_s` (s, 0.05-0.3, Guess 0.13), `.rearm_s` (s, 0-1), `.poise` (x max, 0-2), `.riposte_s` (s,
  0.3-2); Guess.

## Criticals and finishers

C2e, decision 4, owner Q5 (heavy damage, a short warped finisher, never a cutscene).
- **Eligibility** (before `Step`, into `Sense.critical: Option<(CritKind, CharacterId)>`): `Backstab` = within
  `combat.crit.reach_m` inside the target's back cone (`.back_half_angle_deg`), or target `unaware` (content fills it from
  perception, adapter hook); `Riposte` = target `poise_broken` or parried, in reach, in front. Never down, dead or mid-finisher
  (`Finish` targets the Downed: "Non-lethal and mercy").
- **Move**: Light with `Sense.critical` set requests class `Riposte`; sheet `backstab` / `riposte` moves (`classes:
  [Riposte]`, predicate `critical`, rank over `light1`) have `Critical` rows.
- **Alignment**: the attacker is `Warp`-owned onto a victim-relative slot (`finisher.offset`), linear snap over
  `combat.crit.snap_s` (~0.2 s), then held; the victim plays a forced `(Critical(kind), side)` react or death clip,
  `Warp`-locked to the attacker. Both hold `IFrames(All)` while locked (ER [M]). A snap over `.max_snap_m` or a blocked end
  pose falls back to the normal attack.
- **Damage**: `Contact.critical`; the rules multiply. The victim ends in `PhysicsTakeover` (death or knockdown).
  Crime's sneak-attack multiplier is the content's backstab multiplier; stealth takedowns are backstabs, a non-lethal one
  with the row override `lethality: NonLethal` (C20, C15, C16).
- Tunables: `combat.crit.reach_m` (m, 0.5-3, Guess 1.5), `.back_half_angle_deg` (deg, 20-90, Guess 45), `.snap_s` (s,
  0.1-0.4, Reference ER), `.max_snap_m` (m, 0.3-2, Guess), `.backstab_mult` / `.riposte_mult` (1-5, Reference ER 2-3.5).

## Damage packet

C12, decision 5, owner Q6. Fields on `Contact` and `Outcome`, no second pipeline.
- `DamageType`, `StatusId`: content ids (`sf_ids`). Row `damage: [(DamageType, ratio)]` splits `mv`; absent, the default type.
- `Outcome.damage` is after the rules' armour and resistances (for `HitLanded`, sound, VFX); `defender.health` is its sum.
  As built 2026-12-22: `Outcome.raw` (the blow before guard, armour and resistances) and `Outcome.absorbed` (what armour alone took
  off, of what the guard let through) go beside it to `HitLanded`, before the difficulty, for gear that wears.
  `Outcome.buildup` goes to `sf_effects` as `(target, status, amount, credit)`; meters, procs and ticks are its own.
- The adapter owns resistances (C0d, C13); Buildup is adapter data, none shipped at first. 3 and 2 are capacities (consts; engine reason to state, else tunables); more types
  keep the largest, with a load warning.
- As built 2026-12-01 (C12): `sf_ids::{DamageType, StatusId}` (FNV-1a keys like `TagId`); `sf_combat/src/packet.rs`: `Copy`
  `DamageSplit` on `HitRow` and `Contact` (duplicates merge, ratios scaled to 1, > 3 types keep the largest: load warnings;
  negative ratio: load error), sheet `defaults.damage` (default `"physical"`), `Outcome.{damage, buildup}` capped by
  `add_capped`. `StandardRules`: one flat absorb for every type, `health = -sum`, no buildup. The hit event carries the
  packets since C15; not yet: `sf_effects` doesn't read the buildup. Tests: `tests/combat.rs` "Damage packet", `packet.rs` units.

## Non-lethal and mercy

C20, C21, decision 20 (owner 2026-11-26: fists hurt health, non-lethal damage at 0 downs, spare or finish as CP2077;
research `gameplay-2026-11-25/combat-nonlethal.md`, C-R3). Q10-Q15 answered as recommended (owner 2026-11-26; Q10: per-weapon tag
plus per-attack override for chokes and stealth knock-outs, no global toggle).
- **`Lethality { Lethal, NonLethal }`** (Q10): row field `lethality: Option<_>` (per-attack override: takedown, finisher)
  over the weapon's tag in the content's stats (fists, blunt, "subdue" items: `NonLethal`); default `Lethal`, no global
  toggle. Copied to `Contact` and `Outcome`; a buildup or DoT carries its hit's lethality (`sf_effects` request field).
- **Seam**: `CombatRules::outcome_at_zero(&self, contact, defender) -> AtZero { Death, Down(DownKind) }` when health
  reaches 0. `StandardRules`: `NonLethal` -> `Down(Knockout)`, else `Death`; `Fighter.always_recover` (content: essential)
  -> always `Down(Knockout)`. Classic (C5) answers with its own rules.
- **`Downed { kind: DownKind { Knockout, Yielded }, since, until: Option<Tick>, credit: Option<CharacterId> }`** beside
  `FightState`; feeds `defender_state.down` and AI41's downed flag; out of every token pool (C6a).
  - *Knockout*: health 0, the `Knockdown` forced move with `Owner::Physics` (C2c), held, no roll-out; `until` = now +
    `combat.downed.knockout_s`.
  - *Yielded* (Q11): only from a `Yield { who }` command sent by AI37 (humans, its morale threshold; C6 never yields);
    health kept, slot `react.yield` (cower), weapon sheathed, `until: None`.
  - Hits while Downed: `Lethal` -> death, unless `always_recover` (essential NPCs, companions by default: followers.md),
    which restarts the Knockout instead; `NonLethal` -> Knockout, `until` restarts. C2c's knockdown (a player invulnerable, others struck) is
    a standing fighter's poise knockdown (health > 0), not `Downed`: a downed foe is fragile (CP2077).
  - Exits (Q13): **Recovered** (Knockout past `until`: C2c get-up, health `.wake_health` x max; Yielded: no hostile within
    `.leave_m` for `.leave_s`, AI resumes the routine, content lowers disposition) emits `Spared { who, credit }`;
    **Finished** (C21) emits `Finished { who, by }`, then `Died`; any lethal hit: `Died`.
- **Finish** (C21, Q12): `CritKind::Finish` on a Downed target within `combat.crit.reach_m`, not `always_recover`, shown as
  a "Finish" prompt (`sf_interaction` focus); it runs the C2e path (`Warp` snap, `IFrames(All)` while locked, sheet
  `finish` move with a `Critical` row, always `Lethal`, victim's forced death clip from the downed pose). Leaving spares.
- **Events** (C15): `Downed { who, kind, credit }`, `Spared`, `Finished` beside `HitLanded`, `Died { killer }`; quest hooks
  read `Downed` as defeated; crime reads them in content (C23, Q14).
  - As built 2026-12-01 (C15): `CombatEvent::HitLanded` carries `credit` (the attacker for a weapon hit) and the
    `Outcome` packets as `Copy` `Dealt<DamageType>` / `Dealt<StatusId>` (`packet.rs`); a killing hit's `Died { who,
    killer }` follows it on the same tick. `sf_combat_bevy` maps them to entities (`HitLanded.credit/damage/buildup`,
    `CombatantDied.killer`). Combat noise is the content's (it reads `HitLanded`; combat-adapter.md C15). `Downed`,
    `Spared`, `Finished` are emitted by C20/C21, which build the state. Tests: `a_killing_hit_*` (core and app).
- **Co-op**: `Downed` is host state replicated with `FightState`; Finish is a client command the host validates like a hit
  claim. Player yield (Q15): `Yield` is a command on any fighter; no player input yet.
- Tunables `combat.downed.*`: `knockout_s` (s, 10-600, Guess 90), `wake_health` (x max, 0.05-1, Guess 0.25), `leave_m`
  (m, 5-100, Guess 30), `leave_s` (s, 1-60, Guess 10).

## Push and environment contacts

C9, C10, decision 12 (owner 2026-11-12 "dedicated kick with physics pushes"; Dark Messiah).
- **Push**: `Kick` moves and shield bash carry row `push: (impulse, up)` (N s along the hit, upward tilt). Landing sets the
  defender's `pushed_by` for `combat.push.credit_s`; Knockdown → `PhysicsTakeover { impulse, point }` (C2c), lesser tiers
  scale the reaction's root motion (cap `combat.push.max_shove_m`).
- **Hazards**: `sf_interaction` data (IN28) `Hazard { kind, damage: [(DamageType, f32); ≤3], every: Once | Interval(s),
  lethal }`. A body inside one (walking or ragdolled) gets `Contact { source: Environment, credit: pushed_by }` through the
  same order (attacker = a stand-in `Fighter`); i-frames apply, guard and parry don't. Thrown bodies and props (IN36) above
  `combat.push.body_hit_mps` are Environment contacts credited to the thrower.
- **Credit** reaches `HitLanded` and `Died { killer }` (C15, C16); a fall death reports `pushed_by` as the killer.
- Tunables: `combat.push.credit_s` (s, 1-10, Guess 3), `.max_shove_m` (m, 0.2-3), `.body_hit_mps` (m/s, 2-15); Guess.

## Consumables mid-fight (C32)

Decision 22 (owner 2026-11-30: drinking or eating is an upper-body `UseItem` move you can walk during, with a commit
window; a poise break cancels it; whether the item is lost is a tunable, default lost after the sip tick; classic applies
instantly). Research: `gameplay-2026-11-30/combat-review.md` (gap row "Healing / consumables", question 4).
- **Reuse check**: Bevy 0.20 has no ability or item-use layer, no maintained crate has one (decision 1's survey); the
  action layer, the poise armour and the inventory's host path (`mw_rpg_bevy::item_use`, below) are ours and reused.
- **Canonical technique**: an ability that plays a montage and applies its effect at a point in it, ended early by an
  interruption callback (UE Gameplay Abilities `PlayMontageAndWait`: `OnInterrupted` fires when another montage overrides
  it; dev.epicgames.com UAbilityTask_PlayMontageAndWait, search text). Elden Ring commits the player to the drink and
  enemies read its start (PC Gamer "Elden Ring dataminer explains why enemies smack you when you reach for a potion",
  search text only: U). Whether ER refunds an interrupted flask was not found in any source read (U): the default is the
  owner's.
- **Move**: a sheet move with `classes: [Item]` and `use_item: (sip: s)` (move time; clip time when the move has AN34
  `phases`, as its hits). Today every sheet move compiles to `Owner::Clip` with `steer: false` (`sf_combat` sheet.rs
  `compile`): C32a adds `MoveDef.move_scale: Option<f32>` (the field combat-delivery.md's bows and casts name
  `MoveSpec.move_scale`); `Some(s)` compiles to `Owner::Sim` with `steer: s > 0` and `MoveRule.move_scale = s`, `None`
  stays `Clip`. `sf_action` step 9 applies it where the hit-stop rate already scales the intent: below 1 the gait caps
  at `Walk` (no run, no sprint) and the velocity × `s` (roadmap section 3 Q3 "slowed walk"; 0 = rooted). Its clip plays
  on the upper body over locomotion (`MoveRule.layer: Upper`, default `Full`): the host plays it in the graph's masked
  `upper` slot instead of the full-body slot. The press starts it only when the host offers an item (the host's
  `Combatant::withheld` holds `Item` back otherwise: no quick item, none left, hands busy).
- **Commit**: no `Cancel` window opens before `sip` (load warning otherwise); after it the sheet's `Cancel([Move, Dodge,
  ...])` windows apply. What keeps it going is the poise pool (C3a): while the pool holds, every unguarded hit is an
  `Additive` flinch whatever its row tier (`PoiseResult::Held`; the reaction table has no `Additive` rule), so no forced
  move starts; its `armor: [(0.0, End, scale)]` row scales the poise damage taken so the pool holds longer. Any hit that
  finds a reaction rule ends the move: a poise break, a fighter without a pool (its row tier, `Small`+), a rules
  `tier_hint`, death.
- **Spend and apply**: `CombatEvent::ItemUse { who, spend, apply }`. Default: one event at the sip tick with both (an
  interrupted drink keeps its item and applies nothing). `combat.use.spend_on_start` (bool, Guess false; true = the item
  is spent when the move starts, the Souls rule) splits it: `spend` at the start tick, `apply` at the sip if reached. An
  interruption before the sip sends `ItemUseCancelled { who }` (HUD, AI). The framework never names items: which stack
  the move uses is host state (the quick item at the press).
- **Classic** (C5): content without a `use_item` move applies on the press (no move), as OpenMW's `ActionApply`.
- **Morrowind** (combat-adapter.md "Consumables (C32)"): the clip is a key-pose `drink` (AN37 `PoseSeq`: hand to mouth,
  tilt, lower; Morrowind has no drink clip); `spend + apply` is the inventory's own host request (`UseItemRequest` →
  `apply_item_use`: one piece off the stack, the potion's effects on the drinker, `ItemUsed`).
- Tests (C32a): exact ticks of `ItemUse` (sip, also under a hit-stop) and none after an interrupt, `spend_on_start`
  split, Additive flinch keeps the move, a no-pool fighter's `Small` hit ends it, the walk speed cap (a run stick gives
  walk × scale), a `None` move stays `Clip`; owner CB-17 (C32b): drink while the sparring partner swings, both views.
- *Review C32-R (2026-12-01)*: checked against `sf_action` rule.rs/step.rs, `sf_combat` sheet.rs/step.rs/poise.rs/react.rs,
  `mw_player_bevy` avatar.rs/combat.rs, `mw_controls_bevy`, `mw_rpg_bevy::item_use`, `mw_graphs::poses`; fixed the
  owner/steer compile, the speed cap's home, the interruption rule (no "`Large`+": a held pool is always `Additive`).
- *As built C32a (2026-12-01)*: `sf_action` `MoveRule.move_scale` (load-checked [0, 1]) + `Layer` (step 9 `slowed`);
  sheet `use_item`, `move_scale`, `layer` (`MoveSpec.sip`; a cancel before the sip warns, a sip past a short clip warns
  and lands on the last tick, C32b); `sf_combat::item_use`
  (`track` after vitals, before contacts: a sip and a hit on one tick, the sip lands; `FightState.using`), tunable
  `combat.use.spend_on_start`, `sf_combat_bevy` `ItemUse` / `ItemUseCancelled`. Tests: `sf_action` `tests_move_scale`,
  `sf_combat` combat.rs "Consumables mid-fight (C32)" (sip = start + 47 ticks for 0.8 s).

## Views

Decision 19 (owner 2026-11-26, Q7-9; research `gameplay-2026-11-25/combat-views.md` §3).
- **View-independent** (identical for player, NPC, remote player): `ActionState`, `FightState`, moves, clocks, windows,
  i-frames, hit-stop, root motion, contacts, poise, parry, criticals, damage, stamina, tokens, the body's clips. `sf_combat`
  and `sf_ai` have no view input.
- **Per-view profile** (input and presentation data, `sf_action_bevy` and `sf_camera_bevy`, never `sf_combat`): targeting
  (third person lock-on + flick; first person soft aim 3 m / ±30 deg and the 45 deg look limit, built), facing source
  (`face_view` in first person), the dodge's presentation, camera (FOV, shake, comfort) and feedback (trails, VFX, haptics).
- **One dodge** (C18, Q7): one `MoveSpec` (timing, i-frames, cost; CB-6) in both views; the body plays the roll clip, so a
  partner sees a roll; the first-person camera follows a side-dash path along its root motion, no tumble
  (`camera.fp_dodge.{lateral_m, dip_m, roll_deg}`, Guess). Locked 4-way rolls exist only in third person.
- **Switching mid-fight** (Q8): instant; the running move keeps its clock, windows and yaw; only presentation and the next
  steering input change. Entering first person drops the lock that tick (contacts never read it).
- **No view-aware AI** (Q9: fragile in multiplayer): first-person fairness = cues every player gets (C19: audio telegraph
  at windup start, hit-direction indicator from `HitLanded.direction`) + the view-independent token cap (C6a, C0b).
- **Feint and morph** (decision 7, C11): sheet data in both views, gated by input scheme: feint = a windup `Cancel` closing
  `combat.feint.cutoff_s` before the first hit window (s, 0-0.2, Reference Mordhau); morph = chain `next` by look delta.
- Co-op PvE allows mixed views; a host "force first person" option only if PvP ever exists.

## Lock-on and camera

The third-person profile of "Views"; contacts never read the lock.
Lock acquire, break (20 m, 1.5 s unseen, death, traversal), framing, locked locomotion and soft aim as built:
[history](archive/combat-history.md) "Lock-on and camera as built (moved from combat.md 2026-11-26)". Left: C4c.

## Attack step-in (C4w)

Owner Q2 2026-11-25: an attack commits "with a short step-in". Swing clips with no net travel (Morrowind's go out and
back, 0.02-0.52 m, so they play `root_scale` 0: `bevyrrowind/docs/specs/combat-clips.md`) would otherwise swing in
place at a target one step too far.

**Sources (read 2026-12-01).** UE Motion Warping: a montage window, placed from near the start to the moment the strike
lands, adjusts the root so it lines up with a named warp target, with Warp Translation and Ignore Z switches
([UE docs](https://dev.epicgames.com/documentation/unreal-engine/motion-warping-in-unreal-engine),
[`URootMotionModifier_Warp`](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/MotionWarping/URootMotionModifier_Warp);
search summaries, U). Sekiro-like rules (R6 §5, `superfargoth/docs/research/animation/06-souls-combat-feel.md`, from
sekiro-rs `2ad2539`): tracking is yaw, separate from translation; the translation toward the target is clamped and
deliberately falls short of a far target; with no target nothing changes; the late-roll gap comes from tracking that
stops before the strike. Skyrim's True Directional Movement mod corrects melee angle toward an enemy without a lock
([Nexus](https://www.nexusmods.com/skyrimspecialedition/mods/51614), U). No sourced numbers for any shipped game: the
defaults below are `Guess`, tuned live at CB-1r. Elden Ring and God of War tracking values: not found, dropped.

**Canonical technique, adapted.** A UE-style warp window, but additive and clamped rather than snapped: an `Owner::Clip`
window `Step { max, stop, cone }` (`sf_action::WindowKind`, values in the window, cm and deg as integers like
`Turn`). Each tick the window overlaps (move time, so `TimeWarp` and hit-stop apply: a held clock steps nothing), with
`f` = this tick's facing after the `Turn`/`NoTurn` and clip yaw, and `T` = the lock target, else an attack's soft-aim
target (the same `Sense` fields the `Turn` windows read), planar:

1. No `T`, or `T` outside `cone` (half-angle from `f`): no step.
2. `need = dot(T, f) - stop`; `need <= 0`: no step.
3. `step = min(need * dt / (end - t0), max * dt / (end - start))`, added to the clip's root delta along `f` (after
   `root_scale`). `dt` = the tick's overlap with the window.

So the step spreads what is left of the gap over what is left of the window (it arrives at the window's end, as UE's
warp does), never travels more than `max` over the window (the cap is a speed), and never ends closer than `stop` along
the facing: with `T` at angle θ the end distance is ≥ `stop`, so it never passes through the target. It moves along the
facing, not toward `T`: inside `NoTurn` (`Max Attack`..`Hit`) the line is committed and a target that rolls aside makes
`need` shrink or leaves the cone instead of being chased (R6 §5's late-roll gap). Stateless (reads `Sense` and the
clock), so no `ActionState` field and no save change; the mover's collide-and-slide still stops it at walls.

- **Data.** Sheet `WindowDef::Step(max_m, stop_m, cone_deg, from, to)`, validated at load (finite, `max`, `stop` ≥ 0,
  `cone` ≤ 180; two `Step` windows that overlap on one slot are a load error). The game cooks it on attacks (`bevyrrowind/docs/specs/combat-clips.md`): `Min Attack`..`Hit`, values
  from `mw.combat.clips.step.max_m` (m, 0-2, 0.4, Guess: also the speed cap, ≤ ~1.3 m/s on light1's 0.31 s window, about
  a walk, since the swing's feet stay planted), `.step.stop_slash_m` / `.stop_thrust_m` / `.stop_chop_m` (m, 0.6-2.5,
  1.4 / 1.7 / 1.1, Measured: where each swing kind lands with no step, less 0.1 m, BG-123), `.step.cone_deg` (deg,
  0-90, 45, Guess: wider than the 30° soft-aim cone so a locked target still inside the `Turn` catch-up is stepped to).
  BG-123 (owner 2026-12-01: the player slid forward during attacks): the first defaults (0.75 m, one 1.1 m stop) skated
  0.67 m at up to 2.4 m/s from 1.8 m into a range the slash already reached. Morrowind swings yaw the root ~10-20° by the
  hit, so the step along the turning facing closes 80-100 % of its gap. The feet still slide over what is stepped: foot
  IK on swings is B5 (BG-137).
- **The blade in the hand** (BG-455, 2026-12-23). `stop` is measured with one weapon; the shell measures the running move
  with the held one against the target's own limbs (`npc::blade_reach`, cached per move) and sends `Sense::held_stop` = that
  less `combat.step.reach_inset_m` (0.25 m, Measured). The step ends at the nearer of the two, so a dagger steps in closer
  and a longer blade changes nothing.
- **Views.** One rule for both (decision 19). In first person the attack squares up to the view and the soft aim picks
  along the view (`sf_combat/src/aim.rs`), so the step goes where the player looks; the camera rides the body forward
  and is never turned.
- **NPCs** use the same window on their sheets, toward their lock target. **Co-op:** gameplay root on the fixed tick
  from host-sensed targets; a remote target is the interpolated one, with a small correction
  (`superfargoth/docs/research/coop/README.md`).
- **Scale lunge** (action.md `lunge(min, max, standoff)`): stays designed for clips with real travel; not built.

As built 2026-12-01 (C4w): `WindowKind::Step { max_cm, stop_cm, cone_deg }`, `sf_action/src/step.rs` `step_in` (called
from `write_clip`, after the yaw); sheet `WindowDef::Step` (one per move, inside one slot, else a load error); Morrowind
cook `mw_combat/src/windows.rs` `cook_attack` + the three `mw.combat.clips.step.*` tunables, authored in `sword_1h.ron`.
Tests: `sf_action` `tests_step` (exact travel at 1.0 / 1.5 / 2.0 / 4.0 m, cone, no target, soft aim on attacks only,
hit-stop, first person), `sf_combat` `a_step_window_compiles_into_its_slot_and_bad_ones_are_refused`; on the baked clips
`mw_exterior_bevy` `the_step_in_closes_only_the_gap_beyond_the_blade` (BG-123: never past the stop or the cap, lands,
no step inside the stop or without a target) and `bg123_landing_reach_without_step` (measurement).

## Blows up and down (the lean and the look)

One fight, two ways to say where a blow goes; both end in the same `FightState.lean`, which bends blade, trunk and sweep, so
nothing in the fight asks which view it is. (decided by the agents, owner to confirm)

- **Toward a target** (`combat.lean.enabled`, off): third person, NPCs, scripts. The smallest bend with which the move's own blade
  goes its radius deep into the target, where the target will be by then at its present speed (stopped where the two bodies touch); solved until the first hit window
  opens, then held, so a target that turns off in the window is not chased.
- **Where the command points** (`Command::swing_pitch`; `combat.lean.view_pitch.enabled`, off): the first-person input shell
  writes the look's pitch, nobody else writes it. The blow follows it to the end of its last window, at `combat.lean.rate_deg_s`
  like every lean and as far as the sheet's `lean` bends (sword: 55 degrees down, 25 up; an attack's `look` keeps the view within -45
  and 20). Nothing is held: the player aims. Source: Team Fortress 2 reads the view pitch at the moment a melee hit lands
  ([source-sdk-2013 `tf_weaponbase_melee.cpp`](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115/src/game/shared/tf/tf_weaponbase_melee.cpp#L423)).
  Elden Ring, Dark Messiah, Chivalry 2, Mordhau and Avowed were not sourced.
- **Drawn:** the trunk's `AimPitch` for everybody but the own eyes, whose arms hang on the look already. The trunk bends at 0.78 of the
  height, the eye sits higher and does not sink with the knees, so the blade passes somewhat under the crosshair; how much on the real clips is
  not measured.

Tests: `sf_combat/tests/combat/lean.rs`; the walk to both dummies of `level-sparring` in both views, `sparring_heights_tests.rs`.

## Reactions, ragdoll and Delirium

`Tier { Additive, Small, Medium, Large, Knockdown, Death }` x `Side { Front, Back, Left, Right }` (ER four tiers plus SK's
additive minimum, R6 §7). The sheet's `reactions` table maps (tier, side) to a forced move; a missing side falls back to
Front, a missing tier to the next lower.
- **Additive**: no state change; presentation kicks the graph's cosmetic `HitReact` springs (`sf_anim_bevy::Hit`). Guard
  hits at minimum (C2), armor-clamped hits (C3).
- **Small / Medium / Large**: forced `Clip` moves, not cancellable (action.md category `Forced`), with their own root motion
  (`root_scale` keeps the push short) and windows (`Cancel(Dodge)` late in Large for a roll-out). Each sheet entry is
  `(slot, rate, free_s)`: the reaction's cancels open at `free_s` played (AN35).
- **Knockdown / Death**: a forced move with `Owner::Physics`: `sf_action` emits `PhysicsTakeover { impulse, point }` and
  holds the move until the shell's hand-back; a player is invulnerable while down, anybody else is struck (below); a roll-out window
  on the get-up. The content routes it to its ragdoll (Bevyrrowind: walkers' powered ragdoll or Delirium, combat-adapter.md).
  *Struck while down (owner 2026-12-26, `sf_combat/src/down.rs`):* the i-frames of a knockdown and its get-up count for whom
  `combat.down.struck` [on: everybody but players] and `combat.down.struck_player` [off] leave them; a dodge's always count.
  A blow at one that lies takes health and may kill; no reaction, no second knockdown, no poise. `defender_state.down` reaches the
  rules as before, so Morrowind's x 1.5 counts. A body under physics is met where it lies (`Lying`: its place and limbs, told by
  the host each tick), one that only plays its clip in the clip's pose. A death asks the physics layer again.
  *As built C2c (framework, 2026-12-01):* a reaction entry with `get_up: (slot, rate, roll_out, free)` compiles to a
  `Physics`-owned down move (its slot loops, i-frames `All` to the end, out only on `ExitOn::HandBack`) and a forced
  get-up Clip move: i-frames to `roll_out`, `Dodge` accepted and cancelling from it (the roll-out), `REACTION_FREE` from
  `free`. The combat step sets `ActionState::push` (point, direction, the row's mv, `terminal` on a kill) with the forced
  move; a Death with no entry of its own falls back to the knockdown's. Reaction free points now accept their classes
  too (before, a press there never latched). Get-up i-frames to the roll-out: a downed player is never hit before it
  can act (ER gives i-frames on the get-up's first frames, cyberpost.co "invincibility frames in Elden Ring", search
  text only: U). Tests: `sf_combat` `a_knockdown_*` (2), `sf_action` `a_physics_owner_needs_a_hand_back_exit_*`.
- **Backstep** (C2c): a sheet move with `still: true` (`Entry::still`: the stick inside the deadzone, else
  `Refused::Still`) ranked above the roll: a dodge with no direction backsteps, with one rolls (Elden Ring: Sportskeeda
  "How to sprint in Elden Ring", a tap without a direction backsteps). Test `a_neutral_dodge_backsteps_*`.
- **Physics tint**: a Medium or Large reaction may add a Stagger tint over its clip (the clip stays the move and the
  fallback; owner 2026-11-26); Knockdown/Death promote it to the takeover: [physics-tint.md](physics-tint.md) "Hits".

## Animation integration

- Clips play in the graph's full-body montage slot, `Progress` root mode, playhead = chain progress on the action clock
  (`set_slot_progress`), as the mantle does (action.md "As built (A2 slice 2)"); cancels blend in ~0.1 s (R6 adapt).
  Classic content may use an upper-body slot over locomotion.
- **Draw / sheathe** (built 2026-11-05; [history](archive/combat-history.md) "Draw / sheathe as built"): an upper-body clip
  over locomotion, timed on the fixed tick from the baked attach key (`sf_character::ReadyChange`).
- Slots `kind.family.variant`: `attack.<sheet>.<move>[_rec]`, `dodge.roll.{fwd,left,right}`, `react.<tier>.<side>`,
  `guard.<sheet>.{raise,idle,hit,break}`.
- **Sources**: the content's animation-sources manifest, first present wins, then `ClipFallback::Clip` or `Drop`; dropped
  slots leave the chain, a move with every slot dropped is not loaded.
- **LaFAN1-optional rule**: a LaFAN1 (or any private-only) candidate needs a non-LaFAN1 candidate or a content fallback
  after it, checked at load. No C1 slot uses LaFAN1; later: falls, get-ups, stumbles.

## Co-op

Host-authoritative (action.md "Co-op readiness"). Client-predicted: own move starts, clocks, stamina costs, i-frames, own
hit-stop. Own melee contacts are claimed by the attacking client and checked by the host; host only: NPC sweeps, rules,
pools, reactions, deaths, lock validity. `FightState` replicates beside `ActionState`.
Poise, parry, criticals, buildup, push credit and `Downed` are host state. Hit authority: net.md "Hit authority" (C0e, decision 15).

## Tests

Logic keeps exact assertions; feel tests assert sanity and print measurements (`#[ignore = "measurement: ..."]`). Scripted
`Command` streams run through `sf_action::step` + `sf_combat::step` headless (ER `fec0975`).
The C1 test list (chain, tap/hold, sweeps, stamina, hit-stop, seam, determinism, latency, measurements): [history](archive/combat-history.md)
"C1 test list"; each slice's tests are in its as-built notes.

## Owner checks (CB-*)

In `bevyrrowind/docs/visual-checks/combat.md`. The spec's old "CB-6 classic swing" is CB-14; CB-6 is the confirmed roll.

| ID | Checks (slice) |
|---|---|
| CB-1, CB-2, CB-3, CB-3a, CB-6 | confirmed: light chain + roll + hit-stop (C1b; re-check on Morrowind clips), lock-on (C1c), draw/sheathe, sparring reactions (C2a), spammable roll |
| CB-3b, CB-3c | guard + still pose + break (C2b, C2b2; partial); backstep, knockdown, get-up (C2c) |
| CB-4, CB-4b | heavy, charge, openers (C3b, C3c); greatsword, spear, fist (C3d) |
| CB-5, CB-5b, CB-5c | first-person soft aim, look limits (C4, C4b); lock flick switch, shake (C4c) |
| CB-5d, CB-5e | feint and morph in both views (C11); first-person side dash (C18) |
| CB-7, CB-7b | duelist (C6e); audio telegraph, hit-direction indicator (C19) |
| CB-8, CB-8b | parry and riposte (C2d); backstab and riposte finishers (C2e) |
| CB-9, CB-9b | kick (C9); kick into a hazard, credited kill (C10) |
| CB-10, CB-11 | poise (C3a); creature fighters, boss phases (C6f) |
| CB-12, CB-13, CB-14 | bow (C8b); cast over locomotion (C8d); classic swing (C5) |
| CB-15, CB-16 | fist knockout and wake-up (C20, C22); finish or spare a downed or yielded foe (C21) |

## Build plan

| Slice | Deliverable | Test | Visual check |
|---|---|---|---|
| **C1a** core | `sf_action` vocabulary, `Clip` owner; `sf_combat` sheet, vitals, sweeps, contact order, `StandardRules`, hit-stop | headless | none |
| **C1b** player vs dummy | `sf_combat_bevy`, game glue, dummy, level `arena`, stamina bar | 3-hit chain lands 4 hits | CB-1 |
| **C1c** lock-on | built (parts 1-4); strafe clips C1c-2b | breaks past 20 m, on a mantle | CB-2 |
| **C2** guard, reactions | **C2a**, **C2b** built 2026-11-10; **C2c** backstep, knockdown via `Physics` | contact order; guard break at 0 | CB-3a, CB-3b, CB-3c |
| **C3** heavy, openers, poise | C3a-d (poise, heavy + charge, openers, second classes) | second class adds no code | CB-10, CB-4, CB-4b |
| **C4** targeting | soft aim, C4b built; C4c flick switch, shake; per-bone hurt shapes (S5); **C4w** attack step-in ("Attack step-in") | flicked side; soft-aim pick; exact step travel | CB-5, CB-5b, CB-5c; step-in at CB-1r |
| **C5** classic rules | classic `CombatRules` (game side), cone contacts, Classic profile | formula tests | CB-14 |
| **C6** NPC combat | tokens, picker, skill, telegraphs: [combat-npc.md](combat-npc.md); per-rig sheets | baked reach and recovery | CB-7 |
| **C7** net | host-authoritative hits, own-start prediction (co-op phase F) | replay determinism | none |

action.md E1 = combat C1-C3 (windows, sheet, light/heavy/dodge/guard), E2 = C1c + C4 (lock-on, soft aim), E3 = C6.

Lane slices, order = `docs/roadmaps/combat.md` stages (depends and verify there): C2b2 still guard + regen delay; C2c
backstep, knockdown; C2d parry; C2e criticals; C3a poise; C3b heavy + charge; C3c openers; C3d second classes; C4c
third-person profile; C8a-e delivery ([combat-delivery.md](combat-delivery.md), C0c); C9 kick; C10 hazards; C11 feint and morph; C12 damage packet; C13 Morrowind
damage mapping; C14 prop targets; C15 hit and death events; C16 offences; C17 NPC fighters without AI; C18 first-person
dodge; C19 threat cues; C20 non-lethal outcome + `Downed`; C21 Finish (mercy); C22 Morrowind non-lethal mapping; C23
downed offences.
C6a-f and C19 are designed in [combat-npc.md](combat-npc.md) (C0b).

## As built by slice

Built: C1a, C1b, C1c parts 1-4, C4 soft aim, C4b, C2a, C2b. As built, tests and what is not built: [history](archive/combat-history.md)
"As built by slice (moved from combat.md 2026-11-26)" and the entries above it.

## Open questions

None open. Questions 1-3 (co-op hit-stop, missing clips, poise numbers) are answered: [history](archive/combat-history.md)
"Open questions answered (moved from combat.md 2026-11-26)". Non-lethal: Q10-Q15 answered (owner 2026-11-26): "Non-lethal and mercy".
