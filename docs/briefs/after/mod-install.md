# Handoff: mods as they are downloaded (`mod-install`, lane `mods`)

**To try:** drop a mod's `.zip`, `.7z` or folder on the start page (or put it into the mods folder, or "Add mods" and paste its path). It appears in the list, new and on.
A download with parts (`00 Core`, `01 ...`) gives one row per part: the first on, the others off; choices in folders inside folders too (`02 Options/01 Snow`). No test scene: the start page is the place.

**What to look for:** Tamriel Rebuilt: a row for `TR_Mainland.esm (00 Core)`, on, with "Not used: scripts for MWSE ..." under it; the other parts off. Ashfall: on, with
the same warning. Graphic Herbalism is a 7z.

Spec: `superfargoth/docs/specs/mod-install.md`. Page, waiting for its answer: `docs/reviews/sheet-mod-install-2026-12-25.html` (parts as rows, a question or a row
that opens; RAR; mods that lean on MWSE). Only what all three options need is built.

**New, second run:** choices inside folders; `.omwaddon` is loaded (beside an `.esp` it starts off); a needed file that is not installed is named:
"Missing: OAAB_Data.esm. Add the mod it belongs to." To look at: Beautiful Cities (its `Patches` and `02 Options`), Ashfall without OAAB_Data.

**How it works.** `sf_mods/src/archive.rs` unpacks, `list.rs` `add_mods` / `add_archives` bring in, `ModManifest::choice` marks a part, `IssueKind::NotUsed` says what
does nothing here. Morrowind's side: `mw_mods/src/folder.rs` `parts`, `unused`; `MwAdapter::part_mods`.
The order by masters and the names of missing masters were there already (`declare_order`, `ModRow::needs`): row `mod-order` has little left.

**Limits**
- RAR is refused with a sentence. `fomod` installers are not run.
- Of the same content file in two parts the first keeps the usual id; files that name it as master need that one.
- The words of `NotUsed` and of an archive's errors are English in the code, like the other reasons of `sf_mods`; not Fluent.
- What goes wrong with an archive put into the mods folder by hand stands in the log only, not on the page.
- A zip that is still being copied in is refused and read again at the next change of the folder.

**Tested** (25 December, on a merge with `claude/after`): clippy of `sf_mods`, `mw_mods`, `sf_ui_screens`, `mw_boot_bevy`; all tests of `sf_mods` (48) and `mw_mods` (35), the start
page's of `sf_ui_screens` (33), the setup's of `mw_boot_bevy`. All with made-up mods. **Not tested:** a real download, the real game, Windows, CI.
To build on a cloud machine: `apt-get update`, then `libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`.
Seen on the way, not ours: `design-census --check` named `move.freerun.enabled` and `mw.combat.classic.hit_roll.enabled` without a spec.

## Next (lane `mods`)
1. The owner's answers. 2. Failures of `add_archives` on the page. 3. `mod-check`: a page per mod (files, records changed, conflicts, ignored); the data is in
`ModReport` / `ModSummary` (`sf_mods/src/report.rs`) after a load, the start page shows only `ModRow`. 4. The list of ten well-known mods for the laptop: not begun.
