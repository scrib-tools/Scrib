# F: people attack when a quest says so (milestone 2, after F-deaths-count)

**Goal:** `StartCombat` and `StopCombat` start and end a fight, and `SetFight` counts when someone sees the player.

**Why (`.sessions/scout/combatq.py`, Morrowind.esm):** 161 dialogue results and 44 scripts call `StartCombat`, 205 of the calls on the player. Today
the window closes and they stand still.

**Cause (read in code), two holes**
1. `StartCombat` / `StopCombat` have no binding (`mw_script/src/interp.rs:46`).
2. `SetFight` / `ModFight` (197 + 90 results) and taunts change the stats sheet, but the on-sight check reads the record's value:
   `mw_walkers_bevy/src/fight_sight.rs:15` says so. 71 results use `SetFight` alone.

**Already there:** `AiHostilities` (`sf_ai_bevy/src/combat.rs:185`): `entry(actor).add(target, HostileReason::Script, now, cfg)` starts a fight,
`drop_target` ends one, saved with `sf/ai`; the attack bark comes with it. Pattern: `Fights::add`,
`sf_crime_bevy/src/pursuit.rs:196`.

**Slice 1, the fight orders**
1. `AiFn::StartCombat` (one id argument), `StopCombat`: `aifn.rs`; then the path of `AiCall` (`mw_rpg/src/api.rs:572`, a new `GameOp::Fight { target, on:
   Option<Target> }`, `mw_rpg_bevy/src/dialogue.rs:1170`). `actor` by `target_key`; the player is `PerceptTarget::Player(HOST_KEY)`.
2. Message `ScriptFight { actor, target, start }` beside `ScriptAiPush` (`mw_walkers_bevy/src/script_ai.rs:62`), sent like `send_ai_pushes`
   (`dialogue.rs:1794`), applied on `FixedUpdate` `.before(AiCombatSystems)`. Skip: dead actor or target, actor = target, already hostile.
3. `StopCombat`: drop every target of that actor.

**Slice 2, `SetFight`:** `dialogue/fight_disposition.rs:20` already copies the disposition each tick before the check. Copy the sheet's Fight into
`FightSetting::fight` there too, for creatures as well (today it skips them). Persuasion reads the same value (`persuasion.rs:103`).

**Model:** OpenMW 4e718b50, opened today: `aiextensions.cpp:499-526` (not with the dead), `mechanicsmanagerimp.cpp:1676-1758`.
**Trap:** `decide_combat` engages only a target its meter holds at Searching or Alerted. After a talk that should be so; the test must start from
a talk, not from a meter set by hand. If it is not: raise awareness as a hit does.

**Tests**
- `mw_walkers_bevy`: `script_ai_tests.rs` (start makes hostile with `Script`, twice is one entry, stop empties it, a dead one stays out).
- `mw_rpg_bevy`: a result `StartCombat player` + `Goodbye` sends one message; `ModFight` reaches `FightSetting`, a creature too.
**In the game:** console with a person selected: `StartCombat player`, they attack; `StopCombat`, they stop. Then taunt someone until they attack.
**Risks:** people attack who stood still before (wanted).
**Not verified:** nothing compiled; that the console picks the actor for these calls; guards joining in (OpenMW) is left out.
**Docs:** wiki `engine/nav-and-ai.md`, `rpg-and-scripting.md`; `ai-adapter.md:200`; ledger `ai.md`, `dialogue-quests.md`: no earlier try.
