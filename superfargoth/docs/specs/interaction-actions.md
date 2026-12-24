# Interaction: contextual actions on one object (IN47)

**Superseded in part (2026-12-14):** the key model ("The model" rules 1, 4, 6, "Bindings") is replaced slice by slice by
[interaction.md](interaction.md) "Prompt rework" (hold E = grab, Q = next row, crimes red, no commit ring).

Part of [interaction.md](interaction.md) ("Point index and focus"). Fixes BG-41 (a carryable candle offers Take, so
Snuff is unreachable). Decisions come from `superfargoth/docs/research/interaction-prompts-2026-11-29.md` section 5
(sourced, owner-accepted model: `E` = top verb, a second key on the prompt, hold `E` = verb list with a hold ring,
hold-to-commit for costly verbs, invalid verbs hidden, per-action hold/toggle, no radial). Nothing here is decided
anew: each rule cites its research row (R1-R7 = section 5 decisions 1-7, Ra-Rc = its rules (a)-(c)); the few choices
the research left to build time say so and give their reason.

## Reuse check (rule 0) and industry comparison

- **Bevy / crates:** input stays on `bevy_enhanced_input` 0.27 (already in the workspace, Bevy 0.20; research
  section 3) through `sf_ui` keymaps; per-action `sf_ui::PressMode` (`Hold` / `Toggle`,
  `superfargoth/crates/sf_ui/src/keymap.rs:81`) is the per-action setting R6 asks for, so no new dependency. The
  tap/hold/list logic is ours because it must run on the fixed tick (net rule: input as commands), where an
  input-crate condition (per-frame) cannot sit; it is a small pure state machine.
- **Industry:** second interaction key (Cyberpunk, Star Citizen, Skyrim's DAK), hold for the risky variant (KCD2
  rob, Starfield steal protection), one meaning per key (Hitman's softlock fix, RDR2's tap/hold clash), a list
  for changing sets (BG3 complaints, radial write-ups), per-action toggles (TLOU2, The Long Dark, Sea of Thieves).
  All in research sections 1-2.

## Today (read 2026-11-29)

- `rank_verbs` (`sf_interaction/src/verbs.rs:32`) offers only valid verbs (claim would not be refused, `requires`
  matched), sorted by `priority` descending then def order. `FocusStabilizer::list_open` exists
  (`verbs.rs:89`), `FocusState::{verbs, list_open, command(choice)}` too (`sf_interaction_bevy/src/focus.rs:84-115`).
- The game never holds: `mw_interaction_bevy/src/input.rs` `candidates` sends `held: false`; `commands` turns each
  latched press (`UsePresses`, latched on press by `mw_scripts_bevy/src/lib.rs:401` `activate`) into the best verb
  (`command(.., None)`). The prompt (`input.rs` `prompt`) shows the best verb only.
- A carryable `LIGH` def lists Take at `TAKE_PRIORITY` above Snuff/Relight (`mw_interaction/src/light.rs:40,96`).
- Bindings (`mw_controls_bevy/src/lib.rs:172-190`): `E` / pad West = Use; **`Q` = LockOn** (with middle mouse and
  R3); pad faces all used on foot (South jump, East dodge/sprint, West use, North inventory); DPadUp toggles view.
- Defs are baked with postcard (`mw_bake/src/interact.rs:107,188`, product `VERSION` 3); the commit rule is per verb
  (below), so no def field and no version bump (IN47a).

## The model

