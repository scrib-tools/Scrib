# Handoff: `sample-quest` (lane `sample`), 25 December

**For the owner:** `cargo run -p sf_sample`, New game, turn left (west): Finn, the green one, asks for help. The red thief behind the yard has the key; Gwen is in the yard. Your choice B is built: Gwen
does not want to go home and asks you to tell Finn that the yard was empty. The truth pays five pearls, from Finn; the lie pays Gwen's blade, from Gwen. Look for: does one find Finn and the thief
without help? Is it clear that you have a choice, and what it did?

**Built.** Spec `superfargoth/docs/specs/sample-quest.md`. All of it in `records/yard.ron`, places in `levels/start.ron`, words in `sample.ftl`; B needed no code. One more quest like it needs: a file. No switch:
the sample is the engine's own scene.

**Decided here, owner to confirm:** the lie cannot be taken back; Gwen pays with her blade; she stays in the yard, whose door is open.

**Tests:** Linux, no graphics card, 25 December, 19:05, on the merge with `claude/after` at 04898eda7: all of `sf_sample`, 195 passed, 2 ignored; its clippy with `--all-targets`; the four censuses.
New: `the_lie_is_paid_by_gwen_once_and_both_remember_it`; the older two hold the truth. The played run (`playtests/quests/yard.ron`) still ends at the key. Not run: hakari, deny, CI, the game's own tests (nothing of the
game changed).

**Not known:** nobody has seen it in a window. After a load the door is locked again (`sample.md` "What the engine lacks" 18); the key stays with the player.

## For the laptop
Nothing.

## Next
1. Row `engine-look` (not begun; `NEXT.md`), then `level-hosts-home` (`direction.md`, 25th 17:50).
2. `sample-guide`: `superfargoth/docs/starter-guide.md` exists and points at the yard; missing is the page "change this file, see that", and that one more person needs a file.

Lines to add. CHANGELOG: "The sample has a quest with a locked door, its key and a choice at the end, in one file (`records/yard.ron`, SAMPLE-1)."

MERGED: `claude/after-sample-quest` into `claude/after`.
