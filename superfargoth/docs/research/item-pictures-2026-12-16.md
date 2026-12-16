# Item pictures (P1): research, 2026-12-16

Bevy 0.20.1 (Cargo.lock:486). Paths are in the repo; the Bevy source is `~/.cargo/registry/src/*/bevy-0.20.1` or our `superfargoth/vendor/`.

## Findings

**1. Our repo today**
- The icon is a VFS image string only: `inventory_ui.rs:246-260` (`icon_path` gives `sf_ui_content://icons/<stem>.dds`). `carry.rs:513-518` resolves it with `RichImages::resolve` and inserts an `ImageNode`. Cells and tabs do the same (`carry.rs:476-481`).
- `RichImages` (`sf_ui_bevy/src/text_measure.rs:136-148`) has `insert(source, handle)`: a rendered picture can be registered under its own source string with no UI change.
- A model becomes a scene as `WorldAssetRoot(asset_server.load(model))` (`mw_exterior_bevy/src/exterior.rs:934-940`); `prepare` (`:1050-1058`) preloads `WorldAsset`. Item records give the mesh path: `mw_bake/src/body.rs:148-170`. The path is game-side; the framework only needs `WorldAsset` + a model id.
- Off-screen render to an image exists, but only in GPU tests: `Image::new_target_texture` + `RenderTarget::Image` (`sf_sky_bevy/src/sun_view_gpu_tests.rs:69-75`, `sf_atmos_bevy/src/far_weather_gpu_tests.rs:32-37`). `RenderLayers` per worldspace: `sf_world_bevy/src/stream.rs:1936`, `spawn.rs:255` (`SubtreeLayers`).
- Readback exists in production code: `sf_surface_bevy/src/probe.rs:6-28,225` uses `ReadbackOnce::texture` + `ReadbackComplete` (1-3 frames later; needs `TextureUsages::COPY_SRC`). Also `Screenshot::image(handle)` (`vendor/bevy_render/src/view/window/screenshot.rs:107`). No icon, LOD or impostor baking renders off screen today (grep of `RenderTarget::Image`: only tests and vendor).
- Disk cache: `sf_bake` is a content-addressed store (`sf_bake/src/lib.rs:1-20`): product = (step, subject) keyed by the hash of its inputs (`Input::File`, `Record`, `Product`); a changed winning model file changes the hash, so a mod invalidates it. Steps run in a rayon bake, so a GPU step does not fit; whether the runtime can add products to a manifest is unconfirmed (`store.rs:78-160` has `put/get`).

**2. Bevy 0.20 (official example `examples/3d/render_to_texture.rs:31-78`)**
- Target: `Image::new_target_texture(w, h, Rgba8UnormSrgb, None)` + `RenderTarget::Image(handle.into())` on a `Camera3d`, `Camera { order: -1, clear_color: ... }`. Transparent background: clear colour `Color::NONE` (the example uses `WHITE`; transparency is my inference, test it).
- Isolation: the example's own comments (`:62-63`) say lights only reach meshes on a shared `RenderLayers`. Use a spare layer for model, camera and the one or two lights.
- `AmbientLight` is a camera component driven by the sky (`sf_sky_bevy/src/lib.rs:287-295,999`), `Exposure` is owned by `sf_sky_bevy/src/exposure.rs:1-31` (`#[require(Exposure)]`, optional `AutoExposure`).
- Disturbance for a small camera: spawn it without `SkyCamera` (no sky-driven ambient, no atmosphere or auto-exposure metering), with its own fixed `Exposure`, `Msaa::Off`, no GI or deferred or prepass components. Unconfirmed: whether our vendored `bevy_pbr` (`precache.rs`) or GI plugins act on any `Camera3d`; check on first run.
- Ready: a cell picture must not be empty. No official signal exists. Use: `WorldAsset` and dependencies loaded, scene spawned, then the same arrival test as the reveal gate (`docs/wiki/engine/pipeline-warmup.md`: `RevealGate`, `waiting_pipelines()`, `Precache::status`, `sf_world_bevy/src/precache.rs:182`), then 2 extra frames, then `ReadbackOnce`. The third-party `bevy-sensor` docs also note warm-up frames are needed (search result, docs.rs bevy-sensor render.rs).

**3. Others**
- Valheim modding Jotunn `RenderManager`: renders a GameObject to a sprite with a rotation preset (e.g. isometric), writes it to an image file cache tied to the mod version, "a few milliseconds" each (github.com/Valheim-Modding/Jotunn, `tutorials/renderqueue.md`). Camera, light and framing are not described; licence not stated there.
- A Morrowind/OpenMW Nexus mod shows a live 3D preview of the focused inventory item (nexusmods.com/morrowind/mods/47806; page not readable here, 403). No OpenMW core feature found.
- No Skyrim SKSE plugin that renders icons was found. Skyrim I4 and Diablo IV are cited only in our spec (`inventory.md:147-150`): unconfirmed by me.
- No Bevy crate for icon thumbnails found. `bevy-sensor` is headless rendering for sensing, not UI icons; licence and Bevy version not read: do not adopt. Our own code is a small camera plus the example above.
- Framing by bounds, view angle per type, rim light for dark items: no source read. Treat as design choices to verify with the owner's eye.

