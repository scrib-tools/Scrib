> **Status, 2026-12-23** (plan for enemies that cast flying spells, and the next combat rows; read only, nothing built; the spec `superfargoth/docs/specs/combat-delivery.md` wins). All decisions by the agents, owner to confirm.

# Plan: next combat work (2026-12-23, read at 254806fa0, nothing built or run)

Short paths: `rpg/` = bevyrrowind/crates/mw_rpg_bevy/src, `pl/` = bevyrrowind/crates/mw_player_bevy/src, `cb/` = superfargoth/crates/sf_combat_bevy/src, `sc/` = superfargoth/crates/sf_combat/src.

## Part 1: open rows, no new clip, no look needed first
Openness = grep of the combat crates, not a full read. The enemy caster (Part 2) comes before all of them.

1. **C26 perfect dodge**: a last-moment dodge pays (stamina back, counter window). S-M. I-frames and spec `combat-perfect-dodge.md` exist, no code but a field in `difficulty.rs`. Touches the contact step: #8, #10.
2. **C25 guard counter**: a strong answer straight after a block. S. Guard, `Accept` windows and heavy exist; reuses the heavy's clip. Roadmap ties it to C2b2 (feel gate): build off. Conflict: #10 (`sheet.rs`).
3. **C20 knock-outs** (rules half): fists and blunt weapons down people instead of killing. L, split it. `pl/takeover.rs` has `Downed`; no `Lethality`. Conflicts: #26, #18 (`npc_fighters.rs`), saves.
4. **C10 hazards**: spikes and fire hurt whoever is pushed in. M. Knockdown push exists; no `Environment` source (`sc/sheet.rs:95` has Blade and Shot only). The kick itself (C9) needs a clip. Conflicts: few.
5. **C28c difficulty in the options**: S. Data and functions exist (`sc/difficulty.rs`), the row does not (options not checked). Conflicts: #27, #22, #19 (option pages).
6. **C19 rest, a sound as an enemy winds up**: S. The side a hit came from is built (`pl/screen_edges.rs:7`), no audio telegraph found. Conflicts: none seen.

Table out of date: C16 is built for hits (`mw_crime_bevy/src/witness.rs:97`), C8e works for archers. Parry (C2d), kick, finishers wait for clips or the feel gate.

## Part 2: enemies that cast flying spells

### What is there
- **Spell lists: imported.** `rpg/stats.rs:80` `actor_spells`: NPC = by skill (autocalc) + race powers + record; creature = its record. `attach_actor_stats` (`:370`) learns them into `Effects.book` on every NPC and creature, saved per placement.
- **Magicka: there.** The same entity's `Stats`, `Role::Mana`. Combat regen covers fatigue only (`mw_stats/src/derived.rs:135`), so a mage has a finite number of casts.
- **A cast is generic below the request.** `EffectOp::Cast` on any `StatOwner` checks book, recharge, silence, cost, spends and answers `Touch` or `Launch`; `deliver_casts` and `bolts::Launcher` find any caster.
- **Player-only:** `apply_cast_requests` (host owner fixed, `Update`), `readied.rs` (choice, cue, sound at the listener), `withhold_cast` (`With<PlayerBody>`, `pl/combat.rs:1029`), skill training (right so).
- **Three traps:**
  1. A sparring partner's `Stats` are on its avatar child, so `Launcher` says "no body to cast from" and a bolt that hits it lands nothing. Fix: `owner_of` in `bolts.rs` also reads the body's `CombatSheet.owner` (`pl/vitals.rs:41`).
  2. Cast moves are `category: Interact` (`sword_1h.ron:216-230`). The brain's `running` knows only `Attack` (`cb/npc.rs`, "The picker"): it would press the next attack in mid-cast, and `phase_of` reads a cast as Idle.
  3. A bolt flies along `command.view` one or more ticks after the release (`bolts.rs` `launch`): an enemy's aim must be latched at the release.
- **Clips:** people have `cast.self|touch|target` (`base/animation/sources.ron:866-879`, Morrowind `SpellCast`, 2.0 s, release 0.93 s), shared by bow, crossbow and thrown. **Creatures: none in a slot.** `creature.ron` has only `Attack1-3`; the creature graph names `SpellCast@*`, which rigs really have it needs the install. A creature on `Attack1` as its cast is slice 6, data only.

### How OpenMW chooses (ca5e2576)
`prepareNextAction` rates every potion, magic item, weapon and spell and takes the best one: https://raw.githubusercontent.com/OpenMW/openmw/ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f/apps/openmw/mwmechanics/aicombataction.cpp . `rateSpell` gives 0 to anything but a Spell, to race powers, to one still active on its target and to one with no chance or magicka, else effect rating x chance (`spellpriority.cpp:141-167`, same folder).

