# Papers against our code: sound, enemy AI, talking (2026-12-26)

For agents. Every outside claim is from a document opened on 2026-12-26 (PDF text or page text). "Ours" from code, specs and wiki
read the same day (working tree; `sf_ai*`, `sf_crime*`, `sf_people_bevy`, `mw_walkers*` were being edited). Nothing was run: in-game
behaviour below is read from code. "p." = PDF page. A paper's ms are on its hardware, not the RTX 4060 laptop. No new measurement of
ours. Faces: `papers-characters-2026-12-26.md` §4.

Links: [Triton14] https://www.microsoft.com/en-us/research/wp-content/uploads/2016/07/ParametricWaveField.pdf .
[Triton18] https://www.microsoft.com/en-us/research/publication/parametric-directional-coding-for-precomputed-sound-propagation/ (abstract only) .
[Steam] https://valvesoftware.github.io/steam-audio/doc/capi/guide.html . [SteamRepo] https://github.com/ValveSoftware/steam-audio .
[Foley] https://www.cs.ubc.ca/~kvdoel/publications/foleyautomatic.pdf .
[FEAR] https://www.gamedevs.org/uploads/three-states-plan-ai-of-fear.pdf .
[HTN] http://www.gameaipro.com/GameAIPro/GameAIPro_Chapter12_Exploring_HTN_Planners_through_Example.pdf .
[Halo2] https://www.gamedeveloper.com/programming/gdc-2005-proceeding-handling-complexity-in-the-i-halo-2-i-ai .
[KoA] http://www.gameaipro.com/GameAIPro/GameAIPro_Chapter28_Beyond_the_Kung-Fu_Circle_A_Flexible_System_for_Managing_NPC_Attacks.pdf .
[TLOU] http://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter34_Human_Enemy_AI_in_The_Last_of_Us.pdf .
[TLOU2] https://media.gdcvault.com/GDC+2021/Melee+AI+in+The+Last+of+Us+Part+II.pdf .
[TPS] http://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf .
[SCB] http://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter28_Modeling_Perception_and_Awareness_in_Tom_Clancy's_Splinter_Cell_Blacklist.pdf .
[Ruskin] https://cdn.fastly.steamstatic.com/apps/valve/2012/GDC2012_Ruskin_Elan_DynamicDialog.pdf .
[JALI] https://www.dgp.toronto.edu/~elf/JALISIG16.pdf . [Rhubarb] https://github.com/DanielSWolf/rhubarb-lip-sync .
[crates] https://crates.io/crates/bevy_seedling , https://crates.io/crates/audionimbus , https://crates.io/crates/firewheel-ircam-hrtf .

## Ranking: what a player sees or hears, for the least cost
1. Mouths move with voices (one link missing, §7).
2. Enemies waiting their turn circle and flank instead of standing (§4).
3. Owner listens to the built, off sounds; variants and pitch range on impacts (§2).
4. Talk partner gestures while speaking (§7).
5. Muffled sound through walls and doors (§1; needs a new audio backend).
6. Voice priority when the 64 slots are full (§2).
7. Searchers share what was already looked at (§5).
Reject: baked wave acoustics, modal synthesis now, changing the planner.

## 1. Sound in space
**Ours.** `bevy_audio`: pan plus our distance gain (`sf_audio/src/attenuation.rs:21-50`); no occlusion, obstruction, reverb, echo,
air absorption or HRTF for world cues (`audio.md` wiki "Known limits"; spec `audio.md:182-183`). The shore synth alone has a
spherical-head binaural model and its own reverb taps (`sf_audio/src/surf/spatial.rs:1-3`, `surf/master.rs:51`). AI hearing
already routes noise through portals and counts closed doors (`sf_ai_bevy/src/hearing.rs:95-137`); what the player hears does not.
**Best published.**
- [Triton14]: precomputed wave simulation; 100 us parameter decode per source-listener pair on a Xeon E5540, about 100 sources
  (§ Performance); bake 4-20 h per scene (Table 2). [Triton18] adds direction and portals in about 100 MB for large scenes.
