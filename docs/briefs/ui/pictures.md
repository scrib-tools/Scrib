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
Built: the command (46 screens, two looks, ten states: about 4 minutes on four cores, one screen in 5 s) and the page, first version ("before" and "now" are both batch 18).
Next, in this order:
1. After each merge into `claude/ui`: merge it, run the command with `--theme quiet`, make the page again without `--before`, push. Last one by 13:30 Bangkok, 25 December.
2. The amounts nothing, one and fifty are in `demo/sizes/amounts.rs` (talk, journal, bag, worn, chest, trade, saves), outside the clip tests; a picture at rest, at
   1280x720 and at 150 % text each. Still missing there: alchemy, options. A screen's own row may have them instead, as `list` and `service list` do.
3. The demo opens `inventory`, `inventory count` and `trade` at the upper left, because the game's host gives them their place. The pictures show no fault of the screens there.
4. `text over text` no longer counts words under a solid ground of their own (a tooltip, a dialog). "nothing to press" is a remark, no fault.
5. Seen in the pictures: `compose` (for `magic`): the names of the rows ("Range", "Strength", "Time") stand letter under letter, in everyday words. `container` (for `loot`): the tooltip lies on the next items.
Not tested: the pictures against the running game, on a graphics card, or on Windows.
