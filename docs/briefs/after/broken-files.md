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
- `sf_texture` cap and rewrap, KTX2 and DDS. Repaired: 64-bit sums and a count of levels from the file (`level_cap.rs`), a block
  size past 64 bits (`ktx2_out.rs` `level_len`, `rewrap.rs` `read_dds`), a texel block of 256 texels, which `ktx2::Reader::new`
  panics on (`check_descriptor`). `sf_texture_bevy` `read_for_stream` reserved what the file promised, up to 2^64 bytes.

**Which readers a mod's file reaches** (slice 2; slice 1's are not traced yet):

| Reader | Way |
|---|---|
| Bink | `mw_exterior_bevy/src/intro.rs:204` and `menu_backdrop.rs:143` (VFS), `sf_video_bevy/src/lib.rs:533` |
| KTX2 cap | `sf_texture_bevy/src/lib.rs` `load`, plugin at `mw_exterior_bevy/src/exterior.rs:484`; `mw_bake/src/cook.rs:564` |
| DDS, KTX2 blocks | `mw_bake/src/cook.rs:540`, `:598` (rewrap), `mw_bake/src/textures.rs:97` (decode) |

**Not begun, in this order:**
3. New since: `sf_mods/src/archive.rs` unpacks a mod's archive (lane `mods`); damaged and boastful archives are not tested here.
   `sf_mods/src/load.rs`: a mod folder with one broken file of each kind; the load names it, the rest loads. Fixtures to copy:
   `tests_records.rs` (`Pack`, `write_mod`). `repo.rs` `add_folder` and `record_step` report per file already, untested with damage.
4. `sf_level/src/scatter.rs:96`: `per_ha` has no upper limit. Who plants: `mw_exterior_bevy/src/level/scatter.rs:32`
   (`SyntheticForest`, times the most of `DENSITY_SCALE`). The densest level in the repo is `forest-lab.ron`, 220.
5. `sf_fx`, `sf_human`, `sf_worldgen` (`src/world/*.rs` `parse_toml`): manifests name `sf_damage`, nothing uses it.
6. `sf_model`'s 64 MB (three files used 25 MB, reason unknown); long runs of `sf_records`, `sf_mods`, `sf_level` to their end;
   the table above for slice 1.
7. After any new change of a manifest, `cargo hakari` and `cargo deny` again: clean after points 1 and 2
   (2026-12-25, the vendored decoder included).
Then `mw_*` (first `mw_bake/src/textures.rs` `decode_dds`, `decode_ktx2`: the uncompressed ones) and the other Bevy loaders.

**Read, not repaired:** a video that fails while it plays is named by its entity, not its file (`sf_video_bevy/src/lib.rs:404`, `:437`);
the intro logs the path the line before.

**This box:** the tests of `sf_texture` and `sf_texture_bevy` do not link without the C++ library (`intel_tex_2`):
`cargo rustc -p sf_texture --lib --profile test -- -C link-arg=-lstdc++`, then start the program in `target/debug/deps`.

**Tested on the merge with `claude/after` of 25 December, 16:20 Bangkok:** clippy of the touched crates and their users; tests of the covered
crates, `sf_human`, `mw_bake` (191, with the real clips: `git lfs pull --include='**/UAL?_RM.glb'` works here), one merge earlier
`mw_exterior_bevy` `level` (328) and `sf_texture` (144). CI never ran; no real video or mod folder was tried.

MERGED: `claude/after-broken-files` (points 1 and 2; go on with 3 on the same branch).
