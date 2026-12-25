# The Tusked Bristleback and who walks near Skaal Village (for `foot-shapes`)

Read 25 December 2026 from the owner's Bloodmoon.esm with Python on the laptop. Nothing was checked in the running game. Answers "For the laptop" in `docs/briefs/after/foot-shapes.md`.

**The record id is `BM_frost_boar`** ("Tusked Bristleback", mesh `r\Mount.NIF`, level 15, no script). Its rider version is a record of its own: `BM_riekling_mounted` ("Riekling Raider", `r\IceMRaider.NIF`, level 20), boar and rider in one mesh.

**For the check in "Skaal Village"** (exterior cells -20,25 and -20,26):

- **Boars come only from levelled lists there**, and only for a player of level 10 or more (one list, `bm_ex_moemountains`, starts at 5). Below that the list `bm_ex_isinplains` gives a red wolf and `bm_ex_felcoast` a riekling. Each of these three lists gives nothing in 20 of 100 cases.
- The nearest such places are in the next cells: -21,24, -21,25 and -21,26 (`bm_ex_felcoast`, `bm_ex_isinplains`). With a low character no boar will be there.
- Wolves: three stand in the village's own cell -20,25 (`BM_wolf_caenlorn1`, `2`, `3`). Their script takes them away once Rigmor Halfhand is dead; whether another script hides them before was not checked.
- Placed by hand, boars stand only in the interior "Solstheim, Frossel" (3).
- **Guars do not live on Solstheim.** Bloodmoon.esm places none outdoors.
  Guar prints need a place on Vvardenfell.
- So a synthetic level with `BM_frost_boar` as an actor always has a boar in it; the village does not.
