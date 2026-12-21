# One sea state from the open sea into the shore square (plan steps 3 and 4), 2026-12-20

Read-only design and diagnosis by an engineer on `fix/swash-port` at 793abfa8. Code facts with path:line; Swash = `D:/Gamedev/swash`
rev 339d120. Not built. The Hs table was recomputed in Python from the formulas, not by running the Rust code.

## 1. The sea's waves run away from the shore (step 4a, BG-324)

No sign flip in the host: `toward` goes unchanged from the level (`mw_environment_bevy/src/water.rs:770-773`, `sea_parts` :892-895)
into the spectrum, which puts the energy in h0(k) along `toward` (`sf_water/src/spectrum.rs:176-183`). The flip is in the time
evolution: the field is the sum of h(k) e^{+ik.x} and h0(k) is advanced with e^{+iwt}, so each component is e^{i(k.x+wt)} and
travels toward -k, against the wind.

- GPU: `sf_water_bevy/src/shaders/water_fft.wesl:96-99` (`a = h0 e`, `b = conj(h0(-k)) conj(e)`, doc at :9).
- CPU twin: `sf_water/src/twin.rs:206-217` (and `rate = iw(a-b)`), `reference_height` :431-439 (doc :6-7).
- Swash does the opposite: `swash/src/ocean/windwaves.wgsl:180` "h0(k) exp(-i w t) + conj(h0(-k)) exp(i w t): waves run along +k".

Fix: conjugate `e` in both places, `rate = -iw(a-b)`. Test: on the twin, dh/dt and dh/dx along `toward` are negatively correlated
(a crest moves downwind). The shore trains (`water_common.wesl:520`) and the local swell (`sf_shore/src/swell.rs:226,241`,
direction from `toward`, `sf_shore/src/plan.rs:22-26`) already run shoreward: the FFT is the only part running the wrong way.

## 2. The sea is too meek at full wind (step 4b)

JONSWAP: w_p = 22 (g²/UF)^(1/3), alpha = 0.076 (U²/Fg)^0.22, gamma 3.3 (`spectrum.rs:80-87, 122-136`); fetch 50 km
(`mw_water/src/sea_state.rs:22`); deep water, amplitude 1 (`spectrum.rs:64-74`, `mw_water/src/lib.rs:192-198`); no clamp.
Hs: 12 m/s 1.71 m, 20 m/s 2.69 m, 30 m/s 3.85 m (peak 7.1 s, 79 m; discrete tiles 256 m + 64 m at n=128: 3.96 m). The logged
3.85 m (`expected_hs`, `sea_state.rs:154-164`) is what the FFT makes: 3.84 m in swell cascades 0-1, 0.35 m chop.

Where the height is lost, by size:
1. Within 150 m of the square (`LOCAL_SWELL_RAMP_M`, `water_common.wesl:425`) `shore_scales` multiplies the swell cascades by
   (1 - weight) (:607-611) and `shore_waves` fades the trains the same way (:470-472); both are replaced by `sea_at`, which runs
   on Swash's fixed 0.42 m (`sf_shore/src/tunables.rs:51`, max 1.0) and ignores the wind (`plan.rs:22-26`). Near the beach only
   the ~0.35 m chop is left, cut further by `local_chop_att` (:624-630).
2. The fade is linear on both sides (:448, :608) between two independent fields: a ~29 % dip mid-ramp.
3. Outside the ramp the swell is scaled by openness x smoothstep(0, 40 m) (`sf_water/src/shore.rs:409, 960`).
4. Where the level map covers the water, depth attenuation also cuts the swell cascades (`water_common.wesl:868-869`).

## 3. Design: the square's rim driven by our sea state

From Swash (taken unless said): the square hands over at ~2.2 m because shallow water has no dispersion (at 11 m it runs 8-69 %
too fast, `ocean-scales.md:52`): keep the rim shallow. Far amplitude a_shelf sqrt(cg(shelf)/cg(far)) (:103; our `sea_at` already
does it, `sf_water/src/local_swell.rs:121-125`). Directions refracted by Snell, k sin(theta) kept (:110). Breaking caps the highest
crests at ~0.78 h (`sea-field.md:29`), highest wave ~1.1-1.2 Hs (`ocean-scales.md` 3.3): Hs_rim <= ~0.68 h. Dropped: Swash's swell
as a setting separate from the wind (`App.ts:272-273`, `ocean-scales.md:112`); ours comes from our spectrum.

