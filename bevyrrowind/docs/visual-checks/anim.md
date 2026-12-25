# Visual checks: anim (animation lane, `docs/roadmaps/anim.md`)

Open visual checks of the animation lane (ANIM-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## ANIM-4: NPCs turn their heads to you (AN8 look-at + AN8b OpenMW head tracking)

Run: `owner_launch.sh view "Seyda Neen, Census and Excise Office"` (streamed with its actors, you start as the player;
Socucius at his desk, interior range 2.9 m; from the next dev build also `scene anim-look`, same setup), then
`scene wk-balmora` and press F11 to walk the player (a fixed-camera scene starts in free camera: nobody to look at;
exterior 5.7 m). Not `scene census`: it is the render scene (`--single-cell` skips actors; 2026-11-26 launch had no NPC).
Walk up to an NPC from the front. Look for: chest, neck and head turn smoothly to follow your eyes (head most, chest a
little), no snap when it starts or stops; walking past its side lets go (it releases at 90° from its facing, and the op
itself at 120° from the animated aim), no flip-flop when you stand behind it; sneaking unseen or stepping out of range
lets go; pick-up/let-go may lag up to 0.3 s (Morrowind's refresh). Close (A0) NPCs only. A/B: tunable
`mw.anim.head_track.on` (dev tunables panel). Known: beast heads aim ~5° low (head axis measured on human rigs).
Status: OK (owner 2026-11-26, exe c0df7ec9): interior (view Census and Excise Office) "yep all good"; exterior (wk-balmora + F11) "the walkers are fine".

## ANIM-1: loco2 gait picks + feet planted on the walk/jog blend (AN5b short list, AN1d)

Run 1: `owner_launch.sh clip-preview --browse "D:/Gamedev/Bevyrrowind/animation packs/generated/loco2"` (absolute
folder; C = candidates only). Short list (ledger AN5b): walk p16.cfg23.03/.01, walk back.free.00, strafe.l.s10.04/.05,
jog p45.05 + stride.1.03, jog back.s20.04, jog strafe.l.free.02; no usable sprint. Questions: (1) is one walk of
p16.cfg23.03/.01 good enough to ship? (2) one jog of p45.05/stride.1.03? (3) do the arms swing enough (MW swings wider)?
Run 2 (next dev build, GRAPH_FORMAT 16): `scene wk-balmora`, F11, walk then speed up into a jog. (4) no pelvis dip or
knee buckle while walk blends into jog? (5) feet stay put on sidesteps and backpedals (AN1d slides 2-3 cm there)?
Proof log: `walkers feet: ... unplanted` and `head track: player body present` lines in last.log. A/B: graph guard
`plant_speed` 0 (off).
Status: partial (owner 2026-11-26 sitting, run 2 on wk-balmora, dev exe 1c699df9, bake current, both proof lines
seen): (5) YES, "planted feet seem to be planted". (4) NOT JUDGED: the keyboard has no walk input, so the walk clip
and the walk->jog blend were never on screen ("the walk doesn't work because we don't have a specific button to just
walk, but it's alright"); stays open until the player can walk. In passing: "the animations (jog and sprint) are
still wonky, we'll have to find better ones (or generate them)". Run 1 (questions 1-3): NOT ANSWERED at the same
sitting: the review tool's UI was rejected (ANIM-6b). Overlay redone (AN46e): ask run 1 again after ANIM-6b (single
review reads `<clip id>   clip i / n` / `unrated   saved r of n` / `Y keep   N reject   M maybe   5 skate  6 slide  7 pop
8 pose   Z undo   G groups   Tab more`; proof line `browse overlay: ...`).

## ANIM-9: sit/stand batch 1 candidates (AN26a)

Run: `owner_launch.sh clip-preview --browse "D:/Gamedev/Bevyrrowind/animation packs/generated/sit1"` (absolute folder),
C = candidates, G on a group (groups = `seat.<family>[.old].<piece>.<band>`; verdicts land in `sit1/verdicts.toml`). Questions:
(1) G on `seat.chair.enter.front.seat48`: does any take sit down without the hips sliding or the feet skating? yes/no
(2) G on `seat.stool.enter.left.seat64`: does any take turn in 90 degrees and sit, feet stepping (not gliding)? yes/no
(3) G on `seat.chair.loop.rest.seat48` then `.fidget`: does any loop restart without a visible pop at the seam? yes/no
(4) G on `seat.floor.exit.front.seat14`: does any take stand up from the floor believably (no float, no snap)? yes/no
(5) G on `seat.chair.old.loop.rest.seat48`: does any take read as an old person? yes/no
Proof log: `browse grades: <n> clips graded, 0 gated` (136 clips in the folder) in last.log. Keeps = the hub sources and picks for AN26b.
Status: awaiting owner (AN26a). Skipped at the 2026-11-26 sitting: same tool, UI rejected (ANIM-6b). Overlay redone
(AN46e): ask after ANIM-6b. In group review the screen reads `<group>   group i / n` / `take k selected: unrated
saved r of 136` / `N reject   1-4 select   5 skate  6 slide  7 pop  8 pose   Z undo   Down next group   Tab more` (Y / M
once 2 takes are left; 5-8 tag why a take is bad, before its verdict key); each
verdict key answers with a large SAVED or NOT SAVED line. Second proof line: `browse overlay: ...`.

## ANIM-6b: side-by-side group review in clip-preview (AN10), readable overlay (AN46e)

Built: the browser's overlay is three short lines, a large SAVED / NOT SAVED line answers every verdict key, Tab
shows the details. Run: `owner_launch.sh clip-preview --browse "D:/Gamedev/Bevyrrowind/animation packs/generated/loco2"`
(absolute folder). It opens on one clip: `<clip id>   clip 1 / n` / `unrated   saved 0 of n` /
`Y keep   N reject   M maybe   5 skate  6 slide  7 pop  8 pose   Z undo   G groups   Tab more`. Press G: 2-4 takes
side by side, line 3 becomes `N reject   1-4 select   5 skate  6 slide  7 pop  8 pose   Z undo   Down next group   Tab
more`. Keys 5-8 tag why a take is bad (AN46c): line 2 then reads `unrated [skate]`. Questions:
(1) top of the screen: three short lines only, and you can tell which take is selected? yes/no
(2) press 2 then N: a large green `SAVED  take .. = reject` for 2 s, the take leaves, the rest close up in step? yes/no
(3) press Y while more than 2 takes stand: a large red `NOT SAVED: reject takes with N until 2 are left`? yes/no
(4) with 2 left, Y on one and M on the other: SAVED both times, and the next group opens by itself? yes/no
(5) at every moment, is it clear whether your verdict was saved? yes/no
Proof log: `browse overlay: <clip id>   clip 1 / <n> | unrated   saved ... | Y keep   N reject ...` in last.log (then a
`browse verdict:` line per verdict key, `browse key: <K> ignored` per key that does nothing).
Status: awaiting owner (AN46e built 2026-11-26; seen before ANIM-9 and ANIM-1 run 1, which use the same tool).
History: REJECTED at the 2026-11-26 sitting (exe 1c699df9, old overlay): "woah that UI is terrible and it's hard to
understand what's happening. No more wall of text in the test scenes please. I have no idea if my changes were
validated or not...". The old questions 1-4 were not answered. Evidence (`%TEMP%/bw-owner-2026-11-26-1957/last.log`,
3 min): 9 groups opened in list order, zero `browse verdict:` lines and no `verdicts.toml` in loco2: no verdict key
reached the tool, and nothing on screen said so (which keys were pressed is not known).

## ANIM-6c: mirror preview in clip-preview (AN46d)

Built: X shows the mirror image of the clip (or of every take of the group on stage), preview only. Same launch as
ANIM-6b: `owner_launch.sh clip-preview --browse "D:/Gamedev/Bevyrrowind/animation packs/generated/loco2"` (absolute
folder), asked right after ANIM-6b's questions. Questions:
(1) on a clip that goes to one side (Up/Down to a `strafe.l` activity), press X: the same move now goes to the other
side, line 1 ends with `[mirrored]` and a large white `MIRRORED  <clip>  (preview only, nothing saved)` shows? yes/no
(2) does the mirrored move look as natural as the original (no twisted arm or leg, feet still on the ground)? yes/no
(3) press Right, then Left: both clips play unmirrored (no `[mirrored]` on line 1)? yes/no
Proof log: `browse mirror: key X, 0 mirror candidates` in last.log at start (loco2 has no flagged clip today, so no
`mirror candidate (X)` hint shows there), then `browse mirror: <clip id> on` per press.
Status: awaiting owner (AN46d built 2026-11-26).

## ANIM-11: the player sits on a seat (AN26c2)
`owner_launch.sh view "Seyda Neen, Census and Excise Office"` (game location, player mode, default flags, third person). Picks are the provisional
ANIM-9 ones: judge the wiring (starts, lands, holds, leaves), not the takes. Questions:
(1) Stand in front of a chair, prompt "Sit", press E: does the character sit down onto the seat without a jump or a snap at the start? yes/no
(2) Seated: does the body rest on the seat (not floating above it, not sunk into it) in a calm loop? yes/no
(3) Press E or push the stick: does the character stand up and end beside or in front of the chair, without sliding through it? yes/no
(4) Sit again from the chair's left side: does the sit-down start from where you stand (no spin to the front first)? yes/no
Proof log: `player clips: N of M slot clips baked` in last.log, N and M both 48 higher than before (the 48 seat slots; N lower means the seat
bake is missing: `bevyrrowind bake`).
Status: FAIL (owner 2026-11-26 sitting, exe 1c699df9, bake of 19:28): "sitting doesn't work, I tried on many different
seats". Questions 1-4 not reached. Log `%TEMP%/bw-owner-2026-11-26-2003/last.log`: `player clips: 77 of 77 slot clips
baked`, 15 furniture placements indexed, 12 x `activate: Sit (furn_com_rm_chair_03 | furn_com_r_chair_01 |
furn_com_rm_bench_02, 0.9-2.1 m)`, each followed by `activation of <record>: default action`, then nothing: the use
reaches the default action and the sit never starts. The seat path after it (`sf_interaction_bevy` `activate.rs`
finish, `seat.rs` seat_requests / seat_offers / seat_events) has no log line and several silent exits (use refused,
no def or pose slot, seat use already pending, claim refused, no free entrance, `SeatRefused`): which one is not
known. Next: a headless repro in this cell + a log line per exit, then the fix (interaction crates). First or third
person at the time: asked. Replaces IN-32 question (4) "E leaves you standing".

## ANIM-12: attacks and hit reactions on Morrowind clips (AN34 + AN35)
`owner_launch.sh scene level-sparring` (synthetic greybox, muted; F11 player, F to draw). Not built yet: launch only after AN34 and AN35 are
committed. Look at the player's light attacks (LMB, each stick direction) and at the sparring dummy's swings landing on you. Questions:
(1) LMB: does the wind-up read before the strike (a visible pull-back) without looking slow? yes/no
(2) Does the strike snap (faster than the wind-up), the blade carrying a little past the hit (overshoot)? yes/no
(3) Does the recovery play out with no pop between the strike and the follow-through? yes/no
(4) Let the dummy hit you: is the reaction a short flinch that frees you quickly (~0.4 s), its side readable from the body kick? yes/no
Tune live if "no": `mw.combat.clips.rate.*`, `.accent.*`, `.react.*`. Proof log: `sparring: the player: hit N <tier> from the <side>` in last.log
(reactions fire); `player: N attack slot clips carry accents` with N > 0 once C4 puts the sword sheet on Morrowind sections (AN34b; 0 while UAL plays).
Status: planned (after AN34 + AN35; spec combat-adapter.md "Morrowind attack clips").

## ANIM-13: missing moves as key-pose clips (AN37)
`owner_launch.sh scene level-sparring` (10:00, clear, camera `behind`; same sitting as CB-1r; F to draw). Built: nine moves
Morrowind never had, as key poses on its own clips. **J** plays the next one on the player, once and in place (the body
doesn't travel yet: backstep, lunge and leap move it when their rules land); the line shows `J move: <name>` and `move n/9`.
Order: backstep, 1H guard, parry, riposte, parried recoil, kick, jumping chop, 2H guard, shield guard (guards hold 1.5 s).
Ask every question in third, then first person (Tab). Angles and times are first guesses: a "no" says which move.
(1) Do backstep, kick and jumping chop each read as that move (weight shift, limbs going the right way, no limb through the body)? yes/no
(2) Do the three guards (1H, 2H, shield) read as a braced guard, not a frozen idle? yes/no
(3) Do parry, riposte and the parried recoil read as a deflect, a stab and a knocked-open swing? yes/no
(4) Does every move blend in from standing and back out without a pop? yes/no
Reachable: `mw_bake` `every_pose_move_bakes_and_spans_its_keys` (all nine bake on `base_anim` from Morrowind clips, each humanoid
slot plays its move) + `mw_player_bevy` `each_pose_move_plays_once_in_the_full_body_slot` + `mw_exterior_bevy`
`the_moves_key_cycles_the_key_pose_moves_and_the_line_confirms_each`. Re-run `bevyrrowind bake` first. Status: awaiting owner (2026-12-01).

## ANIM-14: bed batch 1, lying loops (AN30a)

Built: 16 generated takes of a person asleep on their back (8 calm, 8 restless); no bed in the scene, the takes play on
the flat floor. Known and not asked: the body lies about 8 cm into the floor (the lift comes with the bake).
Run: `owner_launch.sh clip-preview --browse "D:/Gamedev/Bevyrrowind/animation packs/generated/bed1/_kimodo"` (absolute
folder), G on a group. Questions:
(1) G on `bed.lie.sleep.loop.ground0`: does any take read as a person asleep on their back (not a corpse, not a plank)? yes/no
(2) G on `bed.lie.restless.loop.ground0`: does any take shift in its sleep without a pop or a limb snapping? yes/no
(3) in either group: do the arms and legs rest in a natural place (no hand through the body, no twisted foot)? yes/no
Proof log: `browse grades: 16 clips graded, 0 gated` in last.log. A keep in the sleep group confirms the `lie.bed` hub.
Status: awaiting owner (AN30a generated 2026-11-27; after ANIM-9, same tool).

## ANIM-15: life lab, a daily-life chain (MQ19, bed chain MQ20)

`owner_launch.sh scene level-life` (noon, clear, camera `overview`; `--camera bed`, `bed-foot`, `chair`, `ledge` for close
views). Built: Elone runs a step list on greybox furniture and repeats it (~45 s): walk to the bed, lie down (generated
bed pieces, MQ20), lie 4 s, get up, walk to the chair, sit (the key-pose chair chain, BG-180), sit 4 s, stand, walk to the 1 m ledge,
where the jump down has no clip yet: a red `missing: ledge.jump_down.1m` label shows above her, nothing else plays.
(1) Does she lie down on the bed and get up again without her legs, back or arms passing through it? yes/no
(2) Does she sit on the chair's seat (not in front of it, not sunk into it) and stand up clear? yes/no
(3) Does each move follow the one before without a pop or a snap (stand -> lie -> lie still -> stand, stand -> sit -> stand)? yes/no
(4) At the ledge, does the red "missing" label show and does she just stand there (no other move in its place)? yes/no
Proof log (last.log): one `life steps: elone #0 join <from> -> <clip>: pose N deg max (<joint>), root N cm, yaw N deg` per
join, and `life steps: elone #0 step 9: no clip "ledge.jump_down.1m"` per round. Reachable:
`mw_exterior_bevy` `level::steps_reach_tests` (real bake: every step resolves on her body, the jump down reports missing,
the bed enter ends on the bed: pelvis 4 cm from its centre, 9 cm over the top, lowest body joint 4 cm over it (BG-179); the chair
enter on the seat: pelvis 0.1 cm off centre sideways, 3.9 cm toward the backrest, 5 cm over it; deepest joint (upper
spine) 0.2 cm in front of the backrest face). Headless join numbers: lie-down -> lie 0.8 deg, lie -> get up
0.0 deg, sit joins under 1 deg. Re-run `bevyrrowind bake` first.
Owner 2026-12-02: (1) yes, flows correctly, but she floats a bit above the bed (BG-179); (2) NO: the sit leans backwards
too much and the body clips the chair's backrest (BG-180); (3) yes; (4) yes. Status: partial.
Re-check 2026-12-02 (wt/bed-fit): Q1 (does she lie ON the bed now, not floating: BG-179) and Q2 (does she sit upright
against the backrest without passing through it: BG-180, all `seat.chair.b48` clips game-wide).
Owner 2026-12-02 evening: "all good" (Q1 lies on the bed, Q2 sits upright on the chair). Nitpick: near the chair she often
steps on it (foot IK) before turning 180 deg and sitting (BG-182). Status: pass.

## ANIM-16: animation hot reload in the life lab (MQ21)

Dev build, `owner_launch.sh scene level-life` (noon, clear, `--camera chair`). Built: saving the clip list re-bakes in
play and swaps the new clips into the open scene. While Elone runs her list, the session edits the checkout's
`bevyrrowind/base/animation/sources.ron` and saves: (a) slot `seat.chair.b48.loop` -> the fidget take
(`seat.chair.loop.b48.01`, file `...b48.01.bvh`); (b) a new slot `"ledge.jump_down.1m"` copying `traverse.vault`.
(1) After each save, does a "reloaded N clips" line show within a few seconds, the scene still open, no freeze? yes/no
(2) At her next chair sit does she play the other take, and at the ledge does the red "missing" label go and a move
play? yes/no
Proof log: `anim hot: re-baked in ...: N clips retargeted (M cached), ...` in last.log. Reachable: `mw_bake`
`content_data_real_install` (a VFS manifest swaps a slot's clip, a manifest-only slot plays by name, a re-bake of one
changed slot runs 1 retarget per skeleton). Status: awaiting owner.

## ANIM-17: automatic key poses beside the hand-fitted ones (MQ22)

Dev build, `owner_launch.sh scene level-life --camera beds` (noon, clear; then `chairs`). Built: the bed and chair chains
again from key poses no one typed numbers for (a Kimodo frame fitted to the furniture's data by `motiongen` fit.py:
nothing inside the furniture, the right body parts resting on it, seated upright, lying flat). Two Elones run the same
chain: the front one (blue bed, orange chair) on the hand-fitted clips you passed in ANIM-15, the back one (green bed and
chair) on the automatic clips. One take per piece, chosen by a script (fewest frames inside the furniture), not by an agent.
(1) Does the back Elone lie down, lie and get up on the green bed as well as the front one? yes/no
(2) Does she sit on the green chair as well as the front one (upright, nothing through the backrest)? yes/no
(3) Anything she does worse than the front one? (name it, or no)
Reachable: `mw_exterior_bevy` `level::steps_reach_tests` (both chains resolve on Elone's body and land on their own
furniture from the real bake). Status: **PASS** (owner 2026-12-03: yes, yes, nothing worse).

## ANIM-18: creatures on UniMate clips beside their own (MQ25)

Dev build, `owner_launch.sh scene level-creature` (noon, clear; cameras `guar`, `nixhound`, `mudcrab`, `overview`). Built:
idle, walk and attack made by UniMate (an any-skeleton motion model) on each creature's own skeleton, between that
creature's own Morrowind poses. Each creature stands twice: west (blue post) on Morrowind's clips, east (green post) on
the UniMate clips, same loop at once (idle 4 s, walk 5 s toward you, attack, idle 2 s), foot placement on for both. One
take per action, picked by a script (gates, then the least jitter). The script's numbers say the generated walks slide
their feet more than Morrowind's (foot placement should hide some of it); the cliff racer is left out (BG-185).
(1) Does each green creature idle, walk and attack as a believable animal of its kind (no jitter, no limb through the
body)? yes/no, per creature if they differ
(2) While walking, do the green creatures' feet stay planted about as well as the blue ones'? yes/no
(3) Is any green clip better than Morrowind's own (which creature, which action)? name it, or no
Reachable: `mw_exterior_bevy` `level::creature_lab_reach_tests` (each twin's clips resolve on its own body from the real
bake, the UniMate ones cooked on the creature's skeleton, never retargeted; foot placement on all three). Status:
FAIL (owner 2026-12-03): the green (UniMate) creatures are very bad: they slide, feet not planted, sudden jumps (BG-194).

## ANIM-19: everyday actions, first ambient batch (MQ23)

Dev build, `owner_launch.sh scene level-life-actions` (noon, clear; camera `morning`, then `waiting`, `greet`, `fire`,
`furniture`, close-ups `wall-bar` and `bench-bed`). Built: 28 NPCs, each looping one everyday action with short pauses,
all made by the pipeline tonight with no agent picking by eye (Kimodo takes that start and end on the standing pose,
8 takes per action, the take with the least foot skate kept; furniture pieces from automatic key poses, as ANIM-17).
Rate each numbered action reject / maybe / keep (left to right as the camera sees it):
- `morning`: 1 stretch, 2 yawn, 3 rub neck, 4 wipe brow, 5 scratch head, 6 look up at the sky, 7 look around.
- `waiting`: 8 cross arms, 9 hands on hips, 10 shiver, 11 nod off standing, 12 drunk sway, 13 bow, 14 point.
- `greet`: 15 wave, 16 beckon, 17 startle at a noise, 18 flinch, 19 kneel and inspect the ground, 20-21 a pair talking
  (explains / listens and answers).
- `fire`: 22-23 warm hands (both sides of the fire), 24 sit on the ground by it (older sit1 floor pieces).
- `furniture`: 25 lean back on a wall, 26 lean on a bar, 27 sit on a bench, 28 sit on a bed edge.
(1) Your reject / maybe / keep per number. (2) Does any action pop when it starts or ends (back to standing)? (name it,
or no) (3) Do the furniture users lean and sit on their boxes, not in or beside them? yes/no
Runner-up takes per action (to swap a reject): `animation packs/generated/life1/picks.json`.
Reachable: `mw_exterior_bevy` `level::life_actions_reach_tests` (every step resolves on each NPC's own body from the real
bake, free actions end on their spot, furniture pieces land on their boxes). Status: FAIL (owner 2026-12-03): the actions themselves are mostly fine, but every
entry/exit from standing idle slides the feet sideways to a new stance and drifts the body (BG-192); furniture users jitter and the
bar user slides to the counter instead of stepping (BG-193). Per-number ratings not given; re-check after the fix.
**Re-check (BG-193, 2026-12-03, branch wt/foot-lock), awaiting owner.** Same scene and cameras. Built: the bake now
locks planted feet and refuses a clip whose feet still slide (that slot then shows a red `missing` label); the wall,
bar, bench and bed-edge users were regenerated so they stand where their feet will stay, then lean or sit over planted
feet. Measured (life_joins, real bake): foot drift while planted 11-50 cm -> 0.0-1.4 cm on the furniture pieces, 1-2 cm
-> 0.1 cm on the standing actions. Known: 24 (sit on the ground) has no stand-up yet (red label, refused). Questions:
(1) Close-up `wall-bar`, `bench-bed`: do 25-28 lean or sit down and stand up with their feet staying put? yes/no
(2) Does any of them still jitter on the furniture? (name it, or no) (3) Any standing action (1-23) whose feet move
while they should stand? (name it, or no). Reachable: `level::life_actions_reach_tests` (all four stations land; only
24's exit is expected missing). **Owner 2026-12-03 re-check: PARTIAL.** (1) yes, feet stay put on 25-28. (2) the furniture users still move too much, jittery (people move a little, not this much): BG-201. (3) no, standing actions all good. Note: the bar lean doesn't step forward, he just stands in place: the scene starts each user on its mark, so the walk to the entry point (the step) is never shown; walk-in needs the stop clips (queued B4).
**Re-check 2 (BG-201, 2026-12-03, branch wt/loco-starts), awaiting owner.** Same scene, close-ups `wall-bar` and
`bench-bed`. Built: the four hold loops (25 wall lean, 26 bar lean, 27 bench, 28 bed edge) were remade with Kimodo as
calm 8 s holds (breathing, small weight shifts), pinned exactly on the pose the sit-down or lean ends on, so the hold
starts and ends on that very pose; each hold now plays one whole pass before the stand-up. Measured: jerk p99 152-279
-> 58-125 (the bar lean, keyed every 2 s to keep its forearms on the counter, is the busiest at 125); joins 0.8-4.1 deg.
Still as before: they start on their mark (no walk-in yet). Questions: (1) Do 25-28 now hold still the way a person
leaning or sitting does (a little movement, no jitter)? yes/no, or name the one that still jitters. (2) Any pop when
the hold starts or when they stand up? (name it, or no) (3) Do the bar user's forearms stay on the counter (not in it)?
yes/no. Reachable: `level::life_actions_reach_tests` (all four stations land on their boxes from the real bake). **Owner 2026-12-03 re-check 2: PASS.** (1) yes, they hold still. (2) no pop. (3) not answered. Still no walk-in (needs the walk stop clips, BG-200).

### ANIM-20: walk, jog and sprint, the new moves against Morrowind's (`owner_launch.sh scene level-gait-lab`)
- Kind: test scene `level-gait-lab` (after a `bevyrrowind bake` with the `scrib-motiongen` library holding `generated/loco3/`; without it the first row changes nothing), noon, camera `start`, you in third person on flat ground.
- Panel only (Insert, pad L3+R3; `levels/gait-lab.kit.ron`), no keys. "Moves": Morrowind's (the game now) or the new ones (`anim.gait.new_loops`, off by default). "Pace": what moving does, walk, jog or sprint; here it decides, not the sprint button.
- Do: unarmed, pick a pace, close the panel, move; then the other moves at the same pace. Look from behind and from the side.
- **FAIL (owner 2026-12-07), the same new clips against the November loops:** "elbows very high and far away from the body, the running is very stiff and the walking is feminine for a male character" (`docs/reviews/loco-session-postmortem-2026-12-07.md`). The clips have not changed since. New here: they stand against Morrowind's.
- Reachable (headless): `mw_exterior_bevy` `level::gait_lab::tests` (rows bound, the switch moves, each pace gives its command and speed). That the new clips play needs the bake: not tested in the scene.
- Ask (yes/no): (1) With the new moves, does the body face where you go, and do the feet stay put on the ground? (2) With the new moves, do the arms and the back look natural (elbows close to the body, not stiff)? (3) Are the new moves better than Morrowind's at walk, jog and sprint (if only at some, which)?
- Status: awaiting owner (2026-12-25), against Morrowind's moves.

### ANIM-21: raw turns, starts, stops and pivot (`clip-preview --browse "<repo>/animation packs/generated/pivots1"`)
- Kind: raw takes, 3 per move, before any wiring; the viewer locks no feet.
- **Owner 2026-12-07: 18 keep, 1 maybe, 5 reject** (`verdicts.toml` in the pack folder). Keep: turn.left.180 00 02, turn.left.90 00 01 02, turn.right.180 01 02, turn.right.90 00 02, walk.pivot.180 00 01, walk.start 00 01, walk.stop.left 00 02, walk.stop.right 00 01 02. Maybe: turn.left.180 01. Reject: turn.right.180 00, turn.right.90 01, walk.pivot.180 02, walk.start 02, walk.stop.left 01.
- Take 02 of every turn is a keep that the cook still refuses (feet lift only 1-5 cm, BG-252 on wt/pivots). Next: wired on NPCs, then looked at in the game.

### ANIM-22: NPCs turn in place with your clips (`owner_launch.sh scene level-turns`)
- Kind: test scene `level-turns` (dev build, after a `bevyrrowind bake`), noon, cameras `row` and `feet`. Five NPCs turn on their spot every 3 to 4 s, there and back; from the left 90, 175, 120, 140 and 70 degrees. Kit key (`levels/turns.kit.ron`): `Alt+5` turn clips on / off; the toast names the arm (`Turn clips: ON -> OFF`).
- Built: standing NPCs with a sheathed weapon turn by 60 degrees or more with the turns you kept in ANIM-21 (left 90 take 00, right 90 take 00, left 180 take 00, right 180 take 01); angles in between stretch or shrink the nearer one. Smaller turns and a drawn weapon turn as before. The player is unchanged.
- Do: half a minute with the clips on, then `Alt+5` (the turn as it was) and `Alt+5` again. Look at the feet.
- Reachable (headless, real install and bake): `mw_exterior_bevy` `level::turns_tests::every_turn_clip_plays_in_the_scene_and_none_with_the_toggle_off`. Feet measured: `mw_walkers_bevy` `turn_clips_real_tests`.
- Ask (yes/no): (1) With the clips on, do the feet step and stay put while they stand, without sliding? (2) Do the turns join the standing without a pop at the start and the end? (3) Do the in-between angles (the middle NPC and the one to its right) look as natural as the 90 and the half turn?
- Status: awaiting owner (2026-12-08). Not seen in the game.
- **PASS with a defect (owner 2026-12-08, 82ea55fe):** "it's good but they have this little 'jolt' at the end when their animation will blend suddenly with their idle pose" (BG-257). **Jolt fixed, PASS (owner 2026-12-08, f029d276 on `wt/joins`):** the jolt at the end of a turn is gone ("yes, well done"), the end looks natural, not slow or floaty ("yeah good"), the feet stay put ("yes").
- **Seen again (owner 2026-12-08, 19daf5c6, graphs as files):** stand and turn as before: yes; a live graph edit arrives and goes back without a restart: yes. But "some jumps and jolts still", "very noticeable" from the turn to the idle on 2 of the 5 (BG-265, open).
- **Awaiting owner again (2026-12-08, BG-265; run `bevyrrowind bake` first):** each turn now starts and ends in the idle's own pose, closed at the bake while the feet step. Ask: (1) Is the move from the turn to the idle gone on all five, most of all the right turns? (2) Do the last steps of a turn look natural, not reaching or hurried? (3) Do the feet still stay put while they stand?
- **PASS (owner 2026-12-08, fa46c915, window of 15:46):** "yeah good. there's still like a microstutter at the very end of the clip - when starting the idle, but it's slim and it will do for now"; last steps "yep good"; feet stay put "yeah". A window at 15:03 had no working animations (stale graph format) and does not count.

### ANIM-23: the hips on slopes and stairs, the lean into starts, stops and turns (`owner_launch.sh scene level-body-lab`)
- Kind: test scene `level-body-lab` (dev build, after a `bevyrrowind bake`), noon, you in third person. Kit key (`levels/body-lab.kit.ron`): `Alt+5` hips follow the feet, `Alt+6` lean into starts, stops and turns, each on / off (both start on since the PASS; off before); the toast names the arm. Panel (Insert): `Lean strength`, 0-2.
- Built: going uphill or upstairs the hips no longer sink to the lower foot but stay up as far as the standing legs allow. At a walk uphill the body bobs a few mm more per step.
  The lean: the body tips 2-4 degrees toward where it speeds up, back as it brakes and inward in a bend, the head level and the standing feet in place. A sprint start jolts the hips 2.6 mm more. None in first person.
- Do: walk, jog and sprint up the yellow ramp (left) and the blue stairs beside it, and down again; `Alt+5`; the same again. Downhill hardly differs.
  Then on the flat, `Alt+5` off: start, stop and turn at a walk, a jog and a sprint; `Alt+6`; the same again.
- Reachable (headless): `mw_player_bevy` `tests_body_lab`. Measured: `mw_graphs` `slope_walk::hips_over_the_feet`, `slope_walk::sway`.
- Ask (yes/no): (1) Up and down the ramp and stairs: with `Alt+5` on, does the walk look less crouched, with the feet still on the ground? (2) Does the body bob more than you like at a walk uphill? (3) Start, stop and turn at a jog: with `Alt+6` on, does the body lean into it without looking drunk or stiff? (4) Do the controls feel exactly the same on and off?
- **PASS (owner 2026-12-08), hips and lean:** "I think it's alright for both. The hips is not very noticeable but I think it works." Both are on by default since. Seen on the player only, not yet on NPCs.

### MOVE-PK: slide, long jump, roll, wall run (`owner_launch.sh scene level-parkour`)
- Kind: test scene `level-parkour` (dev build, after a `bevyrrowind bake`: five new clips), 10:00, clear, you are the player. Panel (Insert): the moves on / off (`move.freerun.enabled`; on here, off in the game), slide length, time on a wall, extra speed, time until top speed, how early to crouch for a roll.
- Built: four lanes straight ahead, one move each: a low beam, three gaps, a 4 m drop, a pit beside a wall. The body shows a slide, a roll and a wall run for each side.
- Do: hold sprint down each lane. Green: crouch before the beam. Blue: jump at each edge. Orange: jump off, crouch just before the ground. Purple: jump at the edge close to the wall; jump again to leave it.
- Reachable (headless): `mw_exterior_bevy` `level::parkour_lab_tests`. That the clips look right on the body: seen by nobody.
- Ask (yes/no): (1) Does every move start when you mean it, and never when you do not? (2) Do they go about as far as they should? (3) Does the body fit the move? (4) Does the speed that builds up feel good?
- Status: awaiting owner (2026-12-25).

### ANIM-24: a body that stops steps, it does not slide (`owner_launch.sh scene level-steps`)
- Kind: test scene `level-steps` (dev build, after a `bevyrrowind bake`), noon, cameras `row` and `feet`, F11 for the player on the same floor. Panel (Insert): `Step into the stance` on / off (`anim.steps.on`; on in this scene, off in the game), time of a step, lift, how near a foot stays; `Set off on the nearer foot` on / off (`anim.steps.start_phase`; the same); `First and last step from the walk's own clip` on / off (`anim.steps.clip_parts`; the same).
- Built: when somebody stops, each foot stays where it stands; one that is more than 8 cm off its place is lifted and set there, one after the other, 0.28 s each. The same after a small turn or a push. Everybody has it, the player too.
- Do: half a minute on the four people's feet as they stop; the switch off, and on again; then F11 and walk, run and stop yourself.
- Reachable: the ways, speeds, stops and panel rows by `mw_exterior_bevy` `level::foot_steps_tests` (files alone); that every NPC settles by steps needs the install and the bake (same file, skips without them; never run yet).
- Ask (yes/no): (1) With the steps on, do the feet stay put on the ground when somebody stops, and step into place one after the other? (2) Does the step after the stop look like a person settling, not like a stamp or a limp? (3) Does your own character still stop as directly as before? (4) When somebody sets off, does one foot stay on the ground while the other steps? (5) With First and last step from the walk's own clip on, does setting off look more like a real step than with it off?
- Status: awaiting owner (2026-12-25). Not seen in the game.
