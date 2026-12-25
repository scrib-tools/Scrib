**New lane, 25 December, 13:50.** Owner: finish these systems tonight with more lanes; the subscription ends tonight. `COMMON.md` and the top of `AFTER-V1.md` hold: research, the page with options, spec, then code; build meanwhile what every option needs. Branches `claude/after-<row>` from `origin/claude/after`, back into it often, whole and compiling, by 18:30; off in the game, on in its own scene. The engine first, on made-up content; Morrowind is data and an adapter. No gameplay sessions, no benches. First look in the code what exists: the specs' status lines are old. A lane that has the same file open is told by one line in its brief, not overwritten. Order of the slices: what the owner can see and try first.

# Lane `mods`: Morrowind's mods simply work
Goal: a player drops a downloaded mod folder or archive in, sees it in the list, switches it on, is told in plain words what does not work.
Read: `superfargoth/docs/specs/mods.md`, `mw_mods`, `sf_mods`, `sf_vfs`, the setup screens. Do row `model-swap` of `NEXT.md` first (all facts are in it).
Rows: `mod-install` (a zip with odd folders inside: find the data root as Mod Organizer and OpenMW's guides describe, `Data Files` in `Data Files`, several variants to choose from; 7z and rar only with a licence that fits) - `mod-order` (order of plugins by their masters, missing masters named, a warning for script extender mods that cannot run: MWSE, MGE XE) - `mod-check` (one page per mod: files, records changed, conflicts, what is ignored) - a list of ten well-known mods, each for another mechanism (textures, meshes, new land, quest, bodies, sound, interface, leveled lists, scripts, animation), by name and page. The laptop downloads and tries them: do not download from Nexus, it refuses automated fetches. Tests on made-up mods.

**The owner, 25th 19:08 (`OWNER-1800.md` 33):** one row per mod that opens and shows its parts (C); try the young RAR reader; script extender mods stay off until confirmed.

**Found on the laptop, 25th 17:35: first rows now, before the rest** (facts with file:line: `docs/research/expanded-vanilla-for-mods-2026-12-25.md`, on `claude/after` with the relay's next push; no mod was run).
1. **Choices one folder deeper.** Beautiful Cities' main file offers 3 choices; five plain folders holding 51 numbered ones are dropped and nothing is said (`mw_mods/src/folder.rs` `parts`, `found`), one of them called "Required". It and OAAB_Data ship a `fomod` folder, the installer's own list of the choices, which `BESIDE` skips: read it where it exists, else look one level deeper; whatever is left out is named.
2. **Windows lit at night.** 123 models of these two mods carry a `NightDaySwitch` (`NiSwitchNode`); `mw_nif/src/lib.rs` `visit` shows the active child only. Generic: a model with named states and something that picks one (hour, picked or not).
Rules of COMMON 11 and 12 hold (words, research, page, spec).

**Found on the laptop, 25th 14:50** (Nexus's folder previews against `mw_mods/src/folder.rs` `ModFolder::find`; read, not run). For row `mod-install`, before anything else:
1. **Numbered folders: DONE** (checked 16:45 on `claude/after`, `mw_mods/src/folder.rs`; the rule tried on 16 real downloads, none refused). LEFT: numbered folders INSIDE a plain folder are not offered and nothing says so (Beautiful Cities: `02 Options/NN ...`, `Patches/NN ...`, about 45 folders).
2. **A script extender mod is taken in silence.** Ashfall: `Data Files/` with Ashfall.esp, meshes, sounds and `MWSE/` (272 lua files). Nothing in `mw_mods` or `sf_mods` names MWSE or `.omwscripts`. Say in plain words what will not work.
3. Some mods bring scripts for OpenMW and MWSE and still work as land or data (Tamriel Rebuilt): a line that names what is ignored, no refusal.
4. One mod can be several downloads laid over each other in a given order (The Doors of Oblivion: four); another ships two plugins of which only one should be on (Expanded Sounds).
5. No zip or 7z reading was found in our crates; Graphic Herbalism is a 7z.
Tests with made-up folders of these shapes. Real files come after the owner's yes to the ten mods.
6. BTB's Game Improvements has numbered folders too (`00 Core` with four esp, `01 Rational Names Addendum/MWSE/...`): three of the ten mods seen so far. **The owner said yes to all ten**, they are being downloaded; the results of reading the real files follow in this file.

**Laptop, 25th 16:35, the real files read (17 of 18; the game was not run):**
- Your first row now: the nested numbered folders of point 1. Then `.omwaddon` (only named as "Not used", not loaded). Moved references work outdoors (`mw_world/src/source.rs:182`): an older line here that says "not applied" is wrong. Real number: Tamriel_Data.esm has 14,089 script calls, 79 % run; missing most: PlaceAtMe 704, Cast 353, AddToLevItem 212, RemoveFromLevItem 200.
- `.omwaddon` is not taken as a content file (26 pages of the Expanded Vanilla list name one): the same format as `.esp`, accept it. OpenMW Lua (80 pages) stays off (owner: parked): say it in the list.
- Ashfall needs OAAB_Data: a missing master must be named in plain words, with the file's name.
- Graphic Herbalism: its plants would never look picked, a model with several states is shown in one fixed state. A finding for `docs/bugs.md`, not tonight's work.

**17:00, all ten mods and a list of 458 read on the laptop: `mods-real-list.md` beside this file.** Rows in this order: (1) choices in folders inside folders (dropped without a word today); (2) `.omwaddon`, 25 mods, read a real one before accepting it; (3) a missing master is named in plain words (no such message found in `mw_mods`, `sf_mods` or the texts). Lua stays parked.

**17:35, the real Beautiful Cities archive read:** 51 choice folders inside other folders, all dropped without a word (row 1 above). It and OAAB_Data also ship a `fomod` folder, the installer's own list of choices, which `folder.rs` skips: check whether reading it serves the player better than folder names. Details in `mods-real-list.md`.
