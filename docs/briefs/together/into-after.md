# `claude/together` against `claude/after` (lane together, 25 December, 09:15 UTC)

**Nothing in it is needed urgently.** The repairs this branch held (weather shader, water volumes, lints of the generated world's start) came into
`claude/after` by other hands; its forms are kept here. f3576d1b1 is `claude/after` of about 09:04 UTC plus three stricter tests (ground cover settings,
the sample's story as a save holds it, creation windows at rest) and this lane's ledger lines. To take them: `git merge --no-ff origin/claude/together`.

## Red on `claude/after`, open
**`mw_boot_bevy` `ui_theme::sizes_tests::golden_windows_on_the_smallest`**: fails every time (two runs of two, on Linux), 12 faults, all in the crafting
window at 1280x720, text 150 %, interface 150 %, long words. `docs/briefs/after/ui-words.md` named it for lane `climb`; nobody has repaired it.
- Likely cause, read from the code and not proven: two lanes together. The amount, Make and its note stand under the list and never shrink
  (`craft_screen.rs`, `column_with_end` and `make_line`); the golden look gives every framed part more padding (`themes/golden/theme.css`). At this size
  the end takes the whole column: the list above is squeezed until it cuts its lines, and the note still runs 24 px out of the column.
- To decide: what gives way. For example the note moves into the list that scrolls, so that only the amount and Make stay in sight.

## Checked on Linux, 0 failed but the one above
- Clippy of the whole workspace, warnings as errors, on f3576d1b1. The tunables, catalog, camera, content and wiki checks are ok.
- By name, on the merge before it: `mw_boot_bevy` first start, setup, screens, themes (70, 1 failed); `mw_rpg_bevy` options and menus (37); `sf_sample` menu, levels, gossip (23).
- One merge earlier: the game program (53), the made-up village baked and played (1), `mw_mods` (32). So the unknown record kind `sf.human.face_fit`, which turned
  tests (1) and (2) of `ci/after12` red, is cured.
- **Not run:** Windows, the rest of the workspace's tests, `deny`, `hakari`, a window.

## Still open on f3576d1b1
`design-census`: `level knockdown-lab` and `body.down.enabled` name no spec (lane bodies).

## Between branches that were not in yet at 08:05 UTC
Small, keep both sides: `after-hands` with `after-world-reacts` (`sf_reactions_bevy/src/lib.rs`, the condition that wakes the reactions: it needs both `told_one` and `bathed`).
