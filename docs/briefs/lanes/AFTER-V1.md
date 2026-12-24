# After version 1: work that starts now (owner, 2026-12-24: "you can start")
For a lane whose own file begins with "AFTER V1". For those rows this file wins over points 1, 5, 6 and 7 of `COMMON.md` and over the lane's old rules on branch and pull request. The other points stand: engine first, sheets, sources, magic.
1. **Nothing of it goes into version 1.** Work only on the branch your file names, from `origin/main`; you may create it. Push after every commit that compiles, at least every 45 minutes. If its last commit is younger than 60 minutes, another session is at work: end.
2. **No pull request and no CI run** until your file says so: the test machines belong to version 1. Clippy and the named tests of what you touched run in your own session, and the handoff says that CI never ran.
3. New rows until 2026-12-25 16:00 (Asia/Bangkok), then only finish and write down. End at 20:00. After that perhaps nobody goes on for a while, so the branch must compile after every push, and what is half done stays behind a switch that is off.
4. State and next step: `docs/briefs/after/<name>.md` on your branch, under 4 KB, replaced each time: what works, how to try it, what nobody has seen, what is next. No edits of ROADMAP, CHANGELOG, DECISIONS or `docs/bugs.md`: put the lines there.
5. A sheet: `docs/reviews/sheet-<feature>-2026-12-24.html` on your branch. The coordination finds it there. The answer comes as an edit of your file on `claude/orders`: read it again at every slice. Until then build what every option needs.
6. Repairs that version 1 needs from your old pull request come first, on its old branch.
7. Everything visible gets a small synthetic test scene with its switches on the panel, off in the game. No frame cost claimed without the laptop.
