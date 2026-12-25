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

- **A subtitle no longer lies on the list of verbs** (hold the use key while somebody speaks, small window or large text): it goes above the prompt when it would reach
  into it (`ClearOfToasts`, `sf_ui_bevy/src/notify.rs`); with room it stays low.
- **Notices and subtitles take the theme's colours** (`hud.css`): plate `--mw-panel`, text as everywhere. `fade_lines` fades whatever colour a sheet gave (before, the code's own
  brown plate won every frame).
- A part a mod adds has the shadow and the colour of the others. The question's dim is the shared token.
- The message box had no focus only in the pictures: the demo lacked its screen record; the game has it.
- HUD layout: a name higher than its box is no longer squeezed.
- **A raised subtitle gives way again**: raised over one thing, it stayed there when a list of verbs opened on that very place, or the window changed its size, and lay on the
  list (`lift_lines`; test `a_subtitle_never_lies_on_the_list_of_verbs`).
- **The old look is readable too**: the texts over the world have a shadow, the picked verb has its mark (the rules moved from `hud.css` into the old sheet, which quiet lies on).

To try: pick something up (upper left), be greeted (lower middle), open the bag or the pause menu during a greeting (the line goes), hold the use key on
something with several verbs, open the HUD layout (Messages, Subtitles, Boss health each have a place).

## Not done, not checked
1. Step 2 of `UI-PASS.md` (how other games do it): the pages could not be opened from the cloud session (network), so nothing is claimed. Places are decided from
   `ui-style.md` and the pictures (decided by the agents, owner to confirm).
2. The compass is letters only; a strip or a needle would be a new design.
3. HUD layout: with a corner part picked at the bottom, its panel stands at the top and at 150 % interface size covers part of the upper corners; a part there is
   picked with the tab keys.
4. A part a mod adds without an offset stands at the layout's own margin (2.5 %), not at 6 %: that margin is what every saved arrangement counts from, so it stays.
5. Boss health at the top was not drawn: the demo has no enemy bars.
6. The words on a journey: seen by nobody. A black that ends just after the second shows them for a moment; if that flickers, raise the tunable.
7. A very long subtitle runs over 88 % of the width, wider than the 640 px of running text: narrower, two long ones at the largest text no longer fit.
8. A subtitle that went above the prompt stays there until no line is up, also when the list closes: a line being read never drops.
9. HUD layout at 150 % text: "Toasts" stands 3 px out of its box above and below. Meant: the box shows the part's true size, a name is not squeezed into it.

## State
2026-12-25, 09:25 (Bangkok), merged with `claude/ui`. Ran: `sf_ui_bevy` tests `notify`, `hud`; `sf_ui_screens` tests `hud`, `sizes`, `idle`; the theme tests in `mw_boot_bevy`
(four red ones were spellmaking's: repaired here, `compose_screen.rs`: a choice with no room beside its name goes under it, narrow steps in the old look too); clippy of both `sf_ui` crates; the censuses. Seen as pictures on llvmpipe: HUD, HUD layout, message box, loading screen, in both looks. Not run: the whole
suites, CI, the game.
