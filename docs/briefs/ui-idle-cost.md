# UI that costs nothing at rest: what is left

`sf_ui_screens` is done for closed screens (`open.rs`), `sf_ui_bevy` at rest too (`rest.rs`); ledger `ui.md` 2026-12-23. So is `sf_ui_css`
(`rest.rs`). Next: what an open screen does each frame. By reading, nothing below is built. In Bevy 0.20 conditions join with `or_else` / `or_eager`. Count started systems as `sf_ui_screens/src/tests_idle.rs` does. A
condition that skips a message reader must also be true when a message comes, or an old one is read later.

## Left over
- An open book: `layout_readers` runs each frame.
- `sf_ui_screens`: each of the 22 conditions reads four message queues; one place that notes "input came" would do for all.
- `bevy_flair` `reset_properties` walks every styled node each frame; it shares its set with systems that look for changes.
