# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**Done:** step 1 (look) and step 2 (sheet): `docs/reviews/sheet-setup-2026-12-24.html`. Three layouts that click through, four states, four
questions, A recommended. The answer comes as an edit of `docs/briefs/lanes/life.md` on `claude/orders`.
Opened in a browser here: no script error, no sideways scroll at 390 px. Nobody has judged its look. No Rust was changed, nothing compiled, CI never ran.
Not reachable from the cloud: Longshot's site and new repository (`git.magicbean.dev`). Read instead: its archived GitHub copy, Hookshot, OpenMW, Zelda64Recomp.

**Next, every layout needs it (step 4), read in the code but not begun:**
1. A part is a set of the bake's steps, declared in `base/records/setup_steps.ron` (id, label, the step ids it owns, what it needs, whether the game can
   start without it). One more part = a file. `sf_ui/src/setup.rs` `SetupStage` is the nearest thing today; it only has id, label and weight.
2. State and size per part from the store: `Store::load_manifest` (`Manifest.products`, key = step + subject) grouped by step; the size is the
   object file's length. An empty group = missing. `save_early` (`sf_bake/src/early.rs`) already separates what the game can start without.
3. Failures per part: `Baker::failures()` gives key and reason. `Leftovers` keeps them as lines of text only, so the part's id has to be kept too.
   `bake.rs` joins all errors into one sentence at its end.
4. Time per part: `ChainTimes` (`sf_bake/src/chains.rs`) has start and end of each chain; `Progress` has one stage at a time. `places` and `distance` run
   chains side by side, so `Progress` needs several parts at once. Keep each part's last time beside the store for the next estimate.
5. "Prepare this one": `mw_boot_bevy/src/bake.rs` `run` with a set of parts. Its chains hand results on in `OnceLock` cells and the end reads all of them:
   a chain left out needs its result to be optional, and the old manifest's products of the parts left out must be merged, never dropped
   (`run_map` does this for the map alone). A partial run must not write the finish or the profile fingerprint.
6. "Prepare again" with nothing changed is all cache hits today, and a damaged object is not noticed (`Store::verify` can tell). Decide: verify the
   part's objects, drop the broken ones, bake.
Data that a bug can destroy: tests on a made-up store first, then one review.

**Then:** the texts (`setup-*` in `base/l10n/en/bevyrrowind.ftl`, about lines 996 to 1063) rewritten as the order says. Not begun.
The screen of today stays until the owner approves a layout.

**Lines for the shared files:** none yet. For `docs/wiki`: none, no behaviour changed.
