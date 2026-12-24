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
Built: the command (78 screens in the quiet look: 2 min 30 s on four cores, one screen in 2 to 5 s) and the page: "before" is batch 18 in the old look, "now" is f929d0c78.
Next, in this order:
1. After each merge into `claude/ui`: merge it, run the command with `--theme quiet`, make the page again without `--before`, push. Last one by 13:30 Bangkok, 25 December.
2. The amounts nothing, one and fifty are in `demo/sizes/amounts.rs` (talk, journal, bag, worn, chest, trade, saves), outside the clip tests; a picture at rest, at
   1280x720 and at 150 % text each. Still missing there: options. A screen's own row may have them instead, as `list` and `service list` do.
3. The demo opens `inventory`, `inventory count` and `trade` at the upper left, because the game's host gives them their place. The pictures show no fault of the screens there.
4. `text over text` no longer counts words under a solid ground of their own (a tooltip, a dialog). "nothing to press" is a remark, no fault.
5. `click` on `wear` finds texts off the screen: the view slides away to the bag, that is meant. `hover` on `list`, `craft` and `service list` says
   that the right side moves: it shows another row's facts, that is meant too.

### Faults to point at, in `claude/ui` with kit, pause, magic, alchemy, repair, books, talk and services (f929d0c78). Fixed on your branch already: ignore it.
| Lane | Screen | Fault |
|---|---|---|
| menu | `shared parts` | A row's words stand letter under letter ("A / ro / w"), in every state. `kit::row`'s label at its own width; `magic` repaired its list with `flex_grow: 1`, `flex_basis: 0` (`list_screen.rs` `picture_row`) and asks for the same here |
| climb | `compose` | "Range", "Strength", "Time" letter under letter; at 75 % text the "+" and ">" hang out of the row |
| gaps | `creation window review` | "Sort" letter under letter beside every button |
| items | `wear` | "Take off", "See all", "Weight 50/200" break into two lines in the line of keys, at 1920x1080 already; two keys both say "Take off" |
| items | `container` | The tooltip lies on the next items; an empty chest says nothing, and both sides show a scroll bar with nothing to scroll |
| items | `inventory`, `inventory count` | The name runs into the count ("bread (10%)" and "5"); "Cancel" hangs 39 px out of the amount box; a long name is cut |
| answers | `trade` | With nothing on either side no word says so |
| solid | `load`, `save` | Drawn before their new screen came |
| tools | `hud`, 1280x720 | The list under the prompt ("Bread") lies on the notices ("The bell rings"); the notices stand on plates of their own in another font |
| tools | `hud edit` | "Toasts" is higher than its box |

Not tested: the pictures against the running game, on a graphics card, or on Windows.