1. **Two verbs on the prompt (R1, R5).** From the offered list (`rank_verbs` order): **primary** = the first verb
   whose commit is not required (below), on `E` (tap); **secondary** = the next offered verb that is another verb than the primary
   (a bench's two seats both offer Sit: one key, BG-103), on the Secondary key.
   A verb whose commit is required is never primary: it takes the secondary slot first, so `E` keeps one meaning (tap = primary, hold = list; Hitman, RDR2 clash, pattern
   3). No primary (the only verb needs a commit: an owned item) shows `E` nothing and the secondary alone.
   The secondary shows only when a second valid verb exists (R1). R2 reads "hold ring on the same verb slot as
   Take's secondary"; its other reading (the ring on `E`) would put a 1 s commit hold and the 0.35 s list hold on
   one key, the clash research pattern 3 forbids, so the ring sits on the secondary key.
2. **Hidden invalid verbs (R7).** Only offered verbs appear (today's `rank_verbs` rule). No combat-state hiding by
   default.
3. **Stable list order (R4).** The list is every offered verb in `rank_verbs` order: priority is per-verb data, so a
   class keeps its row (snuff and relight share one priority: the lit and unlit candle put the light verb at the same
   index). Rows appear or vanish with validity, never reorder.
4. **Hold `E` = list (R4, Rc).** Holding `E` past `interact.focus.hold_s` on a target with at least two offered verbs
   opens the list (target and list frozen, as today). The highlight starts on **none**; scrolling moves it
   (wraps through none). Release confirms the highlighted row; release on none cancels (Rc). `Back` cancels at
   any time. A target with fewer than two verbs never opens a list: release runs the primary.
5. **Tap acts on release.** Because `E` has a hold meaning, a tap runs the primary on release before `hold_s`
   (pattern 2: a tap and a hold on one button clash unless the tap waits). A press and release inside one fixed tick
   is still a tap (the host latches edges per frame, below).
6. **Hold-to-commit (R2).** A verb with a required commit runs only after its key is held
   `interact.focus.commit_hold_s` (ring fills); an early release cancels (Rc). A list row commits on its confirm:
   hold, scroll and release is already a deliberate act, never a tap (R2 forbids the tap); the ring guards the
   one-key route only.
7. **Per-action modes (R6, R4).** `Use` `PressMode::Hold` (default) = the above; `Toggle` = a press opens the list
   with the highlight on the primary, a second press confirms, `Back` cancels (Star Citizen's press-once option,
   Sea of Thieves' toggle radial). `Secondary` `PressMode::Hold` (default) = commit ring; `Toggle` = one press commits
   (XAG's single-press alternative). Both hold times are player settings (R6).
8. **State on the prompt (Rb).** The prompt carries the target's state as an icon tag (`lit`, `locked`, `owned`),
   not only a verb word. The icon art and its row are the UI's; this lane passes the tags.

**What needs a commit** is a rule of the verb, not of a def: `CommitRules` (verb tag → `Commit` = `Never` (default),
`Always`, or `IfOwned`), so the same Take is held on every owned object, def'd or def-less; `IfOwned` =
the target has an owner in the shell's `ChangeOwners`, `sf_interaction_bevy/src/world_change.rs:53`). Ownership is
per object today; crime's per-user permission (faction rank, the player's own items) later narrows it through its
gate, never the prompt (crime.md decision 8). The adapter sets `IfOwned` on Take (the Census office items: vanilla
counts the take as stealing, `mw_rpg_bevy/src/inventory.rs:57`) and, since IN47i, on every verb whose class row takes
the object (a book's Read until the reader exists, BG-97).

### Input as commands (net rule 2)

The host latches, per frame, for each of `Use` and `Secondary`, a button `{ down, pressed, released }` (pressed /
released = an edge since the last fixed tick) and the list's `scroll: i8` and `back: bool`, then sends them once per
fixed tick in a new message `InteractInput { player, use_btn, secondary_btn, scroll, back }` beside
`FocusCandidates`, which stays as it is (`held` = `use_btn.down`; a struct-literal test in another crate,
`mw_exterior_bevy/src/sit_repro_tests.rs:305`, builds it). The target and list freeze while `held` **or** the list
is open (Toggle mode opens it with the key up). Nothing latches while the player is paused (`PlayerMode::paused`,
as `mw_scripts_bevy`'s latch today), and a pause closes the list. The shell's gesture machine turns them into at most one
`Gesture` per tick: `Primary`, `Secondary`, `List(row)`, `Cancelled`, plus `commit_progress` (0-1) and `highlight`
for the prompt. The host writes `FocusState::command` for the gesture's verb, as today; validation is unchanged.

### Bindings (R1, R3, Ra)

| Action | KBM | Pad | Note |
|---|---|---|---|
| Use (primary, hold = list) | `E` | West | as today |
| Secondary | `Q` | DPadRight | R1 names `Q`; LockOn moves off `Q` and keeps middle mouse + R3. No pad face button is free on foot (`mw_controls_bevy/src/lib.rs:172-177`), so R3's build-time choice is the free single button DPadRight (XAG: single, non-simultaneous presses). |
| List next / previous | wheel down / up, `ArrowDown` / `ArrowUp` | DPadDown / DPadUp | Ra: not `E` or `Q`. Live only while the list is open: its own input context, active only then, at `ContextPriority` above
`sf_ui_bevy::UI_CONTEXT_PRIORITY` (`router.rs:25`, the HUD's `OpenMenu` on `Escape` sits there) with `consume_input`
(`bevy_enhanced_input` 0.27 `context.rs:6`, `action.rs:203`; the router's own pattern, `router.rs:107-126`), so zoom,
toggle-view and the menu key pause while it is open. |
| Back (cancel) | `Escape` | East | only while the list is open (closes the list, not the menu) |
| List pointer (IN47h) | mouse motion | right stick | only while the list is open: moves a cursor over the rows and highlights the row under it (Star Citizen's interaction mode reaches secondary options "with the cursor or mouse wheel", research section 1). The look inputs, so the camera holds still while the list is open; vertical axis only (a list, R5: no radial). One keymap row whose bindings split by kind so each has its own unit. |

### Tunables (add to interaction.md "Tunables")

| Name | Unit | Default | Range | Source | Net |
|---|---|---|---|---|---|
| `interact.focus.hold_s` (range widened) | s | 0.35 | 0.1-2.0 | Guess (R6: Cyberpunk holds from 0.3 s; under XAG's 3 s barrier) | Presentation |
| `interact.focus.commit_hold_s` | s | 1.0 | 0.1-2.0 | Guess (R2: Cyberpunk car exit 1 s; tomj 1-1.5 s) | Presentation |
| `interact.focus.list_warn_rows` | count | 6 | 2-32 | Guess (R5: no published cap; a def lint warns above it) | Presentation |
| `interact.focus.point_px_per_row` (IN47h) | px | 40 | 5-400 | Guess (a mouse travel per row; no published value found) | Presentation |
| `interact.focus.point_stick_rows_per_s` (IN47h) | rows/s | 4 | 0.5-20 | Guess (cursor speed at full tilt) | Presentation |

Both hold times `Scope::Player` (menu rows, R6), the warn count `Scope::Dev`. Declared beside `FOCUS_HOLD_S`
(`sf_interaction_bevy/src/lib.rs:257`, range today 0.1-1.5) and bound into `InteractParams` (`lib.rs:751`).

## Adapter (interaction-adapter.md "Activation per record class")

Carryable `LIGH`: lit = `E Take`, `Q Snuff`; unlit = `E Take`, `Q Relight` (the built row's word, `activation.rs:259`;
the research's "Light" is the same verb); hold `E` lists Take, Snuff/Relight, then anything else offered (bash on a
locked object, last at `BASH_PRIORITY`, once IN37c1-c2 land: the bash rows are `not_yet("IN37")` today,
`activation.rs:234,241`). Owned carryable light: `E Snuff`, `Q Take` with the ring. Owned def-less item
(Census office): `Q Take` with the ring, `E` nothing. Fixed flame: `E Snuff` (one verb, no list).

## Build rows

| Row | Deliverable | Files | Test (exact unless marked) |
|---|---|---|---|
| IN47a (done) | Core: `Commit` + `CommitRules` (per verb), `prompt_slots(verbs, commit_required) -> PromptSlots { primary, secondary, secondary_commit, list }` per rules 1-3, `list_rows` + `list_too_long` (the def lint); the two new tunables and the wider hold range | `sf_interaction/src/{prompt.rs,tests_prompt.rs,params.rs,lib.rs}`, `sf_interaction_bevy/src/{lib.rs,tests.rs}` | lit candle → primary Take, secondary Snuff, list; unlit → Relight on the row Snuff had; owned (Take `IfOwned`) → primary Snuff, secondary Take with commit; owned single Take → no primary; one verb → no secondary, no list; lint past the cap; defaults (commit 60 ticks at 60 Hz) |
| IN47b (done) | Gesture machine (pure, ticks) + shell wiring: `InteractInput` message, `FocusState::{gesture, highlight, commit_progress, slots}`, freeze on held or list open | `sf_interaction/src/gesture.rs` (+ tests file), `sf_interaction_bevy/src/focus.rs` (+ its tests) | core: tap (pressed+released in one tick) → `Primary`; hold past `hold_s` on 2+ verbs opens, release on none → `Cancelled`, scroll 1 + release → `List(0)`, `back` → `Cancelled`; hold on 1 verb then release → `Primary`; commit secondary released at 0.5 s → nothing, held 1.0 s → `Secondary` once; Toggle modes per rule 7; shell: a held press freezes target + list (today's test kept), progress 0→1; Toggle list open with the key up keeps the target frozen |
| IN47c (done) | Bindings: `Control::UseSecondary` (`Q`, DPadRight), LockOn off `Q`, list context (next, previous, back) live only while open | `mw_controls_bevy/src/lib.rs` | exact default binding table; no two gameplay actions share a default key (LockOn and Secondary on different keys); the list keys are not `E`/`Q`; a tap of `Q` writes the secondary button edge |
| IN47c2 (done) | Game input: latch edges per frame into the tick's `FocusCandidates`, write commands from `gesture` (def'd targets) and from the class verb for def-less ones (`IfOwned` Take via `ChangeOwners`); `mw_scripts_bevy` `activate` keeps only `--activate N`, the press latch moves here | `mw_interaction_bevy/src/{input.rs,lib.rs,tests.rs}`, `mw_scripts_bevy/src/lib.rs` (`activate` only) | headless app: tap on a lit carryable candle → `Activated` verb take; `Q` → snuff; hold `E` + next + release → the row's verb; owned def-less item: tap `E` → nothing, hold `Q` 1 s → take; door: tap still opens; the adapter's `CommitRules` (take `IfOwned`) and the load-time `list_too_long` log, once per def id |
| IN47d | Prompt: `UsePrompt` gains `secondary` (verb + action), `commit_progress`, `rows` + `highlight`, `state` tags; HUD prompt line renders `E <primary>  Q <secondary>`, the ring, the rows | `sf_ui_screens/src/hud.rs` (prompt only), `mw_player_bevy/src/{lib.rs,hud.rs}` (`FocusTarget` extras and the prompt mapping only), `mw_interaction_bevy/src/input.rs` `prompt` | sanity, no picture: prompt text and row labels from a `FocusState` (lit candle: "Take" + "Snuff", glyphs from the two actions; list open: rows in order, highlight none) |
| IN47e | Reachability over the real record db (skips with a message without Morrowind data): "Seyda Neen, Arrille's Tradehouse" has a carryable light whose prompt is `E Take`, `Q Snuff`; after Snuff `Q Relight`; the list opens on it with both rows. (`bash` on the list is IN37c2's test: not offered before it.) | `mw_interaction_bevy/src/tests_*.rs` (new file) | exact on the record db |

Order: a → b → c → c2 → d → e. Owner check IN-19 + IN-47 (one scene) follows IN47e.

## Review (IN47-REV, 2026-11-29)

Checked against code: `verbs.rs:32-130`, `focus.rs:1-200`, `input.rs` (whole), `mw_controls_bevy/src/lib.rs:80-350`,
`sf_ui_bevy` router and actions, `bevy_enhanced_input` 0.27 source (registry), `activation.rs`, `light.rs`,
`mw_bake/src/interact.rs`. Fixed: the bash verb is not offered yet (moved its list check to IN37c2); new input
goes in its own message (no edit in `mw_exterior_bevy`); the list context must outrank the HUD's `Escape`; the
tunables are declared in the shell, not core (IN47a files); the freeze must follow an open Toggle list; pause closes
the list; an unsourced Elden Ring line dropped; R2's two readings stated. Claims verified as written: `rank_verbs`
order and filtering, `FocusState::command(choice)`, the `Q`/LockOn clash, all pad faces bound on foot, postcard
defs at `VERSION` 3, `ChangeOwners`, `PressMode { Hold, Toggle }`.

## As built (IN47a, 2026-11-29)

`sf_interaction::prompt` (`prompt.rs`): `Commit`, `CommitRules`, `PromptSlots`, `prompt_slots`, `list_rows`,
`list_too_long`; 7 tests in `tests_prompt.rs`. The commit rule moved from a `VerbDef` field to a per-verb table: the
def-less class verbs of IN47c2 need the same rule, and the defs format (postcard, 36 literals) stays as it is.
Tunables `interact.focus.commit_hold_s` (1.0 s, Player) and `interact.focus.list_warn_rows` (6, Dev) bound into
`InteractParams`; `interact.focus.hold_s` range 0.1-2.0. Nothing reads them yet (IN47b, IN47c2).

## As built (IN47b, 2026-11-29)

Core `sf_interaction::gesture` (`GestureMachine`, `Button`, `GestureInput`, `GestureModes` with `ListMode` /
`CommitMode`, `Gesture`): 10 tests in `tests_gesture.rs`. A plain secondary fires on press; a commit secondary after
`focus_commit_hold_ticks` held, once; a list open swallows the secondary. Shell `focus.rs`: `InteractInput` message
(+ `class_verb` for def-less targets), `InteractionCommits` resource, `FocusState::{slots, highlight,
commit_progress, gesture, gesture_command}`; freeze on held or list open; the list opens from the gesture machine
only (`FocusCandidates.held` now only freezes). 5 new shell tests in `tests_focus.rs`.

## As built (IN47c, 2026-11-29)

(Since 2026-12-24 the contexts, `ListControl`, `InteractButtons` and `InteractLatch` are the engine's: `sf_player_bevy/src/interact.rs`.)
`mw_controls_bevy`: `Control::UseSecondary` (`use_secondary`: `Q`, DPadRight), LockOn on middle mouse + R3 only; Use
and Use Secondary carry a Hold/Toggle cell (`PressMode::Hold`) bound without the toggle condition, since the gesture
reads the mode. Own keymap context `interact_list` (`ListControl`: scroll = wheel, next/previous = arrows + DPadDown/Up,
back = Escape/East; scope linked to nothing), entity `InteractListControls` at `UI_CONTEXT_PRIORITY + 1`,
`consume_input` + `require_reset`, active only while `mw_game_core::player::InteractListOpen`. Per frame
`InteractButtons` (both buttons' down/pressed/released, scroll -1..1, back, `list_toggle`, `commit_press`) in
`PreUpdate` for IN47c2 to latch. 4 tests: exact default table + no conflicts, Q edges, list keys dead while closed,
Toggle cells as modes.

## As built (IN47c2, 2026-11-29)

`mw_interaction_bevy/src/input.rs`: `latch` (`RunFixedMainLoopSystems::BeforeFixedMainLoop`) adds the controls'
`InteractButtons` into `InteractLatch` (edges OR'd, `down` latest; paused = keys idle + Back); `candidates` sends one
`InteractInput` per tick (`held` = Use down, `class_verb` from the def-less target's `activatable` prompt row) and
takes the edges; `commands` writes `FocusState::gesture_command`; `list_open` feeds `InteractListOpen`. Adapter
`commit_rules()` (take `IfOwned`) replaces the shell default; `lint_lists` warns once per baked def at startup.
`mw_scripts_bevy` `activate` keeps only `--activate` (its controls and enhanced-input deps dropped). 6 tests in
`tests_input.rs`. Open: an owned book's prompt is "Read" (verb `read`, default action Take), so it is not held.

## As built (IN47d, 2026-11-29)

`sf_ui_screens` `UsePrompt` gains `secondary` (`SecondaryPrompt`: verb, action, commit), `commit_progress`, `rows`,
`highlight`, `state`; the HUD line is glyph + verb + name, then the secondary's glyph + verb, a fill bar as the ring
(art is the theme's), the list as a column of rows (`highlight` class), state tags as prompt classes. Game:
`FocusTarget::extras` (`PromptExtras`) filled by `mw_interaction_bevy` `prompt` from `FocusState` (`prompt_extras`,
`verb_prompt`); the primary is now the primary slot's verb (owned candle: E Snuff, Q hold Take); a def-less owned
item's Take moves to the secondary (`candidates` still reads it as the class verb). No `locked` tag yet: lock state is
not in these crates (IN37c). Tests: 2 in `tests_input.rs`, 1 in `mw_player_bevy` `hud.rs`.

## As built (IN47e, 2026-11-29)

`mw_interaction_bevy/src/tests_reach.rs` (skips without an install): the 6 carryable lights of "Seyda Neen, Arrille's
Tradehouse" (real `LightFactsTable`, owners from `owner::insert_records`, the ray's prompt from `activatable` each
frame), through the game's light hook, focus and input. 4 candles are Arrille's (owned): `E Snuff`, `Q` held `Take`,
then `E Relight`; the 2 lanterns are not: `E Take`, `Q Snuff`, then `Q Relight`. Every one starts `lit`, held `E` lists
`Take`, `Snuff` (highlight none), `Back` closes it with nothing run. So the owner check's candles show the owned prompt.

## As built (IN47f, 2026-12-01, BG-103)

The secondary fallback was "the next verb after the primary", so a bench (one Sit per seat) or a counter (one Lean
per standing place) showed the same word on `E` and `Q`. `prompt_slots` now takes the next offered verb that is
another verb than the primary (rule 1); since IN47g the focus holds one choice per verb anyway. Tests: core
`the_secondary_is_the_next_other_verb_never_the_primary_again`, shell `tests_data.rs` `a_two_seat_bench_shows_sit_once`.

## As built (IN47g, 2026-12-01, BG-104)

The hold list showed one row per offered choice, so a counter listed "Lean" once per standing place. The focus now keeps
one choice per verb (`sf_interaction::distinct_verbs`, the first ranked: `rank_verbs` already drops a seat someone
holds, so it is a free one), so the keys, the rows and the commands name actions. Which seat of a bench the player
gets is the first free one in def order, not the nearest (a later aim-aware pick, unplanned). Tests: core
`distinct_verbs_keep_the_first_choice_of_each_verb`, shell `tests_data.rs` `the_hold_list_names_each_action_once`.

## As built (IN47h, 2026-12-01, BG-105)

The open list had only the wheel, arrows and d-pad. Now a pointer moves a cursor over it: `GestureInput::point`
(thousandths of a row, `POINT_PER_ROW`) moves `GestureMachine`'s cursor, row `i` spanning `[i, i+1)` and "none" the row
above (clamped, no wrap; a key re-centres it on the highlighted row). Controls: `interact_list` `point` (mouse motion,
right stick; bindings split into a px action and a dead-zoned stick action) into `InteractButtons::point_mouse_px` /
`point_stick`; the host latch scales them by the two tunables (`InteractParams::focus_point`). Tests: 3 core
(`tests_gesture.rs`), 1 shell (`tests_input.rs` mouse picks Snuff), 1 controls (mouse and stick reach the buttons).

## As built (IN47i, 2026-12-01, BG-97)

An owned book was taken with a tap: its verb is `read` (row default action Take until a reader exists) and the commit
rule was set on `take` only. The adapter's `commit_rules` now sets `IfOwned` on every offered row whose default action
is Take, so the rule follows the action: Read is held on an owned book and drops the hold once its row reads instead.
Tests: `tests_input.rs` rules, `tests_reach.rs` `an_owned_book_in_a_shop_holds_its_read_to_commit` (real install).
