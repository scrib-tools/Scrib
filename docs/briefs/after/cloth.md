# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)

**Decided** (owner, 2026-12-24): option B of `docs/reviews/sheet-cloth-2026-12-24.html`; the order is `gaps.md` on `claude/orders`. Spec and slices:
`superfargoth/docs/specs/cloth.md`. Wiki: `docs/wiki/engine/cloth.md`. CI never ran on any of this. `main` was last merged on 2026-12-24, 12:45 UTC.

**Works (slices 1-6b), off in the game (`cloth.enabled`)**
1. All cloth follows the one wind, shelter included: kinds from `bevyrrowind/base/records/cloth/`, light through it, moving shadow.
2. Near the camera up to six flags and banners swing by themselves (`cloth.touch`, distance, blend). Tents and sails only follow the wind.
3. `ClothPusher` on an entity, or a way in the list `ClothPushes`, pushes them: thick things shove, thin fast ones drag what they fly through.
4. Level `cloth-lab`: its file's `movers` (ball, arrow, walker) are sent from the panel; the player's body pushes too.

**Try it:** `bevyrrowind scene level-cloth-lab`, Insert opens the panel (check CLO-1). Slide the wind 0 to 25 m/s, turn it; camera "banner", then "Send through the
cloth"; walk up to the flag and away.

**Nobody has seen it.** Named tests and clippy passed; shaders and motion vectors ran on a software driver. All numbers of the kinds are guesses. No cost in the
game measured. Not run: `cargo deny`, clippy with the `dev` feature, a real install, the real player's body in the level.

**Next: slice 7, the game side.** Nothing of it is begun. Found while looking:
- *People and creatures:* `BodyProxies` (`superfargoth/crates/sf_physics_bevy/src/proxies.rs`) has every character's posed capsules in the world, each frame. Feed those near
  a swinging cloth into `ClothPushes`; then `bodies_push` in `mw_exterior_bevy/src/level/cloth.rs` goes.
- *Thrown things, arrows:* they are no entities but rows of `Projectiles` (`superfargoth/crates/sf_combat_bevy/src/projectile.rs`), moved in the fixed step. Give interpolated
  places: a whole step's way told in one short frame looks too fast and pushes too hard. The last piece, up to where it struck, is in `ProjectileEnded`.
- *Blows:* where the blade of a swing is in the world was not looked up yet.
- *Which model parts are cloth:* a record file (words of the id, as `breakables.ron` has them), `fit_mesh`, hiding the model's own piece. Not looked up: how
  statics are drawn in the game now, and so where a piece can be taken out.
- Nothing of it may run while no cloth swings (`NearCloths::count()`).

**Known**
- Near and far differ in how far the end sways: a flag at 1.5 m/s is nearly dead near; a banner across 12 m/s flaps more near (0.5 against 0.05 m). A calm flag
  hangs 0.18 m from the far one. `cloth.sim.flutter` is on the panel. The table is in the spec.
- A strong gust can lift the banner over the walker's head.
- Texture holes are drawn filled. With cloth off, the host must show the model's own piece.
- With `shadow.sun.hold.movers` on, cloth in view redraws the held sun shadow each frame; measure it. The rain shelter map was not checked with cloth.

**For the laptop, Morrowind:** the repository lists no exact model names, only word tokens (`interaction-adapter.md` 403: `banner`, `tapestry`, `curtain`). List the
model files whose names hold `banner`, `flag`, `tent`, `sail`, `awning`, `curtain`, and whether the cloth is its own shape.

**Machine:** `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers` (the last runs the ignored render tests); `cargo install --locked cargo-hakari`.

**Lines to add when merged.** ROADMAP "Cloth: capes, banners, tents" becomes "[~] banners, flags, tents, sails: wind and touch built, off, look open (CLO-1); in the game open".
CHANGELOG: "Cloth in the wind from text files, real cloth near the player, off (`cloth.enabled`); level `level-cloth-lab`; shelter boxes calm the wind."
DECISIONS: "2026-12-24 Cloth option B: wind for all, real cloth near the player for flags and banners; bodies, blows, thrown things and arrows push; no tearing or burning now."
