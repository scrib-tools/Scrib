# Handoff: `sample-quest` (lane `sample`), 25 December

**For the owner:** `cargo run -p sf_sample`, New game, turn left (west): Finn, the green one, asks for help. His sister Gwen is locked in the walled yard; the red thief behind it has the key. Look for: does one find
Finn and the thief without help? Does "Locked" say enough? The page with three courses of the story and two questions: `docs/reviews/sheet-sample-quest-2026-12-25.html`.

**Built.** Course A of the page, which B and C contain. Spec `superfargoth/docs/specs/sample-quest.md`. All of it in `records/yard.ron`, places in `levels/start.ron`, words in `sample.ftl`. The one change of code
(`sf_sample/src/usable.rs` `carry`): who has an item has the state `has.<item>`, which a verb of a record can ask for. One more locked door needs: a file. No switch: the sample is the engine's own scene.

**Tests:** none ran yet, the first build is under way; not in `claude/after` before they are green.
Not run: hakari, deny, CI, the game's own tests.

**Repaired on the way:** the design census was red for `knockdown-lab` and `body.down.enabled` (they named no spec; the spec was there).

**Not known:** nobody has seen it in a window. After a load the door is locked again (`sample.md` "What the engine lacks" 18); the key stays with the player.

## For the laptop
Nothing.

## Next
1. The owner's answer to the page. B is Gwen's favour and two rewards: rules and words in `yard.ron` only.
2. Row `engine-look` (not begun; `NEXT.md`), then `sample-guide`: `superfargoth/docs/starter-guide.md` exists and points at the yard now; missing is the page "change this file, see that", and that one more person needs a file.

Lines to add. CHANGELOG: "The sample has a quest with a locked door and its key, in one file (`records/yard.ron`, SAMPLE-1)."
