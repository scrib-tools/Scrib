# Upscaler for every graphics card: state (branch `claude/after-upscaler`, after version 1)

Lane: people. Row `upscaler` of `NEXT.md`. Spec: `superfargoth/docs/specs/upscaler.md`, section "Work"; as built: just below its table.
From `main` 01880ee3e. **CI never ran.** Merges clean with that `main` and with `ci/batch18` as far as `git merge-tree` was run before this commit.

**Works (U1, U2):** crate `sf_upscale`: FSR 3.1.4 as WGSL on wgpu, sizes, jitter, mip bias. Nobody can see it: no camera uses it, the game is unchanged.
Try: `bash bevyrrowind/tools/cargo_turn.sh test -p sf_upscale -- --include-ignored --nocapture` (10 tests, 8 s; three need a device, llvmpipe will do).

**Checked:** those tests, clippy of the crate, hakari generated, `cargo deny` licences, bans and sources. **Not:** deny's advisories (their list
cannot be fetched here), `tools/bevy_variants.sh`, DirectX 12, any real card, other crates' builds with the changed `workspace-hack`.

**Next, U3:** a new crate `sf_upscale_bevy`, beside DLSS's node:
- Camera component (quality, reset, sharpness) requiring `TemporalJitter, MipBias, DepthPrepass, MotionVectorPrepass, Hdr`, extracted as
  `superfargoth/vendor/bevy_anti_alias/src/dlss/extract.rs` does; on removal also drop `MainPassResolutionOverride`.
- Prepare, in `RenderSystems::PrepareViews` before `prepare_view_targets`: build `FsrUpscaler` on a thread, full resolution without jitter until it is
  there; then the override, jitter, mip bias, `STORAGE_BINDING` on the main texture, `TEXTURE_BINDING` on the depth. Wait about 12 steady
  frames before a rebuild on resize (`bevy_framegen` `src/camera.rs` `ResizeGate`).
- Node in `Core3dSystems::EarlyPostProcess`: copy the render-size corner of colour, depth and motion into own textures first (its
  `src/inputs.wgsl`; NaN and infinity out), then `record` with motion scale -render size.
- `ExposureSource::Given` only with `AdaptedExposureView`, as `dlss/prepare.rs` `exposure_flag`; pre-exposure = `camera.exposure`.
- Jitter sign: DLSS gets the negated `TemporalJitter.offset`. Prove FSR's by a rendered test; in `sf_upscale` it is "how far the picture moved".
- Do not take `bevy_framegen`'s `main_pass.rs`: our vendored Bevy already does that.

Then U4 (setting: `sf_sky/src/lib.rs` `Upscaling`, `sf_sky_bevy/src/upscale.rs`; `auto` = DLSS, FSR, TAA; off in the game), then U5 (test level, owner's look).
`bevy_framegen` 0.1.2 source: `https://static.crates.io/crates/bevy_framegen/bevy_framegen-0.1.2.crate`.

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; `CARGO_INCREMENTAL=0`, debug info off.
hakari: `cargo install --locked cargo-hakari --root /tmp/tools`.

**Lines to add when merged**
- ROADMAP 1.24: U1 and U2 built, U3 next.
- CHANGELOG: FSR 3.1 runs in the engine on wgpu alone (`sf_upscale`), not yet on a camera.
