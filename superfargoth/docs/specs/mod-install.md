# Installing mods as they are downloaded

Status: `mod-install` built 25 December 2026, with the owner's answers of that day, `mod-check` open (lane `mods`, rows `mod-install`, `mod-order`, `mod-check`). The pipeline under it: [mods.md](mods.md).

## Goal

The player drops a downloaded archive or folder in, sees it in the list, switches it on, and is told in plain words what will not work. No other
program, no folders to sort by hand.

## Industry comparison

All opened on 25 December 2026.

| Who | Finds the mod's files | Several parts in one download | What cannot run |
|---|---|---|---|
| Mod Organizer 2 | goes down while there is one folder and nothing else; a level counts when it has a known folder or a content file ([simple installer](https://github.com/ModOrganizer2/modorganizer-installer_quick/blob/master/src/installerquick.cpp), [checker](https://github.com/ModOrganizer2/modorganizer-game_gamebryo/blob/master/src/gamebryo/gamebryomoddatachecker.cpp), [Morrowind's names](https://github.com/ModOrganizer2/modorganizer-game_morrowind/blob/master/src/morrowindmoddatachecker.h)) | a window at install: tick the parts. Two or more folders that each look like a mod; `fomod`, `docs`, `images`, `screenshots` and `--...` are not parts ([BAIN installer](https://github.com/ModOrganizer2/modorganizer-installer_bain/blob/master/src/installerbain.cpp)) | not seen in these files |
| Wrye Bash | the same shapes, named simple and complex ([readme](https://github.com/wrye-bash/wrye-bash/blob/dev/Mopy/Docs/Wrye%20Bash%20General%20Readme.html)) | each part is switched on and off at any time; a later part wins over an earlier one; two packages that share files are shown | programs and archives inside a package are skipped and listed ([readme](https://github.com/wrye-bash/wrye-bash/blob/dev/Mopy/Docs/Wrye%20Bash%20Advanced%20Readme.html)) |
| OpenMW | the player unpacks; the launcher then looks through all folders below and offers each that looks like data ([guide](https://github.com/OpenMW/openmw/blob/master/docs/source/reference/modding/mod-install.rst), [launcher](https://github.com/OpenMW/openmw/blob/master/apps/launcher/datafilespage.cpp)) | tick the folders | not seen in these files |

We take: Mod Organizer's way down and its test, Wrye Bash's parts that stay switches, its list of what was skipped. Better than all three: what
needs a script extender is said beside the mod, before the game starts.

## Reuse check

- **Bevy:** drops of files on the window (`FileDragAndDrop`), already read by the folder page (`sf_ui_screens/src/setup_screen.rs`). Nothing for archives.
- **Ours:** the list, its switches and order, `needs`, `loses_to` (`sf_mods/src/list.rs`); order by masters (`mw_mods/src/lib.rs` `declare_order`,
  `sf_mods/src/order.rs`); a folder without a `mod.toml` (`mw_mods/src/folder.rs`). The parts go into these, no second list.
- **`zip`** (MIT) and **`sevenz-rust2`** (Apache-2.0, pure Rust): maintained, their licences fit `deny.toml`. Versions some weeks old, only the features that
  read. A 7z packed with bzip2 is refused: that code's licence is not in `deny.toml`.
- **RAR:** the `unrar` crate brings UnRAR's own code, whose [licence](https://github.com/muja/unrar.rs/blob/master/unrar_sys/vendor/unrar/license.txt) forbids a use, which the
  GPL does not allow. [`rars`](https://github.com/bitplane/rars) 0.13.1 (Apache-2.0; later ones pull the unmaintained `chrono`) began in May 2026 as an experiment with agents; its page says it could use more testing. The owner
  wants it tried. Only its reader is linked (`default-features = false`). A file it cannot read, one with a password and one of several volumes are refused in a sentence.

## Owner

Page: `docs/reviews/sheet-mod-install-2026-12-25.html`. Answer of 25 December 2026 (`docs/briefs/lanes/OWNER-1800.md` 33 on `claude/orders`): "mod parts: C (one row per mod that opens and
shows its parts); RAR: TRY THE YOUNG READER (its licence must fit deny.toml; a file it cannot read is named in plain words, never half unpacked); a mod for the old script
extender: OFF until the player confirms, after the warning."

Decided by the agents, owner to confirm:
- Every mod with scripts for MWSE asks, also one that is mostly land (Tamriel Rebuilt): no count tells the two kinds apart. Scripts for OpenMW and files for MGE XE do not ask.
- To confirm is a second press on the same switch, which then says "Switch on anyway", under the reason. No window. Anything else pressed takes it back.
- The switch of a whole download brings back the parts that were on before it was switched off, else those a new download starts with.

## Design

**Engine (`sf_mods`), for any game**
- `archive.rs`: `unpack(file, into)` reads zip, 7z and rar. An entry that would land outside the folder, a link, an encrypted archive or one that unpacks to more than
  the limit is an error; nothing of it stays. `is_archive(name)`.
- `add_mods` takes a folder or an archive; an archive becomes a folder of its own name, whole or not at all.
- `ModManifest::choice`: a part of a download that is off until the player wants it.
- `ModManifest::names`: what a player knows a needed mod by (a file's name). `ModRow::absent` names those that are not installed, apart from those that are only off.
- `IssueKind::NotUsed { what, files, asks }`: files of a mod that this game does nothing with. A warning, beside the mod in the list; never a refusal. `asks`: a new
  one is off, with those of its folder that need it, until the player switches it on.
- `ModRepository::download`: the folder of a download that gave more than one mod. `ModList::downloads` gives the list in blocks of those that stand together,
  `set_download` and `shift_download` work on a block. A part moves only inside its block; a mod beside it goes past all of it.

**Start page (`sf_ui_screens`):** `StartMod::parts` makes a row that opens; its id has a `/` in it and is no mod's. Closed, it tells what is wrong with its parts.

**Morrowind (`mw_mods/src/folder.rs`)**
- Way down: the folder, its `Data Files`, or the one folder in it, as deep as that goes.
- Parts: two or more folders that each hold data, or numbered ones (`00 Core`). By name; the first is on, the others are choices and load after those before them.
  A part's root is its own folder, so the rest of the pipeline sees an ordinary mod.
- Parts in parts, named with the folders above them (`02 Options/01 Snow`): in a plain folder those that are a choice (several, or numbered); beside data only
  numbered ones. All of it in one folder alone is that folder's own, so a folder of downloads is not taken for a mod.
- `.omwaddon` is a content file. OpenMW's editor writes version 1.3 and no format mark ([writer](https://gitlab.com/OpenMW/openmw/-/blob/master/apps/opencs/model/doc/savingstages.cpp),
  [header](https://gitlab.com/OpenMW/openmw/-/blob/master/components/esm3/loadtes3.cpp)); the three of OpenMW's [example suite](https://gitlab.com/OpenMW/example-suite) were read
  on 25 December 2026, no record left out. Beside an `.esp` or `.esm` it starts off: decided by the agents, owner to confirm.
- The same content file in two parts: the second's id has the part's name behind it, and the two refuse to run together.
- Not used, and said: MWSE (`MWSE/`), MGE XE (`mge3/`, `distantland/`), OpenMW's scripts (`*.omwscripts`).

## Next: the download's own list of choices (`fomod`), researched 25 December 2026, not built

Read: Mod Organizer's [reader of these files](https://github.com/ModOrganizer2/modorganizer-installer_fomod/blob/master/src/fomodinstallerdialog.cpp). The format's own
documentation (`fomod-docs.readthedocs.io`) was blocked from the cloud; read its schema before writing the parser.

- `fomod/ModuleConfig.xml` holds, in this order: a name, a condition for the whole mod, files that always go in, steps with groups of choices, files that go in by
  condition (`readModuleConfiguration`).
- A group says how many of its choices may be on: at least one, at most one, exactly one, any, all.
- A choice brings files or folders, each with `source`, `destination` (without one: the same as `source`) and `priority`; it can set flags that later steps and conditional files ask for.
- The file is UTF-8 or UTF-16, with or without a mark at its start, and may declare the wrong one: the reader there then tries UTF-16, UTF-8 and Latin-1.

What it gives over the names of folders: which choices exclude each other, which one is needed ("Required" in Beautiful Cities), a name and a sentence for each.
Proposal for the first slice: read names, sentences and "exactly one / at most one" onto the parts that `folder.rs` finds already, matched by `source`. A choice whose
`destination` is not the data's root, or that depends on flags, is named as left out. No wizard. An installer that cannot be read leaves everything as it is today.
Reuse: `quick-xml` is in `Cargo.lock` already through other crates; check its licence line and features first. The player answers with the switches of the row's parts.

**Limits:** guided installers (`fomod`) are not run: their folders are offered as parts when they look like data. Two content files in one part that exclude each other are both offered; nothing says that only one may be on.