- [Steam] (Apache-2.0 [SteamRepo]): occlusion by ray (one ray is cheap, sudden), 3-band transmission, HRTF, reflections ("very
  compute-intensive", bakeable to probes), baked pathing probes.
**Difference.** Missing. **Player notices:** a voice or forge behind a wall sounds as if in the room; a cave sounds like a field.
**Cost.** Needs per-voice filters first. `bevy_seedling` 0.9.0 is on Bevy 0.20 [crates], declared at `Cargo.toml:86`, not wired;
it must replace `bevy_audio` (spec "Backend"). `firewheel-ircam-hrtf` 0.6.0 and `audionimbus` 0.18.0 (Steam Audio wrapper) exist
[crates]; neither tried. CPU unknown.
**Verdict: build**, in steps: backend swap; low-pass and gain from the existing portal/door path or one physics ray; then a reverb
preset per room. Steam Audio only if that fails a listen. **Reject** Triton-style baking (hours, against the minutes rule).

## 2. Sounds of things, mixing, music
**Ours.** Impacts from physics contacts choose one sound per surface pair by impulse band (`base/records/impact_sounds.ron`, one
band each today), rate-limited; off. Steps by ground and footwear: off. Events, script sounds, battle/death music: off
(`sf_audio/src/settings.rs:6-63`). Combat blows: on. NPC voices: dev builds only. Surf audio is synthesised live (port of Swash).
Mixer: buses and ducking; at 64 one-shots or a cue's cap the **new** sound is dropped, whatever it is
(`sf_audio_bevy/src/lib.rs:587`). Music: crossfaded moods by priority, no layers or stingers (spec `audio.md:112`).
**Best published.**
- [Foley] (2001): modal resonators driven by contact forces give impact, slide and roll sounds in real time; each object needs
  a modal model. Old but the basis; no newer synthesis paper was opened.
- HDR audio (DICE) and adaptive-music papers: **NOT OPENED**, no claim.
**Difference.** Recorded samples (simpler); no loudness-based priority.
**Player notices:** the same clank each time; in a big fight a near important sound may be missing while far ones play.
**Verdict:** **keep** samples; **small change** (several variants plus pitch/volume range per impact and step row, data; drop the
quietest instead of the newest); **reject** modal synthesis until samples fail a listen. Music layers: **unconfirmed** need.

## 3. Enemy choice
**Ours.** HTN planner, directive stacks and drives (`sf_ai/src/htn.rs`, `directive.rs`, `drive.rs`); only wander and search plan on
HTN (nav-and-ai wiki "Known limits"); attacks by a weighted seeded table (`sf_combat/src/npc.rs`, `combat-npc.md` "Move picker").
Survey already done: `npc-ai-2026-11-08.md`, `ai-ecosystem-2026-11-06.md`.
**Published.** [FEAR]: a 3-state FSM plus A* planning over goals and actions (p.1-7); squad orders and combat talk are separate
from the planner (p.14-16). [HTN]: Transformers: Fall of Cybertron's HTN was considerably faster than its predecessor's GOAP
(p.8). [Halo2]: prioritised behaviour tree with event "stimulus behaviors". Utility basics opened, nothing to add.
**Difference.** Same family. **Player notices:** nothing from swapping methods. **Verdict: keep.**

## 4. Fighting in groups
**Ours.** Attack tokens per target (Doom 2016 shape; `sf_combat/src/tokens.rs`, `sf_combat_bevy/src/npc.rs:167`), difficulty rows
change token counts, windup speed, damage (`sf_combat/src/difficulty.rs:63-98`). Ring slots (AI36, `ai-combat.md`): **not
built**. A fighter without a token gets
`Wait { ring_m }`; the AI steers it to that distance on its present line and there it holds, on purpose, until AI36
(`sf_ai_bevy/src/fighter.rs:9-14`, `chase.rs` "holds the ring"); only the dummy strafes (`mw_player_bevy/src/dummy.rs:367`). From code. Ranged cover: built, off (`ai.cover.enabled`).
**Published.**
- [KoA] p.2-6: a central stage manager, 8 slots around the player, grid capacity (who approaches) and attack capacity (who
  strikes), outer circle for the rest; capacities scale difficulty.
- [TLOU] p.10: a combat coordinator hands out roles (Flanker, Approacher, OpportunisticShooter); p.2-3 an exposure map of what
  the player sees, used as path cost for flanking; p.6-7 cover posts rated by many criteria.
- [TLOU2] p.8 longer, more obvious tells and a dodge; p.21-24 strafe slots from the incoming side, alternating, probed.
- [TPS]: generate points, filter, weight, with fallback queries; raycasts are the cost to limit (§26.7).
**Player notices:** the third enemy stands and watches; nobody gets behind you.
**Verdict: build** AI36 as specced (KoA + TLOU2; already designed, a few ring probes per fighter). Then roles and exposure cost
(**needs the owner's look** at rings first). Tokens and tactical selection: **keep**. Telegraphs: windup is scaled; whether each
clip reads early enough **needs the owner's look**.

## 5. Senses, stealth, search
**Ours.** Central and peripheral cone, distance, light, stance and speed into a timed awareness meter (`sf_ai/src/sight.rs:136-150`,
`perception.rs`); portal-path hearing with doors; search rings around the last known place, radius growing, seeded **per actor**
(`sf_ai/src/search.rs:1-28`). Partial-body sight and "sought" speed-up are neutral in the game, on in test scenes. Gossip
(`ai.memory.enabled`) off; timid flight off; call-outs off (`call-outs.md`).
**Published.**
- [SCB] p.2-4: a plain cone models peripheral and far sight badly; several detection shapes (a coffin-shaped box) plus a timer.
  p.9-10: what matters is what the player thinks the guard can hear; offscreen guards hear less. p.8: do not repeat memorable
  lines.
- [TLOU] p.4-5: shaped vision cone, about 1-2 s to perceive, higher while still in stealth; p.9: a grid search map, seen cells
  cleared, searchers spread out.
**Difference.** Sight and hearing match; search does not coordinate. **Player notices:** two guards check the same corner.
**Verdict: keep** senses; **small change** (claimed or seen points shared per target among searchers; a few bytes each); sight
shape only if a look shows unfair spotting at range.

## 6. Daily life and reactions
**Ours.** Schedules on (`mw.rules.ai.schedules`), activity records over slots and clips (smart objects,
`interaction-activities.md`), concerns, temperament, glances, head tracking, mannerisms. Industry comparison already in
`ai-schedules-2026-11-29.md`, `docs/research/ai-animated-life-2026-12-07.md`, `interaction-activities.md`; no new paper opened.
**Verdict: keep.** Gaps are clips and content, not method.

## 7. Talking
**Do mouths move today? Not with voices.** Faces can (`mw_actors_bevy/src/faces.rs:161-185` maps `Talking(loudness)` to the head's
`Talk` morph), and the voice player writes a loudness envelope `LipSync.level` (`mw_audio_bevy/src/lib.rs:594`, dev builds), but
**nothing copies `LipSync` into `Talking`** (no other reader or inserter in either workspace). Only the `Y` dev key moves mouths,
with a fake signal.
**Ours, rest.** Rules: criteria with weights, priority then specificity, least recently used, seeded pick
(`sf_rpg/src/rules/mod.rs:318,529-561`), dialogue memory, barks with budget, exchanges, recall. Turn and head look at the player:
built (`mw_walkers_bevy/src/greeting.rs`, `head_track.rs`). Talk camera built (`camera.talk.on` true). In a talk the partner only
stands (`greeting.rs:501-504`). No gaze shifts, no eye movement seen, no gestures per line.
**Published.**
- [Ruskin] (GDC 2012): all criteria must hold, score = number of criteria (p.62); responses write memory (p.37, 68); partition
  rules by speaker and search by decreasing score (p.108-112). Ours has all of it in method: **keep**.
- [JALI] (SIGGRAPH 2016): audio plus transcript, phoneme alignment, separate jaw and lip controls with co-articulation rules,
  intensity and pitch from audio (p.2-7). Our spec excludes it as commercial (`dialogue-presentation.md:49-50`).
- [Rhubarb] (MIT, deps permissive): offline CLI, 6 basic plus 3 optional mouth shapes, English (PocketSphinx) or
  language-neutral phonetic recognizer.
**Player notices:** silent closed mouths on speaking people (dev builds); statue-like talk partner.
**Verdict:**
- **Small change now:** `LipSync.level` into `Talking` in the game glue. Cheapest visible win in this file.
- **Small change:** an occasional gesture while a line plays (clip exists for Hello).
- **Build later:** Rhubarb bake (as the spec says). It needs viseme morphs on heads; Morrowind heads have one loudness segment,
  and our generated heads' viseme shapes are **unconfirmed**.
- Audio-driven gesture papers: not searched.

## Blocked: open in Chrome
- Straatman et al., Killzone tactical positions (PDF downloaded, text unreadable): http://cse.unl.edu/~choueiry/Documents/straatman_remco_killzone_ai.pdf
- Guerrilla talks (abstract pages only): https://www.guerrilla-games.com/read/beyond-killzone-creating-new-ai-systems-for-horizon-zero-dawn
- DICE HDR audio (only a site summary reached): https://www.slideshare.net/slideshow/how-high-dynamic-range-audio-makes-battlefield-bad-company-go-boom-1292018/1292018
- Wwise HDR docs (403): https://www.audiokinetic.com/library/edge/?source=Help&id=understanding_hdr
- Triton 2018 full paper and GDC 2017 slides: https://www.gdcvault.com/play/1024008/
- God of War 2018 AI (vault page only): https://gdcvault.com/play/1026000/The-AI-of-God-of
- Leonard, Thief sensory system: https://www.gamedeveloper.com/design/building-an-ai-sensory-system-examining-the-design-of-i-thief-the-dark-project-i-
- Isla 2006 occupancy maps: not located.
