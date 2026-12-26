# Visual checks: NPC AI (superfargoth `docs/specs/ai.md`, prefix `AI-`)

## Synthetic scenes (framework examples, no game data)

### AI-1: AI debug overlay on a synthetic trace (`cargo run -p sf_ai_bevy --example ai_overlay --features debug`, slice AI3)
Status: **awaiting owner** (built and headless-tested 2026-11-09; nothing decides in game before AI4/AI6, so the
trace is pushed at startup: the overlay shows only what the store holds). Backtick opens the console, WASD flies.
1. Click the left capsule, type `ai.select`: amber ring at its feet; above its head, facing the camera, four lines:
   `ai 000...a1 (watched)`, `#110 t2 plan kept_not_better`, `plan [p_wander] | paused`, `op wander running`.
2. `ai.select a2` (middle): red ring, `plan no_plan`, `plan -`, `op -`. `ai.select a3` (right): grey ring,
   `no decision traced yet`. `ai.trace` prints the steps (a1: two lines, `rej be_guard:patrol pre0`).
3. `ai.gizmos off` hides it, `ai.gizmos on` brings it back; `ai.select off` removes it. Look for: text readable
   from ~5 m, not mirrored, follows the camera when you fly round; nothing drawn on the unselected capsules.

## Game scenes

### NV-1: baked navmesh tiles drawn over Seyda Neen (`owner_launch.sh view "Seyda Neen" --hour 12`, slice NV4c)
Status: **confirmed by owner 2026-11-18 (Balmora: `nav.stats` good, `nav.draw tiles` shows tiles streaming and following the terrain).** Two earlier causes fixed: (1) 2026-11-17: outlines follow Detour's detail mesh instead of coarse
polygon edges; (2) 2026-11-18: `NavSpace::build` (`mw_bake/src/nav.rs:298`) listed level-0 terrain tiles 128 m off per axis
(`tx*256` instead of `TileCoord::origin()` = `tx*256-128`), leaving ~3/4 of exterior land without terrain polys; fixed and
exterior navmesh re-baked (80,892 tiles rebuilt). Roofs: Recast keeps every walkable
surface (unreachable islands are standard; pruning from pathgrid seeds is a possible later option).
1. Type `nav.draw tiles`: humanoid tile outlines (19.2 m tiles) out to ~256 m around you, walls brighter; tiles fill in
   over a second or two (4 per frame). Walk or fly ~100 m: new tiles appear ahead, far ones drop behind.
2. Type `nav.stats`: `nav: N tiles (class 0: N) ...; ring: 0 pending, E empty, U unbaked, 0 failed, L loaded, D dropped`.
3. Look for: outlines lie on the ground (not floating or offset by a cell), cover streets and the dock, stop at house
   walls and water; nothing over rooftops you can't reach. `nav.draw off` hides them.

### NV-2: NPCs walk smoothly on the fixed tick (`owner_launch.sh view "Balmora" --hour 12`, slice NV7a)
Status: **confirmed by owner 2026-11-18 (Balmora).** NPC movement moved from frame rate to the 60 Hz tick
with interpolation, and their physics capsules now follow the tick pose (the old AN-7 lead was deleted).
1. Watch street walkers uncapped (high fps), then cap to 30 fps if your build has the cap key/flag: no judder, stepping
   or foot sliding at either rate; turns stay smooth.
2. Walk away until NPCs freeze (processing range) and come back: no pop or slide when they wake.
3. Knock one down / ragdoll it and let it get up; throw a ball at a walker: capsule sits on the body, no snap.
4. Fly the camera into a walker's path: it still steps around the camera.

