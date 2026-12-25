# Pictures of every screen (`claude/ui-pictures`, lane playtest)

**For every lane: your screen as a picture, without a graphics card.** Once: `apt-get install -y mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`. Then

    cargo run -p mw_boot_bevy --example ui_pictures -- /tmp/ui --theme quiet --screen journal

writes `/tmp/ui/quiet/journal/<state>.png` and `findings.tsv`. `--screen` takes a part of a name, `--state hover` one state (its faults go to the
terminal), `--list` all names. Without `--theme` both looks, without `--screen` everything.

- States: `rest`, `hover`, `click` (the second thing one can press), `keys` and `pad` (two steps down), `long` (long names), `1280x720`, `2560x1440`, `text-75`, `text-150`.
- `--screen "journal fifty"`: the same screen with fifty things; `empty` and `one` too.
- `findings.tsv`: a text cut, squeezed or off the screen; a text over another; an everyday word broken in the middle; a list that stands still with half a line at its edge; a part that changes its place or size under the mouse. Not whether it is beautiful.
- A new screen, or a new content for one: a row in `sf_ui_screens/src/demo/sizes.rs`.
- Not real in them: frames, book pages, item icons (drawn stand-ins), the main menu's picture or video (missing), the words of the framework's own labels (English defaults).

The page: `python3 tools/ui-pictures-page.py docs/reviews/ui-pictures-2026-12-25.html --now /tmp/ui/quiet --note "<hash>"`. It keeps its "before" pictures (batch 18, the old look).

## Handoff (lane playtest)
Built: the command (96 screens in the quiet look: 3 min 30 s on four cores, one screen in 2 to 5 s) and the page: "before" is batch 18 in the old look, "now" is
97a12d7a0 (25 December, 09:21 Bangkok). Merged into `claude/ui` since then and not in the pictures: see `git log --first-parent`.
The old look was drawn once more in full (68d102c87), its faults are in a table of their own below; the page shows only the quiet look as "now".
Next, in this order:
1. After merges into `claude/ui`, when it has been quiet for some minutes: `bash tools/ui-pictures-round.sh <folder> "<attribution>"`, about 8 minutes once built (the first build takes 15). It does
   everything, then mend the table below by its last lines. Last one by 13:30 Bangkok, 25 December. It pushes into `claude/ui` only if no code came in while it ran; otherwise merge, build, draw what came in, push.
2. The amounts nothing, one and fifty are in `demo/sizes/amounts.rs` (talk, journal, bag, worn, chest, trade, saves, options with one and fifty rows), outside the clip
   tests; a picture at rest, at 1280x720 and at 150 % text each.
3. The demo opens `inventory` and `inventory count` at the upper left, because the game's host gives them their place.
4. `text over text` no longer counts words under a solid ground of their own (a tooltip, a dialog). "nothing to press" is a remark, no fault.
5. Meant, no faults: `creation window question` with a long text ends in half a line (it is prose one scrolls); `click` on `wear` finds texts off the screen (the view slides away to the bag); `hover` on `list`, `craft`, `trade`, `service list` and `container`
   says that something moves (it shows another row's facts).

### Faults to point at, in 97a12d7a0. Fixed on your branch already: ignore it.
| Lane | Screen | Fault |
|---|---|---|
| climb | `craft`, text at 150 % | The amount and "Make" are below the lower edge: one must scroll to find the button |
| screens | `dialogue` with fifty topics | The list of topics ends in half a line at rest, at 1280x720 and at 150 % text. All lists of the kit stand still at whole lines now (`WholeLines` in `scroll_mark.rs`), this one does not |
| touch | `journal topics` | The list of topics ends in half a line in every state, after the keys at its upper edge |
| menu | `setup folder`, `setup refused`, 1280x720 and 150 % | The list of folders ends in half a line |
| menu | `main menu classic`, long | The version line is cut |
| climb | `mw_boot_bevy`, tests of `ui_theme` | Not a picture: four clip tests of `compose` are reported red by `life` (`options.md`), not run again here |
| items | `inventory`, `inventory count` | The name runs into the count ("trinket 7" and "2"); a long name is cut |
| items | `carry`, `wear`, `container` | The large number ("6") is in another typeface than everything around it |
| tools | `hud edit`, text at 150 % | "Toasts" is higher than its box |

**The old look (`--theme morrowind`, still a choice in Options), all 98 screens at 68d102c87.** What is above shows there too; besides:
| Lane | Screen | Fault |
|---|---|---|
| menu | `list`, `sheet`, `load`, `creation window lists`, `options` | **Nothing shows which row is chosen or which page is open.** `.sf-row.selected` and `.sf-tab.selected` have a rule only in `themes/quiet/kit.css`:47, :56, none in `morrowind/theme.css` |
| life | `keybinds question`, `press`, `reset all` | The rows' words show through the question ("Backspace" in the sentence) |
| solid | `pause question` | The words touch the frame of the box |
| tools | `hud`, `hud edit` | 2560x1440: the subtitle lies on the list of verbs; the chosen verb is not marked; the lines at the upper right are gold on a bright sky and cannot be read |

Gone since 8a8f7fd9e: lists that end in half a line in `load`, `options`, `trade`, `list`, `craft`, `keybinds`, `sheet`, and no sign that they go on; the HUD's list under the notice;
the first start off the grid; the quit question without room; the map's second line of keys; the main menu's hard edge and missing name (68d102c87); the old spellmaking window (bedd99a25); the half line in `creation options` with long names (97a12d7a0).

Found by the pictures and repaired here (8a8f7fd9e, in `claude/ui`): choosing a list row with a remark at the right (magic: a power without effect) ended the program.
The page at 9a9dc5058 lacked 34 screens because of it; replaced.

Not tested: the pictures against the running game, on a graphics card, or on Windows.
