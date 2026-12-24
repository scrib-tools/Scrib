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
Built: the command (83 screens in the quiet look: 2 min 40 s on four cores, one screen in 2 to 5 s) and the page: "before" is batch 18 in the old look, "now" is
db5d6007a (25 December, 05:20 Bangkok). Merged into `claude/ui` since then and not in the pictures: see `git log --first-parent`.
Next, in this order:
1. After each merge into `claude/ui`: merge it, run the command with `--theme quiet`, make the page again without `--before`, push. Last one by 13:30 Bangkok, 25 December.
2. The amounts nothing, one and fifty are in `demo/sizes/amounts.rs` (talk, journal, bag, worn, chest, trade, saves, options with one and fifty rows), outside the clip
   tests; a picture at rest, at 1280x720 and at 150 % text each.
3. The demo opens `inventory` and `inventory count` at the upper left, because the game's host gives them their place.
4. `text over text` no longer counts words under a solid ground of their own (a tooltip, a dialog). "nothing to press" is a remark, no fault.
5. Meant, no faults: `click` on `wear` finds texts off the screen (the view slides away to the bag); `hover` on `list`, `craft`, `trade`, `service list` and `container`
   says that something moves (it shows another row's facts).

### Faults to point at, in db5d6007a. Fixed on your branch already: ignore it.
| Lane | Screen | Fault |
|---|---|---|
| climb | `compose` | "Range", "Strength", "Time" letter under letter in every state; the ">" and "+" stand on or over the window's right edge at rest, and hang out of the row at 75 % text |
| gaps | `creation window review` | "Sort" letter under letter beside every button |
| gaps | `creation window lists`, long names | "weathered" broken inside the word, a row's second line cut |
| items | `wear fifty` | "Take off", "See all", "Weight 210/200" break into two lines in the line of keys at 1920x1080, the second line cut; two keys both say "Take off" |
| items | `inventory`, `inventory count` | The name runs into the count ("bread (10%)" and "5"); "Cancel" hangs 39 px out of the amount box; a long name is cut |
| answers | `trade` | A row that says "in the deal" or "not traded" has its name below its icon and is taller than the others: the rows are off the grid |
| tools | `hud`, `hud edit`, 1280x720 | The list under the prompt ("Bread") lies on the notices ("The bell rings") |
| tools | `hud edit` | "Toasts" is higher than its box |
| menu | `main menu classic`, long | The version line is cut |
| menu | `load`, `options`, `dialogue`, `trade` with fifty | Nothing on the screen says that the list goes on below: no bar, no arrow, at most half a row. One shared mark would do for all |
| nobody yet | `setup folder`, `refused`, `ready`, `failed`, `working` | Not on the grid of `ui-style.md`: no title in the title's size, text from the top edge, another ground. The table of `UI-PASS.md` gives this screen to no lane |

Gone since the last list: the shared row, the empty trade, the old look of `load` and `save`.

Not tested: the pictures against the running game, on a graphics card, or on Windows.
