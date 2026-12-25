# Handoff: `sample-model` (lane `sample`), 25 December

**For the owner:** `cargo run -p sf_sample`. You, Ann, Ben and the brute beyond the stairs are no pills any more: a plain figure, each in their own colour, that stands, walks, runs, falls and swims
(`cargo run -p sf_sample pool`). Look for: do the feet slide, does it turn into a figure soon after the start, does the stick look too odd beside the hand? One question on a page: `docs/reviews/sheet-sample-people-2026-12-25.html`.

**Built.** Spec `superfargoth/docs/specs/sample-model.md`. `sf_sample/src/bodies.rs`; files `records/bodies.ron`, `models/person.glb` (Quaternius, CC0, 0.8 MB, made by `superfargoth/tools/make_sample_person.py`),
`animation/person.animgraph.ron`. One more person with a model needs: a record. No switch: the sample is the engine's own scene, the game does not use it.

TESTS

**Not known:** nobody has seen it in a window. No cost was measured; in the benchmark town the people whose records have a body are models now, so older numbers of `--bench town` do not compare.

## For the laptop
`cargo run -p sf_sample`: does the log name `models/person.glb` or `person.animgraph.ron` in an error?

## Next
1. The weapon and what is held on the hand (joint `hand_r`), then clips for the stick's two swings, a hit and a death: the free library has them (`Sword_Attack`, `Hit_Chest`, `Death01`). The graph must hear of moves for it (`sample.md`, "What the engine lacks" 33).
2. Rows `engine-look`, `sample-quest`, `sample-guide` of this lane: not begun. For the quest: Ben's job (`records/jobs.ron`) is one already, with one person, one foe, no door; what is missing is a second person and the door in it.
   For the guide: `superfargoth/docs/starter-guide.md` exists.

Lines to add. CHANGELOG: "The engine's sample has people with a skeleton instead of capsules (`sample.body`, SAMPLE-1)."
