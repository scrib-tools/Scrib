# Base content as a folder

> **Agent summary (2026-12-08).** Status: slices 1 to 6 built (1 to 3: 2026-12-08, 4 to 6: 2026-12-13). Owner go 2026-12-08
> (audit `docs/reviews/data-vs-code-audit-2026-12-08.html`, step 2). Framework side: `superfargoth/docs/specs/mods.md`
> "Base content folders". No new research: that spec and the audit hold the sources.

## Goal

The game, the bake and the tests read the base content from one folder on disk. Done when:

1. editing any file in it, then building or testing, compiles nothing;
2. a new file in it is found without a line of Rust, also while a dev build runs;
3. an exe started outside the checkout finds the folder beside it, and says which places it looked in when it doesn't.

Not in this step: how the files are written. Graphs are written by hand since 2026-12-08 (animation.md "Short notation"); clips stay in one
manifest, kinds of object stay closed lists (later steps of the audit).

## What is there now

| Content | Compiled in at | Read through the mod system |
|---|---|---|
| 10 record files | `mw_mods/src/lib.rs:89` `BASE_RECORDS` | yes; dev builds lay the checkout's files over the copies |
| `sf_ai` concerns and drives | `sf_ai/src/concern_feed.rs:32`, `notice.rs:39`, listed in `BASE_RECORDS` | yes, but the disk copies are elsewhere, so no live edit |
| replies, checks, chat, lamp rounds | `mw_mods/src/lib.rs:123` `BUILTIN_DATA`, and a second copy in `mw_rpg`, `mw_ai` | yes |
| 3 graphs, 10 poses, the clip manifest | `mw_graphs/src/{lib.rs:34, poses.rs:17, sources.rs:28}` | yes; but `SourcesManifest::builtin()` and `POSES` are also read directly by the bake (`mw_bake/src/anim.rs:73, 103, 120, 181, 896`), past any mod |
| sword moveset, sparring schedule | nothing since slice 4 (2026-12-13): `bevyrrowind/base/combat/movesets/sword_1h.ron`, `base/combat/sparring.ron` | yes: `mw_player_bevy::PlayerFiles::from_vfs` (`combat.rs`, `lib.rs`, `dummy.rs` read it); tests and viewers use `mw_combat::SWORD_1H` / `SPARRING` (read from `mw_base::GAME`) |
| action rules | nothing since slice 4: `superfargoth/base/framework/rules/{base,traversal,seat}.ron` | yes: `PlayerFiles::from_vfs` -> `rules_with`; `sf_action` names only its paths (`BASE_RULES_PATH` ...), tests use `sf_action::BASE_RULES` (read from `sf_base::FRAMEWORK`) |
| weather extra presets | `mw_mods/src/lib.rs:67` | yes |
| levels, their kits, the scene list | nothing since slice 5 (2026-12-13): `bevyrrowind/base/levels/*.ron`, `*.kit.ron`, `base/scenes.ron`, read through `mw_base::GAME` | not the VFS: `level::find` / `names` and `scenes::load` read the folder directly (no mod layer yet) |

| the rest: lamp overrides, texture profiles, the theme rules, the English strings, groundcover, worldgen tables, difficulty, reactions, rock and climate classes | nothing since slice 6 (2026-12-13): `bevyrrowind/base/{bake,ui,l10n,data,worldgen}/`, `superfargoth/base/framework/{combat,ragdoll,rockgen,worldgen}/` | the lamp overrides yes (the bake reads `bake/lamp_emitters.ron` as a VFS file); the others no: read at run time through `mw_base::GAME` / `sf_base::FRAMEWORK` by the crate that needs them (`LazyLock` text and a `*_PATH` constant) |

About 35 test files also `include_str!` the same files, so a text edit rebuilds those test binaries too.

## Design

**Two folders, one mod.** `superfargoth/base/` holds the framework's defaults, `bevyrrowind/base/` the game's. The
builtin mod `mw` mounts both as plain `DirSource` layers, framework first, in place of the compiled-in layers. One mod,
so no profile file changes.

```
superfargoth/base/framework/records/   sf_ai_concerns.ron, sf_ai_drives.ron
superfargoth/base/framework/rules/     base, traversal, seat (sf_action)
bevyrrowind/base/records/              activities, calendar, ... tunables, reactions
bevyrrowind/base/animation/            graphs/, poses/, sources.ron
bevyrrowind/base/dialogue/  ai/        replies, checks, chat; lamp_rounds
bevyrrowind/base/combat/               movesets/sword_1h.ron, sparring.ron   (built, slice 4)
bevyrrowind/base/weather/              extra-presets.ron
bevyrrowind/base/levels/ scenes.ron    test levels, kits (<name>.kit.ron), the scene list (slice 5)
```

