# Night audit 21:28, 2026-12-22

Eighth step-back, read-only, on a2b140301 to ebf259c73.

**Verdict.** Three good hours for a player: the first job plays to its end, and playing it found six engine faults. Nothing
for the frame rate: no number since 16:06, and a speed change is on, unmeasured, since 18:41. The bench block takes ten
minutes, its exes are built since 19:07, and six sessions went past it.

## 1. Progress or drift

- **Real, for a player:** milestone 2 twice in a row (21:16, 21:23). Fixed on the way, in the engine, for any game: people
  block the player (dd2fbc643, the owner's complaint of 11-26), cells that lose their floor while still "active"
  (a195dffe7), fighters that forget or never turn to a target (ff8c70ef6, adb8ec336), footsteps for the player
  (0b9a99b2f), damaged saves played in the game (`damaged.py`).
- **Frame rate: nothing.** P10 (605ae7d89) is on by default with a guessed value; the relay's rule is "on once measured".
- **Drift:** twice a failing run passed by a change to the script, not the game (18:14 a step back, 21:04 no guard). The
  first hid a real bug (BG-28). Nobody looked at the second.

## 2. Claims checked

1. **"The first job, twice in a row, keys and mouse only": true** (`m2_35e.log`, `m2_35f.log`; the console only reads,
   `drive.py:235`). But nine runs failed since 18:12, five by death to the first rat, and between the death of 21:04 and
   the pass of 21:16 the game did not change (3f0814995 is a log line): the script stopped guarding and clicks three times
   in 1.65 s. Whether a guard stops a bite was never checked: BG-429.
2. **"Shelter maps in parts, same picture": true in Balmora, unmeasured, with a hole.** Three near maps of up to 12 parts
   share a queue of one part a frame (36 frames); a new redraw may come every 30 and starts again from part one
   (`shelter_slices.rs:27`, `shelter.rs:436`). A denser place never finishes its map: BG-430.
3. **"A damaged save no longer stops you": true,** played with a file cut in half (`damaged_35b.log`), reviewed in its lane.

Four stale statements corrected in the report.

## 3. Design rules

- No game name entered `superfargoth/` code (diff grepped, the saves merge too). `save.thumbnail.on` is off. The bite's
  range cites OpenMW and lives in `mw_combat`; the roll is generic (`sf_combat::swing_luck`).
- **A shortcut patched, BG-431:** BG-28 was fixed by a list between two movers that never meet. Only
  `mw_walkers_bevy/src/body_block.rs` fills it, so the sample game has no blocking, and walkers are never stopped.

## The 18:19 audit, audited

Its order put "BG-419 with G1b" before the bench block; that hunt took three hours.

## 4. Next

Frame time, cheapest first:

1. **The P block, now:** four target runs, P10 on against off, one joined sky arm. It finishes both milestones.
2. Sky light at a quarter size: -0.65 ms measured, High at 16.6. A toggle for the owner, nothing to build.
3. Transmissive is 1.0 ms over its line and eight switches did not find it: one log line that counts what the pass draws.

Features: see what is merged (G4b), then milestone 3 as a script (fight a person, die, reload, cast). It needs the guard
answer (BG-429), flying spells on and the bows merge. Then beds, spell merchants, mouse sensitivity and field of view.

Stop: passing a run by editing the script without a bug line for the game; merging forest, world and particles ahead
of what a milestone needs; a report of 25 KB.
