# Pictures of every screen (`claude/ui-pictures`, lane playtest)

**For every lane: your screen as a picture, without a graphics card.** Once: `apt-get install -y mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`. Then

    cargo run -p mw_boot_bevy --example ui_pictures -- /tmp/ui --theme quiet --screen journal

writes `/tmp/ui/quiet/journal/<state>.png` and `findings.tsv`. `--screen` takes a part of a name, `--state hover` one state (its faults go to the
terminal), `--list` all names. Without `--theme` both looks, without `--screen` everything.

- States: `rest`, `hover`, `click` (the second thing one can press), `keys` and `pad` (two steps down), `long` (long names), `1280x720`, `2560x1440`, `text-75`, `text-150`.
- `--screen "journal fifty"`: the same screen with fifty things; `empty` and `one` too.
- `findings.tsv`: a text cut, squeezed or off the screen; a text over another; an everyday word broken in the middle; a part that changes its place or size under the mouse. Not whether it is beautiful.
- A new screen, or a new content for one: a row in `sf_ui_screens/src/demo/sizes.rs`.
- Not real in them: frames, book pages, item icons (drawn stand-ins), the main menu's picture or video (missing), the words of the framework's own labels (English defaults).

The page: `python3 tools/ui-pictures-page.py docs/reviews/ui-pictures-2026-12-25.html --now /tmp/ui/quiet --note "<hash>"`. It keeps its "before" pictures (batch 18, the old look).

## Handoff (lane playtest)
Built: the command (96 screens in the quiet look: 3 min 30 s on four cores, one screen in 2 to 5 s) and the page: "before" is batch 18 in the old look, "now" is
ae91bbeca (25 December, 08:24 Bangkok). Merged into `claude/ui` since then and not in the pictures: see `git log --first-parent`.
Next, in this order:
1. After merges into `claude/ui`, when it has been quiet for some minutes: `bash tools/ui-pictures-round.sh <folder> "<attribution>"`, about 8 minutes once built (the first build takes 15). It does
   everything, then mend the table below by its last lines. Last one by 13:30 Bangkok, 25 December. The script ran all night from another folder; in this form (paths) it is only checked for syntax.
2. The amounts nothing, one and fifty are in `demo/sizes/amounts.rs` (talk, journal, bag, worn, chest, trade, saves, options with one and fifty rows), outside the clip
   tests; a picture at rest, at 1280x720 and at 150 % text each.
3. The demo opens `inventory` and `inventory count` at the upper left, because the game's host gives them their place.
4. `text over text` no longer counts words under a solid ground of their own (a tooltip, a dialog). "nothing to press" is a remark, no fault.
5. Meant, no faults: `click` on `wear` finds texts off the screen (the view slides away to the bag); `hover` on `list`, `craft`, `trade`, `service list` and `container`
   says that something moves (it shows another row's facts).

### Faults to point at, in ae91bbeca. Fixed on your branch already: ignore it.
| Lane | Screen | Fault |
|---|---|---|
| climb | `compose` | "Range", "Strength", "Time" letter under letter in every state; the ">" and "+" stand on or over the window's right edge at rest, and hang out of the row at 75 % text |
| items | `inventory`, `inventory count` | The name runs into the count ("bread (10%)" and "5"); a long name is cut |
| tools | `hud`, `hud edit`, 1280x720 | The list under the prompt ("Bread") lies on the notices ("The bell rings", "Mind the step, it is wet.") |
| tools | `hud edit` | "Toasts" is higher than its box |
| menu | `main menu classic`, long | The version line is cut |
| menu | `main menu modern` | A hard vertical edge in the dark ground, left of the middle (seen in the game too) |
| solid, life, answers, climb | `load`, `options`, `trade`, `service list`, `list`, `craft` with fifty | Nothing says that the list goes on below. The talk has a thin mark for it now, `sf_ui_screens/src/scroll_mark.rs`: use it |
| nobody yet | `setup folder`, `refused`, `ready`, `failed`, `working` | Not on the grid of `ui-style.md`: no title in the title's size, text from the top edge, another ground. The table of `UI-PASS.md` gives this screen to no lane |

Gone since the first list: the shared row, the empty trade, the old look of `load` and `save`, all of character creation, the amount box, the worn view's line of keys, the rows of `trade`.

Found by the pictures and repaired here (8a8f7fd9e, in `claude/ui`): choosing a list row with a remark at the right (magic: a power without effect) ended the program.
The page at 9a9dc5058 lacked 34 screens because of it; replaced.

Not tested: the pictures against the running game, on a graphics card, or on Windows.
