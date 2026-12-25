# Do the sounds the step tables name exist? (for `step-sounds`)

Read 25 December 2026, 16:20, with Python on the laptop: the tables of `origin/claude/after-step-sounds` (`bevyrrowind/base/records/`: `sounds.ron`, `step_sounds.ron`, `blow_sounds.ron`, `impact_sounds.ron`, `flight_sounds.ron`) against the 601 sound records of the owner's Morrowind.esm, Tribunal.esm and Bloodmoon.esm and the 7,158 files under `Data Files/Sound`. The game was not started, nobody listened. Answers "For the laptop" in `docs/briefs/after/step-sounds.md` as far as files can.

**Yes, all of them.**

- **All 36 files of `sounds.ron` are there**, and none of its 36 ids takes the name of a record of the game. Every one of the 36 is used.
- **Every name in the 59 cues, the 51 step rows and the rows for impacts, blows and flight** is a sound record or a cue. None unknown. So the log lines `sf.audio.step names sounds that are not there` and `no such sound` are not expected from these tables.
- The check itself was tried with one wrong file name and one wrong sound name: it found both.
- **Format:** every file behind a cue is uncompressed, 16 bit, mono; 22,050 Hz, one of them 44,100 Hz.
- **Loudness:** the quiet files on soft ground are raised up to 9.7 times. No single cue goes over full scale at its highest volume (peak of the file x volume of the record x volume of the cue); the loudest reach just 1.0: `land_soft`, `land_hard_light` and nine cues of `blow_sounds.ron`.

**Not checked:** two layers sounding together, or many people at once, which can go over full scale; whether Bevy's audio takes a volume over 1 as it is written; the log of the scene itself (the coordinator has that line).
