# human-core (lane life), 25 December, 16:00 Bangkok

**For the owner:** scene `level-human`, Insert opens the panel: People shown, Leg length, Weight, Jaw, Open mouth change the left of three people.
All three walk on the spot; the row What they do makes them stand. Off in the game (`character.human.enabled`). Until the real body is converted they are plain figures of square tubes, only there to try the sliders.
Nobody has seen any of it yet.

**The real body, on the laptop** (one after the other; the cloud cannot reach huggingface.co, so nobody has run this on the real file):

    mkdir -p target/human && curl -L --fail -o target/human/gnm_body.npz https://huggingface.co/google/gnm-v4/resolve/main/v4_0/gnm_body.npz
    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --features convert --bin human_convert -- target/human/gnm_body.npz target/human/gnm_body.sfhuman
    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --example human_sliders -- target/human/gnm_body.sfhuman

Keep both printed pages: "NOT AS THE DOCUMENTS SAY" lists what is different from what we assumed. Compare the printed SHA-256 with the model's page and pin it in
`superfargoth/crates/sf_human/src/convert/gnm_body.sha256`. Then put `gnm_body` in place of `made-up` in `bevyrrowind/base/levels/human.ron` (do not commit).
Weight and Jaw should act on it; Leg length and Open mouth are names of the made-up body only.

**Built:** `sf_human::figure` (skinned figure, a few live expressions, `base/framework/human/human.ron`), `sf_human_bevy` (`Human`, `HumanLibrary`), the level's word `humans`,
`GameHumanPlugin` (`mw_fx_bevy`), walking (`HumanMover` beside an `Animator`; moves are `bevyrrowind/base/human/moves.ron`; the clips are the Quaternius ones in the repo, by Git LFS:
if they stand and the log says why, `git lfs pull`), the converter (`sf_human`, feature `convert`). Spec `parametric-human.md`, researched. Wiki `parametric-human.md`.

**Not known**
- The real file: every assumption about it is a check that stops with a sentence or a line on the page. Not checked by anything: that vertex n of the group `head` is vertex n of the head model
  (the face sliders need it).
- `human_convert` itself was compiled, never run; its library part has tests on a made-up archive. Time and memory at full size not measured
  (`cargo test -p sf_human --release --features convert --lib measure_a_full_size_body -- --ignored --nocapture`).
- If a real expression moves the whole body a little, the whole body becomes live and dear. The cornea is drawn solid over the iris: no see-through surface yet.
- `cargo deny` and CI never ran. `pest` is held at 2.8.6 in `Cargo.lock` (newer ones bring a licence `deny.toml` does not list).

- Walking: the tips of the tube feet dip 2 to 9 cm when the heel lifts, their foot is one stiff block; the soles stay within 5 mm on a test walk. Not tried: the real body, a
  Morrowind skeleton, clothes while walking, the live reload of `moves.ron`; cost not measured.

**Next**
0. The joint map `gnm_joints.ron` through the VFS (`HumanLibrary::set_joints` in `mw_fx_bevy/src/human.rs`), so that a mod can replace it. Then walking along a way, not on the spot.
1. `HumanLibrary` reads `<name>.sliders.ron` beside a model (`Sliders::from_text`, `is_for`, `add_to`), so that height, legs, shoulders and age are sliders on the real body; rows for them in
   the level's kit; a person passes through `Sliders::limit`.
2. Run `human_convert` once on a made-up archive written to disk; the measurement above.
3. Pick the live expressions from the converter's page.
4. Two people with the same weights are built twice: share the figure by its key.

Lines to add. CHANGELOG: "The ready-made human: a body and face by named weights, shown, walking and changed live in the scene `level-human`; a converter for Google's GNM Body (`sf_human`, `sf_human_bevy`)."

**Red in `claude/after`, not from here (lane `touch`, particles):** `mw_fx_bevy` `every_shipped_file_is_a_playable_effect`: `records/fx/smoke_column.ron` starts 0 emitters
of 1. Seen in both full runs since 15:55; every other test of `mw_devtools_bevy`, `mw_mods`, `mw_fx_bevy` and `mw_exterior_bevy` `level::` passed at 16:20.

MERGED: claude/after-human-core into claude/after.
