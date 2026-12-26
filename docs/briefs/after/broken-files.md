# broken-files: handoff

**For the owner:** nothing to switch on. A damaged model, texture, video or level from a mod gives an error instead of a crash
or a full memory. glTF is read more strictly: empty lists of points or keys and ranges past the end of the file are refused, no
longer skipped.

`sf_damage` (dev-dependency only) makes seeded damaged copies and runs a reader over them; a failure prints
`SF_DAMAGE=<seed>:<case>`, which brings that one file back. Each covered crate has `src/tests_damage.rs` with a `long_run`.

**Covered, slice 1:** `sf_save` container, `sf_records` RON and TOML, `sf_mods` manifest and profile, `sf_level` parse, repeat, land and
meshes, `sf_model` glTF, `sf_anim` glTF and BVH.

**Covered, slice 2, points 1 and 2** (long runs to the end, passed):
- `sf_video` Bink. Repaired: counts of tracks and frames, picture size, rate and frame places are held against the file
  (`bink.rs` `check_header`, `next_frame`); time stamps overflowed (`lib.rs` `frame_time_us`); a 16x16 block outside its plane
  ended the decode thread, so the decoder is vendored for that one check (`superfargoth/vendor/README.md`).
- `sf_texture` cap and rewrap, KTX2 and DDS; `sf_texture_bevy` `read_for_stream`. Repaired: sizes, level counts and block sizes from the file
  that overflowed or were reserved unseen (`level_cap.rs`, `ktx2_out.rs`, `rewrap.rs`, `check_descriptor`).

**The way of a mod's file** (slice 2): Bink `mw_exterior_bevy/src/intro.rs:204`, `menu_backdrop.rs:143`, `sf_video_bevy/src/lib.rs:533`; KTX2 and DDS
`sf_texture_bevy/src/lib.rs` `load`, `mw_bake/src/cook.rs:540`, `:564`, `:598`, `mw_bake/src/textures.rs:97`. Slice 4: `mw_fx_bevy/src/human.rs:45`.

**Covered, slice 3** (points 3, 4 and most of 5):
- `sf_mods` archives (`archive.rs`, zip and 7z): no crash, no large memory, nothing written outside the folder; nothing to repair. A mod
  folder with an empty, cut, too deeply nested or non-text record file: the load names each one and loads the rest.
- `sf_level` `scatter`: `per_ha` over 10,000 (a tree on each square metre) is refused; before, a mod could ask for any number.
- `sf_fx` effects. Repaired: a flipbook of absurd columns or rows is refused (256 each way at most, `def.rs` `MAX_FRAMES`); its frame
  count overflowed when the picture was cut up (`sf_fx_bevy/src/levels.rs:51`).
- `sf_worldgen` world recipe, geology, cover, materials, bridges, species. Repaired: `nan` and `inf` passed the checks of all but the
  species file (`recipe.rs` `numbers_toml`); a world of absurd size overflowed its count of samples (`world/recipe.rs` `dims`).

**Covered, slice 4** (`sf_human/src/tests_damage.rs`; each copy is read, then used: a person made, dressed, drawn, put on a skeleton):
the cooked model, its fitted sliders, the files for looks (`human.ron`), parts, joints and wardrobe, the records of measures, sliders, ready people, races, and face marks.
Repaired: a wardrobe could ask for billions of `rounds` or `lifts` and never end (256 each at most, `fit/wardrobe.rs`); `inf` and `NaN` passed
in a garment's colour, in the distances of `hands_together`, in a race's skin (`numbers.rs`), in a model's picture places and twist shares (`model.rs` `check`).

**Covered, slice 5, ONLY ON `claude/after-broken-files`** (after the last cut; merges clean): the bake's own readers of pictures
(`mw_bake/src/textures/tests_damage.rs`): uncompressed and palette DDS, KTX2, TGA, BMP, PNG. No crash found. Repaired: a small TGA, BMP or
PNG that claims a size it cannot hold is refused before memory is taken for it (`textures.rs` `believable_size`; before, up to 512 MB each).

**Not begun, in this order:**
1. `sf_model`'s 64 MB (three files used 25 MB, reason unknown); the long run of `sf_records` to its end; the table above for slice 1.
2. `sf_worldgen`: the baked files of a world (`layers.rs`, `water.rs`, `dem.rs`, `guide.rs` and others) are not tested.
3. The converter of `sf_human` (`convert/`) and its solvers for old bodies and heads: tools, never run in the game.
Then the other readers of `mw_*` and the other Bevy loaders.

**Read, not repaired:** a video that fails while it plays is named by its entity, not its file (`sf_video_bevy/src/lib.rs:404`, `:437`);
the intro logs the path the line before.

**This box:** the tests of `sf_texture` and `sf_texture_bevy` do not link without the C++ library (`intel_tex_2`):
`cargo rustc -p sf_texture --lib --profile test -- -C link-arg=-lstdc++`, then start the program in `target/debug/deps`.

**Tested, slice 4 (25 December, 19:00 Bangkok, Linux):** clippy of `sf_human` with all targets; all its tests; the long runs of its readers to
their end (3,000 to 20,000 copies each) and those of `sf_human_bevy`. Earlier slices: their crates' tests and clippy; BG-399 fails on Linux, known.
`cargo hakari` and `cargo deny` are not on this box: slice 4 adds only `sf_damage` as a dev-dependency, both crates are in hakari's `final-excludes`.
CI never ran on this branch; no real mod archive and no real `.sfhuman` was tried.

**Tested, slice 5 (20:25 Bangkok, Linux):** `mw_bake`'s `textures::` tests (17), its long run (50,000 copies of each of 8 files), clippy of `mw_bake`.
With `claude/after` of 19:34 (87c4a500f) merged in, all tests of `mw_boot_bevy` (98), `sf_net_bevy` (7) and `sf_sample` `it` (194) are green.
`mw_exterior_bevy` on the same state: 582 of 584 green (the walking people only after `git lfs pull` of their clips); red: the two of
`come_back_tests` for `mw/talked`, whose repair came into `claude/after` afterwards (not run here again). The whole of `claude/after` as it is now was not built here.

MERGED: `claude/after-broken-files` (slices 1 to 4). Not merged: slice 5.
