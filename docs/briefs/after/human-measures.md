# human-measures (lane world), 25 December

**For the owner:** nothing to see yet. The human's 352 nameless numbers can become 21 sliders with names (height, weight, shoulders, hips, legs, muscle, build, age,
and 13 for the face), and ten people are written down to start from. Nobody has seen them on the real body.

**The one command for the laptop** (after `human-core`'s converter has made the cooked model from `target/human/gnm_body.npz`):

    bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --example human_sliders -- target/human/gnm_body.sfhuman

About 10 seconds of work after compiling (measured here: 9.3 s for a made-up body of 36,960 vertices and 261 shapes, 4 cores). It writes `gnm_body.sliders.ron` beside the model and prints a page:
**send the whole page back.** What it tells: the average person in metres and kilograms (should read like a person of 1.71 m); for each slider wanted and found; what was left out, with the reason.

**Built** (`sf_human/src/measures/`, records `superfargoth/base/framework/records/human.ron`, spec `superfargoth/docs/specs/human-measures.md`): 7 tests, clippy clean. CI never ran;
`cargo hakari` and `cargo deny` are not installed in the cloud, so neither ran (new edges only to crates already in the workspace: `ron`, `blake3`, `sf_records`, `sf_base`).

**How others use it**
- Load: `register_kinds`, the records file through the VFS (`HUMAN_RECORDS`), `Book::from_records`. `Sliders::from_text`, `is_for(&model, &book)`, `add_to(&mut model)`. From then on a person is
  `HumanShape` with `("height", 1.0)`; always pass it through `sliders.limit(&person)` before `evaluate`. Ready people: `book.presets[..].person()`.
- `human-creator`: `FittedSlider { name, page, range }` are the rows, `Ruler` reads "1.82 m" off a body. Names for the player go into the text files, by id.
- One more slider, measure or person: a line in the records or a mod.

**Not known, or a guess**
- The converter must name the rows of `skeletal_pca_mapping` `skeleton_*` (as mixes) and keep `body_*`, `face_*`. Other names: change `numbers` and `uses` in `human.ron`.
- The face points assume that vertex n of the body's group `head` is vertex n of the head model. If not, the measures of the face are "left out: its points do not fit".
- `farthest` (8), the ten people, and what muscle gives to arms, chest and neck: guesses. Age and build come from ANSUR II (soldiers of 17 to 58).
- The papers named in the order could not be opened (hosts blocked); the spec says so and what was read instead.
- No children, no old skin: the model has none.

**Next:** read the laptop's page; correct ranges and points; look at the ten people with the owner.
