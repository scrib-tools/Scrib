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

**Which readers a mod's file reaches** (slice 2; slice 1's are not traced yet):

| Reader | Way |
|---|---|
| Bink | `mw_exterior_bevy/src/intro.rs:204` and `menu_backdrop.rs:143` (VFS), `sf_video_bevy/src/lib.rs:533` |
| KTX2 cap | `sf_texture_bevy/src/lib.rs` `load`, plugin at `mw_exterior_bevy/src/exterior.rs:484`; `mw_bake/src/cook.rs:564` |
| DDS, KTX2 blocks | `mw_bake/src/cook.rs:540`, `:598` (rewrap), `mw_bake/src/textures.rs:97` (decode) |

**Covered, slice 3** (points 3, 4 and most of 5):
- `sf_mods` archives (`archive.rs`, zip and 7z): no crash, no large memory, nothing written outside the folder; nothing to repair. A mod
  folder with an empty, cut, too deeply nested or non-text record file: the load names each one and loads the rest.
- `sf_level` `scatter`: `per_ha` over 10,000 (a tree on each square metre) is refused; before, a mod could ask for any number.
- `sf_fx` effects. Repaired: a flipbook of absurd columns or rows is refused (256 each way at most, `def.rs` `MAX_FRAMES`); its frame
  count overflowed when the picture was cut up (`sf_fx_bevy/src/levels.rs:51`).
- `sf_worldgen` world recipe, geology, cover, materials, bridges, species. Repaired: `nan` and `inf` passed the checks of all but the
  species file (`recipe.rs` `numbers_toml`); a world of absurd size overflowed its count of samples (`world/recipe.rs` `dims`).

**Not begun, in this order:**
1. `sf_human`: `tests.rs:142` already cuts and flips the cooked file; `sf_damage` is not in its manifest and its text files
   (`parts.rs`, `look.rs`, `fit/wardrobe.rs`, `races`, `faces`) are not tested.
2. `sf_model`'s 64 MB (three files used 25 MB, reason unknown); the long run of `sf_records` to its end; the table above for slice 1.
3. `sf_worldgen`: the baked files of a world (`layers.rs`, `water.rs`, `dem.rs`, `guide.rs` and others) are not tested.
4. After any new change of a manifest, `cargo hakari` and `cargo deny` again: slice 3 changed none.
Then `mw_*` (first `mw_bake/src/textures.rs` `decode_dds`, `decode_ktx2`: the uncompressed ones) and the other Bevy loaders.

**Read, not repaired:** a video that fails while it plays is named by its entity, not its file (`sf_video_bevy/src/lib.rs:404`, `:437`);
the intro logs the path the line before.

**This box:** the tests of `sf_texture` and `sf_texture_bevy` do not link without the C++ library (`intel_tex_2`):
`cargo rustc -p sf_texture --lib --profile test -- -C link-arg=-lstdc++`, then start the program in `target/debug/deps`.

**Tested, slice 3 (25 December, 17:50 Bangkok, Linux):** clippy of `sf_mods`, `sf_level`, `sf_fx`, `sf_worldgen` with all targets; all their
tests except the measurements. One fails, BG-399 (`field_stones_without_a_prior_are_todays`, Linux only, known, `main` too). The long runs
of slice 3's readers passed to their end (20,000 to 50,000 copies each).
No `mw_*` crate was changed or run. CI never ran; no real mod archive was tried.

MERGED: `claude/after-broken-files` (slices 1 to 3).
