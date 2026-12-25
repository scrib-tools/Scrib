# human-core (lane life), 25 December, evening

**For the owner:** scene `level-human`, Insert opens the panel: People shown, Height, Leg length, Weight, Build, Age, Jaw width, Open mouth change the left of three people
("Converted body only": Shoulders, Hips, Muscle; they do nothing to the square figures).
All three walk on the spot; the row What they do makes them stand. Off in the game (`character.human.enabled`). Until the real body is converted they are plain figures of square tubes, only there to try the sliders.
Nobody has seen any of it yet.

**The real body, on the laptop** (one after the other; the cloud cannot reach huggingface.co, so nobody has run this on the real file):

    mkdir -p target/human && curl -L --fail -o target/human/gnm_body.npz https://huggingface.co/google/gnm-v4/resolve/main/v4_0/gnm_body.npz
    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --features convert --bin human_convert -- target/human/gnm_body.npz target/human/gnm_body.sfhuman
    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --example human_sliders -- target/human/gnm_body.sfhuman

Keep both printed pages: "NOT AS THE DOCUMENTS SAY" lists what is different from what we assumed. Compare the printed SHA-256 with the model's page and pin it in
`superfargoth/crates/sf_human/src/convert/gnm_body.sha256`. Then put `gnm_body` in place of `made-up` in `bevyrrowind/base/levels/human.ron` (do not commit).
The third command writes `gnm_body.sliders.ron` beside the model: all sliders of the panel then act on the real body. Without that file they do nothing (a warning names each).
A file made before this evening is still taken; run the command again after every new conversion: sliders of another body are refused. Open mouth is a name of the made-up body only.

**New this evening:** `HumanLibrary` reads `<name>.sliders.ron` beside a model and passes each person through `Sliders::limit`; `gnm_joints.ron` comes through the VFS, so a mod can replace it.
The made-up body has stand-ins for eight sliders (the same lines as on `claude/after-human-creator`).

**Built:** `sf_human::figure` (skinned figure, a few live expressions, `base/framework/human/human.ron`), `sf_human_bevy` (`Human`, `HumanLibrary`), the level's word `humans`,
`GameHumanPlugin` (`mw_fx_bevy`), walking (`HumanMover` beside an `Animator`; moves are `bevyrrowind/base/human/moves.ron`; the clips are the Quaternius ones in the repo, by Git LFS:
if they stand and the log says why, `git lfs pull`), the converter (`sf_human`, feature `convert`). Spec `parametric-human.md`, researched. Wiki `parametric-human.md`.

**Not known**
- The real file: every assumption about it is a check that stops with a sentence or a line on the page. Not checked by anything: that vertex n of the group `head` is vertex n of the head model
  (the face sliders need it).
- `human_convert` and `human_sliders` ran as programs on a made-up archive on disk (25th, evening): cooked file, licence, sliders file and page are written, a missing file is refused with the
  download command. Try it without the real file: `cargo test -p sf_human --release --features convert --lib write_the_made_up -- --ignored` writes `target/human/made_up.npz`.
  A made-up body of the real one's size: converted in 0.8 s, 446 MB of memory at the peak, 79 MB cooked, loaded and checked in 70 ms, one person with all 352 shapes 16 ms (cloud machine, off the frame).
  huggingface.co was still refused to the cloud at 18:40 (403), so the real file has not been read by anybody.
- If a real expression moves the whole body a little, the whole body becomes live and dear. The cornea is drawn solid over the iris: no see-through surface yet.
- `cargo deny` and CI never ran. `pest` is held at 2.8.6 in `Cargo.lock` (newer ones bring a licence `deny.toml` does not list).

- Walking: the tips of the tube feet dip 2 to 9 cm when the heel lifts, their foot is one stiff block; the soles stay within 5 mm on a test walk. Not tried: the real body, a
  Morrowind skeleton, clothes while walking, the live reload of `moves.ron`; cost not measured.

**Next**
1. Walking along a way, not on the spot.
2. The real file through the three commands above, on the laptop or in the cloud once huggingface.co is open there.
3. Pick the live expressions from the converter's page.
4. Two people with the same weights are built twice: share the figure by its key.

Lines to add. CHANGELOG: "The ready-made human: a body and face by named weights, shown, walking and changed live in the scene `level-human`; a converter for Google's GNM Body (`sf_human`, `sf_human_bevy`)."

25th, 17:35 Bangkok: every test of `sf_human`, `sf_human_bevy` and `mw_fx_bevy` and the scene's (`mw_exterior_bevy` `level::human`, with the real clips) passed; clippy of the four crates too. CI never ran.

MERGED: claude/after-human-core into claude/after.

25th, 19:16 Bangkok, on 900416189 (Linux): clippy of `sf_human` with `convert`, all 18 tests of `sf_human_bevy`. All of `mw_boot_bevy` (the setup screen with BG-590 and BG-593 in it): 92 passed, 6 failed,
all six `sizes_tests::*_small*`, one fault: the page "creation shape" cuts a choice's value. `claude/after-pad-all` holds the repair (`chargen_rows.rs`, 919095708), not in `claude/after` at that time.

25th, 19:47 Bangkok, face sliders on the real body. Wrong: the 24 face points were vertex numbers of Google's separate head model, but the body's group `head` holds the same vertices in another order (and eight points had weights adding to 0.999 or 1.001: up to 1.6 mm at head height).
Proven on `gnm_body.npz` against `gnm_head.npz`: all 66 vertices lie within 0.0001 mm of their twins, with the same neighbours, the same 46 groups, the same moves in all 383 expressions, left mirrors right; `human_sliders`: 28 sliders, nothing left out (before: 18, 35 lines left out). Not proven: the look; a head fitted elsewhere (`.fitted.obj`) and marks like `head#1234` still count in the head model's order; `neck_girth` reaches 0.11 of its step.
