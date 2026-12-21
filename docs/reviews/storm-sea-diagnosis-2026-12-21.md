# Why the sea stays small at 30 m/s (BG-325, BG-351), 2026-12-21

Read-only diagnosis on `fix/swash-port`. Numbers come from a Python copy of our formulas (spectrum, FFT bands, `sea_at`, shader weights),
not from the running game or the Rust/WGSL code. Paths: `W` = `superfargoth/crates/sf_water_bevy/src`, `S` = `.../sf_shore/src`.

## Verdict

The wind reaches the spectrum (owner's log: 30.0 m/s, 50 km, expected Hs 3.85 m) and no preset scales the height (Medium: 128 grid,
3 cascades, `W/lib.rs:316-333`). Four separate causes:

1. **No whitecaps: three gates in series, each enough alone** (section 3).
2. **The drawn sea is flat past ~450 m**, so from the beach no wave ever stands above the horizon.
3. **The 50 km fetch makes a short, moderate sea**: 3.85 m at 30 m/s, against 500-550 km defaults in two open-source ocean tools.
4. **The surf is capped by depth, by design**: the 2.2 m rim allows Hs 1.50 m from about 11 m/s up, so 12 and 30 m/s look alike there.

## 1. Height budget, swash-lab (Hs, m)

Eye at x 7 (camera "surf"), square pinned (rim at x -33); with the square following the eye the distances shift.

| | 12 m/s | 30 m/s |
|---|---|---|
| Spectrum, all bands (peak period, length) | 1.71 (5.3 s, 43 m) | 3.85 (7.1 s, 79 m) |
| Swell cascades 0-1, what the FFT and rim take | 1.69 | 3.84 |
| Same spectrum limited by an 11.2 m bed (TMA) | 1.53 | 2.88 |
| At the rim, before / after the 0.68 h cap | 1.72 / 1.50 | 4.43 / 1.50 |
| Drawn at 20 m (in the solver, ~1.3 m deep) | <= ~0.9 (depth limit, not simulated) | <= ~0.9 |
| Drawn at 60 m | 1.60 | 1.71 |
| Drawn at 100 m | 1.11 | 2.60 |
| Drawn at 200 / 300 m | 1.32 / 1.39 | 3.41 / 3.61 |
| Drawn at 400 / 450 / 500 m | 0.87 / 0.34 / 0.02 | 2.25 / 0.89 / **0.04** |

Lost in code:
- **Far:** `displacement_weight` (`W/shaders/water_common.wesl:702-705`) fades each cascade at 10-16 times its *shortest* wave.
  Cascade 0 holds 32-256 m waves, so the 79 m peak is gone at 320-512 m although 8 m clipmap cells still carry it (~10 per wave).
  Cause: the displacement texture has no mips (`water_material.wesl:923`), so short waves cannot be dropped alone.
- **100-150 m:** the linear crossfade between two independent seas (`water_common.wesl:437-441, 607-611`): about -30 %.
- **Near:** depth-limited breaking (`S/swell.rs`, `shore.swell.breaking`). This is physics; the level is shallow.

There but not reading: at 200-300 m the height is ~3.5 m, but Hs over peak wavelength is only 0.040 at 12 and 0.049 at 30 m/s, so the
storm is a scaled-up breeze. Rms slope is 0.18, crests are never sharp, and nothing is white. That this is what the owner sees is inference.

## 2. Fetch

Yes, it caps the storm. Hs / peak length at 30 m/s: 50 km 3.85 m / 79 m; 200 km 8.3 / 200; 550 km 14.6 / 393. The game's thunderstorm
(16 m/s on the sea-state curve) gives 2.21 m.
- Physics: a fully developed sea is H = 0.21 U²/g (Stewart 16.4, geo.libretexts.org; U at 19.5 m): 3.1 m at 12, 19 m at 30 m/s (using our
  10 m wind). JONSWAP itself never stops growing with fetch (same page): at 200 km and 12 m/s it gives 3.70 m, above that 3.1 m, so a
  long fetch needs a fully-developed cap.
- Crest (master 03cad683): `_fetch = 500000`, `_chop = 1.6` (`OceanWaveSpectrum.cs:31,64`).
- GodotOceanWaves (local clone): `fetch_length` 550 km (`wave_cascade_parameters.gd:20`), same alpha and peak formulas as ours.
- No source was read for Sea of Thieves, AC IV or RDR2; the 2026-11-17 doc's claims about them stay unverified.

Limits: our largest tile is 256 m. 100 km fits (5.65 m, 2026-11-17 table; ~125 m waves). At 200 km only ~1.3 peak waves fit a tile, and at
550 km half the height is cut (7.6 of 14.6 m). A longer fetch needs a larger first cascade.

