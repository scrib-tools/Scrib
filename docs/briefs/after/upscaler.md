# Upscaler for every graphics card: state (branch `claude/after-upscaler`, after version 1)

Lane: people. Row `upscaler` of `NEXT.md`. Spec: `superfargoth/docs/specs/upscaler.md`, section "Work"; as built: just below its table.
Holds `main` 238dcb31e (batch 18). **CI never ran.**

**Works (U1 to U5):** FSR 3.1.4 as WGSL (`sf_upscale`), on a camera (`sf_upscale_bevy`), and as a setting: `render.upscaler` = `dlss` (default, the game as
before), `auto` (DLSS, else FSR), `fsr`. **Try:** `bash bevyrrowind/tools/owner_launch.sh scene level-upscale`, Insert: Upscaler, Quality, FSR sharpens; the first
line of the panel says what really runs. In the game: console `render.upscaler fsr` with `render.upscaling quality`.

**Nobody has seen it**, and it never ran on a real graphics card or on DirectX 12. No milliseconds measured.

**Checked:** all tests of `sf_sky_bevy` (170), the upscaler tests of `sf_sky`, hakari, the three census checks, wiki references.
**Not yet:** the level's test (`mw_exterior_bevy` `upscale_lab`) and clippy were still compiling when this was written; `cargo deny` advisories; the whole workspace.

**Next:** the owner's look (UP-1). Then U6, the cost: console `ab render.upscaler dlss,fsr` at 1440p. Only then `auto` as the default, with the two edits the
spec names under "As built, U4". Not needed for the look: U7 (newer shaders), U8 (a mask for particles and rain; without it they may smear, with DLSS too).
An options row for the player ("Upscaler") waits for the interface pass (`options.ron` belongs to lane life).

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; `CARGO_INCREMENTAL=0`, debug info off.
hakari: `cargo install --locked cargo-hakari --root /tmp/tools`.

**Lines to add when merged**
- ROADMAP 1.24: U1 to U5 built, waits for UP-1.
- CHANGELOG: FSR 3.1 on every graphics card: `render.upscaler` (`dlss`, `auto`, `fsr`; default as before), scene `level-upscale`.
- `docs/bugs.md`: DLSS's mip bias holds for one frame only (read in the code, not measured): `prepare_dlss` sets it when the context is made, `extract_cameras`
  (`vendor/bevy_render/src/camera.rs:674`) writes the camera's own -1 over it on every later frame. Quality should have about -1.58: textures are softer than meant. Changes look and cost.
