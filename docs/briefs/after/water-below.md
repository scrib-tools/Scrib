# water-below: what floats and rises under water (lane water, branch `claude/after-water-below`)

**For the owner to try:** scene `level-source-sea`, jump into the pool under the fall and stay down; panel (Insert) "Under water", switch "Specks and bubbles". Look for: specks that pass as
you swim, a string of bubbles at each breath, faster as the breath bar empties, small air off hands and feet in a fast swim, a white cloud under your jump and under the fall. Three questions: WA-55.
It is your answer B of 25 December. In the game it is off: console `fx.below.enabled true`.

## State, 25 December (researched; spec `superfargoth/docs/specs/water-below-life.md`, slices 1 to 4 built)
- Rules as data: field `below` of the record `sf.fx.water` (`bevyrrowind/base/records/water_fx.ron`), effects in `base/records/fx/` (`water_specks`, `water_specks_murky`, `breath_bubbles`,
  `swim_bubbles`, `plunge_bubbles`, `fall_bubbles`). One more needs a file.
- Engine: `sf_fx/src/below.rs` (rules, `Diver`), `sf_water_fx_bevy/src/below.rs` (`BelowPlugin`, `Divers`). Morrowind's feed: `mw_environment_bevy/src/below.rs`.
- Nobody has seen it, no graphics card here, no milliseconds measured. Every number is a guess.
- Tests (Linux, 25 December, on the merge eb1dc2786 of 21:01; CI never ran): `sf_water_fx_bevy` whole (14), `mw_environment_bevy` whole (139), `mw_exterior_bevy` `source_sea`, `level::effects`, `wade` (17);
  `sf_fx` whole (30) before that merge, which did not touch it. Clippy of all four with all targets, the censuses and the wiki check are green. NOT run: `cargo deny`, `cargo hakari` (one dev-dependency and one moved from dev, both ours).
- **Not in `claude/after`, not in tonight's `main`:** it missed the last cut (20:11) by minutes. The branch holds `claude/after` of 20:52 (95064b676), compiles and is green. To bring it in: merge the newest
  `claude/after`, clippy and tests as above, `cargo deny check`, `cargo hakari generate --diff`, the two censuses, push. Conflicts so far were only lines side by side in CHANGELOG and the water ledger.

## Known
- Things and corpses that fall in take no air down: only bodies the swim rule holds do (`InWater`).
- In first person the mouth is close to the eye: a puff may look large. The place is `MOUTH` in the feed.
- A column under a fall is one length for every depth.
- Each puff and trail is an effect of its own against `fx.max_instances` (64): with many swimmers near, the smallest and farthest go.

## Next
1. The owner's look (WA-55), then amounts in the files, then `ab fx.below.enabled false,true` under water for the cost.
2. Rapids, the owner's answer C (`water-fall.md` "Next" 1): standing waves behind steps, then spray over stones. NOT begun.
3. `water-seam` (J7, J8); `water-rivers` is not begun.
- First: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config`. A cold test build takes about 15 minutes.

## For the laptop
`bash bevyrrowind/tools/owner_launch.sh scene level-source-sea`, camera `under-fall`: is there a column of bubbles under the fall, and no line `particle effects:` in the log?
