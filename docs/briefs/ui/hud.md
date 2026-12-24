# `hud` (lane `tools`): what is wrong, handoff

## Done
- **Notices and subtitles in a second, white font** (the owner's "subtitles"): their column stood under no screen's root, so no sheet reached it
  (`sf_ui_bevy/src/notify.rs`, now a `UiStyleRoot`). Test `a_notice_is_in_the_sheets_font` (`sf_ui_css`); seen in the picture `hud/rest`.
- **The developers' text at the upper left**: off in play, F1 brings it and takes it away; a developer's key still says for 4 s what it did. A graphics
  preset picked in Options is only in the log. A test scene without a panel keeps its one line. `mw_devtools_bevy/src/live_ab.rs`, test `play_shows_no_developer_text_until_f1`.

To try: start the game, nothing stands at the upper left; F1 twice. Let somebody greet you: the line is in the game's font.

## Wrong, from the pictures (theme `quiet`), not done
1. Subtitles and notices ("Taken") share one column at the lower middle, look the same and push each other away. `Toasts::push` is used for both: subtitles come
   from `barks.rs`, `exchanges.rs`, `script_audio.rs` (all `mw_rpg_bevy/src/dialogue/`). They need a queue, a place and a HUD part of their own.
2. At 1280x720 a notice lies over the rows of the prompt's hold list ("The bell rings" and "Bread", 53x14 px): the only text fault found.
3. Marks, quest, prompt and compass have no ground and no shadow: pale letters over a pale sky (compare the upper right of `hud/rest`).
4. The chosen row of the hold list differs from the others by colour only; the demo has none chosen, so no picture shows it.
5. The edges are 16 px, off the grid's 6 % (`ui-style.md`); marks and quest stand 80 px apart by a fixed number, not under each other.
6. The compass is "NE 048": letters and degrees, a scaffold.
7. Message box: buttons 30 px high (the rows of the kit are 40), a fourth wraps alone under three; the world shows through the plate.
8. `notify.rs` writes the colours of a notice every frame (its fade), so a sheet cannot colour it: `NotifyColors` wins.
9. Loading: nothing wrong that one can point at. Its picture states `hover` and `click` have nothing to press, which is right.

Not looked at: text at 75 and 150 %, 2560x1440, long names, `hud edit`, `message box` beyond `rest`. Step 2 of `UI-PASS.md` (how other games do it) is not done: no source was opened.

## Next
1, 2 and 3 first, then 7. Rules go into `themes/quiet/hud.css`, still empty. Then the pictures again (`docs/briefs/ui/pictures.md`).

## Asked of `menu`
A shadow or a plate for text over the open world, as a token: the HUD has no screen's ground under it.

## State, 2026-12-25 04:30 (Bangkok)
In `claude/ui`. Green in the cloud on the merge: `sf_ui_css`, `sf_ui_bevy` whole; `sf_ui_screens` `tests_sizes`, `tests_idle`, `hud`; `mw_devtools_bevy` `live_ab`; before the merge
also clippy of `sf_ui_css`, `sf_ui_bevy`, `mw_devtools_bevy`. No CI run, and nobody has seen it in the game.
