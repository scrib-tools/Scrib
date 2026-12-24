# Order for the cloud lane `claude/lane-climb`: real trees and rocks

The rows are in `docs/briefs/lanes/climb.md` on `claude/orders`, under `COMMON.md` there, which wins over everything
(`git fetch origin`, `git show origin/claude/orders:docs/briefs/lanes/climb.md`). Read both at the start of every slice. The general rules
(start, machine, delivering, one builder at a time) are those of the lane's first order: `git show 91c396f2e^:docs/briefs/lane-climb/ORDER.md`,
without its rows. Its rule for the start holds: a last commit younger than 60 minutes that does not begin with `Order:` means another session is at work.

State, 2026-12-24 09:10 Asia/Bangkok: none of the five rows is begun. The bake rows are finished: 91c396f2e in #35 is READY and stays named in its
description until it is merged. After it the branch holds only the merge of main (batch 7) with its conflicts solved, and this file.
Next: row 1. Check each cause in the code first. READY by 20:00 today, row by row; nothing new after 12:00 that cannot be ready by then.
When all rows are done, remove this folder and write `READY, lane DONE`.
