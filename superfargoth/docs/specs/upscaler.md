# Vendor-neutral temporal upscaler

Status: **U1 to U5 built** (2026-12-25; `sf_upscale`, `sf_upscale_bevy`, the setting `render.upscaler`), run on a software Vulkan device only; off in the game.
Next: the owner's look at `scene level-upscale` (UP-1), then U6.
Spec of 2026-12-23, ROADMAP 1.24. Choices marked
"(decided by the agents, owner to confirm)" are open.

**Agent summary.** FSR 3.1.4 runs under our exact stack (Bevy 0.20.1, wgpu 30.0.2) as WGSL compute, with no vendor library. Take
the shaders and host code of `sp-fidelity` (MIT) and the Vulkan/DX12-corrected wgpu backend from `bevy_framegen` (MIT). Write our own
thin Bevy node beside DLSS's. Do not take `bevy_framegen` whole: it rewrites Bevy's extracted views, which our vendored patches
already handle. Fallback: `wgpu-ffx` (AMD's own shaders as SPIR-V). FSR 4 and XeSS are closed DLLs: later, as plugins like `sf_dlss`.

## Goal

Every GPU gets a temporal upscaler with DLSS's quality steps (67, 58, 50, 33 % per axis, `sf_sky/src/lib.rs` `UpscaleQuality`).
Today a machine without DLSS falls back to Bevy's TAA at **native** resolution (`sf_sky_bevy/src/upscale.rs:1-7`), so it shades
2.25 times the pixels of Quality. DLSS stays first on RTX.

Not in scope: frame generation, the ray-traced path (DLSS Ray Reconstruction also denoises; FSR 3.1 does not replace it).

## What we run on

- wgpu, wgpu-hal, naga 30.0.2 (`Cargo.lock`); only `wgpu-core` is patched, own, for bind group walks (`vendor/README.md:57`).
- Our `bevy_render` asks for every feature and limit the adapter has under the `Functionality` priority, and enables experimental
  features (`vendor/bevy_render/src/renderer/mod.rs:380-390`, `:415`). A feature the GPU has is therefore on; no device change needed.
- Backends: Bevy's default is all of them, or `WGPU_BACKEND` (`vendor/bevy_render/src/settings.rs:74-86`). Bevy's DLSS is Vulkan only
  (`vendor/bevy_anti_alias/src/dlss/mod.rs:5`).

## Reuse check

Versions read from each `Cargo.toml`; commits in Sources.

| Candidate | State, target | Shaders and route into wgpu | Backends | Licence | Verdict |
|---|---|---|---|---|---|
| **sp-fidelity** + `-wgpu` 0.3.8 | 2026-12-16, active, one author, "produced entirely using AI coding agents"; **wgpu 30.0.1** | FSR 2 and **3.1.4** as WGSL, through naga | wgpu's; "DX12/Vulkan conformance is not yet established", measured on Metal | MIT | **Take: shaders and host.** Its backend is untested on our APIs |
| **bevy_framegen** 0.1.2 | 2026-12-14, one month old; **Bevy 0.20, wgpu 30** | sp-fidelity `=0.3.3` with its own corrected backend (`src/fsr/backend.rs:1-6`: naga compiled parts to nothing or to invalid code on Vulkan) | Vulkan, DX12. README: software Vulkan in CI, by hand an RX 7900 XT on Vulkan and DX12 (vkd3d-proton) | MIT | **Take: the backend file.** Not the plugin: `src/main_pass.rs:1-14` swaps `ExtractedView`/`ExtractedCamera` during the main pass |
| **wgpu-ffx** 0.1.0 | trunk 2026-09-21; **wgpu 29**, a bot branch for 31, none for 30; "early / experimental" | AMD's GLSL to SPIR-V by glslc, checked in; passthrough or naga (`wgpu-ffx/src/pass.rs:28-43`) | CI installs Mesa and WARP | MIT | **Fallback.** Needs a wgpu 30 port; no reactive generation, FP32 only |
| feathrise_fsr3 0.2.0 | 2026-11-08; Bevy `=0.20.1`, wgpu `=30.0.1` | wraps `wgpu-ffx` | says "Vulkan" | MIT/Apache | Reference for that port; source not studied |
| AMD FSR SDK 2.4 (**FSR 4**) | 2026-10-28 | signed DLLs, `amd_fidelityfx_upscaler_{dx12,vk}.dll`; needs raw handles (wgpu-hal) | DX12, Vulkan; Windows | binary only, no reverse engineering (`docs/license.md`) | **Later, as a plugin.** "requires ... the signed binary distribution" (`super-resolution-ml.md:50`) |
| fsr-sdk 0.3.0 | 2026-10-29, SDK 2.3 | DLL loader | DX12 only | **MPL-2.0** | No: DX12 only, and needs a `deny.toml` exception |
| Intel **XeSS** | 2026-09-09 | `libxess.dll`; cross-vendor path needs SM 6.4 (guide `:107`), Vulkan 1.1 (`:131`) | DX11, DX12, Vulkan | Intel Simplified, binary only; headers MIT | Later, as a plugin, if Arc owners ask |
| Arm **ASR** | 2025-06-23 | HLSL/GLSL, C++ host, derived from FSR **2.2.2**, "mobile-optimized" | Vulkan sample backend | MIT | No: older algorithm, no wgpu port found |
| fsr (Embark) 0.1.11 | 2024-04-07 | FSR 2 C++ bindings | Vulkan, DX12 | MIT | No: unmaintained, C++ build |
| bevy_metalfx 0.5.0 | 2026-10-19, Bevy 0.20, wgpu 30 | Apple framework | Metal only | MIT/Apache | Park: our CI has no Mac build |
| Bevy TAA | in tree | WESL | all | MIT/Apache | Stays the native-resolution choice; it does not upscale |

Bevy has no FSR of its own: request #5232 is open, the FSR 2.2 PR #12768 is closed (titles and states read, not the threads).

**Licence.** MIT is on `deny.toml`'s allow list and compatible with GPL-3.0-or-later. No vendor binary is linked, so
`LICENSE-EXCEPTION.md` is not needed for FSR 3.1. Its scope already names FidelityFX and XeSS runtimes, but ported GPL code is not
covered by it, so an FSR 4 or XeSS DLL must stay in a separate package, like `plugins/sf_dlss`. Vendored files need a
`THIRD_PARTY_NOTICES.md` entry that keeps AMD's and both authors' notices.

**wgpu features FSR 3.1 asks for** (`sp-fidelity-wgpu/README.md` "Features"): `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`,
`TEXTURE_ATOMIC`, `TEXTURE_FORMAT_16BIT_NORM`, `FLOAT32_FILTERABLE`; `SUBGROUP` and `SHADER_F16` optional in sp-fidelity.
bevy_framegen requires `SUBGROUP` too (`src/fsr/mod.rs:32-40`). Six storage textures per stage (WebGPU's default is 4). A device that
lacks one keeps TAA. Forced wave64 is not available (sp-fidelity `README.md`), so AMD's wave64 variants are not used.

## Industry comparison

- **Vendor upscaler first, neutral one behind it.** The Death Stranding 2 PC port offers DLSS, FSR 3.1, XeSS and its own Pico
  (our `docs/research/look-cyberpunk-decima-2026-12-07.md:157`, third-party source). UE5 and Frostbite ship DLSS beside
  TSR or FSR (`specs/sky-lighting.md`, Upscaling). Same shape here: DLSS, then FSR, then TAA.
- **AMD itself keeps two tiers:** FSR 4 as signed binaries, FSR 3.1 as the analytical version. The open tier is the only one that can
  live inside a GPL executable.
- **Masks are standard, we have none.** FSR takes reactive and transparency-and-composition masks; DLSS takes a bias mask. Already
  our gap R3 (`specs/industry-audit.md:396`, `specs/weather.md` open question 9).

## Inputs

FSR column: `sp-fidelity/src/fsr3upscaler/mod.rs` (`FfxFsr3UpscalerDispatchDescription`) and AMD's `super-resolution-upscaler.md`.
Ours: `vendor/bevy_anti_alias/src/dlss/` unless stated.

| Input | FSR 3.1 needs | We have | Gap |
|---|---|---|---|
| Colour | linear HDR before tonemapping, render size | `view_target.source`, `node.rs:78`, in `EarlyPostProcess` (`mod.rs:200`) | none |
| Output | storage texture, output size | `view_target.destination`; `STORAGE_BINDING` added in `prepare.rs:73` | our node adds the same usage |
| Render size | corner of a full-size texture | `MainPassResolutionOverride`, inserted by `prepare.rs:121` | **we must insert it**; DLSS's SDK picks the size today |
| Depth | one float, inverted, infinite far | `Depth32Float` (`bevy_core_pipeline/src/core_3d/mod.rs:5`), prepass | none; pass near, `f32::MAX` far and vertical FOV from the projection (**DLSS never asked for these**) |
| Motion vectors | current to previous, in pixels after scaling | `Rg16Float` (`prepass/mod.rs:60`); written as (current − previous) × (0.5, −0.5) (`prepass.wesl:197`); DLSS scale **−render size** (`node.rs:87`) | none: bevy_framegen uses the same −render size (`src/camera.rs:43`) |
| Jitter | pixels, in −0.5..0.5 | `TemporalJitter`, projected with (2, −2) / size after AMD's own diagram (`bevy_render/src/camera.rs:799-801`); DLSS gets the **negated** offset (`node.rs:85`) | sequence and phase count come from FSR's helpers. **Sign to prove by test** |
| Exposure | 1×1 texture or auto; pre-exposure | `ViewExposureTexture`, `camera.exposure` (`node.rs:62-74`) | bevy_framegen fixes auto exposure and pre-exposure 1.0 (`src/fsr/upscaler.rs:82-86`, `:173`): **we pass ours**, same opt-in rule as DLSS |
| Reactive, transparency masks | optional R8, render size | none; `bias: None // TODO` (`node.rs:82`) | **missing** for DLSS too: rain, particles, scrolling water may smear |
| Mip bias | log2(render / output) − 1 (AMD doc `:290`) | `MipBias`; DLSS sets its own (`prepare.rs:113`) | we set it |
| Reset | bool | `TemporalHistory.reset` (`upscale.rs:43`), used by doors and the exterior | wire it |
| Frame time | ms | Bevy `Time` | extract it |
| View scale | view units to metres | none passed | a value on the component, 1.0 by default |

Our passes already read `MainPassResolutionOverride` (water, clouds, night sky, sky motion, SSAO, contact shadows: `vendor/README.md` rows
14, 21, 25), so FSR inherits the work done for DLSS. A pass that only worked under DLSS by chance will show here.

## Recommendation

(decided by the agents, owner to confirm)

1. **FSR 3.1.4, in WGSL, inside the game.** Vendor two MIT parts: sp-fidelity's FSR 3 host and shaders, and bevy_framegen's `fsr/backend.rs`.
   Start from the pair its author reports running on AMD hardware, sp-fidelity **0.3.3** with that backend. Move to 0.3.8 as its own step: it fixes
   viewport-border and luma-history bugs and cuts GPU time by about 64 % on Metal (its README), but changes the shaders the backend's
   corrections are written against.
2. **Our own Bevy part:** a component, a prepare system and a node beside DLSS's, in the same sets. Not in vendored Bevy, and no
   rewriting of Bevy's extracted views. Its crate: a new thin `sf_upscale_bevy`, so `sf_sky_bevy` gains a dependency, not 3 000 lines.
3. **Setting:** `Upscaling::Dlss(q)` becomes "temporal upscaler at quality q" plus which one: `auto`, `dlss`, `fsr`. `auto` = DLSS where
   supported, else FSR, else TAA. Old saved values still parse.
4. **Off in the game** until the owner passed look and cost, then `auto` by default.

**Cost, unmeasured on our hardware.** Known: Apple M5, 1280x720 to 1920x1080, 1.69 ms at 0.3.8, 4.73 before (sp-fidelity
`CONFORMANCE.md` "FSR3 upscaler performance"). DLSS costs 2.07 ms at 1440p on the reference laptop (`specs/frame-budget.md:66`); that line
is FSR's budget too. AMD states 134 MB working set at 1440p Quality, for its own DX12 build.

**If it fails.** Broken or slow WGSL through naga: port `wgpu-ffx` to wgpu 30 (effort not estimated) and use its SPIR-V by
passthrough on Vulkan. If that fails too: AMD's Vulkan DLL behind the `sf_dlss` ABI pattern, on Windows only. TAA stays in every case.

## Work

One commit each. "Headless" means a software Vulkan adapter or no GPU at all; the software adapter must first prove it has the features above.

| # | Slice | Test headless | Needs a graphics card |
|---|---|---|---|
| U1 | Vendor host, shaders and backend at 0.3.3; notices, `deny.toml` check, hakari | every FSR 3 shader variant we use compiles through naga 30 | pipelines build on NVIDIA and AMD, no validation error |
| U2 | Pure function: quality and output size to render size, mip bias, phase count, jitter | exact values against AMD's tables (`super-resolution-upscaler.md:65-71`, `:271-277`, `:297-303`) | no |
| U3 | Component, prepare, node, `MainPassResolutionOverride`, reset, exposure | app test: component in, override and usages set; component out, camera restored (as `upscale.rs` tests do for TAA). A still jittered pattern converges on the software adapter; a flipped jitter sign fails | log lines on both APIs |
| U4 | Setting, `auto` choice, support resource, `UpscalingSetting` live switch, preset conditions | each support combination resolves as listed; old names parse | no |
| U5 | Synthetic test level: thin lines, moving object, foliage, particles, with a panel toggle DLSS / FSR / TAA | level loads, scene lint | **owner's look** |
| U6 | Cost: console `ab` on the upscaler tunable, 1440p Quality and Performance | no | reference laptop; an AMD card before we claim AMD support |
| U7 | sp-fidelity 0.3.8 shaders | U1 and U3 tests again | A/B of cost and look |
| U8 | Reactive mask written by precipitation and particles, given to FSR and DLSS (closes R3) | mask is non-zero where a particle draws | owner's look |

U5 must come right after U3 and U4: the owner looks before U6 to U8.

**As built, U1 and U2** (`superfargoth/crates/sf_upscale`, knows wgpu, not Bevy; decided by the agents, owner to confirm):
- `sp-fidelity` is a plain dependency, pinned `=0.3.3`, not vendored: it has no dependencies of its own and we change nothing in it.
  Ours is only the backend (`src/backend.rs`, frame generation cut out). Its two shader corrections are exact text matches;
  `workarounds_fit_the_shaders` fails when another version no longer matches.
- `FsrUpscaler` is `Send` through one `unsafe impl` (risk 3), so the crate has its own lint table: `unsafe_code` is denied there, not forbidden.
- Exposure is a choice at build time (`ExposureSource`): FSR's own estimate, or our 1x1 texture with the pre-exposure of each frame.
- `record` always gives the encoder back; a failed frame is an error, not a panic. Building compiles the pipelines: off the frame.
- llvmpipe has every feature FSR asks for, so U3's picture tests can run there too. Numbers: `docs/ledger/sky-weather.md`.

**As built, U3** (`superfargoth/crates/sf_upscale_bevy`; `FsrUpscaling` on a camera with `Msaa::Off`; decided by the agents, owner to confirm):
- Until the pipelines are compiled, and for 12 steady frames after a new size, the camera renders at full resolution, without jitter.
- `FsrSupport::available()` is false without the graphics features and from the first failure on: U4 falls back to TAA by it.
- Jitter: Bevy's `TemporalJitter.offset` moves the picture the other way, so FSR gets the negated offset, as DLSS does. Proven by a rendered
  test that fails with the sign turned; the same for the motion vectors.
- The mip bias is written every frame: camera extraction overwrites the render world's `MipBias` with the camera's own each frame.
- A view that does not fill its target (split screen) is not upscaled.

**As built, U4** (`sf_sky` `Upscaling`, `Upscaler`, `sf_sky_bevy/src/upscale.rs`; decided by the agents, owner to confirm):
- Two settings: `render.upscaling` keeps its values (off, taa, a quality), `render.upscaler` says who serves a quality: `dlss` (default), `auto` (DLSS,
  else FSR), `fsr`. What cannot run becomes TAA, also when FSR fails while it runs. Old saved values parse as before.
- `Upscaling::Dlss(q)` stays the name of a request, so nothing that asks changes; `Upscaling::Fsr(q)` is only ever what runs (`ActiveUpscaling`).
- `auto` as a *quality* picks by the size of the output, as DLSS does (native, 1.5, 2 or 3).
- `render.fsr.sharpness` is 0 until somebody has looked (a guess). The ray-traced path never uses FSR: it does not denoise.
- **When `auto` becomes the default:** in `bevyrrowind/base/records/graphics_presets.ron` the levels medium, high and ultra of `sg.post.no_dlss` go, and
  `default_upscaling` (`mw_environment_bevy/src/render.rs`) says the same: until then a build without DLSS asks for `taa` there and never reaches FSR.

**As built, U5:** `level-upscale` (`bevyrrowind/base/levels/upscale-lab.ron` + `.kit.ron`), check UP-1. The panel's first line says what really runs.

## Risks

1. **AI-written, single-author code, at both levels.** Conformance is recorded on Metal only; bevy_framegen's checks on AMD were one card,
   by hand. We would own about 2 600 lines of backend (`src/fsr/backend.rs`).
2. **naga.** The Vulkan corrections rewrite shaders around faults its author found in naga. A Bevy upgrade means re-checking all of them.
3. **Threads.** The backend is `Rc<RefCell<..>>` (`backend.rs:284`), so not `Send`. It needs a non-send resource or a port to `Arc<Mutex>`; the
   first pins our node to one thread.
4. **Transparents without motion vectors** smear until U8. FSR reads the same incomplete vectors as DLSS.
5. **Compile graph.** Stock `sp-fidelity-wgpu` turns on wgpu's `gles` and `webgpu` (`Cargo.toml:17`), and bevy_framegen depends on the `bevy`
   umbrella crate. Vendoring the files avoids both; `tools/bevy_variants.sh` must still show one Bevy.
6. **No AMD or Intel card in our tests.** The owner's reference machine is an NVIDIA laptop, where FSR runs but proves nothing about others.

## Sources

Opened in this run; crates also unpacked from crates.io.

- sp-fidelity 0.3.8, `github.com/stevepryde/sp-fidelity` @ `1414329d679fe4abd2778735b74d0ca4d5e0b1cc`
- bevy_framegen 0.1.2, crates.io package (its forge was unreachable, so no history or issues read)
- wgpu-ffx, `github.com/cwfitzgerald/wgpu-ffx` @ `6fe7064064b396b30df97341c2ca957ca1b00884`; wgpu 31 branch @ `72a34ca9ac039b5daa7f44ba2c0f92b9db386cc3`
- FSR SDK 2.4.0, `github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK` @ `7539ae8b6568ad29ed78a753404351daf3b5cca7`
- XeSS, `github.com/intel/xess` @ `de0fb9c1c510661c571164e1418ceca8101dab69` (`doc/xess_sr_developer_guide_english.md`, `LICENSE.txt`)
- Arm ASR, `github.com/arm/accuracy-super-resolution-generic-library` @ `0501f490bd9946a2e1806b5363d7ab8a9a6a5e0a`
- fsr, `github.com/EmbarkStudios/fsr-rs` @ `2ec24b8abae1d6013d444cd472fa9712c584a21b`
- Manifests and README heads only: feathrise_fsr3 0.2.0 @ `7f6679f1d3b1b35e82cac35583431d20fa132f9e`, fsr-sdk 0.3.0 @
  `bcb069f524b59993587a3f445c65be41f135e76c`, bevy_metalfx 0.5.0 @ `3b8e0da4ac6aff55797dade902d48b8e3061d074`
- Ours: repo @ `03d3285d1b1862cfb315b04ab81da15e9eb8a42a`
