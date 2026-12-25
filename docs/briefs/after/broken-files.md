# broken-files: handoff

Slice 1, first part. `sf_damage` (dev-dependency only) makes seeded damaged copies and runs a reader over them; a failure prints
`SF_DAMAGE=<seed>:<case>`, which brings that one file back. `sf_gltf` checks a glTF file before the `gltf` crate reads it.

**Covered:** `sf_save` container (also a damaged table of contents under a right hash), `sf_records` RON and TOML, `sf_mods` manifest and
profile, `sf_level` parse, repeat, land and meshes, `sf_model` glTF, `sf_anim` glTF and BVH. Each has `src/tests_damage.rs` with a `long_run`.

**Not begun:** `sf_mods/src/load.rs` (a mod folder with one broken file), `sf_texture` (`rewrap.rs`, `level_cap.rs`), `sf_fx`, `sf_human`,
`sf_video`, `sf_worldgen`; their manifests already name `sf_damage`. Then `mw_*` and the Bevy loaders.

**Read in the code, not yet tested or repaired:**
- `sf_video/src/bink.rs` `open`: `parse_header` of the decoder reserves room for the header's track count (up to 2^32) unread; `max_frame_size`
  is only held against the header's own file size; up to 32768 x 32768 pixels. Wants a check against the real file length in front.
- `sf_texture/src/level_cap.rs` `plan`, `meta_end`: sums of 64-bit offsets from the file without a check (overflow).
- `sf_level` `scatter`: `per_ha` has no upper limit; the host plants the trees.