### AI-2: wanderers run the HTN wander/idle methods over the navmesh (`owner_launch.sh view "Balmora" --hour 12`, slice MA3)
Status: **confirmed by owner 2026-11-18 (Balmora): nobody frozen, NPCs follow the drawn paths, log line OK, `nav.draw paths` correct.** Rhythm (point 3) not commented. Ground wanderers now plan with `mw_ai::methods` (HTN over `sf_ai`) and walk
`sf_nav` navmesh paths (`NavCorridor`); the pathgrid is only a fallback (fliers, unbaked cells).
Log: `ai: N wanderers on navmesh, M on pathgrid fallback (since start: X navmesh walks arrived, ...)`: N most wanderers, X rising.
1. Street wanderers walk smooth paths to points near their spawn, stop, sometimes fidget, then walk again.
2. Nobody stands frozen for long, walks into walls, or leaves its area. `nav.draw paths` shows the paths.
3. Fidgets vary (never the same one twice in a row). Is the walk/pause/fidget rhythm right? (Plain pauses are 2-5 s,
   not OpenMW's per-tick re-roll; say if NPCs fidget too often or too rarely.)

### AI-3: perception gizmos and NPCs noticing the player (AI26 + AI8, 2026-11-25)
- Kind: game, dev build (`dev` now enables `sf_ai_bevy/debug`). `owner_launch.sh view "Seyda Neen" --hour 12`, then
  again at `--hour 23`. Third person (F11). Console: `ai.perception on`, `ai.select` + click an NPC.
- Look for: grey cones with ground arcs at each NPC; walking into a cone turns it yellow → orange → red with
  "<band> N%" rising; a sphere where it last saw you and "LKP ... s ago" growing behind cover; "search held" + ring
  while it searches (it walks to the spot, looks around, widens, gives up after ~30 s, then wanders); "light N%"
  over the player dropping in shade / at night (pitch dark = unseen, known until crime LW4); sprinting/landing
  leaves blue rings sized to the noise reach (run 12 m, sneak 2 m), fading in ~2 s; text never overlaps `ai.gizmos`.
- Log: none required. Status: awaiting owner (gameplay-roadmaps-5).

### AI-11: perception lab, controlled cases (AI47, owner request 2026-11-25)
- Kind: level, dev build. `owner_launch.sh scene level-perception` (overview) or `level-perception-{light,cover,
  hearing,search,impacts}` (one camera per area; hour 23, clear; gizmos on via `--set ai.perception=true`). F11 drops
  the player; Ctrl hold sneak, Shift hold sprint, V throws a ball.
- Light: walk each lane north to its guard: the lit lane's band rises early (~12 m post) and fast, the dark one late or
  never; "light N%" higher in the lit lane. Cover: walk the white line: band stays down behind the wall, rises in line
  with a gap; the LKP marker stays at the gap. Hearing: cross the 4/8/14 m stripes: run heard at 4 and 8 not 14,
  sneak never, sprint at 14, walk 4 only; rings show each step's reach; hearing alone tops out at Curious.
- Search (AI47b, 2026-11-25): the level now has a navmesh; the search guard should leave its post and walk around the boxes. Log: `nav: level tiles 60 in X ms`. Impacts make no noise yet (IN18).
- Status: owner 2026-11-25 "worked, too early to tell"; owner 2026-11-26 (after AI47b, AI8i, AI8h2, MA18): "all good": OK.

### AI-12: sneaking hides you from sight (MA18 + LW4, owner request 2026-11-25)
- Kind: level, dev build. `owner_launch.sh scene level-perception-light` (hour 23, clear, gizmos on). F11 drops the player.
- Dark lane (x -72, guard-dark): walk north to the guard upright, then again holding Ctrl. Sneaking: his meter fills
  clearly slower and he notices you much later (headless: 1.00 vs 0.24 at 90 ticks in 0.40 light). Lit lane (x -48):
  sneaking still slows it, less. Sprinting gives you away (fast movement reveals). Behind him you stay hidden longer.
- Weights are Guess tunables `crime.stealth.*`, live since LW4b2 (e.g. `--set crime.stealth.crouched_concealment=60`). Morrowind's sneak skill formula is MA5.
- Status: owner 2026-11-25 "seems to work but no guard is ever moving": Curious/Suspicious reactions never built (AI8h1/h2), search guard didn't search (AI47c diagnosis). AI8h2 + AI8i done 2026-11-25: re-check: a guard at Curious turns to face you, at Suspicious walks ~3 m toward where he saw you and stands facing it, then walks back to his post when the band drops.
- Verdict owner 2026-11-26: OK ("when they are suspicious they step toward me, look around and walk back"). Alerted guards stand still: expected, Alerted response = AI29 (warn, pursue) and combat (MA4d, MA10).

### AI-13: NPCs greet the player (MA4c2, 2026-11-26)
- Kind: game, dev build (voices on: they are dev-only). `owner_launch.sh view "Seyda Neen" --hour 12 --sound`, F11 drops
  the player (the free camera is never greeted). Wandering NPCs around the lighthouse and the docks.
- Proof log line: `greeting: N greeted (M without a voice)` (first greeting, then each time the total doubles; M > 0 is
  an NPC with no voiced Hello, e.g. most creatures).
- Q1: walk up to a wandering NPC (within ~2.5 m for a typical Hello 30): does it stop, turn its body to face you and say a
  greeting? yes/no
- Q2: stay near it, step around it within ~7 m: does it NOT greet a second time, and walk on after ~4 s? yes/no
- Q3: walk ~8 m away and come back: does it greet again? yes/no
- Q4: approach one from behind: does it turn around smoothly (no snap)? yes/no
- Status: FAIL (owner 2026-11-26, dev exe at 1c699df9): "doesn't seem to greet me no ... don't think I saw them
  turn smoothly either". Log `%TEMP%/bw-owner-2026-11-26-2011/last.log`: player body present, 30 movers, head track
  "1 tracking the player", no `greeting:` line: no greeting ever started. Cause and fix: see the re-check below.
- Re-check (fix 2026-11-26, AI-13 fix commit): the greeting read "fully noticed" (the Alerted awareness band) as "in
  combat", and a player in plain view reaches Alerted within a second, so the greeting reset every tick. Now only a
  `Fight` directive is combat. Same scene and command. An NPC greets ~2 s after it first sees you (it looks, may step
  toward you, then greets): stand in front of it for 3 s. New proof line, logged before any greeting:
  `greeting: N in reach (C in combat, P other package, U not seen, H player hidden or dead), G greeting` (N > 0 once
  you stand within ~2.5 m of an NPC), then `greeting: N greeted (M without a voice)`. Q1-Q4 as above.
- Status (re-check): awaiting owner.

### AI-14: far NPCs run at tier 0 and come back without a pop (AI10c2, 2026-11-26)
- Kind: game, dev build. `owner_launch.sh view "Balmora" --hour 12` (exterior, noon), F11 drops the player.
- Proof log line: `tier0: N logical, Q queued, P placed (X other-space)` with N > 0 (NPCs past the AI radius are
  tier 0: they stand where they are, their state runs on the world graph; one line a second at most).
- Q1: from the bridge, watch NPCs more than ~100 m away for 30 s: does any jump from one place to another while you
  watch? (expected no)
- Q2: walk toward a far NPC: does it start moving normally when you get near, with no pop? (expected yes)
- Q3: turn away for 10 s and back: is every nearby NPC still there, none vanished? (expected yes)
- Status: Q1 PASS (owner 2026-11-26, exe 1c699df9: "I don't see far npc jumping from place"; proof `tier0: 498
  logical, 0 queued, 49 placed`). The owner saw far NPCs "slide. Then they are animated as I get closer" and accepts
  sliding at that distance. Q2 covered by that remark (no pop reported); Q3 not answered: stays on the to-check list.

### AI-15: NPCs keep their place when you leave and come back (AI10c3a, 2026-11-26)
- Kind: game, dev build. `owner_launch.sh view "Seyda Neen" --hour 12` (exterior, noon), F11 drops the player.
- Proof log line: `actors: N poses kept at unload` with N > 0 once the village unloads (one line a second at most).
- Q1: watch where a wandering NPC stands, run ~300 m away along the road until the village is out of sight, come
  back: is it where you left it (or a few steps from there), not back at its original spot? (expected yes)
- Q2: same for its facing: does it face the way it did, without a snap when you arrive? (expected yes)
- Q3: is every NPC of the village still there? (expected yes; known gap AI10c3b: one that walked into a
  neighbouring cell may be missing until that cell reloads)
- Status: Q3 PASS (owner 2026-11-26, exe 1c699df9: "nobody seems missing"). Q1-Q2 NOT TESTED: no `actors: N poses
  kept at unload` line, the village never unloaded in a 2.5 min run. Stays on the to-check list (run ~300 m away first).

### AI-16: an NPC that walks across a cell border stays (AI10c3b2, 2026-11-27)
- Kind: game, dev build. `owner_launch.sh view "Seyda Neen" --hour 12` (exterior, noon), F11 drops the player.
- Proof log line: `actors: N re-homed` with N > 0 once an NPC has crossed a cell border (one line a second at
  most; `, M without a held placement` after it = M bodies the fix cannot move yet, report M).
- Q1: follow an NPC that walks along the road out of the village until it has gone ~50 m, then run on past it
  ~150 m so the village behind unloads while the NPC stays in view: is it still there? (expected yes)
- Q2: while you follow it, does it keep walking smoothly, with no jump or one-frame flicker anywhere along the
  road? (expected yes)
- Q3: go back to where that NPC started: is there no second copy of it standing there? (expected yes)
- Status: awaiting owner. Headless: the swap on a hand-built cell tree (AI10c3b2) and one test against the real
  streaming runtime (AI10c3b3: the body outlives its home cell, no twin when it reloads).

### AI-17: a far NPC walks into the loaded town without a pop or a twin (AI10c3c2b2, 2026-11-27)
- Kind: game, dev build. `owner_launch.sh view "Balmora" --hour 12` (exterior, noon), F11 drops the player.
- Do: walk through Balmora for ~30 s (so its NPCs get bodies), run ~300 m out along the road north until the town
  is out of sight, wait ~30 s, then come back and stand at the town's edge looking into the streets for 60 s.
- Proof log line: `ai.tier0: N bodies spawned into loaded cells, M kept placements moved` with N > 0 (an NPC that
  walked into a loaded cell while it had no body got one at once); `ai.stats` prints the same counts.
- Q1: while you watch the streets, does any NPC appear out of nothing in front of you? (expected no: they appear
  only out of view)
- Q2: do you see the same NPC twice (two copies standing or walking)? (expected no)
- Q3: do NPCs walk in from the side streets as you wait, rather than the streets staying empty? (expected yes)
- Status: awaiting owner. Headless: three scenes on the real streaming runtime (AI10c3c2b1) and their counts
  (AI10c3c2b2: one crossing write and one spawn per walker).

### AI-18: an NPC sent through the lab's load door goes in out of view (AI12h, 2026-11-29; in the lab AIL-4, 2026-12-01)
- Kind: game test scene, dev build. `owner_launch.sh scene level-ai` (AI lab, noon, clear, labels on). Later
  in-context check, once this passes: Balmora, `ai.sendto Balmora, Eight Plates` from the console.
- Do: aim at Fargoth near the start and press Select nearest (Alt+5), then Through the load door (Alt+8): the toast
  answers `fargoth -> Balmora, Eight Plates`. Follow it to the yellow facade (camera `load door`) and watch it stand
  at the door while you look; turn away for ~5 s, then go through the load door yourself (it leads into The Eight
  Plates; nothing leads back to the lab: relaunch).
- Proof log line: `ai.links: N crossed, M held seen, K refused` with N >= 1 and M >= 1 (it waited while seen).
- Q1: while you watch, does it stand at the door rather than vanish in front of you? (expected yes)
- Q2: once you looked away and went in, is it inside The Eight Plates? (expected yes)
- Q3: is it there exactly once, and is there no copy of it left standing in the lab? (expected yes)
- Status: **FAIL 2026-12-01** (owner, exe main 7406906a, scene level-ai): Q1 yes (waits at the door while watched); Q2 no, it was not inside The Eight Plates (BG-162). Owner: NPCs should not wait for the player to look away; they go through in view.

### AI-20: an NPC told to sit takes a free seat in the lab and sits on it (AI14h, 2026-11-29; in the lab AIL-4, 2026-12-01)
- Kind: game test scene, dev build. **Bake first** (`bevyrrowind bake`: a stale bake loads 0 seat clips, BG-84).
  `owner_launch.sh scene level-ai` (AI lab, noon, clear, labels on). Later in-context check, once this passes: The
  Eight Plates, `ai.use seat` from the console.
- Do: aim at Fargoth near the start, Select nearest (Alt+5), then Sit on a free seat (Alt+9): the toast answers
  `fargoth -> a seat (N within 70 m)`. Follow it to the roofed seats room (camera `seats`: two chairs, a bench) and
  watch it sit. Then Next (panel, NPC tab) to another NPC and Alt+9 again.
- Known gap: the seat's own collision may nudge a seated NPC off its frame (BG-98); note it, it is not this check.
- Q1: does it walk to a free seat (not one someone already sits on) and sit down on it? (expected yes)
- Q2: once seated, does it stay sitting, facing out of the seat, without sliding or jittering? (expected yes)
- Q3: told the same on a second NPC, does it pick another free seat rather than the first one's? (expected yes)
- Status: **FAIL 2026-12-01** (owner retry, sword sheathed, exe main 7406906a, scene level-ai): Q1 fargoth walks to a seat but stays standing in front of it, no sit pose; Q3 the second NPC goes to the same seat, bodies overlap (BG-165). First run: every Alt+9 fell while the sword was drawn and combat held the NPCs (BG-157). The lab has no navmesh resident (614 tiles unbaked, BG-166).

### AI-19: NPCs notice and answer you, each by its temperament, in the AI lab (AI28-AI50, AI20g, MWR1c, 2026-12-01)
- Kind: game test scene, dev build. `owner_launch.sh scene level-ai --sound` (as AI-21; sound on: the lines are the
  check), camera `reactions`, noon, clear. Game keys only: F draws the sword, E uses (a carryable lamp: hold E, Snuff).
- Do: (1) stand right in front of the scholar (ienas sarandas, west) ~15 s; (2) step back to ~8 m from the guard
  (hlaalu guard) and press F; (3) sheathe, walk to house 1 on the street and stand by its bed ~40 s while the
  shopkeeper is at the counter; (4) Dusk 19:00, wait for the lamps, snuff one while the lamplighter is near it.
- Q1: in front of the scholar, does it ask what you want, and if you stay, cry out as if to run? (expected yes)
- Q2: sword drawn ~8 m from the guard, does it walk toward you? (expected yes; it stops ~6 m off, where combat takes it)
- Q3: after ~30 s by the shopkeeper's bed, does the shopkeeper call out at you? (expected yes)
- Q4: snuffing a lamp near the lamplighter, does it turn its head to the lamp for a few seconds? (expected yes)
- Status: **FAIL 2026-12-01** (owner, exe main 7406906a, scene level-ai): Q1 unsure (log: her Hello played 13:15:45; the only flee line, 13:16:59, is a male voice, not hers; the owner also opened dialogue with her at 13:16:44); Q2 no, the guard does not move even when hit (BG-160, combat holds it); Q3 no call-out at the bed (BG-161, maybe combat-held too); Q4 not testable (panel, BG-128). Retry (sword sheathed): Q1 not testable (the scholar was the one sent to sit), Q3 still no call-out (BG-161).

### AI-21: the AI lab: labels tell the truth, NPCs keep their hours, shelter from a storm (AIL-3, 2026-12-01)
- Kind: game test scene, dev build. `owner_launch.sh scene level-ai` (lab level `ai-lab`, camera `overview`, noon,
  clear, labels on). Insert opens the lab panel (NPC / Time / Weather and the Checks tab); every press shows
  its confirmation. Hours only go forward: relaunch to start over. Lying in bed waits for the lie clips (AN30c): a
  bed window is a stay beside the bed.
- Do: read the labels over the five NPCs at noon. Select the shopkeeper (clagius clanler: aim at it, Alt+5), press
  Next schedule edge (Alt+6) and watch it leave the counter for its bed at 20:00. Press Storm on (Alt+7), wait until
  the sky has turned to ashstorm, watch the two commoners, then Storm off. (The lamp question moved to AI-22.)
- Q1: does every NPC's label say what it does, where to and why, and match what you see it do? (expected yes)
- Q2: at its schedule edge, does the shopkeeper walk from the counter to the bed in its house and stay there? (expected yes)
- Q3: in the storm, do the two commoners go under the shed roof, and come back out once it clears? (expected yes)
- Status: **PARTLY PASS 2026-12-01** (owner, exe main 7406906a, scene level-ai): Q1 yes but hard to read, wants an opaque box (BG-163); Q2 FAIL, the shopkeeper reaches its bed then circles it endlessly (BG-159); Q3 yes, the commoners shelter and come back out.

### AI-22: street lamps lit at dusk, out at dawn, in the AI lab (AI27e/f + AI27g, 2026-12-01)
- Kind: game test scene, dev build. `owner_launch.sh scene level-ai` (as AI-21), lab panel (Insert) Time tab.
  Lamps are dark by day in Modern (`mw.rules.ai.lamps_dark_by_day`, on); the lab starts at noon with the lamps out.
- Do: look at the lamp row (camera `lamps`). Press Dusk 19:00 and watch the lamplighter (eldafire) walk the six lamps,
  then Dawn 06:00 and watch again.
- Q1: after dusk, does the lamplighter walk the lamp row and light all six lamps one by one? (expected yes; was AI-21 Q4)
- Q2: after dawn, does the lamplighter walk the row again and put all six lamps out one by one? (expected yes)
- Status: **FAIL 2026-12-01** (owner, exe main 7406906a, scene level-ai): Dusk not pressable (panel, BG-128); time set to 19:00 by hand, the lamplighter did nothing (BG-158); dawn: nothing either.

### AI-CLIMB (passed 2026-12-26 but for a climber frozen on the yellow top, BG-665): people climb onto ledges and drop off, a creature goes round or gives up (NV9, 2026-12-23)
- Kind: game test scene, dev build. `owner_launch.sh scene level-climb` (level `climb-lab`, camera `overview`, 10:00, clear). Opens on the
  free camera; F11 puts the player under it. Insert opens the panel, no keys. Green 1 m and red 5 m have no ramp, yellow 2 m and orange
  3 m have one behind.
- Do: (1) from the free camera, watch the climber go round the three tops for about 3 minutes, a new top every minute. (2) Fly behind the
  tops to the ramps, F11, run up the yellow ramp, stand in the middle of the top until both enemies have come (if one does not notice you,
  go near it and run back up). (3) The same in the middle of the green top: at its edge an enemy below can hit you. (4) Panel, first switch on.
- Q1: does the climber get onto the green and the yellow top with a real climbing move, and drop off again without a jerk? (expected yes)
- Q2: on the yellow top, does the person who attacks you climb up while the animal runs round to the ramp? (expected yes)
- Q3: in the middle of the green top, does the animal give up, go well away and stand facing you, not push against the wall? (expected yes)
- Q4: with the switch on, can you tell where people may climb, and why nobody gets onto the red pillar? (expected yes)
- Good to know: to the orange top the climber may climb onto the side of its ramp where it is low, and it crosses the yellow top on its way
  back. "Fill health" on the panel heals you and the enemies.
- Log: `nav: level tiles`, and with the switch on `nav.draw links: N tiles, ...`.
- Reach: `level/climb_lab_tests.rs` (ways, hours, start places, panel) headless; the cast's records only with an install (its ignored test).
- Status: awaiting owner.
