# UI that costs nothing at rest: what is left

`sf_ui_screens` is done for closed screens (`open.rs`), `sf_ui_bevy` at rest too (`rest.rs`); ledger `ui.md` 2026-12-23. Next `sf_ui_css`, then what an
open screen does each frame. By reading, nothing below is built. In Bevy 0.20 conditions join with `or_else` / `or_eager`. Count started systems as `sf_ui_screens/src/tests_idle.rs` does. A
condition that skips a message reader must also be true when a message comes, or an old one is read later.

## `sf_ui_css` (`plugin.rs`)
- `take_fallback_fonts`: `FallbackFontFolder` exists. `compose_root`: its inputs changed. `attribute_errors`: one of its two messages came.
- `style_roots` looks at every overlay each frame: a new root, or another root sheet. `apply_classes`: a changed class, a new root or button,
  another device or root class.

## Left over
- `sf_ui_bevy` `font_fallback.rs`: still each frame. A condition on `AssetEvent<Font>` comes a frame late (Bevy's UI runs before the events are
  written), and every text with a borrowed sign would flash boxes for that frame.
- An open book: `layout_readers` runs each frame.
- `sf_ui_screens`: each of the 22 conditions reads four message queues; one place that notes "input came" would do for all.
- `sf_ui_screens` `theme.rs`: three small systems without a condition.
