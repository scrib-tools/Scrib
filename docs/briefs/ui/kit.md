# `kit` (lane `menu`): handoff

**Built:** the rules (`superfargoth/docs/specs/ui-style.md`), the shared parts (`sf_ui_screens/src/kit.rs`, role classes in `widgets.rs`), one sheet per part
(`bevyrrowind/base/ui/themes/quiet/*.css`, `sheets` of a `ui.theme` record), the page "shared parts" in `demo/sizes.rs`; defaults are the theme `quiet` and
the main menu `modern`, whose automatic background never enlarges the small video. A player who picked a look before keeps it.

**New, 2026-12-25 04:30 (Bangkok):**
- **The interface grows with the window** (`sf_ui::window_growth`): 2560x1440 looks like 1920x1080, drawn sharper; a smaller window keeps the sizes. Write px, not `vh`.
- **The line of keys** stands at the lower left of every menu, for mouse and keys too. A click on a hint is its key (`UiActionPress`), so **no screen needs a
  Back button**. "Select" is named on a pad only. A screen's list is in `legend_of` or its `legend()`. It is on by default now (`ui.legend.enabled`).
- **The question** (`widgets::Question`) dims what is behind it and takes the clicks there.
- **`kit::row`**: its words stood letter under letter beside a value (seen in a picture); they take the room there is now.
- **The ground** was too light: Bevy mixes light, not colour values. `--quiet-ground`, `--quiet-raised`, `--quiet-hover` are set for that.
- **The main menu** in `quiet/menu.css`: the edge of the grid, the three text sizes, the accent only for the focus.

## Next, in this order
1. **The main menu**, steps 1 to 3 of `UI-PASS.md`: not done as a player would (every state, sources of two or three games). Only pictures of `rest`, `click`, 720 and 1440 lines were looked at.
2. The way in and out of a screen (at most 0.2 s, none with "Reduce motion"), and the sounds (move, choose, back, refused).
3. A row with a small picture at its start; a large picture beside a title (asked by `magic`).
4. The footers of the bag, the worn view and the crate draw their own hints: these cannot be clicked. `LegendKey` on a hint's root does it.
5. The pull request from `claude/ui` into `main`, one CI run per merge round. **None is open yet.**

The cloud can draw: `apt-get update`, then `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev` (the last four also to compile at
all). The picture command: `docs/briefs/ui/pictures.md`.

## Asked of `menu` by other lanes
See the line in each `docs/briefs/ui/<part>.md`. Done: the line of keys for mouse and keys (`books`, `magic`, `options`, `services`), the question as a shared part (`pause`).

## State
In `claude/ui` as 60d4a2588 (2026-12-25, with save and load, death and the pictures of the other lanes merged in).
Green in the cloud, by name: `sf_ui`, `sf_ui_bevy`, `sf_ui_screens` whole; `mw_boot_bevy` `ui_theme`; the settings test of the line of keys in `mw_rpg_bevy`; the perf panel's
scale in `mw_devtools_bevy`. Clippy: `sf_ui_bevy`, `sf_ui_screens`, `mw_boot_bevy`, `mw_devtools_bevy`. Not run: CI, the game, `cargo hakari` (`mw_devtools_bevy` has `sf_ui_bevy` as a normal
dependency now). The clip tests' lists of the main menu count for the old look only; in the quiet one it fits everywhere. **Nobody has seen any of it in the game.**
After the last changes of `menu.css`, the shared row and the ground no new picture was drawn.
