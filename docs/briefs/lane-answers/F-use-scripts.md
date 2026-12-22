# F: a script answers when you use its object; beds work (milestone 2, after F-script-reads)

**Goal:** `OnActivate`, `Activate` and `ShowRestMenu` work, so quest objects react and the player can sleep in a bed.

**Why (`.sessions/scout/onactivate.py`, Morrowind.esm):** 137 of 632 scripts read `OnActivate`, 42 of them set a journal. With the
open briefs 31 run whole (text search, upper bound). **Beds:** `bed_standard` needs only `MenuMode` and these: 1226 placed beds in 618 cells; E on them does
nothing today (`ACTI` row, action `Script`, no handler: `mw_interaction/src/activation.rs:271`).

**Already there:** the engine pipeline (`sf_interaction_bevy/src/activate.rs`): `ScriptActivate` enters at the gates and never reaches scripts again.

**Model:** OpenMW 4e718b50 `refdata.cpp:300-326`, `miscextensions.cpp:305-328`, opened today. Reading `OnActivate` returns the flag, clears it and from
then on takes the default away; `Activate` gives it back and runs the default if a use was waiting (containers and actors: always).

**Change**
1. Engine: a set `ActivationSystems::Handlers` between `Collect` and `Gates`; `PendingUses::take_handled(pred)` removes uses. Locks then act only on
   the script's own `Activate`, as in OpenMW. Not `refuse()`: `lock_gate` (`sf_crime_bevy/src/host.rs:684`) does not skip refused uses.
2. `ActivationFlags` (per placement: takes over, waiting use with its verb), owned by `GlobalScripts`, handed to `ScriptHost` as `&mut` like
   `reports` (`global_scripts.rs:390`). Reads happen inside a run, so no `GameOp`. Not saved, cleared on load.
3. `Builtin::OnActivate`, `Activate`, `ShowRestMenu`: `interp.rs:46`, `instances.rs:576` (forward), `script_host.rs`.  Self only.
4. Handler system: a use by `PLAYER`, not `from_script`, on a placement whose script takes over: remove it, set the flag. Skip verbs that are not
   Morrowind's (bash, snuff, relight, sit, lie, lean: `interaction-adapter.md:276`).
5. Before `Collect`: write the waiting `ScriptActivate` with the verb the player used.
6. `ShowRestMenu`: write `RestOpen { bed: true }` (`mw_rpg_bevy/src/rest.rs:186`). Owned beds (a crime in OpenMW): later.

**Trap:** scripted items that work today would become impossible to take when their script stops at a missing function (`bittercup`, the
`sealedtreasury*` papers: buttons). Rule: outside `ACTI`, take over only if every call of the script is bound (`Binding::of`); else keep today's
behaviour and log the script once.

**Tests**
- `sf_interaction_bevy` `tests_activate.rs`: a handled use gives no approval and no refusal; a `ScriptActivate` still passes.
- `mw_script`: first read 1, second 0; `Activate` without a waiting use runs nothing.
- `mw_rpg_bevy`: a bed fixture gives one `RestOpen`; an item with an unbound call is still taken.
**In the game:** E on a bed in an inn: the rest screen offers Sleep. Taking `bk_notetoamaya` adds its journal line.

**Not verified:** nothing compiled; the order of fixed step and pipeline.
**Docs:** rows DQ-6, DQ-8 (`scripting-adapter.md:318,378`); wiki `engine/interaction.md`, `rpg-and-scripting.md`; ledger `interaction.md`, `dialogue-quests.md`.