VFS paths stay as they are, so mods that replace a file keep working. Exception: the two `sf_ai` files move from
`records/` to `framework/records/`; `content.records = ["framework/records/", "records/"]` applies them before the
game's `reactions.ron`, which overrides them. Within a folder the order is by name, and no two game files depend on it
(slice 2 proves it: the record set equals today's).

**Finding the folder.** A small crate without dependencies, `sf_base`, has one type:
`BaseFolder { name, checkout }` with `dir()`, `text(path)` and `files(prefix, extension)`. `dir()` takes `base/<name>`
beside the exe, then `checkout` (the source path compiled in), once per process. Neither there: an error that prints
both paths, and the game stops before opening a window. No compiled-in copy as a fallback: it would be the old problem
again, and would hide a broken package. `sf_base::FRAMEWORK` and `mw_base::GAME` are the two values.

**Who may read it directly.** Game code reads through the VFS, so a mod wins. `text()` is for tests, viewers and the
few defaults that exist before a VFS does. It reads at run time, so a test that uses it needs no rebuild.

**Lists that go.** `BASE_RECORDS`, `BUILTIN_DATA`, `mw_graphs::BUILTIN`, `POSES`, `ListedDir`, `BuiltinFolders`,
`embedded_with_disk`, and the `#[cfg(feature = "dev")]` disk mounts in `mw_boot_bevy/src/mods.rs:113-143`. The bake takes
the poses its manifest's slots play (`SourcesManifest::poses`), so a mod's pose needs no list. Dev and release then differ only in the watcher.

## Slices

| | What | Proof |
|---|---|---|
| 1 | `sf_mods`: a `content.records` entry ending in `/` means every record file below it, by path order, resolved again at each record step and in `LoadedProfile::route` | a made-up mod gains a second record file after loading; the route calls it a record and the reload applies it |
| 2 | `sf_base`, `mw_base`; move the records, dialogue, AI and weather files; mount the folders; tests read `text()` | `RecordDb` holds the same records before and after (dump compared once); a new file in `records/` is applied |
| 3 | `mw_graphs` files move; poses taken from the manifest's slots; the bake takes its manifest from the VFS it was given everywhere | bake product keys unchanged; a mod's pose file under a made-up name is baked |
| 4 (built 2026-12-13) | moveset, sparring and action rules read through the VFS: files moved, `include_str!` gone, `PlayerFiles` (in `PlayerClips`) carries them from the VFS to the sheet, the sparring resource and the rule set | `mw_player_bevy` `tests_files`: a made-up mod layer changes one attack's `stamina` (the loaded sheet), the sparring reach, and one rule's slots in the `RuleSet` |
| 5 (built 2026-12-13) | levels, kits and scenes listed from their folders. Moved to `bevyrrowind/base/levels/` and `base/scenes.ron`; `level::names()` lists the folder, `level::find` / `kit::find` read it, `scenes::load` reads `--file` else the folder (the cwd and exe-folder copies and the built-in lists are gone); tests read `mw_base::GAME.text(..)` | `level::tests::a_level_file_dropped_into_levels_is_listed_and_opens_by_name` (a made-up folder and level name) |

| 6 (built 2026-12-13) | the 15 content files the earlier slices left (the Luau runtime library is code and stays, opted out of the census) moved to the base folders and read at run time | `content-census --list embed` is 0; per reader, its lib tests; edit a moved file, `test -p <reader> --no-run`: no "Compiling" line |

After slices 2, 3, 4 and 6: edit one moved file, run `cargo_turn.sh test -p <crate that reads it> --no-run`, expect no
"Compiling" line. `node tools/content-census.mjs --update-baseline` locks in the lower `embed` count.

## Risks

- **An exe kept for a comparison reads today's files.** A release or bench exe used to carry its own content; now an
  older exe in a checkout reads the newer folder. Copy `base/` beside any exe kept for an A/B (`perf suite --exe`).
- **A file moves under a running game** when a session switches branch. Dev builds already live with this (they mount
  the checkout). A record file that doesn't parse applies nothing on a reload and is reported
  (`mw_boot_bevy/src/hot_reload.rs:53`); at start it is an error in the mod report.
- **First start after the change re-checks the bake:** the builtin mod's stamp changes from file contents to size and
  date (`sf_mods/src/load.rs:130`). The traces compare contents, so unchanged products are not rebuilt.
- **`mw_graphs/src/tests.rs:12`** compares and blesses the generated graphs: it must write to the new folder.
- **Slice 3 touches files `wt/joins` also changes** (`mw_graphs`, the graph files), so it starts from main after the merge.
- There is no packaging script yet. Whoever writes one copies both folders to `base/framework` and `base/game` beside the exe.

## Not moved here

Nothing is left (slice 6, 2026-12-13). Open: the slice 6 files are read at run time by the crate that needs them, not through
the VFS (no mod layer replaces them yet, except `bake/lamp_emitters.ron`); moving each reader behind its host's VFS is a later
step per system. `mw_script/luau/mw.luau` stays compiled in: it is the Luau runtime library the emitted scripts call, code
(census opt-out).