**4. Cost (my estimates, not measured)**
- RGBA8 at 84 px: 28 KB each, 2,500 items = 70 MB; at 120 px: 57.6 KB, 144 MB; with the 120 px cell only for the bigger setting. BC7 or mips would cut this to a quarter. Focus size 256 px: 262 KB each; all 2,500 = 655 MB, so render the focus size only on demand, keep an LRU of ~32.
- Disk: PNG of a 120 px icon is probably 10-30 KB (guess): ~25-75 MB total. Cache the cell size on disk; the focus size is cheap (one frame) and need not be cached, or cached on demand.
- An atlas saves nothing in memory; it saves bind groups only. UI batches by texture, so ~60 visible cells are 60 batches (unmeasured). Start with one image per item.

## Recommended design

Generic: the framework names no game. Content adapter supplies `item id -> model asset path` (already a record field).

1. **`sf_ui_screens` item (framework, Bevy-free part):** `inv.icon_rule` rows resolve an item (category, keyword, model match, order) to a `Picture` = `Icon(path)` | `Model(path, view preset)` + colour + marker. Rust owns the matcher; rows are a file (patchable, `sf_mods`). The `ItemInfo.icon: Option<String>` stays a source string (`sf_item_picture://<key>`), so `carry.rs` changes only to pass the size.
2. **Icon wins only if large enough:** rule field `min_px` (default = cell size); a 32 px icon fails, so the model render is used; if no model, the icon enlarged (fallback, as today).
3. **New crate `sf_item_picture_bevy`** (thin plugin; logic Bevy-free in `sf_ui_inventory` or a `sf_item_picture` crate):
   - `PictureQueue`: requests from the visible grid window (focused item first), `pictures_per_frame` = 1 (tunable, `Guess`), only while the Carry view is open.
   - Studio: one camera on spare layer, `RenderTarget::Image`, clear `Color::NONE`, fixed `Exposure`, no `SkyCamera`, `Msaa::Off`; one key light + one fill + one rim (rim for dark items), all on that layer; framing from the scene's merged AABB (fit sphere, fixed view angle from the rule's `view` preset: tilt and yaw per category row, file).
   - Steps per picture: load `WorldAsset`, spawn on the layer, wait ready (above), 2 frames, `ReadbackOnce` into bytes, despawn, store, `RichImages::insert(source, handle)`.
   - Sizes: `cell` (from UI scale, 84 at 1080p, rounded up to the next 16) and `focus` 256 (tunables, both rendered by the same code).
4. **Disk cache:** folder `<cache>/item_pictures/<digest>.png`; digest = hash(model file fingerprint from the VFS winner, rule row, view preset, size, studio version constant). A mod changing the model or the rule gives a new digest; old files are swept by the existing `Store::gc` pattern or a count cap. Read before render: on a hit no GPU work.
5. **When:** lazily, when the item first shows in the grid (no bake step: needs a window and GPU). Optional later: an opt-in warm-up on idle. Never at the frame cost of more than one render per frame.
6. **Data rows:** `inv.icon_rule` (match, picture, colour, order, `min_px`, `view`), `inv.picture_view` (tilt, yaw, fov, margin, light set per category). Tunables declared in the crate catalog and wired (CONTRIBUTING).
7. **Tests:** headless: rule matching and cache digest change with the model fingerprint; queue order and per-frame cap; override changes the behaviour. GPU test with `new_target_texture` (pattern in `sun_view_gpu_tests.rs`): picture is not fully transparent (log-line sanity only, no visual verdict). Visual check scene to the owner (`visual-checks/inventory.md`).

**Traps:** (a) empty picture if captured before pipelines compile; (b) our sky/exposure/GI systems targeting any `Camera3d`; (c) item models carrying lights, particles, animated nodes, or `SubtreeRange`/LOD ranges that cull the mesh from the studio view (the world spawner adds them; do not use it); (d) sRGB vs linear format on readback; (e) many models share one picture (dedupe by model, not item); (f) `ReadbackOnce` bytes may have padded rows (`probe.rs:9-12`); (g) readback is async: do not despawn the model before the event.

**Trap (b) checked in the code (2026-12-16): a second `Camera3d` does disturb the game, also when inactive.**
- `camera.single()` fails with two: `mw_assets/src/billboard.rs:19`, `mw_assets/src/particles.rs:733`, `mw_actors_bevy/src/actor_fx.rs:192`.
- The first one found wins, in no fixed order: `mw_actors_bevy/src/held.rs:366`, `mw_walkers_bevy/src/physics.rs:895`.
- Only while active: lowest `order` wins in `sf_precip_bevy/src/occlusion.rs:283`; an extra viewer in `sf_sky_bevy/src/lamp_cache.rs:904`; maybe
  the focus in `sf_world_bevy/src/reveal.rs:482`. Already safe: `sf_sky_bevy/src/shadow_budget.rs:568` (window targets only).
- So step 1 of P1: one way to name the player's view (look for an existing marker first), these queries use it, a test with two cameras.
  Not checked: render-world systems that run per view.

## Unknown until it runs
- Whether our vendored render and GI plugins touch an extra camera, and the real cost per picture.
- Whether NIF items have usable bounds when loaded as `WorldAsset` (equipment with parts, lights, no-mesh items such as gold).
- The look: angle, light and rim per item type (owner decides).
- Whether the runtime may write the `sf_bake` manifest (otherwise the own folder in step 4).
- UI batching cost of 60 separate images versus an atlas.
