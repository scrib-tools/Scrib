# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)

**Decided** (owner, 2026-12-24): option B of `docs/reviews/sheet-cloth-2026-12-24.html`. The order is `gaps.md` on `claude/orders`. The spec and the
slices: `superfargoth/docs/specs/cloth.md`. CI never ran on any of this.

**Done**
1. Shelter in the one wind field: `WindShelterVolume` on an entity (`sf_wind`, `sf_wind_bevy`). Grass meshes and particles feel it. Rain lean, blade grass, fog
   and cloud drift do not: they read the weather's mean wind.
2. `sf_cloth`: the kind-of-cloth record, the bend in the wind (shader and CPU twin), a made mesh.

3. `sf_cloth_bevy`: cloth drawn in the wind, off (`cloth.enabled`); a `Cloth` on an entity hangs one.

**In work:** slice 4, records, game adapter and the level `cloth-lab`.

**Next:** slice 5 the solver with pushers, 6 the near half with thrown things and an arrow in the level, 7 the game side (who pushes; which model
parts are cloth).

**Nobody has seen any of it.** Nothing was run with a graphics card. The bend's twin test passed on a software driver.

**For the laptop, Morrowind:** the repository lists no exact model names for banners, tents or sails, only word tokens (`interaction-adapter.md` 403: `banner`,
`tapestry`, `curtain`). List the model files whose names hold `banner`, `flag`, `tent`, `sail`, `awning`, `curtain`, and whether the cloth is its own shape.

**Machine:** `apt-get update`, then `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`; `cargo install --locked cargo-hakari`. One building agent at a time.

**Lines to add when merged:** CHANGELOG: "Shelter in the wind: a box that calms the weather's wind for grass meshes, particles and cloth."
