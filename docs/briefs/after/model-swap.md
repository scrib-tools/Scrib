# Handoff: a mod's `.glb` takes a `.nif`'s place (`model-swap`, lane `mods`)

**To try:** make the folder below in the mods folder, switch the mod on, `bevyrrowind bake`, start the game: every placed bucket has the new
shape. The bake prints "N models replaced by a mod's" and names those that kept their own because they move. No scene, no switch: the mods page is the switch.

```
<user data>/mods/remade_props/
  mod.toml
  assets/meshes/m/misc_com_bucket_01.glb          same path and name as the .nif, only the ending differs
  assets/meshes/m/misc_com_bucket_01.png          the colour picture, named in the .glb relative to it
  assets/meshes/m/misc_com_bucket_01_n.png        normals, green down
  assets/meshes/m/misc_com_bucket_01_spec.png     red metal, green roughness, blue occlusion
```
```toml
id = "remade_props"
name = "Remade props"
version = "1.0.0"
[content]
assets = ["assets"]
[texture]
profile = "wareya-pbr"
```
Pictures may lie under `assets/textures/` too (`../../textures/...` in the `.glb`). Pictures inside the `.glb` are not read; `.gltf` with a separate `.bin` is refused.

**How it works.** Owner row, 25 December: "a mesh reference resolves through load order as textures do". `Vfs::replacements` finds the pairs (a later mod's `.nif`
wins again), `mw_bake::model_swaps` leaves out what bodies are made of, `sf_model::steps::ModelSwaps` lets every mesh step read the `.glb` under the `.nif`'s
name. So cells, far field and saves name the model as before. One list for the warning and the swap: `mw_vfs::MODERN_ALTERNATES`.
- Size, axes, origin: metres, Y up, the original's pivot (x, z, -y). Ours is 0.0142875 m a unit; the remake's 1/70 is 0.01 % smaller.
- Collision, lamps, doors and furniture places come from the `.nif`. An item without a collision node of its own gets a body fitted to the new shape.
- Animated, skinned and morphing models, particles and switches keep the `.nif`. So do body parts, armour and creatures.
- The `.glb`'s pictures now go through the texture bake with their companions, also when a record names a `.glb` directly.

**Limits.** Without a bake the old shape shows. A `.glb` that does not parse: the bake names it and the `.nif` is drawn. A name with no `.nif` is no swap: the record must name the `.glb`.

**Tested** (25 December, on the merge with `claude/after`): clippy of `sf_vfs`, `sf_model`, `mw_vfs`, `mw_mods`, `mw_bake`, `mw_boot_bevy`; all tests of `mw_vfs`,
`mw_mods`, `mw_bake`, except `the_climb_and_use_slots_cook_from_the_bundled_pack` (its clip pack is a Git LFS file this machine lacks); of `sf_vfs` and
`sf_model` the named ones. **Not tested:** real models, the real game, CI.
**Repaired on the way:** 17 tests of `mw_mods` were red in `claude/after`, and the game would have refused `human_faces.ron`: its record kind was not registered (lane `climb`'s row).

## For the laptop
Put `m/misc_com_bucket_01`, `f/furn_de_table_02`, `f/furn_de_bookshelf_02` from `D:/Gamedev/scrib-remake/out/meshes` in as above and bake. Does the bake say
"3 models replaced"? Do they stand where the old ones stood, right side up, with their pictures, and do things on the table lie on it?

## Next (lane `mods`)
`mod-install`, `mod-order`, `mod-check`, the list of ten mods: not begun. Each needs research, the page for the owner and the spec first (`COMMON.md` 12).
Facts already found: `MwAdapter::folder_mods` (`mw_mods/src/folder.rs`) takes the folder, its `Data Files` or its one folder as the root; `ModList::add_mods`
copies a folder in; no archive reader (zip, 7z, rar) is in the workspace.

