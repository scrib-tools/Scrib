# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)

**Decided** (owner, 2026-12-24): option B of `docs/reviews/sheet-cloth-2026-12-24.html`; the order is `gaps.md` on `claude/orders`. Spec and slices:
`superfargoth/docs/specs/cloth.md`. Wiki: `docs/wiki/engine/cloth.md`. CI never ran on any of this. `main` was last merged at fc49efd78.

**Works (slices 1-4), off in the game (`cloth.enabled`)**
1. Shelter in the one wind field: `WindShelterVolume` on an entity. Grass meshes, particles and cloth feel it. Rain lean, blade grass, fog and cloud drift do
   not: they read the weather's mean wind.
2. `sf_cloth`: the kind-of-cloth record, the bend in the wind (shader and CPU twin), a made mesh, a flat piece of a model turned into cloth.
3. `sf_cloth_bevy`: a `Cloth` on an entity hangs one: both sides, light through it, moving shadow, motion vectors.
4. The game reads kinds from `bevyrrowind/base/records/cloth/`; the level `cloth-lab`; any scene's panel can pin the wind (speed, gusts, way).

**Try it:** `bevyrrowind scene level-cloth-lab`, Insert opens the panel (check CLO-1). Slide the wind 0 to 25 m/s, turn it, go through the cameras.

**Nobody has seen it.** Named tests, clippy and two render tests on a software driver passed; that says it draws where it should, not how it looks. All
numbers of the four kinds are guesses. No cost measured. Not run: `cargo deny`, clippy with the `dev` feature, the game on a real install.

**Next**
1. Merge `origin/main`.
2. Slice 5, the solver in `sf_cloth` with pushers (spec "The simulation", "What pushes"). Nothing of it is begun.
3. Slice 6, the near half in `sf_cloth_bevy`: slots, positions of this and last frame in a storage buffer, a weight per slot; switch and distance on the
   panel; a ball and an arrow through the banner in `cloth-lab`. Where it goes: `MeshTag` bits 16-23 are the slot (0 = none, unread now); mix in
   `cloth_common.wesl` `cloth_vertex` and `cloth_position`, last frame through `cloth_air_then`'s path; material bindings 100 and 101 are taken; `hang` writes slot 0
   again when a cloth changes; the bounds are `reach`, the solver stays inside or enlarges them.
   A panel button is a `Button` row plus `app.kit_action` (`level/wind.rs`); a thing on a path: `Carrier` / `carry` in `level/effects.rs`.
4. Slice 7, the game side: pushers on people, creatures, weapons, thrown things; a data file that names which model parts are cloth.

**Known**
- Texture holes are drawn filled. With cloth off, the host must show the model's own piece.
- With `shadow.sun.hold.movers` on, cloth in view redraws the held sun shadow each frame (`MovesInPlace`); measure it.
- The panel's Reset leaves the wind; its own button takes it back. The rain shelter map was not checked with cloth.
- A banner edge-on to a storm swings over within about 10 degrees of wind turn: steep, no jump.

**For the laptop, Morrowind:** the repository lists no exact model names, only word tokens (`interaction-adapter.md` 403: `banner`, `tapestry`, `curtain`). List the
model files whose names hold `banner`, `flag`, `tent`, `sail`, `awning`, `curtain`, and whether the cloth is its own shape.

**Machine:** `apt-get update`, then `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`; `cargo install --locked cargo-hakari`. One building agent at a time.

**Lines to add when merged.** ROADMAP:288 "Cloth: capes, banners, tents" becomes "[~] banners, flags, tents, sails: wind done, off, look open (CLO-1); touch open".
CHANGELOG: "Cloth in the wind from text files, off (`cloth.enabled`); level `level-cloth-lab`; shelter boxes calm the wind." DECISIONS: "2026-12-24 Cloth
option B: wind for all, real cloth near the player for flags and banners; bodies, blows, thrown things and arrows push; no tearing or burning now."
