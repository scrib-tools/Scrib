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
- **A journey says that it loads** (`mw_exterior_bevy/src/loading_screen.rs` `tell_journey`): once the black between two places has stood for a second
  (`stream.fade.words_after_s`, a guess), the loading screen comes over it: "Loading Balmora" and the bar. A door's short black stays as it was. For trips, doors, jail and a
  load in the running game, in dev runs too. The first loading screen says "Loading" where it said nothing.
- **The HUD goes with the black** (`show_hud`): drawn by another camera than the player's, it stood on it. No subtitle there either.
- "A spoken line or notice still stays on top of repair, level up and death" (`UI-PASS.md`, third round) was seen in 60d4a2588, which did not have the subtitle's half yet
  (f7892d4b9 came after it). From there on no subtitle shows over a full screen. A **notice** still does, at the lower middle, on purpose: "Your game was saved" has to be read.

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

8. The words on a journey: seen by nobody. A black that ends just after the second shows them for a moment; if that flickers, raise the tunable.

## State
2026-12-25, 07:35 (Bangkok), merged with `claude/ui`. Tests by name: fade and reveal gate (21), HUD (14), loading (13), teardown (2); clippy of `sf_world`, `sf_world_bevy`, `mw_player_bevy`, `mw_exterior_bevy`.
Not run: the whole suites, CI, the game. Next, if somebody goes on: "Not done" 5, 6, 3, then the two faults of `pictures.md` for `tools`.
