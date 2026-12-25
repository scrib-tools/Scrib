# What real mods need from us (laptop, 25 December 2026, 16:50)

Read from the files of the ten test mods (`C:\scrib-mods`, 17 of 18 files unpacked) and from the 485 pages of
modding-openmw.com/lists/expanded-vanilla/. Code read on `trial/ui2` (contains `claude/after` up to ce55cca3a).
**The game was not run with any mod.** Row by row: `sorted.tsv` (step, group, section, name, Nexus number, files, needs OAAB, why).

458 mods: 329 should load, 18 load in part, 77 do nothing, 10 ours but off, 24 ours and on.

## Already works, do not build
- Numbered folders: `mw_mods/src/folder.rs` `parts` (9e88ad4fe). Its rule, ported to `parts.py`, on the 16 unpacked downloads:
  none refused. MOP 6 parts, Tamriel Rebuilt 3, Tamriel Data 2, Graphic Herbalism 2, its patches 23, BTB 1.
- MWSE, MGE XE, `.omwscripts`, `.omwaddon` are named as "Not used" (folder.rs `OTHERS`, `OTHER_FILES`).
- Moved references outdoors are applied (`mw_world/src/source.rs:180-189`); indoors ignored by design.
- Record kinds: none in these plugins that we do not read.

## What breaks, most mods first
| Mods | What | Why | Where |
|---|---|---|---|
| 79 name `.omwscripts` | OpenMW Lua | parked by the owner: only say so | folder.rs `OTHER_FILES` |
| 25 name `.omwaddon` (7 have nothing else) | content file not loaded | only esm, esp accepted. OpenMW's own format: check its header and record versions against our reader before accepting it, I did not open one | folder.rs `usable` |
| 11 | music by place | tracks play by mood only (`base/records/music.ron`) | steps 126-136 |
| 10 candidates | choices in folders inside folders | `parts` looks for data one level down; a plain folder that only holds numbered ones ("02 Options\NN ...", "Patches\NN ...") is dropped and nothing is said. Beautiful Cities has 42 such paths. Some of the 10 may come from the list site's own unpacking, not the mod | folder.rs `parts`, `found` |
| 5 | sheathed weapons on the body | a put-away weapon is hidden | `mw_actors/src/held.rs` |
| 4 | models with states | `NiSwitchNode` shows its active child only, nothing switches it: picked plants, lit windows; container lids never play | `mw_nif/src/lib.rs` `visit` |

Confirmed 17:35 in the real files (`C:\scrib-mods\11-49231`, `12-49042`, unpacked, readers run): Beautiful Cities 3.3.0 has 51 folders inside `02 Options`,
`04 Project Atlas and GiTD Patches` and the like. It and OAAB_Data ship a `fomod` folder, the installer's own list of the choices; folder.rs skips it (`BESIDE`).
One of the dropped ones is called "02 Options\03 Weather Mechanics for (OpenMW) - Required". `parts.py` on its main file: 3 choices (00, 01, 06), five folders left out.
Its Patches file: about 95 flat choices, many exclude each other or need another mod, some hold a plugin of the same name (with and without Waterworks).
`Beautiful cities of Morrowind.ESP`: 665 cells, 96 pieces of land, 224 path grids, 376 moved and 9,200 deleted references, needs Tamriel_Data.esm and OAAB_Data.esm;
1,286 script calls, 83 % known. OAAB_Data.esm: 980 calls, 69 % known. Deleted references are taken out one by one (`mw_records/src/lib.rs:8-10`).
Lit windows: 123 of the two mods' models have a `NightDaySwitch` (74 in OAAB_Data), so rank the "models with states" row higher than its 4 mods.
OAAB_Data: `00 Core\OAAB_Data.esm`, 10 more numbered folders, flat: `parts` offers those with data.

## Smaller, from the files
- A missing master must be named: Ashfall needs `OAAB_Data.esm` (109 mods of the list are tagged with it). Not checked what we say today.
- A part is chosen whole: BTB's `00 Core` holds four plugins, one a patch for Patch for Purists, one optional; Graphic Herbalism's
  `00 Correct UV Ore` holds two of which only one may be on. Not checked whether single plugins can be switched off.
- `01 Rational Names Addendum` (BTB, only MWSE) and `03 Distant Land MGE XE` (TR) are left out of the choices. `unused` may still name them: not checked.
- Model blocks we do not convert: NiFlipController (16 models in Ashfall: moving pictures stand still), NiPathController 3, NiPlanarCollider 1,
  NiCollisionSwitch 17. The last derives from NiNode in the `tes3` crate, so by reading its children stay and only its collision flag is lost.
- `NiTextureEffect` (20 models in the Graphic Herbalism patches) is ignored on purpose: "Reflection Mapped" parts look like the plain ones.
- Levelled lists: no merging found in our crates; the last mod wins.

## Script commands (for lane quests)
Counted against `interp.rs`, `askfn.rs`, `aifn.rs`, `statfn.rs`; words in script text, a few per cent either way. Known: Morrowind 95 %, BTB 99,
Patch for Purists 94, Tamriel Rebuilt 93, Doors of Oblivion 89, Tamriel Data 79 (14,089 calls), Ashfall 70, Expanded Sounds 47.
Missing, calls in TR + Tamriel Data + Doors of Oblivion: PositionCell 1113, PlaceAtMe 1019, SetPos 875, Cast 657, ClearInfoActor 625,
PlaySound3D 418, GetSoundPlaying 303, PlayGroup 280, SetDelete 230, AddToLevItem 212, RemoveFromLevItem 200, Equip 182, PlaceAtPC 182,
then Unlock / Lock / GetLocked, PlaceItemCell, GetEffect, ExplodeSpell, FadeIn / FadeOut, StopSound, GetCurrentWeather.
Tamriel Data's AddToLevItem and RemoveFromLevItem change loot lists while playing: that state has to be saved.
