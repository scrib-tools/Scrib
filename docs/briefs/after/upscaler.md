# Upscaler for every graphics card: state (branch `claude/after-upscaler`, after version 1)

Lane: people. Row `upscaler` of `NEXT.md`. Spec: `superfargoth/docs/specs/upscaler.md`, section "Work"; as built: just below its table.
Holds `main` 238dcb31e (batch 18). **CI never ran.** 

**Works (U1, U2, U3):** `sf_upscale`: FSR 3.1.4 as WGSL on wgpu. `sf_upscale_bevy`: the component `FsrUpscaling` renders a camera smaller and upscales it.
Nobody can see it: no setting adds the component and no game loads the plugin.
Try: `bash bevyrrowind/tools/cargo_turn.sh test -p sf_upscale_bevy -- --include-ignored --nocapture` (3 tests, 6 s once built; llvmpipe will do).

**Checked:** those tests (both signs turned by hand: a test fails each time), clippy of the new crate, hakari (nothing to change), both tunables checks.
Not run again after the merge of `main`: the tests of `sf_upscale`. **Never:** `cargo deny` advisories, DirectX 12, a real card, the whole workspace,
`ExposureSource::Given` on a camera (no test has an adapted exposure), a window that changes its size (only the wait before a rebuild is tested).

**Next, U4:** the setting. `sf_sky/src/lib.rs` `Upscaling`, `sf_sky_bevy/src/upscale.rs`: `auto` = DLSS, FSR where `FsrSupport::available()`, TAA; old saved values still parse; off in the
game. `FsrUpscaling::new(ratio, sharpness)`: the ratio from `UpscaleQuality` (1.5, 1.7, 2, 3), the sharpness a new tunable; `TemporalHistory.reset` into `reset`. The camera's old
MSAA comes back by `UpscaleSnapshot`, as for TAA. The timer is `fsr_upscaling`: add it to `sf_sky_bevy/src/quality.rs:206` `.cost`. Then U5 (test level, owner's look).

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; `CARGO_INCREMENTAL=0`, debug info off.
hakari: `cargo install --locked cargo-hakari --root /tmp/tools`.

**Lines to add when merged**
- ROADMAP 1.24: U1, U2 and U3 built, U4 next.
- CHANGELOG: FSR 3.1 runs in the engine on wgpu alone (`sf_upscale`) and on a camera (`sf_upscale_bevy`), not yet a setting.
- `docs/bugs.md`: DLSS's mip bias holds for one frame only (read in the code, not measured): `prepare_dlss` sets it when the context is made, `extract_cameras`
  (`vendor/bevy_render/src/camera.rs:674`) writes the camera's own -1 over it on every later frame. Quality should have about -1.58: textures are softer than meant. Changes look and cost.
