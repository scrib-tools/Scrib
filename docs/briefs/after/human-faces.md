# human-faces (lane climb), 25 December

**For the owner:** a program that takes an old painted head and finds the realistic one nearest to it, with skin, brow, lip and eye colour. Nobody has seen a real result:
the heads and the human model are on the laptop only. Page with one choice to make: `docs/reviews/sheet-human-faces-2026-12-25.html`.

**The one command for the laptop**, once `human-core`'s converter has made `target/human/gnm_body.sfhuman` (it had not when this was written; without it the tool stops with an error):

    bash bevyrrowind/tools/cargo_turn.sh run --release -p mw_bake --example old_faces -- target/human/gnm_body.sfhuman

With `b_n_dark elf` or any part of a head's id as a last word: only those heads. It writes `target/human/faces/`: `page.html` (old and new side by side, front and turned, features as found
and 1.4 times), one `<head>.face.ron` each, and views as pictures. **Show the owner the page**; send back the lines it prints (known, off, worst, NO FIT).

**If the likeness is poor: points.** `python superfargoth/tools/face_points.py target/human/faces` (Google's detector, 1.6 GB, nothing is uploaded) writes `<head>.points.ron`; run the command
again, it uses them. That script was **never run**; it is written from Google's sources. By hand works too: a point's name and a pixel of a view (spec, "Points").

**Built** (`sf_human/src/faces/`, record `superfargoth/base/framework/records/human_faces.ron`, spec `superfargoth/docs/specs/human-faces.md`): the fit, the file, colours, points, views, the page.
9 tests on a made-up head whose numbers are known: found again to 0.14 mm (the average face is 4.6 mm off). 32 tests of `sf_human` green, clippy clean on it and on the tool. The tool compiles and was never run (no install here).
CI never ran; `cargo hakari` and `cargo deny` are not installed in the cloud (new edge only: `mw_bake`'s dev-dependency on `sf_human`).

**Not known, or a guess**
- All sigmas, reaches and sizes in the record. First thing to turn when faces come out too average: `surface_sigma` down; too strange: up.
- The fit starts without points from heads that face forward: ears and a long neck may lead it wrong; "worst" in the printed lines shows it.
- Vertex n of the body's group `head` = vertex n of the head model (the named points rest on it, as for `human-measures`).
- From 196 triangles the made-up nose was lost, and `sure` still said 0.92: do not trust `sure` on coarse heads.
- Khajiit, Argonians, elf ears, tusks: outside of the model; expected `NO FIT` or the wrong ears (`human-peoples`).

**Waits (15:00) for** the converter: it does not exist yet, so the command above cannot run. Asked for in `human-core.md`.

**Next:** the owner's look at the page; then the painted marks (page, way B); then a named person's record names its `.face.ron`, and Morrowind's set-up runs the fit as a bake step (today it is a tool); a `.glb` front end for heads of other games.

Lines to add. CHANGELOG: "Old heads to faces of the ready-made human: the fit, its file and a comparison page (`sf_human::faces`, tool `old_faces`); not in the game." Ledger: none (nothing measured on real data).

MERGED: `claude/after-human-faces`. On the merged state: `sf_human` 32 tests green; `mw_bake` 226 green, 1 red here only (`the_climb_and_use_slots_cook_from_the_bundled_pack`: its GLB is a Git LFS pointer in this checkout).