### Decisions (decided by the agents, owner to confirm)
1. **No new kind of row, but a new move kind for the brain.** A row names a cast move (`cast_target`); `MoveSpec.release` (`sc/sheet.rs:532`) marks it. `draw` does not fit: no hold, no strength, no reload, no arrow. *Reason: the player's own move.*
2. **The host offers, the picker decides.** Framework component `CastReady`: per way out (`variant`) whether something is ready and, for a bolt, its `Ballistics`, muzzle, radius. The brain writes `ActionVariant` with the press. *Reason: combat stays free of spells; tactics stay a file.*
3. **Choice of spell** (host, per way, between moves): known, class Cast, not a race power, `plan` = Ready, first entry of that way, hurts health, not still active on the target; the highest mean magnitude x duration; ties by id. *Reason: OpenMW's filters, one number; it does not know the player's resistances.*
4. **First slice: target spells that damage health.** Then self (heal), then touch. The rest later. *Reason: the bolt is what the player sees and can dodge.*
5. **Cast rows go into `sword_1h.ron`.** Without `CastReady` they have no reach, as a draw without a launcher. *Reason: out of magicka or silenced it fights on with what it holds, no second table, no switch of sheet.*
6. **It keeps its distance while it can still cast:** in `pick`, a row that shoots or casts and only cools down makes the fighter wait at its band instead of closing for a blade; blades in reach still win. *Reason: else a mage casts once and runs up. Overlaps the archers' S8 slice 6: build it once.*
7. **Token `Ranged`; `Charged` when the burst is >= `big_area_m`**. Held from press to release. *Reason: the spec's pool rule.*
8. **Telegraph = the clip's 0.93 s** plus the hand particles. The cast reads as `TargetPhase::Casting`, the player's too.
9. **Line of sight and lead: the archer's**, `ShotLine` and `LeadTuning`, over "launcher or cast flight". Blocked: no start; blocked during the cast: it finishes where it last aimed. *Reason: a cast cannot be held.*
10. **Stagger breaks it, nothing is spent** (cost falls at the release, `CastMoment::Cancelled`); the row's cooldown stays. No cast armour yet.
11. **Bystanders:** a bolt and its burst hurt anyone, as the player's. A bystander blames the mage (`cast/harm.rs`, `AiDamaged.by`) and may turn on it; crime files the player's harm only. The mage does not start with an ally in the line; it does not check the burst's radius around allies or itself until slice 3.

### The player's answers
- **Dodge:** works, i-frames let bolts and bursts through. **Wall:** works, bursts ask for line of sight.
- **Block: does nothing.** `bolts::land` inflicts whatever the guard; `Outcome.deliver` of the spec is not built. Slice 5, else the shield feels broken.
- **Resist, reflect, spell absorption:** rolled in the effects step when the entries land (`sf_effects/src/standard.rs:141`, `mw_effects/src/cast.rs:378`), whoever casts. Test it with an enemy caster in slice 1.

### Data and tunables
- `tactics/sword_1h.ron`: `(move: "cast_target", token: Some(Ranged), band: Some((5.0, 20.0)), cooldown_s: 3.0)` (guesses); later `cast_self` with `gates: [SelfHealthBelow(0.4)]`, `cast_touch` with `Melee`.
- Level spawn points: `knows: ["<spell>"]` beside `carries` (`sf_level`; #8 and #24 edit that file). Level `mage.ron`, kit, scene `level-mage`, the next free CB number.
- `magic.npc.enabled` (bool, **off**; also needs `magic.bolt.enabled`), `magic.npc.choose_every_s` (s, 0.1-5, 0.5), `combat.delivery.area.big_area_m` (m, 1-20, 4; in the spec, not declared in code). All Guess, live, in the game `CATALOG`.

### Slices (one commit each; tests headless, made-up names)
1. **A visible enemy caster.**
   a. Framework: `cb/npc_cast.rs` (`CastReady`, a `CastRun` like `ShotRun`), `phase_of`, `running`, `ShotLine`, decision 6 in `sc/npc.rs`. Tests "spark"/"hexer": casts in band; no second press in mid-cast; stagger gives the token back; not ready = swings; ally or wall in the line = no start; holds its distance while cooling.
   b. Game: `rpg/cast/fighters.rs`: choose, write `CastReady`, latch at `Start`, at `Release` write the `Cast` op in `FixedUpdate` (seed from owner id and tick) with the aim latched; `owner_of` fix; cast sound at the body. Level, scene, visual check, `knows`. Tests: magicka falls by the cost; at 0 it swings; the bolt hurts the player's sheet; a dodge takes nothing; a reflecting player hurts the caster; an override of the switch changes it.
   Two commits; b is what the owner sees.
2. **People of the world cast:** `AiCombatReach` from the cast band (`pl/fighter_arms.rs` `write_reach`), promotion there, magicka kept across demotion (it is in `Stats`). Test over the real records which people qualify, printed only. Merge after #26, #18, #19.
3. **Care with bursts:** no start when the burst would reach an ally or itself; `Charged` token.
4. **Heals itself:** `cast_self`. 5. **Touch, and a guard that counts:** `Outcome.deliver` or its small form for bolts. 6. **Creatures:** cast moves for rigs that have the clip, `Attack1` for the rest; first check the rigs on the install.

### Risks
- **Biggest: too many casters.** Autocalc gives spells to every trained NPC, so with the switch on many ordinary people, traders included, would throw bolts, and most deal damage the player cannot block. Slice 2 needs the count from real records first; then a minimum share of skill or a class field decides.
- **Merges:** `cb/npc.rs`, `sc/npc.rs` with #26 and #10; `cast.rs`, `harm.rs`, `readied.rs`, `pl/combat.rs` with #25 and #8. Build after #10 and #25.
- The owner has seen neither flying spells (CB-25) nor the archer (CB-28): ask for those looks before slice 2.
- Not checked: whether `fireball` exists in the install, creature rigs' clips, a sparring partner's hand particles (its effects entity has no body, so probably none).