A pure function, no Bevy:
- Components: 12 from our S(w) over the band of cascades 0-1 (`Cascades::band`) at equal-energy frequencies (as
  `equal_energy_frequencies`, `swell.rs:120`); directions = stratified quantiles of the Donelan-Banner spreading
  (`spectrum.rs:154`) around `toward`, golden-ratio pairing kept; amplitude sqrt(2 m0 / 12) each; period and direction follow
  the live sea state.
- Shoaling and refraction to the rim depth: Snell, angle capped at `LIMIT` (`swell.rs:22`); amplitude
  a sqrt(cg_far/cg_rim) sqrt(cos theta_far / cos theta_rim).
- Depth-limited breaking: scale all components by min(1, 0.68 h_rim / Hs_rim). Outside the rim `sea_at` draws the envelope
  min(Ks(r) Hs, 0.68 h(r)) divided by its rim value (1 at the rim), so the rim and the draw use one function, one clock, the same
  phases: the seam stays exact. The energy cut off becomes foam carried into the rim zone.
- FFT crossfade with power-preserving weights (cos and sin of the ramp). The FFT and `sea_at` are different realisations: a
  crest cannot be followed across the 150 m ramp, but height, period and direction match.
- Time step: substeps follow sqrt(g (h + 0.9 Hs + 0.3)) (`sf_shore/src/step.rs:56-61`). 2.2 m rim, 1536 cells, 16.7 ms frame:
  today (0.42 m) 4; capped 1.5 m sea 5; 6 m rim with a 3 m sea 7; 10 m rim with a 3.85 m sea 8.

## Options (owner's call, in player terms)

- A (recommended): big waves rise and break into a surf line further out, drawn without simulation; white water rolls into the
  simulated patch where run-up, backwash and splashing stay real. ~25 % more simulation time. Nothing at the outer surf line
  reacts to objects.
- B: the patch reaches deeper water so the surf line is inside it: patch 1.4-2x wider, ~2x the steps, roughly 3-8x the cost, and
  in deep water this solver's waves come out too fast and too steep (Swash's own finding).
- C (later): Swash's full sea field over the real sea floor (waves bend round headlands, calm lees, breaking on sandbars):
  0.028 ms per iteration, 1400-4900 iterations to settle (~8 s at 0.3 ms per frame, `sea-field.md:16-20`), +18 MB
  (`sea-field.md:9`), target <= 0.5 ms per frame (`ocean-scales.md:19`).

## Files and slices

1. Direction fix: `water_fft.wesl:9,96-99`; `twin.rs:6-7,206-217,431-439`; a downwind test in `sf_water/src/tests.rs`.
   Look: coast-lab, wind 12, eye 5 m above the sea ~60 m offshore facing the beach: waves run onto the beach.
2. Sea state into the square with the cap and the outside envelope: new `LongWaves::from_spectrum` in `sf_shore/src/swell.rs`;
   `plan.rs` `swell_for`; `local_swell.rs` `sea_at` :113-125 and its WESL copies (`shore_sea.wesl`, `water_local_swell.wesl`);
   swell rebuild sites `sf_shore_bevy/src/render.rs:287,844,886,1054,1093`; the `tunables.rs:51` slider.
   Look: level-swash, cameras "surf" and "above", sea wind 12 / 20 / 30 m/s on the panel.
3. Fade and foam for broken arrivals: `water_common.wesl` `shore_scales` :607 and `local_swell_at` :448 (power-preserving
   fade); `shore.rs:409` (ramp). Look: same scene, "above" camera, sweeping 150 m out.

Not checked: coast-lab's measured rim depth; whether the openness reaches 1 at coast-lab's beach; the solver's cost in ms.
