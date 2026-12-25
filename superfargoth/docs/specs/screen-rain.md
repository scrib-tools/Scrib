# Rain on the screen

Status 2026-12-25: slices 1 to 3 (rule, roof, drops, the game's host, the scene) written, never seen; state in `docs/briefs/after/screen-rain.md`. Switch `water.lens.rain.enabled` (off in the game), scene `level-screen-rain`.
Part of [water-underwater.md](water-underwater.md) "W-LENS": the drops after surfacing are built and on; this gives them a second source, the rain, and better runnels.

## Goal
In heavy rain drops land on the camera, hold, let go and run down with a trail. None under a roof, few when looking down, more when looking up or into the wind. After the rain, or under a roof, they dry off one by one.
Nothing is drawn and nothing is paid while it is dry. The interface stays clear.

## Industry comparison
Code opened on 2026-12-25, at these commits. Blocked: slideshare, 80.lv, github.io. "Heartfelt" on Shadertoy and its ports are CC BY-NC-SA: not opened, never to be used.

- **[Community Shaders `WetnessEffects.hlsli`](https://github.com/community-shaders/skyrim-community-shaders/blob/b0451bf/features/Wetness%20Effects/Shaders/WetnessEffects/WetnessEffects.hlsli)** (GPL-3.0), `GetWallRainDrop`, `GetWallRainStreakEvent`:
  rain on walls, not on the lens. A drop has a hold time, a release time and a speed by its size (small ones never run); its head loses water on the way; the trail is a thin film that drains; edges are filtered by pixel size.
- **[Lens Rain](https://github.com/Kink3d/LensRain/blob/b05fb73/Assets/LensRain/Resources/LensRain.shader)** for Unity (no licence file: ideas only): particles drawn into a picture of their own, whose slope bends the frame.
- **[RainDrop](https://github.com/smkplus/RainDrop/blob/f1c6f73/Assets/Shaders/GlassImageEffect.shader)** for Unity (MIT): the frame is read where a painted normal picture points.
- **[Renzora `rain.wesl`](https://github.com/renzora/engine/blob/b16ad20/assets/shaders/rain/rain.wesl)** (Bevy): drops and runnels as one height field, its slope bends the frame; between the drops the glass is hazy, and runnels wipe it clear. Three field reads and nine for the haze per pixel.
  Where the shader comes from is not stated: looked at for what it does, no code taken.

| | Community Shaders | Lens Rain | Renzora | Ours today (after surfacing) | Ours after this |
|---|---|---|---|---|---|
| Where | walls | camera | camera | camera | camera |
| Hold, let go, run | yes | particles | runs at once | runs at once | yes |
| Trail | draining film | no | yes | row of beads | draining film |
| Knows roof, view, wind | roof by the game | no | no | no | yes |

## Reuse check
- Bevy 0.20: `FullscreenMaterial` and the post effects have nothing for drops (checked in W-LENS). No crate was found.
- **Ours has nearly all of it:** the pass `water_lens` (`sf_water_bevy/src/lens.rs`, `shaders/water_lens.wesl`): after the upscaler, before bloom and tonemapping, so before the interface; refraction, blur, beads, running drops, drying one by one, masked at the
  waterline, skipped while dry. Rain strength: `WaterRain.intensity` (`rain.rs`), 0 indoors. No new pass, no new binding.
- Hold, release, speed by size and the draining trail: the idea is Community Shaders', the maths is our own (a closed form of the way, so the film needs no memory). No code taken, so no notice.

## Owner
2026-12-25, 11:55: "all the good ideas from renzora should be included yes" (candidate 9, the rain only). 2026-11-26, on the drops after surfacing: yes, about 4 s, running down, the same in first and third person.
2026-12-25, 15:19, on `docs/reviews/sheet-screen-rain-2026-12-25.html`: "A, B is too distracting. Only outside. Drops should fade as we aim and fight". So: drops near the picture's edges, `centre_clear` 0.75.

## Design
**How wet** (`sf_water/src/lens.rs`, Bevy-free). `LensWetness` keeps its dive part as it is and gets `rain`, moved towards a goal: up over `fill_s` (4 s), down over the drying time that exists. Both are drawn, each with its own drops; under water both are 0. Aiming or a fight empties the rain's part over `busy_fade_s` (0.6 s).

    heavy = smoothstep(from, full, intensity)                 from 0.5: a drizzle leaves the lens dry
    hit   = side_share + (1 - side_share) x max(0, dot(-rain direction, view forward))
    goal  = heavy x hit x open_sky

Rain falling straight down hits a level lens with `side_share` (0.35) and one that looks up fully; looking down fades `side_share` to 0. Wind tilts the direction, so facing into a storm is wetter than turning away. The direction is the falling rain's own (`sf_precip_bevy::velocity`).

**Under a roof.** The host tells the rain at the camera once a frame (`WaterLensSky`: how heavy, which way, open sky, busy), and `SkyCheck` says when to cast rays up
against the world's collision (a closure in a resource, as `FireShelter` is, cannot borrow the physics). Asked five times a second, only while it rains, at the camera and at four points 0.5 m around;
the share is `open_sky`, so an eave fades instead of cutting. Leaves count as open.

**What is drawn** (`water_lens.wesl`). In place of `running`: per column a hashed event with size, hold time, release and speed; small drops stay put and dry, big ones let go, follow a gently bent path and leave a film that thins. The dive keeps its own drops: the owner has passed that look, and this one is off in the game.
Refraction comes from the slope of the drop. New drops land in time slots by hash, so nothing jumps when the strength changes. Both twins (CPU and shader) share the event function.

**Keeping the view clear.** `centre_clear` (0 to 1): fewer and smaller drops towards the middle, by the column for those that run, so none crosses the middle. Drops only bend and blur what is behind them, they add no light, and there is no haze over the whole frame.

**Snow and ash** never wet the lens: only kinds that wet the ground feed `WaterRain`.

**Cost.** Goal and wetness 0: no uniform, no pass, no ray, as today. In rain one full-screen pass; not measured. Upscaling and motion blur do not see it.

**Tunables** (`water.lens.rain.*`): `enabled`, `strength` (both for the player's options once the look is passed), `from`, `full`, `side_share`, `fill_s`, `busy_fade_s`, `centre_clear`, `run_speed`, `film_s`.

## Slices
1. The rule and the seam (`sf_water`, `sf_water_bevy`), fed by the host. Tests: dry gives no uniform and asks for no ray; a roof empties the lens; looking down is drier than up; the dive's own values are unchanged.
2. The drops: hold, release, run, film. Test: at a fixed time the twin's drop moves only down and its film only thins; the shader compiles.
3. Scene `level-screen-rain`: a storm, an open yard, a porch, a tower to look down from; panel with switch, weather, cameras, strength, clear middle, speed, trails, times (no wind row yet).
4. After the page's answer: values of the chosen option, fading while aiming if wanted.
