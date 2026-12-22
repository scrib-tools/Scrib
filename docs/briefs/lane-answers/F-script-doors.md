# F: stone doors and gates that a crank opens (milestone 2, right after F-use-scripts)

**Goal:** a script can turn and slide an object, so the first main quest job can be done: Caius' errand needs the cube in Arkngthand, and its
stone doors open only by script.

**Why (Morrowind.esm, `route.py`, `scr.py`):** the way in is exterior cell (0, -2). `in_dwrv_crank_arkn` (script `arkn_doors`) turns
`arkn_door00` and `arkn_door01`, 1.8 m in front of the load doors. No other way in (door records). Behind them nothing is locked on
the way to the cube (Hall of Centrifuge, Cells of Hollow Hand). Same mechanism: Dagoth Ur, Ghostgate, Nchuleftingth, Holamayan.

**Cause (read in code)**
1. `Rotate`, `RotateWorld`, `MoveWorld`, `Move`, `SetAngle`, `SetAtStart` have no binding (`mw_script/src/interp.rs:46`).
2. The stone doors are `STAT` without a script: a script cannot find them. `ScriptRefs::build` indexes scripted bases, people, creatures and
   containers only (`base_targetable`, `mw_rpg_bevy/src/dialogue/local_scripts.rs:172`).

**Already there:** the engine's mover, `sf_interaction_bevy/src/furniture.rs`: `PromoteFurniture` (body kinematic, visuals become an entity),
`MoveFurniture { pose }` per fixed tick, rest writes the overlay (saved). The game lists pieces in `activated` and gives them a pivot in
`FurnitureHook::spawn` (`mw_interaction_bevy/src/index.rs:197, 303`), both through `movable`.

**Change**
1. At content load, from the script texts: a set of **moved bases**: every named target of the six calls, plus the script's own base if the script reads
   `OnActivate`. Not the rest: `signrotate` and `float` sway hundreds of signs and boats each tick; they stay unbound as today.
2. `base_targetable`: also a base in that set. `movable`: also a base in that set (class: none needed for a move; check `Piece.class` users).
3. `GameOp::MoveObject { target, change }` along the path of `ShowMap`; a system before `PhysicsSystems::Step` sums a tick's changes per placement and
   sends promote, then move. Rates are per second: times the fixed step. Angles and axes through `mw_world::convert`.
4. Keep the script's angles (x, y, z) per moved placement, not the quaternion: `SetAngle Z 90` sets one of them.
5. No `home` for these: `move_in` stores one on the first move.

**Model:** OpenMW 4e718b50 `transformationextensions.cpp:628` (`Rotate`: degrees x frame time, added to the reference's own angle).
**Tests:** `mw_script`: `Rotate Z 10` for 1 s gives 10 degrees. `mw_interaction_bevy`: a `STAT` in the set is listed with a pivot, a sign is not.
`mw_rpg_bevy`, real install: `arkn_door00` resolves by name; crank used, after 9 s it stands 90 degrees off, after 23 s back.
**In the game:** Arkngthand, E on the crank: both leaves open, stay about 5 s, close. Then the whole errand: Caius, Hasphat, cube, Hasphat, Caius.
**Risks:** a precombined static cannot be promoted (`stream.rs:2100`, logged): check for these two. The leaf may squeeze the player. Needs `OnActivate`, `MenuMode`, `GetSecondsPassed` first (F-use-scripts, F-script-reads).
**Not verified:** nothing run; that E cannot reach the load doors through the stone today.
**Docs:** row DQ-7; wiki `engine/interaction.md`, `rpg-and-scripting.md`; ledger `dialogue-quests.md`: no earlier try.
