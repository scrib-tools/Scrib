# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)

**Decided** (owner, 2026-12-24): option B of `docs/reviews/sheet-cloth-2026-12-24.html`; the order is `gaps.md` on `claude/orders`. Spec and slices:
`superfargoth/docs/specs/cloth.md`. Wiki: `docs/wiki/engine/cloth.md`. CI never ran on this.

**Works (slices 1-7b), off in the game (`cloth.enabled`)**
1. All cloth follows the one wind, shelter included: kinds from `bevyrrowind/base/records/cloth/`, light through it, moving shadow.
2. Near the camera up to six flags and banners swing by themselves (`cloth.touch`, distance, blend). Tents and sails only follow the wind.
3. `ClothPusher` on an entity, or a way in the list `ClothPushes`, pushes them: thick things shove, thin fast ones drag what they fly through.
4. Level `cloth-lab`: its file's `movers` (ball, arrow, walker) are sent from the panel.
5. In any running game (`sf_cloth_push_bevy`, engine): people, creatures, blows, arrows, bolts and loose things push. Switches `cloth.push.*`.

**Try it:** `bevyrrowind scene level-cloth-lab`, Insert opens the panel (check CLO-1). Slide the wind 0 to 25 m/s, turn it; camera "banner", then "Send through the
cloth"; walk up to the flag and away.

**Nobody has seen it.** Named tests and clippy passed; shaders and motion vectors ran on a software driver. All numbers of the kinds are guesses. No cost in the
game measured. Not run: `cargo deny`, clippy with the `dev` feature, a real install.

**Slice 7b, in the world** (`sf_cloth_world_bevy`): with `cloth.enabled` on, streamed models that a rule in `bevyrrowind/base/records/cloth/parts.ron` names hang real cloth in place of their
cloth parts. Headless tests with made-up models only. The words in the rules are guesses. No test: sleeping worldspaces, an origin shift. Clippy also clean on `mw_exterior_bevy`, `mw_devtools_bevy`,
`sf_scene_bevy`, `sf_lod_bevy`, `sf_interaction_bevy`. **The row is built; next is the owner's look.** The lane goes on with `claude/after-lamps`.

**`main` with batch 18 (238dcb31e) is merged in** (2026-12-25), without a conflict. Green on it: all of `sf_cloth`, `sf_cloth_bevy`, `sf_cloth_push_bevy`, `sf_cloth_world_bevy`, `sf_wind`, `sf_wind_bevy`, `sf_level`;
`cloth`, `catalog` and `lod_live` of `mw_fx_bevy`, `mw_exterior_bevy`, `mw_devtools_bevy`, `sf_world_bevy`; clippy of the two game crates, `sf_cloth_world_bevy` and `sf_cloth_push_bevy`; the three censuses.
Left for when the interface pass is in `main` (trial merge with `claude/ui` ae91bbeca): 2 conflicts, `mw_exterior_bevy/src/exterior.rs` and `mw_fx_bevy/src/lib.rs`.

**Known**
- Near and far differ in how far the end sways (table in the spec); `cloth.sim.flutter` is on the panel.
- A strong gust can lift the banner over the walker's head.
- Texture holes are drawn filled. The first cloth on screen may lack until its pipeline is compiled.
- With `shadow.sun.hold.movers` on, cloth in view redraws the held sun shadow each frame; measure it. The rain shelter map was not checked with cloth.

**For the laptop, Morrowind:** turn cloth on near banners and read the log lines "cloth in ..."; list the model files whose names hold `banner`, `tapestry`, `curtain`, `flag`, `tent`, `sail`, `awning`, their materials and textures, whether the cloth is its
own material, and whether `mesh.cook` skips them as animated.

**Machine:** `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers` (the last runs the ignored render tests); `cargo install --locked cargo-hakari`.

**Lines to add when merged.** ROADMAP "Cloth: capes, banners, tents" becomes "[~] banners, flags, tents, sails: wind and touch built, off, look open (CLO-1); in the game open".
CHANGELOG: "Cloth in the wind from text files, real cloth near the player, off (`cloth.enabled`); level `level-cloth-lab`; shelter boxes calm the wind."
DECISIONS: "2026-12-24 Cloth option B: wind for all, real cloth near the player for flags and banners; bodies, blows, thrown things and arrows push; no tearing or burning now."
