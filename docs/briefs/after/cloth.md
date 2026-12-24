# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)

**Decided** (owner, 2026-12-24): option B of `docs/reviews/sheet-cloth-2026-12-24.html`; the order is `gaps.md` on `claude/orders`. Spec and slices:
`superfargoth/docs/specs/cloth.md`. Wiki: `docs/wiki/engine/cloth.md`. CI never ran on this.

**Works (slices 1-7a), off in the game (`cloth.enabled`)**
1. All cloth follows the one wind, shelter included: kinds from `bevyrrowind/base/records/cloth/`, light through it, moving shadow.
2. Near the camera up to six flags and banners swing by themselves (`cloth.touch`, distance, blend). Tents and sails only follow the wind.
3. `ClothPusher` on an entity, or a way in the list `ClothPushes`, pushes them: thick things shove, thin fast ones drag what they fly through.
4. Level `cloth-lab`: its file's `movers` (ball, arrow, walker) are sent from the panel.
5. In any running game (`sf_cloth_push_bevy`, engine): people, creatures, blows, arrows, bolts and loose things push. Switches `cloth.push.*`.

**Try it:** `bevyrrowind scene level-cloth-lab`, Insert opens the panel (check CLO-1). Slide the wind 0 to 25 m/s, turn it; camera "banner", then "Send through the
cloth"; walk up to the flag and away.

**Nobody has seen it.** Named tests and clippy passed; shaders and motion vectors ran on a software driver. All numbers of the kinds are guesses. No cost in the
game measured. Not run: `cargo deny`, clippy with the `dev` feature, a real install.

**Half built: 7b-1, in `sf_cloth` only** (tests, clippy): the record `sf.cloth.parts` and `sheets()`. No game file, nothing hangs in the world yet.

**Next: 7b-2, a thin crate `sf_cloth_world_bevy`** (read in the code, not run):
- *Which placement:* `LodChain` (`sf_world_bevy/src/lod_live.rs`) needs its placement id and model, set in `StaticSpawner`, and readers for them, template, parent, local, layers. Same id = same placement
  after `apply_lod_screen` swaps the chain.
- *Statics in the scene:* `Streaming` needs a list of a near group's covered, not promoted placements. Ask on `CellLoaded`, on a switch on, on a rule change; send `PromoteToEntity` only once the model's cloth is ready.
- *Geometry:* own asset and loader over `baked_path(mesh_step, model, mesh_ext)`, materials of every level and level 0's vertices. Template parts are in the order of a level's submeshes (`build_template`).
- *Hang:* `Cloth` with a piece as child of the chain's parent at its `local` (the mesh stays in the model's space); layers; `VisibilityRange` from 0 to the last level's end, again on `Changed<LodPart>`. `hang.rs`
  `seed` should use the sheet's corner, or flags on one pole move in step.
- *Hide:* `Visibility::Hidden` on the model's own cloth parts after `ClothSystems::Hang`, only if all its cloths are `Hung::drawn()`. A marker on those parts whose removal takes the cloth down.
- *Take down and ask anew* on: switch, rules, kinds, `BendSettings`. Parked worldspaces: queries need `Allow<Disabled>`, and a child put there wakes them.
- *Then:* tunable for `smallest`, catalogue, hakari, SYSTEMS.md, rules in `bevyrrowind/base/records/cloth/` (`mw_fx_bevy/src/cloth_tests.rs` expects a kind in each file there). Textures the repository
  knows: `tx_banner_temple_04`. Precombine members cannot be promoted; uncooked (animated) models have no parts.

**Known**
- Near and far differ in how far the end sways (table in the spec); `cloth.sim.flutter` is on the panel.
- A strong gust can lift the banner over the walker's head.
- Texture holes are drawn filled. With cloth off, the host must show the model's own piece.
- With `shadow.sun.hold.movers` on, cloth in view redraws the held sun shadow each frame; measure it. The rain shelter map was not checked with cloth.

**For the laptop, Morrowind:** list the model files whose names hold `banner`, `tapestry`, `curtain`, `flag`, `tent`, `sail`, `awning`, their materials and textures, whether the cloth is its
own material, and whether `mesh.cook` skips them as animated.

**Machine:** `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers` (the last runs the ignored render tests); `cargo install --locked cargo-hakari`.

**Lines to add when merged.** ROADMAP "Cloth: capes, banners, tents" becomes "[~] banners, flags, tents, sails: wind and touch built, off, look open (CLO-1); in the game open".
CHANGELOG: "Cloth in the wind from text files, real cloth near the player, off (`cloth.enabled`); level `level-cloth-lab`; shelter boxes calm the wind."
DECISIONS: "2026-12-24 Cloth option B: wind for all, real cloth near the player for flags and banners; bodies, blows, thrown things and arrows push; no tearing or burning now."
