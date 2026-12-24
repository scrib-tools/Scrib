# `kit` (lane `menu`): handoff

**Built:** the rules (`superfargoth/docs/specs/ui-style.md`), the shared parts (`sf_ui_screens/src/kit.rs`, role classes in `widgets.rs`), one sheet per part
(`bevyrrowind/base/ui/themes/quiet/*.css`, `sheets` of a `ui.theme` record), the page "shared parts" in `demo/sizes.rs`; defaults are the theme `quiet` and
the main menu `modern`, whose automatic background never enlarges the small video. A player who picked a look before keeps it.

**Nobody has seen it.** Checked by layout and sheet tests only; no picture was drawn.

## Next, in this order
1. **The interface does not grow with the window.** 20 px are 20 px on 1080 and on 1440 lines, so everything in px is a quarter smaller there; what is in `vh` (bag,
   main menu) is not. Plan: in `sf_ui` `interface_scale`, times `max(1, min(height / 1080, width / 1920))`, never below 1 so that 1280x720 stays; the limits
   (`ui.size.min_*_px`) count after it. `sf_ui_bevy/src/text_size.rs` puts `UiScale` on fonts in `vh`: there only the player's part may go, or they grow twice.
   `sizes.rs` `check` computes the wanted scale with the same function.
2. **The line of keys** (`legend.rs`) shows only with a pad. For mouse and keys too: at the left edge of the grid, no plate, "Select" left out; a click on a hint does
   what its key does (`UiActionEvent`), so a screen needs no Back button.
3. **The main menu**: the seven steps of `UI-PASS.md`; its rules move from `ui/morrowind/theme.css` (`.modern`) to `quiet/menu.css`, with the three text sizes.
4. `widgets::Question`: dim what is behind it, take the clicks there.
5. The way in and out of a screen (at most 0.2 s, none with "Reduce motion"), and the sounds (move, choose, back, refused).
6. The pull request from `claude/ui` into `main`, one CI run per merge round.

The cloud can draw: `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev` (the last four also to compile at all).

## Asked of `menu` by other lanes
See the line in each `docs/briefs/ui/<part>.md`.

## State, 2026-12-25 04:00 (Bangkok)
In `claude/ui`. Green in the cloud, by name: `sf_ui`, `sf_ui_css`, `sf_ui_screens` whole; `mw_boot_bevy` `ui_theme`; `mw_rpg_bevy` `player_options`; `mw_exterior_bevy` `menu`
(its last repair: `menu_saves` only). Clippy: the three `sf_ui*` crates named here, not the game's. No CI run yet. The next step after 1 and 2: draw the page
"shared parts" with the picture tool of `playtest` (`docs/briefs/ui/pictures.md`).
