# UI that costs nothing at rest: what is left

`sf_ui_screens` is done (`open.rs`, ledger `ui.md` 2026-12-23). Next `sf_ui_bevy`, then `sf_ui_css`: one commit each. By reading, nothing
below is built. In Bevy 0.20 conditions join with `or_else` / `or_eager`. Count started systems as `sf_ui_screens/src/tests_idle.rs` does. A
condition that skips a message reader must also be true when a message comes, or an old one is read later.

## `sf_ui_bevy`, work without a cause
- `keybinds.rs` `drive_rebind`: names every held key as a `String` each frame, thrown away unless a capture runs. Keep the held inputs typed, name
  them only during a capture; the frame before it is still needed (the press that starts a capture is held).
- `router.rs` `dispatch_actions`: clones the target's id each frame. Look for a started action first.
- `router.rs` `sync_navigable`: lists every focusable of an open screen each frame. Return early while the stack, the focus and the new
  focusables are unchanged and the focus is still a focusable.
- `display.rs` `apply_display`: builds the monitor list, names too, each frame. Needs a cause: store, window, monitors, or a plan with steps left.
- `font_fallback.rs` `register_fallback_fonts`: checks each frame, since Bevy empties the collection. Read first what marks that.

## `sf_ui_bevy`, systems that need not start
- `route_stack`: another stack version. The three `PostUpdate` root systems: the same, or `Added<UiScreenRoot>`.
- `sync_navigable`: a `UiFocusable` is there, or the focus is in use. `track_typing`: the focus is in use. `navigate`: a direction is held, or was.
- `learn_key_names`, `play_feel`, `message_box_back`, `apply_reader_events`: a message came. `advance_motion`: a `UiMotion` is there.
- `sync_message_box`: `MessageBoxes` changed. `apply_keymap`, `apply_rebinding`, `bump_theme_tick`: their resource changed.
- Readers: a `RichReader` is there; `reader_input` also when an action or the wheel came.
- Toasts: one is up, or was in the frame before. `lift_toasts` also when an `UnderToasts` node changed place or size: it comes down only while
  no toast is up, so with the plain condition the next toast would stand too high.
- `Last`: `clear_activations` with something in it; `sync_profile` and `sync_machine_settings` on a change, while dirty, on exit.
- `tick_setting_trial`: a trial runs. `emit_setting_changes`: the store has changes.

## `sf_ui_css` (`plugin.rs`)
- `take_fallback_fonts`: `FallbackFontFolder` exists. `compose_root`: its inputs changed. `attribute_errors`: one of its two messages came.
- `style_roots` looks at every overlay each frame: a new root, or another root sheet. `apply_classes`: a changed class, a new root or button,
  another device or root class.
