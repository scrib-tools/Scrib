# F: a script's question gets its answer; shrines work (rows DQ-8, DQ-13; after F-script-reads, F-use-scripts, F-script-spells)
**Goal:** the button chosen in a script's message box reaches the script, and `Cast` runs: shrines bless and cure, the Temple's pilgrimages can end.

**Why (Morrowind.esm, today, text search):** 36 scripts read `GetButtonPressed`; 24 of them are shrines and altars. All 24 need `OnActivate`
and `Cast` too; the 16 cure shrines also `GetEffect`, `GetCommonDisease`, `GetBlightDisease`. Others: Mehrunes' shrine, the Bitter Cup, two sealed papers.

**State (opened today).** The box half exists, the answer goes nowhere:
- `show_events` (`mw_rpg_bevy/src/dialogue.rs:1861`) shows a box with buttons (`boxes.show`) and drops the id it gets.
- The engine writes `MessageBoxAnswer { id, index }` (`sf_ui_bevy/src/notify.rs:73,257,274`). Outside tests nobody in the game reads it.
- `GetButtonPressed` is no `Builtin`, so it reads the neutral value.

**Model:** OpenMW 4e718b50 `mwgui/messagebox.cpp:87,141,169` and `mwscript/guiextensions.cpp:79`: one value for the whole game, -1 until a box closes,
read once then -1 again; a new box resets it. Our spec (`scripting-adapter.md:322`) wants it per script instance, which is safer: keep the spec's way.

**Change, two commits**
1. Buttons. The `MessageBox` event carries which script asked (instance key; none for a dialogue result). `show_events` keeps `box id -> asker`; a system
   on `MessageBoxAnswer` stores the index in that instance's state. `Builtin::GetButtonPressed`: returns it once, else -1. Not saved in this slice: a
   save cannot be made while the box is up (check).
2. `Cast "spell" target` -> `EffectCommand` `EffectOp::Cast` needs the spell known and costs magicka; a shrine's does neither. Use `Inflict` with the
   record's entries on the target (`sf_effects/src/op.rs:62`), the way `cast.rs` lands a touch. Then the reads: `GetEffect` (an active effect of that
   kind), `GetCommonDisease` / `GetBlightDisease` (an affliction in the book), through the `MwSheets::knows` seam of F-script-spells.

**Traps:** the default button is OpenMW's `sOk` when none is given: ours shows a toast then, fine. A box does not pause the clock, so the script ticks on while it is
up: -1 must mean "not yet". Two boxes queue (`MessageBoxes` is a FIFO): answers must find their own asker.
**Tests, by name (`mw_rpg_bevy`):** a fixture script asks, reads -1, then the index once, then -1; two askers get their own answers; real install:
`shrinekoalcave` (cast, button, use: the shortest) after "yes" with the offering in the bag gives the blessing and takes the offering.
**See it:** any Temple shrine: E, choose, the blessing shows among the effects.
**Not verified:** nothing compiled; the shrine's exact offering; whether `Inflict` needs resist flags for a cure; saving with a box open.
**Docs:** wiki `engine/rpg-and-scripting.md`; ledger `dialogue-quests.md`; `scripting-adapter.md:382`.
