# Pictures of every screen (`claude/ui-pictures`, lane playtest)

**For every lane: your screen as a picture, without a graphics card.** Once: `apt-get install -y mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`. Then

    cargo run -p mw_boot_bevy --example ui_pictures -- /tmp/ui --theme quiet --screen journal

writes `/tmp/ui/quiet/journal/<state>.png` and `findings.tsv`. `--screen` takes a part of a name, `--state hover` one state (its faults go to the
terminal), `--list` all names. Without `--theme` both looks, without `--screen` everything.

- States: `rest`, `hover`, `click` (the second thing one can press), `keys` and `pad` (two steps down), `long` (long names), `1280x720`, `2560x1440`, `text-75`, `text-150`.
- `findings.tsv`: a text cut, squeezed or off the screen; a text over another; a part that changes its place or size under the mouse. Not whether it is beautiful.
- A new screen, or a new content for one: a row in `sf_ui_screens/src/demo/sizes.rs`.
- Not real in them: frames, book pages, item icons (drawn stand-ins), the main menu's picture or video (missing), the words of the framework's own labels (English defaults).

The page: `python3 tools/ui-pictures-page.py docs/reviews/ui-pictures-2026-12-25.html --now /tmp/ui/quiet --note "<hash>"`. It keeps its "before" pictures (batch 18, the old look).
