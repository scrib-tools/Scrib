# Row 7: everything by gamepad (CHAIN-6, BG-46)
**Goal.** With only a pad: every action and screen reachable, operable, closable. Read in code, nothing run; guesses marked (G).
Paths: C = `mw_controls_bevy/src/lib.rs`, U = `sf_ui_bevy/src`, S = `sf_ui_screens/src`.

## Now: play (`Control::def`, C:193-236; UI C `actions.rs:107-130`)
| Action | Pad | | Action | Pad |
|---|---|---|---|---|
| move / look | sticks | | light / heavy | RB / RT |
| jump | South | | guard | LB |
| dodge, sprint | East | | cast | LT |
| use | West | | next spell | D-left |
| use secondary | D-right | | lock on | R3 |
| view | D-up | | sneak | L3 |
| inventory | North | | map / menu | Select / Start |
| **ready weapon** | **none** (F) | | **zoom** | **none** (wheel) |
| walk | none (light stick) | | quicksave, load | none (Start > Save, Load) |
| **journal** | **none**: raw `J`, `mw_rpg_bevy/src/dialogue.rs:124,1649`, outside the keymap | | character | none (Start) |

- Start menu already opens Rest, Magic, Character, Level up, Save, Load, Options (`mw_exterior_bevy/src/pause_menu.rs`
  `host_pause_menu`). Not Journal. So cast, map, rest and spells are **already built**: do not redo.
- **Free on foot: D-down only.** Quick replies (`dialogue/replies.rs:273`, all four D-pad) and the verb list (C:285) borrow
  the D-pad at a higher priority while live, and consume it.
- **Input layer:** `PressMode` hold / toggle only; no tap, hold time or chord for the pad (`pad:Ctrl+South` is refused,
  `tests_profile.rs:51`). `bevy_enhanced_input` 0.27.2 has `Tap`, `Hold`,
  `Chord`, `BlockBy`. Defaults are Rust in C; the player's rebinds are data (profile `[bindings.gameplay]`).

## Now: screens (all stock screens get D-pad / left-stick focus with repeat, South, East)
| Screen | By pad | Missing |
|---|---|---|
| pause, main menu, death, rest, level up, magic, character, message box | full | legend |
| inventory, container, trade, services | tabs LB/RB, X/Y/L3/R3, LT view; count by D-pad | legend except the Carry view (`carry.rs:483`) |
| options, key bindings, save / load | tabs, sliders left / right, West clears or deletes | legend; how a pad leaves a running capture (G: check) |
| map | pan by steps, LB/RB zoom (`map_screen.rs:338`) | smooth pan |
| journal, books | LB/RB pages, West lists or takes (`journal.rs:939`, U `reader.rs:403`) | a way to open the journal |
| dialogue | regions and links (`dialogue.rs:820`) | scrolling back a log with no links (G) |
| lockpick | stick, South, West, East | - |
| character creation | tabs, lists, "suggest a name" | typing a name (`chargen_screen.rs:310`) |

- **No right-stick scroll**: no such `UiAction`; `ScrollArea` follows the wheel or the focus (`widgets.rs:578`).
- **Cursor stays shown** in menus: `grab_cursor` (`mw_player_bevy/src/lib.rs:1047`) never reads `InputMode`.

## Shipped games (opened this run: OpenMW `4e718b5`; web pages not tried)
- `mwinput/bindingsmanager.cpp:367-386`: A use, X weapon, Y spell, L3 sneak, LB journal, RB rest, R3 view, B inventory, Start menu.
- `controllermanager.cpp` `axisMoved`: **while the view button is held, the triggers zoom** ("Preview Mode Gamepad Zooming").
  `camera.lua` `updatePOV`: a press up to 0.25 s switches view, longer is a preview. We copy this.
- Menus: triggers cycle windows, right stick scrolls, the cursor hides on a pad press, each window names its buttons
  (`windowbase.hpp` `ControllerButtons`). `textinput.cpp`: A = OK, no on-screen keyboard.

## Layout (decided by the agents, owner to confirm)
- **D-down: ready / sheathe.** The one free button.
- **D-up: tap = view (now on release), hold + right stick up / down = zoom**; the look holds still meanwhile.
- **Journal: an entry in the Start menu**, like Rest and Magic. `J` moves into the keymap unchanged; pad slot empty but bindable.
- **Menus: right stick scrolls**; a one-line legend from the live keymap; cursor hidden while `InputMode` is the pad.
- No new keyboard key.

## Slices (a commit each)
1 to 4 are built (c75e6d4c3, d5f7cf89e, 7f03e895c, 375895fa8; how it is: `ui-adapter.md` "Gamepad in play"), so the tables above are out of date for them.
5. **Legend** (engine). Lift Carry's hint row into `widgets.rs`; screens return `(UiAction, label)`; shown for a pad only, `ui.theme` tokens.
   Tests: `the_legend_names_the_bound_buttons`, `a_rebind_changes_the_legend`.
6. **Pad-only pass**: made-up screens in S `demo.rs`: `every_stock_screen_opens_moves_confirms_and_closes_by_pad`.

   **Partly built** (23 December): bar, switch and nine screens (`sf_ui_screens/src/legend.rs`). Left: the screens KM-6 lists as "not there yet".

**Found for 5 (23 December, not built).** Own file `sf_ui_screens/src/legend.rs`, not `widgets.rs` (lane-combat edits it). Move out of `carry.rs`:
`Hint`, `spawn_hint`, `spawn_key`, `glyphs` and the hint loop of `Footer::sync` (`wear.rs`, `slide.rs` use them too; theme classes `.sf-carry-verb`,
`.sf-carry-glyph` in `bevyrrowind/base/ui/morrowind/theme.css`; `tests.rs` names carry classes in three places). One bar, its own UI root at the
bottom, above the open screen's z (`screen_z`), below `MESSAGE_BOX_Z`; shown while `InputMode` is the pad and the input target is not on the HUD layer.
Carry and Wear keep their footer. Words: `ScreenLabels` holds the English, `localize_labels` (`mw_exterior_bevy/src/pause_menu.rs`) fills them from Fluent.
Buttons besides A and B: character creation LB/RB tabs; save / load X delete; options LB/RB pages; key bindings X; journal LB/RB pages, X side list;
container LB/RB panes, X count, Y take all; trade LB/RB, X, Y, L3, R3; services LB/RB pages; lockpick X auto, hold A; map LB/RB zoom.

**For 6.** Unchecked: leaving a running key capture by pad (`sf_ui_bevy/src/keybinds.rs` `drive_rebind`, `sf_ui_screens/src/keybinds.rs`). A modal in tests:
`registry_with_modal()` in `tests.rs`; right stick: `tilt` in `tests_stick.rs`. Next free look id: KM-6.

No on-screen keyboard in this row: "suggest a name" finishes creation. Tell the owner.

## Risks
- `Control::ALL` has a fixed length; new actions also need Fluent labels `keybind-gameplay-*`.
- Saved profiles store bindings: a player who bound D-down gets a conflict row, not a loss (G).
- Right stick while locked on: check how target switching reads it before slice 3 (not read).
- **Merge:** lane-combat adds no pad binding (bows use Guard and attack) but edits `sf_camera_bevy/src/lib.rs`, S `hud.rs`, `widgets.rs`.
  lane-life edits U `lib.rs`. lane-screens touches no controls and, by its log, adds no screen.

## Try
Any walk scene, pad only: D-down draws; tap D-up, then hold it and push the right stick; Start > Journal, scroll, East, East.
Docs: `ui-and-menus.md`, `player-chain.md` row 19.
