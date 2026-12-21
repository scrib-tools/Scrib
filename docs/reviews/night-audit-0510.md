# Night audit 05:10, 2026-12-22

Session 7, read-only, on sessions 3 to 6 (44a950af to 848cb27b). Nothing was run: test verdicts are read from the code.

**Verdict.** No drift into over-optimising. The drift went the other way: four sessions, three features that nobody can
call done, and no frame time work, while High misses its floor by 0.9 ms and 1.9 ms of it sits behind two switches.
A player can use nothing new that was checked. Main has no green run on the night's work, and the walk key will fail the next one.

## 1. Progress or drift

- **Real:** the 1440p baseline (`target/perf/c2_1440_20261222/summary.md`): High 17.62 ms, Medium 14.08.
- **Built, not done:** locks by roll (44a950af, on), locks by hand (b11d8295, off), walk key (935f8669), casting's engine
  half (848cb27b, nothing wired). None ran in the game: the steerable launch is refused.
- **Not said anywhere:** High at 1440p is 2.24 ms slower than on 12-14 (15.38). Per pass, from the two run files:
  `main_transmissive_pass_3d` 0.61 -> 1.85 (+1.23), `atmos_translucent_media` 0 -> 0.69, `main_opaque_pass_3d`
  4.31 -> 4.79 (+0.48), `clouds_composite` +0.18; caustics -0.57. The first two alone put High at about 15.7 ms.

## 2. Claims checked

1. **"Left Alt walks": breaks a guard.** Alt is the scene panels' quick-key modifier (`sf_scenekit_bevy/src/input.rs:61`).
   `mw_exterior_bevy/src/level/kit.rs:108-110` asserts `key:AltLeft` is unbound; `Control::Walk` binds it
   (`mw_controls_bevy/src/lib.rs:194`). CONTRIBUTING's key check ("every kit and modifiers") was not run. BG-360.
2. **"You can pick locks": not shown.** The tests write `UseApproved` on a made-up chest (`tests_locks.rs:23-38`) and rank
   verbs from hand-fed tags. No test walks focus, prompt and E on a real locked door. It is on with no switch, against the
   night's own rule (run in the game, cost measured). BG-361.
3. **"Both presets miss at 1440p": true.** GPU-bound.

Also: the last green CI run is on 5b8f24cb, before the night's work. b11d8295 failed on one test only (fixed in
36e039f1); the run on 935f8669 is still going and should fail on claim 1.

## 3. Design rules

- No game names in `superfargoth/` (diff 330b00ba..HEAD grepped). Casting and the sweet spot are generic; moves and lock
  kinds are data (`challenges.ron`, moveset fields).
- **Content in Rust:** the verb to lock-class map (`mw_crime_bevy/src/lib.rs:186-187`) and the two user tags (`locks.rs:116`).
  "One more tool needs a line in interaction.ron" (commit 44a950af) is false. BG-362.
- **A key takes second place:** with a pick in hand, E picks even when the key is in the bag (`interaction.ron`: `pick`
  priority 3, no key condition). BG-363.
- Three more systems on the fixed step (`mw_crime_bevy/src/lib.rs:235`), which is over its budget already.

## The 03:50 audit, audited

It ordered the 1440p runs (right). Its rule "never two frame rate rows in a row" then produced none in four sessions.
Its BG-358 figure was the 1080p one; at 1440p the pass tripled.

## 4. Next

Frame time, cheapest first, all on the existing `fb2b.exe`, standing, 2560x1440:

1. `water.network.draw` mesh against map (BG-358, up to 1.2 ms).
2. `sky.translucent_fog.far_media` on against off (BG-357, 0.7 ms).
3. Then the traced walk (BG-356). Start its build first thing and triage bugs beside it; touch no source meanwhile.
4. `main_opaque_pass_3d` +0.48 ms since 12-14 (BG-364): diff the two runs' tunables before any code.

Features: one test that reaches the lock prompt through focus on real data. Then casting's host half (the chain's
widest gap), with the same kind of test.

Stop: a fourth feature without a reach test; LW8, LW11c and LW11d before a lock was picked in the game; default keys
chosen without the key check; reports that say "you can".
