# Handoff: mods as they are downloaded (`mod-install`, lane `mods`)

**To try:** drop a mod's `.zip`, `.7z` or folder on the start page (or put it into the mods folder, or "Add mods" and paste its path). It appears in the list, new and on.
A download with parts (`00 Core`, `01 ...`) or several content files is one row; "Show parts" opens it: the first on, the others off; choices in folders inside folders too
(`02 Options/01 Snow`). A mod with scripts for MWSE is off; its switch asks and is pressed twice. `.rar` files are read. No test scene: the start page is the place.

**What to look for:** Tamriel Rebuilt: one row, "Parts on: 1 of 3", or off with "Not used: scripts for MWSE ..." if its core has some. Ashfall: off, with the warning; its
switch then says "Switch on anyway". Graphic Herbalism is a 7z. Any real `.rar`: none was tried yet.

Spec: `superfargoth/docs/specs/mod-install.md`. Page `docs/reviews/sheet-mod-install-2026-12-25.html`, answered on 25 December (C, try RAR, MWSE off until
confirmed); all three are built. Three small choices of ours are in the spec under "Owner".

**New, second run:** choices inside folders; `.omwaddon` is loaded (beside an `.esp` it starts off); a needed file that is not installed is named:
"Missing: OAAB_Data.esm. Add the mod it belongs to." To look at: Beautiful Cities (its `Patches` and `02 Options`), Ashfall without OAAB_Data.

**How it works.** `sf_mods/src/archive.rs` unpacks, `list.rs` `add_mods` / `add_archives` bring in, `ModManifest::choice` marks a part, `IssueKind::NotUsed` says what
does nothing here. Morrowind's side: `mw_mods/src/folder.rs` `parts`, `unused`; `MwAdapter::part_mods`.
The order by masters and the names of missing masters were there already (`declare_order`, `ModRow::needs`): row `mod-order` has little left.

**Limits**
- RAR in several volumes or with a password is refused with a sentence. `fomod` installers are not run.
- Of the same content file in two parts the first keeps the usual id; files that name it as master need that one.
- The words of `NotUsed` and of an archive's errors are English in the code, like the other reasons of `sf_mods`; not Fluent.
- A zip that is still being copied in is refused and read again at the next change of the folder.

**Tested** (25 December, second run, on a merge with `claude/after`): clippy of `sf_mods`, `mw_mods`, `mw_records`, `sf_ui_screens`, `mw_boot_bevy`. All tests of
`sf_mods` and `mw_mods` before the last merges, after them `tests_list`, `tests_folder` and the start page's of `sf_ui_screens`; all of `mw_boot_bevy`. Mods made up, three real `.omwaddon` files of OpenMW's example suite read.
Third run, 25 December 18:22: all tests of `sf_mods`, `mw_mods` and `mw_records` pass on 4fe62f22d.
Fourth run, 25 December 19:55 (the owner's answers): all tests of `sf_mods`, `mw_mods` and `sf_ui_screens` before the last merge, after it the start page's; clippy of the three
and of `mw_boot_bevy`, `cargo deny`, hakari on the merged code. The rar reader was fed two archives its own writer made (RAR 2.9 and 5), 600 broken copies of each, a cut one and one volume.
Fifth run, 25 December 21:45: no new code; CI (`ci/after24`, Windows) passed `sf_mods`, `mw_mods`, `sf_ui_screens` and `mw_boot_bevy`.
**Not run:** a `.rar` packed by WinRAR.
**Not tested:** a download from Nexus in this code, the running game.
**Red, not from here:** six `ui_theme::sizes_tests::*_small*` of `mw_boot_bevy`: the page "creation shape" (character creator, lane of `claude/after-human-creator`): a row's value
is squeezed ("The weathered lantern ..." by 24 px at 100 %, "A tall one" by 3 px at 150 % on 1280x720).
To build on a cloud machine: `apt-get update`, then `libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`.
Seen on the way, not ours: `design-census --check` named `move.freerun.enabled` and `mw.combat.classic.hit_roll.enabled` without a spec.

## Next (lane `mods`)
1. A real `.rar` and a real download with parts on the laptop.
2. `fomod`, the download's own list of choices: `superfargoth/docs/specs/mod-install.md`, "Next". Researched, no code.
3. Lit windows and picked plants (BG-592): `superfargoth/docs/specs/model-states.md`. Researched, no code; the page for the owner comes first for the plants.
4. `mod-check`: a page per mod (files, records changed, conflicts, ignored); the data is in `ModReport` / `ModSummary` (`sf_mods/src/report.rs`) after a load, the
start page shows only `ModRow`.
5. The list of ten mods is chosen and read (`mods-real-list.md` on `claude/orders`): nobody has run the game with one yet.
