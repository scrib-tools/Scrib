# `hud` (lane `tools`): handoff

## Done
- **The developers' text at the upper left**: off in play, F1 brings it and takes it away (`mw_devtools_bevy/src/live_ab.rs`).
- **Notices and subtitles are two things** (`sf_ui_bevy/src/notify.rs`). Notices ("Taken") stand at the upper left in play; over a full screen, whose title is
  there, at the lower middle. Subtitles stand at the lower middle, two at most, a repeated one without "(x2)". Each is a part of its own in the HUD layout.
- **No subtitle over a full screen** ("Sniff." under talk, training, the pause menu, over death, the greeting under repair): the game writes `ScreenOverPlay`
  (`mw_player_bevy/src/hud.rs` `show_hud`). A line a script has somebody say belongs to the story: over a screen it is a notice.
- **Boss health** has its default place at the top middle, away from the replies (`hud_parts.ron`).
- Bars, compass, marks and quest stand on the grid's 6 % edge; their texts have a shadow for a pale sky, and side notes the colour of text.
- The picked row of the hold list: the accent and a bar at its left, as every focus. The compass says "NE", no degrees.
- Message box: buttons 40 px high, more than two under each other, an opaque plate over a darker world.

To try: pick something up (upper left), be greeted (lower middle), open the bag or the pause menu during a greeting (the line goes), hold the use key on
something with several verbs, open the HUD layout (Messages, Subtitles, Boss health each have a place).

## Not done, not checked
1. Step 2 of `UI-PASS.md` (how other games do it): the pages could not be opened from the cloud session (network), so nothing is claimed. Places are decided from
   `ui-style.md` and the pictures (decided by the agents, owner to confirm).
2. The compass is letters only; a strip or a needle would be a new design.
3. `notify.rs` writes the colours of a line every frame (its fade): a sheet cannot colour it, `NotifyColors` wins.
4. HUD layout: with a corner part picked at the bottom, its panel stands at the top and at 150 % interface size covers part of the upper corners; a part there is
   picked with the tab keys. In the demo the name "Toasts" is 4 px higher than its box (there without the game's `sample` size).
5. The picture `message box` / `keys` shows no focus: not looked into whether only the demo lacks it.
6. A part a mod adds (`.sf-hud-part`, "Lantern" in the picture) has no shadow and stands at 2.5 %, not 6 %.
7. Boss health at the top was not drawn: the demo has no enemy bars.

## State
2026-12-25, 05:45 (Bangkok). On the merge with `claude/ui`: tests of `sf_ui_bevy` whole; `sf_ui_screens` HUD, HUD layout, idle, sizes; `mw_rpg_bevy` barks, exchanges,
replies, script voices, notices; `mw_player_bevy` HUD. Clippy of those four crates. Pictures of HUD and message box read. No CI run, not seen in the game.
Next, if somebody goes on: "Not done" 5, 6, 3.