## 3. Why no whitecaps

1. **Threshold never reached.** Foam needs a Jacobian under 0.35 (`W/lib.rs:494`, `water_fft.wesl:189-190`), tested on **each cascade
   alone**. Over 30 random 128² fields at 30 m/s, 50 km, choppiness 0.8 (`sf_water/src/spectrum.rs`), the lowest value was 0.71 / 0.64 / 0.60
   for cascades 0 / 1 / 2: 0 % of the sea. At 550 km it is still 0 %, so more height alone brings no foam.
   Summed over cascades: area under 0.5 is 0.006 % (chop 0.8), 0.10 % (1.0), 0.89 % (1.3).
   Crest takes the determinant of the displacement in its combined animated-waves texture, coverage 0.55 (`UpdateFoam.compute:87-102`,
   `SimSettingsFoam.cs:36`). GodotOceanWaves tests per cascade too, but at 0.5 / 0.5 / 0.25.
   Threshold, gain and decay are hardcoded in `WaterLook::from_optics` (breaks the tunables rule).
2. **Removed around the square.** Whitecap foam is multiplied by the FFT swell's share, which is 0 at the rim and only complete 150 m out
   (`water_material.wesl:924`; carried foam: `water_foam_field.wesl:94-102`). `sea_at`, which replaces it, makes no foam: the waves breaking at
   the depth limit outside the square stay green.
3. **Not drawn.** The scene sets `water.foam.style=swash` (`scenes.ron:1395`). That branch sets foam to 0 and returns nothing outside the
   square (`water_material.wesl:1161, 1191-1193, 463-465`); the wiki says so ("draws nothing until F2").

Spray at the crests does not exist in our water; nothing switches it off.

## 4. BG-351: a measuring error, not the solver

The test measures 12 s (`sea_drive_tests.rs`), under two peak waves at 30 m/s, with 12 fixed phases. The **input** `sea_at` at that row in that
window is already 1.09 m at 30 and 1.68 m at 12 m/s (GPU solver: 1.06 and 1.63). Over 20 minutes it is 1.59 and 1.60. At 30 m/s, 12 s windows
range from 0.87 to 2.26 m (5-95 %). A 1-D shallow-water model over 300 s gives 1.65 and 1.66. Close BG-351 by fixing the test.
What is real: both winds share the 1.63 m cap of that beach (1.50 m on swash-lab).

## 5. Fix, in commit-sized slices

First on a new synthetic open-sea level (bed 60 m or deeper, no shore square, eye 3 m and 12 m, wind slider). swash-lab stays as it is: its
depths are Swash's contract, and 11 m of water cannot hold a storm.

| # | Slice (engine unless said) | Owner sees | Headless proof | Risk |
|---|---|---|---|---|
| 1 | Open-sea level (data). Fold test on the summed cascades; threshold, gain, decay, choppiness become tunables, threshold set from the fold statistics to a published whitecap cover | White crests that grow with wind | CPU twin: ~0 % at 5 m/s, monotone, near the law at 10-20 m/s; GPU = CPU | Too much chop makes loops; small FFT cost |
| 2 | Foam outside the square falls back to the normal foam look (F2), blended by the window's own weight | Whitecaps on swash-lab and coast-lab too | Shader twin: outside, style `swash` = `cut` | Seam at the square's edge |
| 3 | Displacement mips, sampled at vertex spacing; the fade follows what the mesh carries | Waves on the horizon | Hs drawn at 500 m within 10 % of the spectrum; no vertex aliasing | Mip cost each frame; velocity and waterline must share it |
| 4 | Fully-developed cap in the spectrum, larger first cascade; then a longer default fetch. The game's fetch and storm curve are Morrowind adapter data | A real storm sea | Hs <= 0.21 U²/g; realised Hs within 5 % per wind | Small-grid detail, CPU twin, boats; calm seas grow too |
| 5 | Power-preserving crossfade, and foam where `sea_at` breaks at the depth limit | No dip; a white outer surf line | Hs along a line has no dip over 10 %; foam only where capped | Foam seam at the rim |
| 6 | BG-351 test: several phase sets, 5 minutes | Nothing | Hs(30) = Hs(12) within 10 % at the cap | Test time |

Whitecap law: W = 3.84e-6 U^3.41 (Monahan and O'Muircheartaigh 1980, read in search results only): 1.8 % at 12 m/s. 30 m/s (42 %) is outside
its data: cap it.

Try today without code: `water.sea_fetch_m` 100000 in the console, camera "sea" or further out (expected Hs 5.65 m). It will still have no foam.

## Not verified

GPU output of any number here; how many steps the mesh really needs per wave; cost in ms; the solver's own height at 20 m; whether slice 1
alone passes the owner's look.
