# Interface pass, part `pause` (lane `solid`): Escape menu, leaving, death, save and load

## What was wrong (read from the code; no picture seen yet)
- Escape menu: eleven to thirteen entries in one small framed window; most were windows of the game, not things one does with a paused game. **Changed.**
- "I am stuck" and the HUD layout stood in it. **Now in Options** (Gameplay; Interface).
- Save and load: a framed window of 720 px; place, date, level, time played and the real date run together in one line under each save. Open.
- Save and load: a row without its picture keeps an empty frame; the picture is 256 px wide, too small to show large. Open.
- Save and load, from the main menu: the saves of every character stand in one list and no row says whose it is (`SaveMeta::character_name` is there, nothing shows it). Open.
- Save mode: the first row reads "New save (Day 24 - ...)", the date in brackets. Open.
- Death: a framed window of 320 px in the middle of a dark screen; the line about the newest save repeats the place, date, level, time and stamp in one run. Open.
- The question (leave, overwrite, delete) is a framed box over the entries; the shared part belongs to `menu`. Open.

## Other games
No game page could be opened in this session (the sites are blocked), so nothing here rests on one.

## The Escape menu now
Resume, Save, Load, Options, Main menu, Quit. Under a gap, smaller: only the windows the device in hand has no key or button for.
- Keyboard: Character, Magic, Rest (the journal has J). Pad: also Journal. Level up while one is ready.
- An entry goes by itself once its window has a key (Character and Journal have an action to bind; Magic and Rest have none yet).
- Taking those out without a key would have shut the player out of magic and rest. **For the owner:** which keys for Character, Magic and Rest? With them the menu is the six entries alone.

## Asked of `menu`
- A shared full-screen column (title, large entries, line of keys): `sf-pause` draws its own until then (`bevyrrowind/base/ui/morrowind/theme.css`, section "pause menu", on the `--menu-*` tokens).
- The question as a shared part in the quiet style.

## Next, in this order
1. Save and load full screen: the list at the left (place, then the in-game date; kind of save), the chosen save's facts and picture at the right (`saveload.rs`, `SaveEntryView`; host `mw_saves_bevy/src/menu.rs`). No empty frames.
2. Whose save it is, in the main menu's list.
3. Death: no window, a large title, the entries under it, one short line about the newest save (`death_screen.rs`, `mw_saves_bevy/src/death.rs`).
4. Pictures of all four from `playtest`'s command; merge `claude/ui` and take `ui-style.md` over.

## Handoff, 2026-12-25
**Done, in `claude/ui`: the Escape menu.** Named by the owner "too many items in the Escape menu": closed, but for the windows without a key (above).
- Try: Esc in play; with a pad, Start. Options > Gameplay > "I am stuck"; Options > Interface > "Arrange the HUD".
- Changed: "I am stuck" no longer asks first (it is two menus deep and says what it does); dead, in a fight, seated or climbing, a notice says why not.
- Tested on Linux, headless, on the merge with `claude/ui`: `sf_ui_screens` pause, roles, sizes, idle (41); `mw_boot_bevy` themes and the modding page (35);
  `mw_exterior_bevy` pause menu, HUD layout, prepare again (27); `sf_sample` menu (9); clippy on the four crates. Not run in the game, no picture seen.
- A mod's sheet that moved `.sf-pause` as a window now styles `.sf-pause-column` (`modding-the-interface.md`).
- **Not started:** save and load, death, the question's look. Go on with "Next" 1.
- Cloud build: `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`, `CARGO_INCREMENTAL=0`, debug info off; the first build takes about 20 minutes.
