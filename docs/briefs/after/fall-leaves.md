# Handoff: fall-leaves (lane playtest, 2026-12-25)

Row `fall-leaves` of `NEXT.md`, branch `claude/after-fall-leaves`, from `claude/after`; `claude/after-particles` (flipbook) is merged in, it changes the same lines.
**Researched, spec and page written, slice 1 of 5 built.** Nothing to look at yet: no scene, no leaves in the game, no switch.

- Spec: `superfargoth/docs/specs/fall-leaves.md`. Page: `docs/reviews/sheet-fall-leaves-2026-12-25.html`, no answer yet. Two questions: how many leaves (A, B or C), does the season count. Recommended: B, yes.

**Slice 1, the words of an effect file** (wiki "Particles", "Leaves, shards"):
- `facing: Tumble`, `sway: (aside_m, every_s, tilt_deg)`, `lies_s: (from, to)` in `sf_fx/src/def.rs`; `PlayFx::spread` and `PlayFx::ground` in `request.rs`.
- Drawn by `Loose` in `sf_fx_bevy/src/effects.rs` and `shaders/loose_init.wgsl`, `loose_update.wgsl`, `facing_tumble.wgsl`. Files without the words carry no attributes for them.
- Tests: `sf_fx` `what_lies_down_still_counts`; `sf_fx_bevy/src/loose_tests.rs` (three draw: `--ignored`, llvmpipe is enough).

**Tested 25th, with `claude/after` 73dfa9138 merged in:** `sf_fx`, `sf_fx_bevy` headless and all 28 that draw (llvmpipe), clippy of `sf_fx`, `sf_fx_bevy`, `mw_assets`. CI never ran.
`landing_tests::drips_fall_from_the_edge_to_the_ground` failed once of five runs, under load beside two other drawn tests; alone it passed three of three. Likely the load; cause not looked for.

**Limits:** the ground is a plane; a leaf is lit as its whole crown is, not by the way it faces; a `StandingFx` knows no ground.

**Next, slice 2** (needs no answer): the record `sf.fx.shed` and the rule in a new file of `sf_fx`, the crate `sf_leaves_bevy` that asks (pattern: `sf_weather_bevy/src/landing.rs`). Tunables off by default, in `CATALOG`.
Then slice 3: the leaf pictures and effect files, scene `level-fall-leaves`, the switch on its panel. An effect must have `inherit_size` cards apart from the crown: send `spread`, leave `size` at 1.

**Cloud:** `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev` first. The first build of the effect tests takes over 15 minutes on 4 cores.

**ROADMAP line:** falling leaves `[~]`, the effect words built, page awaiting the owner.
