# human-faces (lane climb), 25 December, evening

**Owner, 18:00: the way of the six heads works, all faces like this.** New for it: Google's fitter over every head, and the step from its head to our body. On the laptop, in this order:

1. The converter, if `target/human/gnm_body.sfhuman` is not there yet: `human-core.md`.
2. Pictures of all heads, and our own fit as a stand-in:
   `bash bevyrrowind/tools/cargo_turn.sh run --release -p mw_bake --example old_faces -- target/human/gnm_body.sfhuman`
3. Google's fitter over them, in its own Python: `python superfargoth/tools/fit_heads.py target/human/faces --body target/human/gnm_body.npz --steps 500`. One `<head>.fitted.obj` each. It may be stopped and started again; a head that
   has its file is left out. The laptop measured 335 s a head at 500 steps, so a hundred heads are about nine hours: try it first with `--only` and one head. **This script was never run** (the cloud cannot reach the models). If the laptop's
   own script for the six already works, let it write the same file: lines `v x y z`, the head model's vertices for the found identity with no expression, no turn.
   **A `.fitted.obj` from before 25 December, 20:45, or from the laptop's own script, is in the head model's order and gives a wrong face: delete it, or reorder it with `of_body` of `superfargoth/tools/head_order.py`.**
4. Step 2 again: heads with a `.fitted.obj` print `fitted head, gap N mm`, the others `OWN FIT`. A gap over about 2 mm (a guess) = our body cannot make that face: say which heads.
5. Show the owner `target/human/faces/page.html`. In the game: `head: "<name of the file without .face.ron>"` beside `model: "gnm_body"` in `bevyrrowind/base/levels/human.ron`, then `scene level-human` (camera `head`).
   The person has the head's skin colour, and its brows, lips and scars faintly on the skin. Files made before 25 December, 20:00 have no marks: step 2 writes them anew.

Built: `sf_human/src/faces/fitted.rs` (spec "A head fitted elsewhere"), `HumanLibrary::face`, the word `head` of a level's `humans`. On the made-up head of 196 triangles whose nose our own fit loses, the
right face is found again to under 0.5 mm. Nothing of it has seen a real head. No person of the game wears such a face yet.

**The part before the skin colour and marks is in `claude/after` since 87c4a500f** (25th, 19:35 Bangkok). Green there or one merge before: 28 named tests of the four crates, clippy of the five with all targets. CI has not run on it yet.
huggingface.co was still refused for the cloud session that wrote this (403, about 18:40 Bangkok), although the owner said yes: with it open, a cloud session can run the converter and the script itself.

**Skin colour and painted marks (25th, about 20:00):** `Human::head` names a head; `faces/marks.rs` tells paint from painted light (spec, "Painted marks"). All numbers of `marks` in `human_faces.ron` are guesses.
Look at the page first: too dirty = `quiet` up or `strength` down; brows too weak = `strength` up. The page shows the marks too. Tested on the made-up head only, no real one; nobody has seen it.
**Only on `claude/after-weather`, not in `claude/after`:** the last cut was made at 20:12. Merged with `claude/after` b2e869317 or later. Next step: merge this branch into `claude/after`, no conflicts were seen.
On the merged state: all tests of `sf_human` (87) and `sf_human_bevy` (23) green, clippy of both. Before the last merge: `mw_exterior_bevy` `level::human` 8 green, 1 red in the cloud only (the walking clips are Git LFS
pointers there). Clippy of the game crates did NOT finish: it stops at two faults in `sf_sky_bevy` that are not from here (`night.rs:143` too many arguments, `sun_glare.rs:79` pass by value). CI never ran.

**The text below is from the afternoon; the choice on its page is made (B).**

**For the owner:** a program that takes an old painted head and finds the realistic one nearest to it, with skin, brow, lip and eye colour. Nobody has seen a real result:
the heads and the human model are on the laptop only. Page with one choice to make: `docs/reviews/sheet-human-faces-2026-12-25.html`.

**If the likeness is poor: points, once `face_points.py` is repaired (below).** `python superfargoth/tools/face_points.py target/human/faces` (Google's detector, 1.6 GB, nothing is uploaded) writes `<head>.points.ron`; run the command
again, it uses them. That script was **never run**; it is written from Google's sources. By hand works too: a point's name and a pixel of a view (spec, "Points").

**Built** (`sf_human/src/faces/`, record `superfargoth/base/framework/records/human_faces.ron`, spec `superfargoth/docs/specs/human-faces.md`): the fit, the file, colours, points, views, the page.
9 tests on a made-up head whose numbers are known: found again to 0.14 mm (the average face is 4.6 mm off). 32 tests of `sf_human` green, clippy clean on it and on the tool. The tool compiles and was never run (no install here).
CI never ran; `cargo hakari` and `cargo deny` are not installed in the cloud (new edge only: `mw_bake`'s dev-dependency on `sf_human`).

**Not known, or a guess**
- All sigmas, reaches and sizes in the record. First thing to turn when faces come out too average: `surface_sigma` down; too strange: up.
- The fit starts without points from heads that face forward: ears and a long neck may lead it wrong; "worst" in the printed lines shows it.
- FALSE, seen on the real body: vertex n of the body's group `head` is not vertex n of the head model (same vertices, another order; `human-core.md`, end). The named points are
  repaired; a `.fitted.obj` and marks `head#1234` made with the head model's numbers must first be put in the body's order, by position:
  `fit_heads.py` now does that through `head_order.py` (tried on made-up points, never on the real files). Not repaired: `face_points.py` writes `head#1234` marks in the head model's order; do not use it before.
- From 196 triangles the made-up nose was lost, and `sure` still said 0.92: do not trust `sure` on coarse heads.
- Khajiit, Argonians, elf ears, tusks: outside of the model; expected `NO FIT` or the wrong ears (`human-peoples`).

**Next:** the five steps above; the found iris colour on the eye (a look of `looks.ron` by nearest colour; Dark Elves need a red one); then a named person's record names its `.face.ron`, and Morrowind's set-up runs the fit as a bake step (today it is a tool); a `.glb` front end for heads of other games.

Lines to add. CHANGELOG: "Old heads to faces of the ready-made human: the fit, its file and a comparison page (`sf_human::faces`, tool `old_faces`); not in the game." Ledger: none (nothing measured on real data).

MERGED: `claude/after-human-faces`. On the merged state: `sf_human` 32 tests green; `mw_bake` 226 green, 1 red here only (`the_climb_and_use_slots_cook_from_the_bundled_pack`: its GLB is a Git LFS pointer in this checkout).
