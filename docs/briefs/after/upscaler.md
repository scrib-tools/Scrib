# Upscaler for every graphics card: state (branch `claude/after-upscaler`, after version 1)

**In `claude/after` since 25 December, 11:25 Bangkok**; what ran on the merge: `moves.md`. Next for this lane: `claude/after-parkour` (designed, a draft, nothing built).

**For the owner:** scene `level-upscale`, panel with Insert: "Upscaler" on fsr. Are fences, wires and leaves calm, and does the runner leave no trail behind the fence?

Lane: people. Row `upscaler` of `NEXT.md`. Spec: `superfargoth/docs/specs/upscaler.md`, section "Work"; as built: just below its table.
Holds `main` 238dcb31e (batch 18). **CI never ran.**

**Works (U1 to U5):** FSR 3.1.4 as WGSL (`sf_upscale`), on a camera (`sf_upscale_bevy`), and as a setting: `render.upscaler` = `dlss` (default, the game as
before), `auto` (DLSS, else FSR), `fsr`. **Try:** `bash bevyrrowind/tools/owner_launch.sh scene level-upscale`, Insert: Upscaler, Quality, FSR sharpens; the first
line of the panel says what really runs. In the game: console `render.upscaler fsr` with `render.upscaling quality`.

**Nobody has seen it**, and it never ran on a real graphics card or on DirectX 12. No milliseconds measured.

**Checked:** all tests of `sf_sky_bevy` (170), the upscaler tests of `sf_sky`, the level's test, the preset, kit, console A/B, tunables and render settings
tests of `mw_exterior_bevy`, `mw_devtools_bevy`, `mw_environment_bevy`; clippy of those five crates; hakari, the three census checks, wiki references.
**Not:** a build with `--features dlss`, `cargo deny` advisories, the whole workspace, the level opened in a running game (its trees and runner are
Morrowind's). Merges without conflict into `main` 238dcb31e and `claude/ui` fd8925491.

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
