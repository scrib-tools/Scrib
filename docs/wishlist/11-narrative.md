# 11 Narrative: dialogue, quests, cinematics, voice, choices and consequences, journal, reactivity

Written 2026-11-27. Face animation is also in 05 and 10; NPC reactions and barks as behaviour in 07; consequences of
crime in 09; audio mix and voice buses in 12; journal and map screens in 13; authoring tools in 14. Status: `built` /
`partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass (presence and wiring read or grepped, not
run), `D` = docs only.
**Every web source below was read as a search summary only, so all external claims are U** (not read in full).

## Top of the art

- **GTA VI (release reviews):** reviewers report little repeated NPC dialogue after 60 to 200 hours, texts and calls
  answered in context, a partner who starts conversations, and scenes that change with who you bring
  ([Forbes](https://www.forbes.com/sites/paultassi/2026/11/18/grand-theft-auto-6-review-a-perfect-crime/),
  [covergeek](https://covergeek.com/gta-6-review/),
  [COGconnected](https://cogconnected.com/review/grand-theft-auto-vi-review/), U). Contextual prompts reportedly
  replace GTA V's wheel ([guide](https://www.6cheats.com/en/guides/gta-6-dialogue-npc-interaction-system-explained), U);
  NPC memory is not officially confirmed.
- **RDR2:** about 500,000 lines and 1,200 actors (search summary across outlets, e.g.
  [Hollywood Reporter](https://www.hollywoodreporter.com/heat-vision/red-dead-redemption-2-cast-interview-how-new-western-was-made-1157998), U);
  short conversations with any passer-by
  ([GamesRadar](https://www.gamesradar.com/how-red-dead-redemption-2-built-on-bullys-social-interactions-to-deliver-the-most-fun-you-can-have-in-video-games), U).
- **Cyberpunk 2077:** every conversation is a first-person scene with player control and "hidden choices, small
  ripples" ([GDC 2024 write-up](https://gamedeveloper.com/design/hidden-choices-small-ripples-how-cdpr-merged-cinematics-and-interactivity-in-cyberpunk-2077), U);
  lip sync and expression generated from audio plus transcript in 10 languages
  ([80.lv](https://80.lv/articles/cyberpunk-2077-uses-jali-to-automate-facial-animation), U); an in-house quest editor
  ([GDC session](https://schedule.gdconf.com/session/where-story-and-tech-meet-cyberpunks-quest-editor-in-action/898814), U);
  quest design that makes consequences visible ([Sasko, GDC 2023](https://www.gamedeveloper.com/marketing/10-key-takeaways-from-the-quest-design-of-cyberpunk-2077-and-the-witcher-3), U);
  2.1 added cinematic, radio and overhead subtitles with size options
  ([CDPR](https://www.cyberpunk.net/en/news/49591/update-2-1-accessibility-features), U).
- **Witcher 3:** a generator builds a first pass of each dialogue timeline, designers polish it
  ([PC Gamer](https://pcgamer.com/most-of-the-witcher-3s-dialogue-scenes-was-animated-by-an-algorithm), U).
- **Baldur's Gate 3:** all 248 actors performance-captured
  ([PC Gamer](https://www.pcgamer.com/baldurs-gate-3-used-motion-capture-from-248-actors-to-bring-its-npcs-to-life-youre-not-only-hearing-the-actors-voices-but-youre-also-seeing-their-physical-performances), U).
- **KCD2:** a script of over 2.2 million words
  ([Gamingbolt](https://gamingbolt.com/kingdom-come-deliverance-2-has-over-2-2-million-words-in-its-script), U).
- **Decima (Horizon FW):** 22 hours of cinematics ([GDC Vault](https://gdcvault.com/play/1029340/The-Cinematics-of-Horizon-Forbidden), U).
- **Crimson Desert:** reviews fault story, dialogue and fetch quests despite many cutscenes
  ([GamesRadar](https://www.gamesradar.com/games/rpg/jack-of-all-trades-master-of-none-crimson-desert-launches-to-mixed-steam-reviews-with-players-praising-the-rpgs-visuals-but-calling-its-story-bland-and-controls-ridiculously-bad/),
  [Push Square](https://www.pushsquare.com/reviews/ps5/crimson-desert1), U): scale does not buy this area.
- **Elden Ring:** no quest log; players report missed and locked questlines, and markers were patched in later
  ([PC Gamer](https://www.pcgamer.com/elden-rings-npc-quest-markers-are-just-a-band-aid), U).
- **Systems:** Valve picks lines by most-specific rule over hundreds of world facts
  ([Ruskin, GDC 2012 slides](https://cdn.fastly.steamstatic.com/apps/valve/2012/GDC2012_Ruskin_Elan_DynamicDialog.pdf), U);
  Yarn Spinner 3 storylets and saliency
  ([docs](https://docs.yarnspinner.dev/write-yarn-scripts/advanced-scripting/storylets-and-saliency-a-primer), U);
  Creation Kit Story Manager starts quests from events and fills aliases
  ([CK wiki](https://ck.uesp.net/wiki/Story_Manager), U); UE 5.6+ MetaHuman solves face animation from audio into
  Sequencer ([docs](https://dev.epicgames.com/documentation/en-us/metahuman/audio-driven-animation), U).
- **Generative AI:** Ubisoft's Teammates is a research prototype, not a shipped game
  ([Ubisoft](https://news.ubisoft.com/en-gb/article/3mWlITIuWuu0MoVuR6o8ps), U). The 2025 SAG-AFTRA agreement
  requires consent and disclosure for voice replicas
  ([TheWrap](https://www.thewrap.com/sag-aftra-video-game-deal-details/), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. DQ-n = `docs/roadmaps/dialogue-quests.md`.

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| Conversation session: greeting, topics, choices, one speaker per player | BG3 | built | `sf/sf_rpg/src/dialogue.rs`, `mw/mw_rpg_bevy/src/dialogue.rs` | V | Fargoth flow owner-confirmed (DJ-1) | - | |
| Conditional line selection (INFO filters), text macros, result scripts | Morrowind/OpenMW | built | `mw/mw_rpg/src/{filter,text,runner}.rs` | V | disposition and stat paths mostly headless | S | DQ-10 |
| Dialogue window with clickable topic links | classic RPG | built | `sf_rpg/src/link.rs`, `sf_rpg_ui`, `sf_ui_screens/src/dialogue.rs` | V | resizable window wished | S | |
| Persuasion and services from dialogue | Morrowind | partial | `mw_rpg_bevy/src/dialogue/{persuasion,services}.rs` | V | awaiting owner (DJ-2) | S | |
| Journal book, saved | Morrowind, KCD2 | built | `sf_rpg/src/quest.rs`, `sf_ui_screens/src/journal.rs` | V | | - | |
| Quest status, objectives, failure, aliases | CK, Witcher 3, CP2077 | specced | `quests.md`, DQ-17..19 (code has stage only) | V | no active/done/failed, no quest view | M | DQ-17a |
| Tracked quest, objective markers or guidance | CP2077, GTA | specced | `quests.md`, DQ-20/21 | V | nothing on HUD or compass | M | DQ-19, MAP4 |
| Global and object quest scripts | Papyrus, REDscript quests | partial | `mw_rpg_bevy/src/dialogue/{global,local}_scripts.rs`, `mw_script` | V | 62.8 % of call sites bound at DQ-2 (AI calls added since); wiki still says local scripts don't run (stale) | M | DQ-5b4, 5c2 |
| Script edge events (activate, pick up, death, hit) | Creation Kit | specced | DQ-6, DQ-12 | D | quests can't see these | M | IN31, combat |
| Quests changing the world: enable/disable, lock, move, place | all | missing | no such op in `mw_rpg/src/api.rs` `GameOp` (DQ-7) | V | biggest narrative blocker left | L | DQ-7, locks |
| Main quest completable | all | partial | `mw_rpg/tests/main_quest_trace.rs` | D | headless bot reaches 15 of 355 stages (bot gaps included) | L | DQ-6..15 |
| Rule-database selection, once/cooldown, memory | L4D, Yarn 3 | specced | `dialogue-rules.md`, DQ-23/24 | V | no `sf_rpg` rules module | M | |
| Voiced greetings and idle chatter | RDR2 | partial | `mw/mw_audio/src/voice.rs`, `mw_audio_bevy` `VoicePlugin` | V | **`dev` feature only**: release NPCs are silent | S | AU-3..5 |
| Combat, crime and event barks | RDR2, KCD2 | partial | `SayVoice` message | V | only tests send it; no bark queue or priority (DQ-25) | M | combat, crime events |
| Subtitles for barks and scenes | CP2077 | missing | line text goes to a debug log; subtitle setting only in the UI demo | V | no subtitle widget, size or speaker options | S | DQ-29b |
| Timed quick replies to NPCs | CP2077, GTA | specced | DQ-39 | D | | M | DQ-23, 25 |
| Cinematic conversations: auto shots, pacing, timed choices | Witcher 3, BG3, CP2077 | specced | `dialogue-presentation.md`, DQ-27..29 | V | no stage crate, no camera takeover | L | camera |
| Conversation interrupts and resume | CP2077 | specced | DQ-31 | D | | M | combat, crime |
| Lip sync from voice | CP2077 (JALI), UE | partial | loudness `LipSync` in `mw_audio_bevy`; `mw_actors_bevy/src/faces.rs` `Talking` | V | **nothing connects them:** mouths move only on the dev `Y` key; visemes specced (DQ-32) | S then M | |
| Gaze, nods, gestures, facial emotion in talk | all AAA | partial | `mw_walkers_bevy/src/head_track.rs` | V | head turn only; gestures specced (DQ-30), emotion not planned | L | anim lane, 10 |
| In-engine cutscenes (timeline of camera, actors, audio, events) | Sequencer, Decima, RED | missing | no spec; authored shots left to dialogue Stage 6 | V | no sequencer or walk-and-talk | XL | camera, anim, tools |
| Performance capture, staged animation | BG3, RDR2 | missing | owner rule: packs and Kimodo, no mocap | D | out of scope; generated staging instead | - | |
| Video playback | all | partial | `sf_video(_bevy)`, `mw_exterior_bevy/src/intro.rs` | V | no script op plays a movie | S | script host |
| Authoring format for new content (scenes, Yarn import) | Yarn, Ink, articy | specced | `dialogue-authoring.md`, DQ-35/36 | D | new games can't write dialogue yet | L | DQ-23 |
| Line IDs, translated string tables, voice keys | all | specced | DQ-37; `sf_ui/src/l10n.rs` localises UI | V | dialogue text not localisable by mods | M | |
| Visible consequences and reactivity (reputation, gossip, world state) | CP2077, KCD2, BG3 | partial | disposition, faction and journal ops; `ConsequenceRules` AI25 | V | effects stay inside dialogue | L | AI25, DQ-7 |
| Event-started and generated quests | Skyrim Radiant | missing | alias seam only (queued after Stage 6) | D | | L | DQ-17, 23 |
| Phone, letters, remote conversation | CP2077, GTA VI | missing | | D | Morrowind needs none; framework seam only | M | |
| Co-op conversations and shared journal | BG3 | partial | `Conversations` claim | V | no networking; listeners specced | M | 15 |

## Christmas list

1. Walk up to anyone and get a framed scene with gaze, gesture and lips, generated, no hand animation.
2. Walk-and-talk, and conversations you can leave, interrupt or shoot your way out of.
3. A town that talks: overlapping barks with subtitles, gossip about what you did, nothing repeating for hours.
4. Authored cutscenes on a timeline editor with live scrubbing, hot reload and the player's own gear.
5. Quests as data graphs with a visual debugger: why a line or stage is unavailable, answered in one click.
6. Consequences you can see: shut shops, new guards, changed rumours, a journal that records the cause.
7. A story manager that casts living NPCs and real places into side stories and never takes a quest-critical one.
8. Every line, mod lines included, voiced or not, in any language, with matching mouths.
9. A quest view that guides when asked and stays silent in Classic: notes, people met, "what was I doing?".
10. Optional generated chatter behind the `LineProvider` seam: off by default, local, no game effect.

## What's left

1. **Scripts that move the world:** DQ-6, DQ-7, DQ-8, DQ-9, then death, magic and jail hooks (DQ-12..15). Without
   them the main quest stops; rerun the trace after each slice.
2. **Cheap fixes (S):** feed `LipSync` into `Talking`; show bark subtitles; get voices out of `dev` once the owner has
   heard them (AU-3..5); correct the wiki's "local scripts do not run".
3. **Quest status and objectives** (DQ-17..20): data first, so dialogue, AI and UI read one source.
4. **Rule database and barks** (DQ-23..25): one selector for topics and the world's chatter, with combat and crime
   emitters.
5. **Cinematic presenter** (DQ-27..30), then viseme bake and interrupts (DQ-31/32): the Modern Morrowind look.
6. **Authoring and localisation** (DQ-35..37): scenes and line tables as mod content, before anyone writes new story.
7. Not yet specced, needs the owner's go: a timeline sequencer for cutscenes (camera takeover is its first piece),
   walk-and-talk, facial emotion, and event-started quests.
8. Net-ready: quests stay host state, one driver per conversation, rule randomness on host ticks (already decided).
9. Do not chase actor-captured volume; spend on generated staging, selection quality and visible consequences.
