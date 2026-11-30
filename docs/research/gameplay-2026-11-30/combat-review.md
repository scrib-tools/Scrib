# Combat lane roadmap review (2026-11-30)

Reviewed: `docs/roadmaps/combat.md` (line numbers below are that file's), against the combat specs, the combat-feel ledger,
anim rows and shipped games. Source tags: **[R]** = read in this run (page fetched or search result text); **[S]** = search-result
snippet only (not opened, treat as weaker); **[V]** = verified in our repo this run. Claims I could not source are marked
"unsourced" and are a proposal, not a finding.

## 1. Verdict

- **Build-ready for Stages 0-2 core and Stage 4 (C6a-d, C12) as headless work; not build-ready as an unattended 10 h plan end to end.**
- The design is unusually complete (decisions 1-20, typed rows, tests named for most rows). The weakness is not design, it is
  **what the loop can finish alone**: 24 rows end in "owner CB-x", but only CB-1, 3b, 5, 5b, 6 exist in
  `bevyrrowind/docs/visual-checks/combat.md` [V]; CB-3c, 4, 4b, 5c-e, 7, 7b, 8, 8b, 9, 9b, 10-13, 15, 16 are listed in the
  spec table (`combat.md:379-396`) but have no registered scene, camera or look-for text, which CONTRIBUTING requires before an owner check.
- **Single biggest risk: the anim lane chain AN33 -> AN34 -> AN36 -> AN37 gates Stage 1 feel (C3b, C2b2), all of Stage 2
  (C2d, C2e, C9) and the first real feel check of Morrowind swings; there is no feel check before ~5 rows are built on top of it
  and no fallback if the retimed swings fail (section 5).**
- Second risk: modern-combat features players expect from the named references are absent (section 3): weapon skills, guard
  counter, difficulty/assist, healing in combat, boss encounter framing, hit audio/VFX, perfect-dodge reward.

## 2. Definition check

Rows lacking a clear deliverable, test or dependency, or contradicting something:

| Where | Problem | Fix |
|---|---|---|
| L140 C2b2 | Depends "anim C4" (attack clip pass) but the still guard pose comes from AN35/AN37 (`Shield@block` becomes `guard_hit`, held pose = AN37; roadmap L231-232, anim.md:166-168). Wrong dependency; loop could start it early or wait wrongly. | Depends: AN35, AN37. |
| L141 C2c | Depends AN37 backstep; AN36 (`PoseSeq`) is the root of AN37 and not listed anywhere in combat deps. Status of AN36 not confirmed done in anim.md:167. | List AN36 -> AN37 chain in section 6; mark which combat rows are blocked until it lands. |
| L142 C18 | "same dodge `MoveSpec` (CB-6 timing)", yet CB-6 is uncommitted (L23). Loop starts on an uncommitted base. | Add a Stage-0 row: commit CB-6 roll + anim batch first (owner go), else C18 is untestable. |
| L145 C3c | "typed i-frames" is undefined in the row; not defined in L36-115 either. Jump attack needs AN37 "jumping attack" (anim.md:168) but Depends lists only C3b. | One-line definition (i-frame type = which `Contact.source`/class it ignores, as ER i-frames vs grabs) + Depends AN37. |
| L146 C3d | "no new code" for `fist`, but fist non-lethal tags arrive in C22 (L171), later. Fine as data, but the `fist` sheet has no crime/non-lethal rows until then. | State that `fist` ships lethal until C22. |
| L147 C17 | One row with ~6 deliverables (Fighter, health from records, reactions, death, 8 weapon-biped rigs, werewolf, raven). CONTRIBUTING: "if it needs 'and', it's two slices". | Split: C17a Fighter + health + death; C17b creature sheet routing. |
| L162 C20, L188 C6f | Same: C20 is a state machine plus events plus `always_recover` plus DoT; C6f has 7 deliverables plus a research first step ("read, no code", OpenMW root travel). | Split each; make the OpenMW read its own research row with a ledger line. |
| L172 S1/S2 | "physics owns S1-S4": no ID in the physics lane, no depends, no verify. C6f (L188) and C8a (L197, via S5) depend on it. A loop cannot start S5 if S1/S2 do not exist. | Name the physics row IDs, or move S1/S2 into this roadmap. |
| L160 C10 | Depends IN28 (interaction lane) with no check that IN28 exists in `docs/roadmaps/interaction.md`; verify only "credit test". | Confirm IN28 status; if absent, C10 ships its own minimal hazard component and IN28 adopts it. |
| L189 `(ai)` row | No ID, no verify beyond "owner AI-8". | Give it IDs or drop from this table. |
| L216 C7 vs L86-88 decision 15 | Decision 15 chooses attacker-claimed hits + plausibility check, but C7 verify is "replay determinism", which tests a deterministic host sim, not claim validation. | Verify: plausibility rejects forged tick/range/move-id (exact), plus replay. |
| L197-199 C8a-c | `MoveSpec.draw` "absent today" (L198). Row adds a new `sf_combat` sheet field and aim modes in one slice with owner CB-12. Bow/crossbow/thrown clip timings are already specced (`combat-clips.md:78-79`), good, but no clip-pass row. | Add anim-side dependency (AN33 for ranged keys) to C8b. |
| L119-120 vs section 4 rows | Many rows say "owner CB-x" as the Verify; no row says what *headless* test closes it, so the loop cannot mark `[x]`. | Rule: every row lists a headless exit test; owner check is a separate "awaiting owner" status, not a blocker. |
| L136-147 vs L22-28 | "Stage 1 ends with a duel on Morrowind swings" but CB-3b (guard) and the whole look of swings are still unconfirmed or awaiting the owner; Stage 2/4 start on unconfirmed ground. | See section 5, early gate. |
| L60 vs L57 | "Clips are Morrowind's own" but "the roll stays UAL `Roll`" (CB-6). Not a contradiction, but the two clip sources (UAL roll, Morrowind swings, PoseSeq poses) will blend in one body; no row checks retarget/pose-matching between the sources at transitions (roll -> attack cancel at 0.56-0.60). | Add a transition check to C3c (roll attack): exact blend, no pop. |
| L50 / spec combat.md:17 | Decision 3-5 reverse non-goals, but the spec still lists "weapon skills (later data)" as a non-goal (`combat.md:17`). Roadmap is silent. | See gap table: row W1. |

Also note: CB-5, 5b, FP-1/1b/2 are "built, awaiting owner" (L26-27); later rows (C11, C18) build on first-person limits that the owner has not yet accepted.

## 3. Gap table vs modern shipped melee games

Rows below are listed with the gap; none is judged "not worth it". Proposed IDs follow the next-free-C convention (C24 onward).

| Feature | Shipped games (source) | Roadmap has | Proposed row (crates, test) |
|---|---|---|---|
| **Weapon skills / arts** (per-weapon active move costing a resource) | Elden Ring Ashes of War: one skill per weapon on one button, FP cost 6-20+ per skill, swappable, some cost HP [S: eldenring.wiki.gg/wiki/Skills, gamesradar Ashes of War, game8]. Black Myth: Wukong spells and heavy attacks use Focus [S: videogameschronicle hands-on] | "later data" non-goal in spec (`combat.md:17`); not in roadmap | **C24** weapon skill slot: `MoveSpec` class `Skill`, `focus` pool in `Vitals` (name by content), sheet data only. `sf_combat`, `mw_combat` data. Test: spends FP, refuses at 0, sheet-driven, no new code per skill. |
| **Guard counter / shield-attack** (attack out of guard) | ER guard counter: heavy input right after a shield block, needs stamina to absorb the hit [R: fextralife search text] | missing (research `combat.md` §1 said "add to C3", not carried into roadmap) | **C25** `Accept([GuardCounter])` window on a guarded hit; adds poise damage. `sf_combat`. Test: exact window, stamina cost. |
| **Perfect-dodge reward** | Stellar Blade: Perfect Dodge on last-second dodge, perfect block negates damage [S: playstation beginners guide, pushsquare]; Lies of P perfect guard, no damage, little stamina, raises stagger [S: gameinformer via search]; KCD2 perfect block costs no stamina, enables riposte [R: kingdomcomedeliverance.wiki.gg Basic Combat] | parry (C2d) yes; dodge has i-frames only (CB-6) | **C26** `Outcome.evaded_in_window`: a hit that is i-framed inside the last `perfect_dodge_s` grants a bonus (stamina refund, counter `Accept`). `sf_combat`. Test: exact tick. Rules decide the bonus; framework only reports. |
| **Dodge tiers by load** | ER: roll tiers by equip load (light <30%, medium to 70%, heavy to 100%, over 100% no roll/backstep); i-frame counts differ across sources (13-14 listed) [R: twinfinite, eldenring.wiki.gg search text; sources disagree] | one roll, i-frames 0.02-0.40 s (ledger 2025-11-25) | **C27** roll `MoveSpec` variants picked by a rules-provided "load class"; heavy armour has a real cost, which also makes C3a poise armour a trade-off. `mw_combat` data + rules. Test: exact variant per load. |
| **Difficulty / assist settings** | Lies of P added difficulty tiers (story to hardcore, "Butterfly's Guidance") after its own team struggled [R: gamesradar, pcgamer search text]; Stellar Blade Story mode weaker enemies + Action Assist slows enemies before attacks and shows the button [R: samurai-gamers/search text], difficulty changeable during play [S: pushsquare]; ER patch 1.18 assisted mode only for the first boss [S: thefpsreview]; Sekiro and ER have none, and the community is split [S: mein-mmo poll] | decision 16 (L89-90): token counts, skill, telegraph time, damage; no row builds it. C6a only "counts per difficulty" | **C28** `CombatDifficulty` resource (data profile): damage in/out, token caps, skill, telegraph floor scale, **assist toggles** (telegraph slow-mo, parry window widen, auto-guard). `sf_combat`, game UI row. Test: exact scalings; windows shared by all actors still symmetric. Also feeds accessibility (below). |
| **Accessibility inputs** | Stellar Blade Action Assist; KCD2 timing window widens with skill [R: KCD wiki]; Sekiro-style generous deflect timing and a missed deflect becomes a guard [R: superjump/gamesradar search text] | none | Fold into C28: widen `parry_ticks`, hold-to-guard, input buffer length, aim assist strength (all tunables). Test: window sizes per profile. |
| **Hit feel: hit-stop by weapon weight, audio/VFX layers** | Avowed hitstop tuned per animation/weapon [R: pcgamer headline + search text]; MH Wilds beta criticised for cut hitstop [R: pcgamer headline]; academic: hit stop, sound coherence and camera control make "impact feel" [R: lin22features.pdf search text]; unverified community ranges 2-3 / 4-6 / 6-10 frames light/medium/heavy at 60 fps (single community blog; unsourced as fact) | hit-stop built (ledger 2025-10-27), `HitLanded` credit event (C15); "haptics/trail tags" in research, **no row** | **C29** `HitFeel` data per `(weapon class, tier, material)` : hit-stop frames both sides, shake trauma, sound id, spark/decal id, haptic; emitted by `sf_combat_bevy`, played by effects/audio lanes. Test: exact table lookups; owner scene. |
| **Enemy health / stagger HUD, boss bar, damage readouts** | Standard in all compared games (unsourced beyond play); Sekiro posture shown to the player [R: activision support page text] | explicitly parked "damage numbers"; poise has no HUD, "Sekiro's payoff without its HUD" (L47) | **C30** minimal enemy lock-on bar + boss bar + optional poise/stance meter as a setting. `sf_combat_bevy`, UI lane. Test: reads `Vitals`, no gameplay feed. |
| **Boss encounter framing** | ER stance: bosses ~80-120 poise, longer regen delay (base/13 s), Radahn 200 poise, 15.4 s delay; Furnace Golem breaks by total damage [R: eldenring.wiki.gg/wiki/Stance fetch]; phases swap on thresholds (spec combat-npc.md:163) | phase swap data only in C6f; no arena, music, intro, fog-gate/lock-in, defeat reward flow | **C31** `Encounter` component: trigger volume, boss bar, music cue, leash/reset, drops. `sf_interaction` + `sf_combat_bevy`. Test: reset restores full state exactly. |
| **Healing / consumables in combat** | ER flasks (a core resource); KCD2 potions; Lies of P healing cells (unsourced here) | none in roadmap; magic only (C8d) | **C32** `UseItem` action class: upper-body drink/eat clip with `Armor` window, interrupts on poise break, cancel rules. `sf_combat`, `mw_combat` data. Test: exact interrupt behaviour; Morrowind potions via records (adapter). |
| **Attack direction vs target, directional block** | KCD2 5-zone combat rose, direction of block matters, feint by changing direction, master strike per weapon [R: KCD wiki fetch] | direction is for the *swing*, decision 7; guard is an 80 deg arc; no zone block | Keep as the owner-chosen 3-way. Gap: **C33** optional directional block "zones" is an alternative rules mode (Classic-adjacent); list only. |
| **Feint/morph/drag/accel** | Mordhau: feint window open until last 50 ms of windup, feint strikes/stabs/combos/morphs/kicks, riposte can't be feinted, parry-into-parry, low stamina parry disarms [R: mordhau tips search text] | C11 feint + morph; drag/accel skipped | OK; add parry-into-parry and "low stamina parry fails" as rules data to C2d (Mordhau). |
| **Enemy turn taking** | Doom 2016: shared token pool, tokens returned after attack, exception to rule [R: itch devlog search text; gdconf Q&A]; no sourced token counts. TLOU2: behaviour = attack list + destination + motion type + enter/exit; attack has start conditions (range, facing), timeline events and invincibility windows; longer, more obvious tells than before [R: gamedeveloper Allen Chou fetch] | C6a tokens, C6b picker, C6d telegraph floor | Match. TLOU2's "attack start conditions" = our gates; keep. Add: enemy "pressure break" (when the player is on the ropes, back off) is **missing**: **C34** (unsourced; Doom GDC talk would source it; fetch slides). |
| **Readability / telegraph rules** | DS3 attack = anticipation, attack, recovery; similar opening poses with different durations, distinguish by subtle cues and sound [R: gamedeveloper Anatomy of an Enemy Attack DS3 search text]; telegraph vs expectation split [R: gamedeveloper readability search text]; community definition: telegraph early enough to dodge at once; delay when an immediate dodge is too early [R: steam discussion, community view] | C6d lint (floor), C19 audio cue | Match; add **delay-hold detection** (a hold longer than X before the hit window flagged distinct from windup floor) to C6d; the roadmap already says "delayed swings are authored `Accept` holds" (L75). |
| **Poise/stance** | ER: poise damage per hit, break = stunned, regen after delay, weak spot riposte, 13 poise/s regen [R: eldenring.wiki.gg Stance fetch]; Sekiro posture drained by attacks and deflects, regen over time, deathblow [R: activision, gamesradar, superjump text] | C3a, C2d, C2e | Match. Note ER's regen is per-actor-size scaled; our `regen_delay_s` 0.5-5 is Guess (`combat.md:208-222`); consider ER's base/13 formula as the default (sourced). |
| **Kick / environment kills** | Dark Messiah: kick into spikes kills, fire disables then kills, ledges; critics: overused, spikes ubiquitous [R: pcgamer, gamedeveloper search text] | C9, C10 | Match. Add a **level design budget** note: hazard volumes per level, to avoid the "everything dies to spikes" tic. No code. |
| **First-person melee depth** | Mordhau/Chivalry swing direction by look; KCD2 first-person combat rose [R] | decision 19, C11, C18 | Gap: **first-person shield/weapon raise visuals, view-model hit feedback, and kick view-kick** are visual-lane rows with no ID here (FP-2 exists). List: **C35** view-model recoil/hit-stop on 1P (Avowed: 1P master timings [R: roadmap L99; source pcgamer headline]). |
| **Stagger-by-direction hit reactions on players** | Already Hit1-5 by side (AN35) | AN35 | Match. |
| **Lock-on and camera** | sticky lock, flick | C4c | Match. Missing: **target-switch in crowds, ranged-target lock, and soft-aim for gamepad (aim assist)** as a tunable; C8b mentions aim modes only. |
| **Combos and long chains / combo finisher** | KCD2 combos end in an undefendable special technique if all hits land [R: KCD wiki fetch] | chain `next` data (C3) | Data-only capability; list as sheet feature **C36** "all-hit combo finisher" (sheet predicate `chain_all_landed`). |
| **Co-op PvE friendly fire etc.** | Roadmap Q4 | C7 | Match. |
| **Mounted/dismemberment/damage numbers** | | parked | Listed as parked by the owner (L219); no action. |
| **God of War 2018 stun/grab, axe recall style** | I found titles of the GDC 2019 talk only [S]; no content read | missing | Unsourced; fetch GDC Vault "Taking an Axe to God of War Gameplay" before judging. |
| **Stellar Blade input latency note** | Director: 0.5 s gap between press and skill on screen, a deliberate choice for fluid animation [S: automaton-media]; | our retime rules and buffer ledger | Counter-example for feel: our `Accept` windows from the roll chain (0.56-0.60 cancel) chose responsiveness. Record in ledger. |

Stamina economy (not a gap): ER backsteps and rolls cost 12 stamina regardless of load [R: search text twinfinite/fextralife]; our cost 12 matches the ledger (2025-11-25). Doc conflict to log: stamina regen "has no delay timer" in spec (`combat.md:200-206`); KCD2 and Mordhau both make low stamina a distinct failure (cannot attack; parry at low stamina disarms) [R: KCD wiki, mordhau tips]. Add the "at 0 = parry fails / hits cost health" behaviour as a rules choice (KCD2: at zero stamina hits cost health even when blocked [R]) in C2b2.

## 4. Morrowind leakage

The roadmap is mostly clean; places where Morrowind shapes the design beyond clips and the Classic seam:

1. **Three swing types (chop/slash/thrust) by movement keys** (L10, decision 7 L61-63). This is Morrowind's attack-type set used as the player-facing direction model. KCD2 uses five zones and a feint by direction change [R]. Keep but name it a **content-pack choice**: sheet data keyed on direction classes, so another game (or HD pack) can have 5 or 8.
2. **One hit per attack from Morrowind's single `Hit` key** (`combat-clips.md:20+`: "One hit per attack (the original honours one hit key)"). Modern weapons have multiple hit windows (ER multi-hit combos in one clip). Roadmap says `Hit(0)` only (anim.md AN33). Make multi-hit generic, only the Morrowind data uses one.
3. **Creature sheets from `Attack1-3`, lunge threshold 0.75 m, `hit_frac` 0.5** (C6f L188; ledger 2026-11-26). The thresholds are fitted to Morrowind's 234 moves; they are named `mw.*` tunables, so they are in the adapter, good. But the species-file schema (`CreatureCombat`, `hit_s`) lives in `mw_combat`; a second game needs the same schema. Move the schema to the framework, data to the adapter.
4. **Fixed 3-biped-slot skeleton of `upper`/full-body clips** (`combat-clips.md` "play in the full-body slot (fallback quality)"). Morrowind's upper-body-only clips are why the classic profile plays "over walking legs" (L18). The modern profile playing them full-body is a fallback shaped by the source asset, not by feel; this is where "swings feel weak" will come from (section 5).
5. **Damage types and resistances `mw.physical/mw.fire` (adapter, C13)**: placement is correct; but `Outcome.damage: [(DamageType, f32); ≤3]` capacity 3 and buildup 2 (L54-55) are fitted to ER's split; fine as capacities, no change.
6. **Non-lethal "fists damage health, fatigue-first only Classic"** (L114-115): modern-first, Morrowind only as Classic. Clean.
7. **`always_recover` essential NPCs, `Knockout@tail`, crime hooks C16/C23 (assault/murder)**: crime categories are Morrowind-like; the owner already marked them adapter. Check the C23 offence names live in `mw_combat`, not `sf_combat` (L210 puts them in `mw_combat`: fine).
8. **Parked "OpenMW `aicombataction.cpp` ratings"** shapes nothing now.
9. **Weapon classes in C3d** (`WeaponTwoHand/TwoWide/HandToHand` L146) are Morrowind weapon-type IDs used as the "second classes" naming. Framework class names should be generic (`two_hand`, `polearm`, `unarmed`).

No leakage found in the framework rows (C3a, C2d, C2e, C6a-d, C8a/c): they are generic.

## 5. Clip risk

What the plan does if retimed Morrowind swings fail the owner's check:

- Roadmap decision 6 (L57-60) drops Quaternius, Kimodo and mocap combat clips and MG-C1; the only path is Morrowind clips + AN34 retime + AN37 key-pose `PoseSeq` accents. **There is no fallback arm.** The owner already rejected UAL2 sword chains "very bad" and Kimodo swings "unusable" (L29-30), so a failure leaves nothing between "retime harder" and "stop".
- Early check: the first owner look at Morrowind swings is "owner CB-1 re-check" at the anim C4 row (L137), which depends on AN34, B5, Q2. Rows C2b2, C3b, C3c, C11 and C2d/C2e all stack above it. A 10 h loop could build ~8 rows before anyone sees a swing.
- **Proposed early gate (row C-G1, before C3b):** build only AN33 + AN34 + anim C4 for one sword, register `level-sparring` with a toggle between the current UAL swings and the Morrowind retimed swings (CONTRIBUTING: one scene, live toggle), and put CB-1 re-check there. Everything combat-feel above it waits "awaiting owner". Headless-only rows (C12, C13, C6a-d, C8a-c, C14, C15) do not depend on it and should run first in the loop.
- **Fallbacks to prepare as data, not code:**
  1. Keep UAL swing slots in `sources.ron` behind a `clip_source` flag (the sheet already has `ClipFallback::Clip`, `combat-clips.md:9`); ER-style reaction: weight and hit feel often come from timing and hit-stop more than from the clip (unsourced; test in the same toggle scene with C29 HitFeel on/off).
  2. Authored `PoseSeq` key poses for the *three* sword swings (AN36/AN37 already exist for backstep, riposte, kick; extend to the attack set), so anim lane can replace a bad Morrowind swing per swing.
  3. Sources for further free clips: any free pack, plus Kimodo for non-swing moves (anim.md AN37 allows "Kimodo too", Q1). Owner decision 2026-11-25 still rejects mocap and paid packs; a **decision question** is below.
- Hit feel mitigations that do not depend on clips: hit-stop, camera shake, hit sound, and VFX (C29) cost little and cover for animation weakness in shipped games (Avowed: hitstop tuned per weapon [R: pcgamer headline]); the roadmap has hit-stop built but none of the rest.

## 6. Owner questions (at most 4)

1. **Weapon abilities.** Elden Ring lets every weapon carry one special move that costs a magic-like resource, and Black Myth: Wukong spends a focus resource on heavy moves [S]. Should the player have one special attack per weapon, spent from a resource, in this combat? *Recommended: yes, one per weapon, from a "focus" bar; no change to Morrowind's magic.*
2. **Difficulty and assist.** Should the player be able to change difficulty at any time and turn on assists that slow enemy attacks and widen the parry timing (as Stellar Blade and Lies of P allow)? *Recommended: yes, one profile, changeable mid-game; default is the full-challenge setting.*
3. **If the Morrowind swings feel bad.** If the retimed Morrowind sword swings are judged weak, may we build new swing animations ourselves from key poses (hand-authored), or must it stay only on Morrowind's own motion? *Recommended: allow hand-authored key-pose swings, still no mocap, no paid packs.*
4. **Healing in a fight.** May the player drink a potion or eat during combat (with the animation vulnerable to being interrupted), as in most compared games? *Recommended: yes; the drink can be interrupted by a heavy hit, and potions are Morrowind's own items.*

Not owner questions (decided from sources): hit-stop weights, i-frame counts, token counts, input mapping for guard counter or skills, buffer length, UI layout of bars; all are tunables with `Guess` and a source line.

## 7. Sources

Read in this run (page fetched or result text read). "(text)" = the search tool's summary of the page, not the page itself.

- eldenring.wiki.gg Stance, fetched: https://eldenring.wiki.gg/wiki/Stance
- Elden Ring poise/stance/hyper armor/guard counter (text): https://eldenring.wiki.fextralife.com/Stance , https://eldenring.wiki.gg/wiki/Hyperarmor , https://eldenring.wiki.fextralife.com/poise
- Elden Ring dodge tiers / i-frames (text, sources disagree): https://eldenring.wiki.gg/wiki/Invincibility_Frames , https://twinfinite.net/guides/elden-ring-dodge-rolls-equip-load-explained/
- Elden Ring skills (text): https://eldenring.wiki.gg/wiki/Skills , https://gamesradar.com/elden-ring-ashes-of-war
- Elden Ring assist mode (text): https://www.thefpsreview.com/?p=149438 ; mein-mmo poll: https://mein-mmo.de/en/does-elden-ring-need-an-easy-mode-you-have-a-clear-opinion,797389
- Sekiro posture (text): https://support.activision.com/fi/sekiro/articles/sekiro-shadows-die-twice-game-mechanics , https://gamesradar.com/sekiro-shadows-die-twice-proves-your-mother-was-right-about-good-posture , https://www.superjumpmagazine.com/the-art-and-science-of-sekiros-combat/ , https://gameinformer.com/interview/2018/08/21/hidetaka-miyazaki-on-sekiro-shadows-die-twice
- Lies of P perfect guard (text): https://www.gameinformer.com/tips/2023/09/19/lies-of-p-20-soulslike-tips-tricks-secrets-and-more-to-help-pinocchio-survive-krat ; difficulty: https://www.gamesradar.com/games/rpg/soulslike-prince-lies-of-p-added-difficulty-settings-after-its-own-developers-struggled-to-beat-it-most-couldnt-even-make-it-halfway/ , https://www.pcgamer.com/games/action/lies-of-ps-new-easier-difficulty-modes-reveal-the-true-soul-of-a-soulslike-and-surprise-its-not-dropping-dead-every-time-a-monster-sneezes
- KCD wiki Basic Combat, fetched: https://kingdomcomedeliverance.wiki.gg/wiki/Basic_Combat (note: the page is the series wiki; KCD2 specifics beyond it are not verified)
- Mordhau (text): https://pcgamer.com/mordhau-tips , https://mordhau.fandom.com/wiki/Combat
- Dark Messiah (text): https://www.pcgamer.com/kicking-guards-in-dark-messiah-of-might-and-magic , https://www.gamedeveloper.com/game-platforms/analysis-paradoxes-in-i-dark-messiah-of-might-magic-i-
- Doom 2016 tokens (text, weak): https://serfofcinder.itch.io/archetype-portal-to-hell/devlog/738495/enemy-ai-tech-talk , https://gdconf.com/news/speaker-qa-kurt-loudy-jake-campbell-break-combat-philosophy-doom , https://80.lv/articles/gdc-the-combat-mechanics-of-doom (not opened)
- The Last of Us Part II melee (GDC 2021, Allen Chou), fetched: https://www.gamedeveloper.com/design/how-naughty-dog-defined-melee-attacks-and-behaviors-in-i-the-last-of-us-part-ii-i-
- DS3 enemy attack anatomy (text): https://www.gamedeveloper.com/game-platforms/anatomy-of-an-enemy-attack-in-dark-souls-3 ; readability: https://www.gamedeveloper.com/game-platforms/designing-for-difficulty-readability-in-arpgs
- Hitstop (headlines only, bodies truncated): https://www.pcgamer.com/games/rpg/if-youve-been-worried-about-avowed-not-looking-punchy-enough-obsidians-combat-designer-has-a-hitstop-animation-superpower-that-might-reassure-you , https://pcgamer.com/games/rpg/capcom-if-youre-listening-monster-hunter-wilds-needs-its-hitstop-back ; impact feel paper: https://faculty.washington.edu/zkwen/articles/lin22features.pdf (text)
- Stellar Blade (text): https://www.pushsquare.com/news/2024/04/stellar-blade-difficulty-designed-to-be-challenging-yet-approachable , https://automaton-media.com/en/news/stellar-blade-director-explains-games-0-5-second-lag-when-doing-perfect-parries-or-dodging/ , https://samurai-gamers.com/stellar-blade/sblade-game-difficulty-guide/
- Black Myth: Wukong hands-on (text): https://www.videogameschronicle.com/features/hands-on-black-myth-wukong-is-frantic-hard-as-nails-and-visually-stunning
- God of War 2018 (titles only, nothing read): https://gdcvault.com/play/1026023/contactUs
- Ours [V]: `docs/roadmaps/combat.md`, `superfargoth/docs/specs/combat.md` (:17, :200-262, :379-396), `combat-npc.md` (:163), `bevyrrowind/docs/specs/combat-clips.md` (:9, :78), `docs/ledger/combat-feel.md`, `docs/roadmaps/anim.md:161-168`, `bevyrrowind/docs/visual-checks/combat.md`.

Not covered (search too thin, left unsourced): Monster Hunter Wilds focus mode and weapon design, God of War combat content, Black Myth: Wukong design interviews, Chivalry 2 specifics, Doom token counts and pain-state/pressure logic, KCD2-specific (not KCD1) numbers, Lies of P Round8 interview text.
