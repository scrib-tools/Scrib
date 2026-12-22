# F: quests give and take spells (milestone 2; row DQ-13, first slice; small)
**Goal:** `AddSpell`, `RemoveSpell` and `GetSpell` work, so a reply that rewards a spell gives it and a cured patient is cured.

**Why (Morrowind.esm, counted today; text search):** 45 replies call `AddSpell`, 9 `RemoveSpell`; today each only logs "unhandled". Rewards that never
arrive: Mark and Recall (Felisa Ulessen), two summons (Sharn gra-Muzgob, Balmora), 23 of Eno Hlaalu's, and Divayth Fyr's potion (takes corprus,
gives three immunities: main quest).
41 object scripts add a spell (sick NPCs and creatures get their disease), 15 read `GetSpell` (is the patient still sick).

**All the parts exist, nothing joins them (opened today):**
- Engine: `EffectOp::Learn` / `Forget` (`sf_effects/src/step.rs:734,767`): book, abilities and diseases start or end at once; the book drops
  a second Learn. Sent as `EffectCommand { target, ops }` (`sf_effects_bevy/src/lib.rs:141`), run on the next fixed tick, for players and actors.
- The model: OpenMW 4e718b50 `mwscript/statsextensions.cpp:480-570` does the same (add; not a spell or power: apply at once).
- The way in: stat ops do exactly this trip: `GameOp::Stats` -> `Rpg::apply` (`dialogue.rs:1182`) -> `stat_commands` -> `send_stat_commands` (:1815).

**Change**
1. `mw_script`: `Builtin::AddSpell`, `RemoveSpell`, `GetSpell` (`interp.rs:46`), three `Host` methods with `None` defaults, forwarded in
   `instances.rs`; `GetSpell` answers like `GetDeadCount` (`answer`). `functions.txt:159-161`: status.
2. `mw_rpg/src/api.rs`: `GameOp::Spells { target, learn: bool, spell }`; `runner.rs`, `script_host.rs` as `on_death`.
3. `GetSpell` reads the book: `MwSheets::knows(&self, who, spell) -> Option<bool>`, default `None` (`mw_rpg/src/stats.rs:38`), implemented on
   `DialogueSheets` and `WorldSheets` (`dialogue.rs:1419,1448`) through `EffectIndex` and `Effects.book.knows`.
4. `Rpg::apply`: same owner rule as `Stats`, into `effect_commands`; `send_effect_commands` beside `send_stat_commands` (`dialogue.rs:1370`).
   Add the op to the console's target list (:950).

**Watch:** an actor without `Effects` drops the command with a warning (`lib.rs:301`): log once per actor. A script that calls `AddSpell` every tick must not send every tick: skip when `knows` is already true.
**Ruled out here:** `Cast` (46 scripts, shrines and traps), `GetEffect` (17), message box buttons: shrines need all of them plus F-use-scripts.
**Tests, by name:** `mw_script`: an added spell reaches the host. `mw_rpg_bevy`, real install: Sharn's "necromancers" result leaves two Learn commands for
the player; `corprus` given then removed leaves none in the book; `GetSpell` 0 then 1.
**See it:** console `AddSpell "mark"` as a script line, then Z offers it if it can be cast today (C17: flying spells are not offered).
**Risk:** low. **Not verified:** nothing compiled; order against F-script-reads (same files: after it).
**Docs:** wiki `engine/rpg-and-scripting.md`; ledger `dialogue-quests.md`; `scripting-adapter.md:383-387`.
