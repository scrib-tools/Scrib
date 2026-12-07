# What makes an open world's NPCs feel alive, and how small teams got there

Research notes, 2026-12-07 (web only). Every claim has a URL fetched in this run. Marks: **[1st]** developer talk, chapter, postmortem, interview, devlog or paper; **[2nd]** news or fan write-up of a developer statement; **[crit]** critical analysis. Pages that came back truncated are named in "Not found".

## Short answer

1. The sources that argue the point (Guerrilla, CD Projekt, Warpefelt's study, Hitman, Smart Zones) put perceived life in **awareness and reaction**, **purposeful activity tied to place and role**, and **visible persistence**. Animation fidelity of the activity itself is not what they name.
2. The most damning failures are NPCs that ignore events near them, or react wrongly. That is a bigger problem than a plain animation.
3. Nobody I read names exact hand-on-prop manipulation as the main driver. Rockstar describes it as months-long polish on a very large team (section 5).

## 1. Big-budget references

**Rockstar (RDR2, GTA V, GTA VI)**
- RDR2: the interaction system grew out of upgrading gang members to be "smarter and equipped with better memories", then was extended to the whole world. Players can talk to nearly anyone "without ever drawing a gun", and the options depend on the person and the situation. Sarwar calls it "a huge leap forward". [2nd, Wccftech relaying Rockstar] https://wccftech.com/rockstar-explains-npc-interaction-rdr2/
- Critical view: RDR2 NPCs react to you but "only exist in relation to me"; Witcher 3's Novigrad and Yakuza's Kamurocho feel like places where things happen without the player. The author says the problem is not AI quality but NPCs having no lives independent of the player. Camp party scenes are the strongest counterexample. [crit, Kotaku] https://kotaku.com/red-dead-redemption-2s-puppet-like-npcs-make-its-world-1830081078
- GTA V ambient dialogue: reusable archetypes (ranger, wannabe celebrity) with a line pool for ambient talk and another for reacting to the player (too close, aimed gun, hit car). Replies are short and end the exchange to keep it simple. The analyst calls small one-off remarks "an often overlooked, but critical part of the game's interactivity". The article is an inference, not Rockstar's own account. [crit, Game Developer] https://gamedeveloper.com/design/breaking-down-gta-v-s-pedestrian-dialogue-system-an-analysis-with-speculative-examples
- Scenario points (GTA IV format, documented by fans; GTA V uses a different file format, so treat as the concept only). Each scenario has a task type (Stationary, MoveBetween, Group, Seated, Wandering), a time window `StartEnd`, a spawn probability `Prob`, `MaxInRange` to cap density, `WillAttractPeds`, `TimeTillPedLeaves`, and per-model blocks. [2nd, fan wiki] http://www.grandtheftwiki.com/Scenarios.dat
- GTA VI budget figures: Mark Tennant (VP Animation) is quoted as saying the team built "close to a thousand animation sets for ambient activities" plus "hundreds of bespoke one-off events and custom sequences". [2nd, TechRadar interview] https://techradar.com/gaming/there-are-close-to-a-thousand-animation-sets-for-ambient-activities-how-rockstars-gameplay-animation-makes-gta-6-a-fully-living-and-breathing-world-from-breathtaking-foot-chases-to-details-like-how-characters-open-a-door . Separate headline counts (600,000 NPC animations vs 300,000 in RDR2 and 55,000 in GTA V) are in search results only and are a different metric: https://gamingbolt.com/grand-theft-auto-6-features-well-over-600000-animations-double-of-red-dead-redemption-2
- Rob Nelson: "It's really design before intelligence" (via search result, not read in full): https://tech.yahoo.com/gaming/articles/gta-vi-33-000-unique-192818550.html

**CD Projekt**
- Witcher 3: Philipp Weber says the team in 2012 focused on a correct day/night cycle and daily routines, with reactions to the player getting less attention. NPCs initially dropped everything (including babies) when Geralt caused chaos. The fix was giving NPCs sets of locations to move to (50 Novigrad harbour sailors have about 200 possible locations). In an eight-house village, players check whether the people really exist. [2nd, mein-mmo relaying Weber] https://mein-mmo.de/en/the-witcher-3-wanted-realistic-npcs-but-that-caused-mothers-to-abandon-their-babies,1582612/
- Cyberpunk 2077 at launch: critics said scared pedestrians vanish when out of view and NPCs keep repeating an action until the player moves. A CDPR investor-call remark placing NPC behaviour "in the general category of bugs" is only via a forum repost (unverified). [2nd, search-result summaries] https://www.playstationlifestyle.net/?p=841377 and https://www.tomshardware.com/news/cyberpunk-deletes-idling-cars-scared-crowds (headline only; body not retrieved)
- 2.0: PC Gamer reports "believability" as the guiding word, plus improved crowd reactions, pathfinding and despawning, and crowds that can turn aggressive. I could not read the patch-note text itself. [2nd] https://pcgamer.com/as-cdpr-resurrected-cyberpunk-2077-it-focused-on-one-word-believability (headline only) and https://pcgamer.com/cyberpunk-2077-2-0-patch-breakdown (contents list only). Treat the 2.0 change list as unconfirmed.

**Warhorse (KCD, KCD2)**
- GDC 2026 abstract: NPCs follow daily routines and respond to player actions even when the player is elsewhere. KCD2 has nearly 2,400 NPCs, about half in one city, and needed AI level-of-detail, with the scripting interface independent of the LOD tier. [1st abstract, GDC Vault] https://gdcvault.com/play/1035718/Supporting-Thousands-of-NPCs-in
- Daily-life detail (breakfast with others, work, shopping, pub) and routines that change on events are reported second-hand. [2nd] https://wccftech.com/kingdom-come-deliverance-2-dev-talks-about-dynamic-npc-routines-and-emergent-storytelling-for-side-quests/

**Guerrilla (Horizon Forbidden West)** (the most useful source for this brief)
- Espen Sogn, GDC 2023: he called Zero Dawn's living world a "failure" (partly hyper-critical). It looked vibrant but did not feel vibrant: behaviours existed in isolation, a sawmill looked functional but no NPC paid attention to it, and NPCs felt "like set dressing". [1st via Game Developer's talk report] https://www.gamedeveloper.com/marketing/adding-texture-to-the-people-and-places-of-horizon-forbidden-west
- The fix was "texture": small layered details with narrative implications. Tribes got signature behaviours (Tenakth draw knives from a different place; Utaru sit close, arm round shoulders, talk nose-to-nose; each tribe carries water differently). Test: can you tell who these people are just by watching? Same source.
- Progress without a permanent change: long loops (a painter works along a wall, then reverses) and two states with a long pause (a crate moved to the floor, much later moved back). Same source.
- Every non-combat NPC is in a crowd system with designer rules for reactions and walk paths, plus an attitude system for personality. NPCs lean on walls, move materials and drink from cups. [2nd, PlayStation Blog] https://blog.playstation.com/2021/11/22/horizon-forbidden-west-an-authentic-world/

**Ubisoft**
- AC Unity (Therien): "It's not The Sims", but NPCs follow routines (shining shoes, building barricades); "dozens" of behaviours per NPC, about six moods that change face and gait, "crowd stations" around events, and 70+ animators. [2nd, Kill Screen] https://www.killscreen.com/assassins-creed-unity-making-crowd-main-character
- Unity AI recycling and crowd-event postmortem exist as GDC talks. I read only their listings. https://www.gdcvault.com/play/1022141/Massive-Crowd-on-Assassin-s

**IO Interactive (Hitman)**
- Crowd members are a minimal state machine (idle, walking, pending walk), with preferred and maximum speeds. Authored crowd groups look at points of interest. "Behaviour zones" are pulses from events (a drawn gun) that trigger looking, avoiding, alerted, scared or prone, tuned per level. Crowds "never calm down once you set them off". A crowd agent can be "possessed" by a full behaviour-tree AI when a situation needs it. Absolution had 1,200 agents with 500 visible. [2nd, Game Developer] https://gamedeveloper.com/design/the-ai-of-hitman-2016-

**Bethesda (Radiant AI)**
- Promised in 2005: about 1,000 NPCs with 24/7 goals. Shipped: schedules exist, but NPCs can't buy anything, food is free, few steal, and conversations repeat across whole cities because of the voice-recording budget. Emil Pagliarulo: designers need control, and "things can go haywire when NPCs have a mind of their own". The author argues the "not scripted" framing is dated. [crit, blog] https://blog.paavo.me/radiant-ai
- Nesmith said Skyrim's version is more advanced but subtler, and that "the quirkiness of Radiant AI in Oblivion is what makes it noticeable". [2nd] https://frvr.com/blog/news/elder-scrolls-designer-explains-that-radiant-ai-is-an-enormous-investment-for-bethesda-but-every-improvement-actually-makes-it-less-noticeable-to-players/
- Lesson: deep invisible simulation does not read as life. Visible, legible behaviour does.

**Naughty Dog (TLOU2)**
- "Vague knowledge" awareness state between fully aware and unaware (enemy AI, via search results only). [2nd] https://www.gamespot.com/articles/the-last-of-us-2s-upgraded-enemy-ai-will-make-for-/1100-6470119/
- Collinsworth's ambient talk and the ally talk are members-only. Nothing usable on barks or names. https://gdcvault.com/play/1027207/Bringing-Allies-to-Life-in

**Others**
- Square Enix (FFXV, Miyake GDC 2018): ambient AI uses smart objects (a chair carries traits that suggest an action and animation) and rule-based logic. Heat maps of NPC behaviour showed a busy market street against quiet side streets. Spatial awareness (distance and facing) drives conversations. No numbers. [2nd] https://gamedeveloper.com/programming/the-ai-systems-that-govern-i-final-fantasy-xv-i-s-believable-npcs
- Capcom (Dragon's Dogma 2): Itsuno says they worked to stop Pawns repeating lines; per-NPC thinking was a major cause of town performance problems. [2nd, search results] https://pcgamer.com/games/rpg/galaxy-brained-npcs-thinking-too-much-were-the-source-of-dragon-dogma-2s-performance-woes-in-towns-say-devs
- Hogwarts Legacy, Sucker Punch: nothing found.

## 2. Small-team and simulation references

- **Gothic:** per community documentation, routines run in a script state when the NPC has nothing else to do. Talking or taking damage interrupts the routine, and it restarts afterwards. NPCs find places to stand or sit by named freepoints. [2nd, modding wiki] https://ataulien.github.io/Inside-Gothic/DailyRoutine . No Piranha Bytes interview on animation count found. A 2024 GameStar claim that Piranha Bytes builds an "illusion of a world that works without the player" is search-result-only.
- **S.T.A.L.K.E.R. A-Life:** online AI within roughly 150 m of the player, offline graph simulation beyond. Smart Terrains add rules to NPCs that enter them. Many planned features were cut (factions, NPCs defending camps or gathering round fires). The article admits part of the effect is illusion. [2nd] https://gamedeveloper.com/design/a-life-an-insight-into-ambitious-ai . S.T.A.L.K.E.R. 2 shrank the full-simulation radius (Edge, via search result).
- **Shadows of Doubt (solo dev devlog):** replaced precomputed routines with a goal-based "sims-like stat system" (eat, drink, sleep). Spontaneous reactions to noises and sightings are part of the intended feel. AI update rate drops far from the player so about 95% of citizens are cheap. The post says nothing on animation. [1st] https://colepowered.itch.io/shadows/devlog/78044/shadows-of-doubt-devblog-15-moving-in-the-citizens
- **RimWorld / Dwarf Fortress:** Sylvester says the game is designed to generate story, and that the simulation must be one a player can observe and comprehend. Simple graphics are an asset. He is described as inspired by player-written Dwarf Fortress stories. [2nd] https://gamedeveloper.com/design/how-i-rimworld-i-fleshes-out-the-i-dwarf-fortress-i-formula (search summary). I did not read the page.
- **Kenshi, Mount & Blade, Outward, Stardew:** no usable first-hand source found.

## 3. Ingredients and what the evidence says

- **Smart Zones (academic/industry chapter):** a Living Scene is NPCs in roles (main, supporting, extra) with behaviours chosen by probability for variety. Synchronisation points make the scene coherent: when the juggler finishes, spectators stop commenting and congratulate. Latecomers sync to the current behaviour. Triggers include time, presence and object use. Roles reuse across scenes. [1st, Game AI Pro 2 ch. 11] https://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter11_Smart_Zones_to_Create_the_Ambience_of_Life.pdf
- **Schedules and purpose:** Gothic, KCD, Witcher 3, Shadows of Doubt and Unity all lead with routines. Witcher 3's lead says players test them in small villages, and that reactions got too little attention.
- **Scenario points:** GTA IV's format shows the cheap authoring recipe. One point, one looping animation set, a time window, a spawn chance and a density cap.
- **Attention and gaze:** only search-result evidence. A TU Delft master's thesis found characters responding to a person's gaze with their own were rated more believable and socially present, with other findings inconclusive. A Penn study found viewers read procedurally animated gaze as trust. Single studies, not read in full. https://repository.tudelft.nl/file/File_c8f1ac34-9d06-4958-9c58-90c71712707e and https://repository.upenn.edu/hms/158
- **Reactions:** see the next section. Weber's panic fix (give a set of destinations) and Hitman's per-level behaviour zones are the two concrete designs I found.
- **Group behaviour:** Smart Zones roles and sync points; Utaru sitting close; Unity crowd stations.
- **Persistence and consequence:** A-Life cascades; KCD NPCs follow routines while the player is away; RDR2 gang memory. Critic: consequences only toward the player feel like puppets.
- **Variety:** Smart Zones probabilistic choice; Unity moods; Horizon tribe-specific carry and greet styles; GTA archetype pools.
- **Transitions:** only Shroff's chapter (section 5) says anything concrete.
- **Which gives most life per unit of content?** No developer ranks these. The only ranking evidence is Warpefelt's study of what breaks immersion (next section). Everything else is inference from what each source emphasises.

## 4. Failure cases

- **Study of 14 AAA games** (Morrowind, Oblivion, Skyrim, Fallout 3, LA Noire, Fable 3, AC Revelations and others). The values violated most were Lack of Awareness, Models of Others (10 violating games in each of the two rating studies), Adaption, and Model of Self. Examples: Fable 3 villagers ignore bullets flying past; an Oblivion lizardman pushed into a moat is "merrily" greetings-happy afterwards; a Skyrim hunter chats while a crab kills him. The paper's six "anti-heuristics" boil down to being omniscient when it should not be, oblivious to what it should notice, and failing to improve its situation. [1st, paper] https://people.dsv.su.se/~hw/papers/Warpefelt%20Str%C3%A5%C3%A5t%20-%20The%20Dos%20and%20Donts%20of%20NPC%20social%20capability.pdf
- **Repetition and visible clockwork:** the same paper says players start seeing patterns. Oblivion repeats conversations because of the VO budget (blog above). CP2077 NPCs repeat an action until the player moves (reddit-sourced criticism via search).
- **Over-dropping:** Witcher 3 NPCs dropped babies (mein-mmo above).
- **Popping / vanishing:** CP2077 launch (links above).
- **Dissociation from the world:** Zero Dawn's sawmill with no one attending it (Sogn); RDR2's "movie set" Valentine (Kotaku).
- **Sliding into furniture, synchronised idles, frozen stares:** no source found that treats them as a named top failure. Shroff's chapter does name foot sliding as the cost to hide when correcting motion.

## 5. Animation content budgets and reuse

- **Shroff (Game AI Pro 2 ch. 36):** 360 degrees of start-to-walk coverage from three animations (0, 120 left, 120 right), using motion correction that spreads the remaining rotation evenly over the animation's rotating frames, with a little foot shuffle authored in to hide sliding. More coverage by adding 60-degree variants if fidelity falls short. Motion correction also applies to one-off animations "where the end position of the character is set by the game", such as entering a vehicle or using a specific object: compute the offset to the target and apply a delta per frame. Game-driven plus animation-driven movement is the recommended mix. [1st] https://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter36_Realizing_NPCs_Animation_and_Behavior_Control_for_Believable_Characters.pdf
- **Rockstar (GTA VI):** about 1,000 ambient animation sets plus hundreds of bespoke one-off events (Tennant, via TechRadar above). This is the aspirational ceiling, not a small-team budget.
- **Ubisoft (Unity):** "more than 70 animators" (Kill Screen above).
- **Horizon:** reuse is deliberate. Tribe-specific animations are not reused everywhere (Game Developer above). Long looping animations and two-state pauses fake progress cheaply.
- **Hitman:** motion graphs and a learned controller choose from recorded clips for crowd locomotion. Distant agents get reduced or no animation. [2nd] https://gamedeveloper.com/design/the-ai-of-hitman-2016-
- **Fine manipulation:** the one explicit statement is Rockstar's Mike Jones on a door opened with the hip while carrying drinks: "That took months of development, but it matters." [2nd, TechRadar above]. This is a detail from the studio with the largest animation team in the field. Horizon's example props (crate, cup, wall lean) are tied to a purpose and place, not described as hand precision.

## 6. Where a tiny team should spend (ranked by perceived life per unit of content)

1. **Awareness and reaction to the player and to nearby events**, including not doing absurd things. Evidence: the worst violations in the 14-game study are lack of awareness and not reacting; Witcher 3's panic problem; Hitman behaviour zones as a cheap design (one pulse, a handful of responses: look, avoid, scared); Fable 3 villagers ignoring gunfire. https://people.dsv.su.se/~hw/papers/Warpefelt%20Str%C3%A5%C3%A5t%20-%20The%20Dos%20and%20Donts%20of%20NPC%20social%20capability.pdf
2. **Purposeful movement tied to place and role** (a routine that goes somewhere for a reason, with a signature task per group). Evidence: Sogn's sawmill and "set dressing" lesson; Gothic/KCD/Shadows of Doubt routines. https://www.gamedeveloper.com/marketing/adding-texture-to-the-people-and-places-of-horizon-forbidden-west
3. **Persistence and off-screen continuity** (the world goes on without you; a cheap LOD for distant NPCs). Evidence: KCD GDC abstract; A-Life; Shadows of Doubt (95% cheap). https://gdcvault.com/play/1035718/Supporting-Thousands-of-NPCs-in
4. **Scenario points with a few looping activities, time windows, spawn chance and density caps.** The cheapest authoring pattern found. Evidence: GTA IV scenarios; FFXV smart objects; Smart Zones. http://www.grandtheftwiki.com/Scenarios.dat
5. **Role variety through identity rather than clip count**: group-specific carry, greet, sit and walk styles, moods, probabilistic behaviour choice. Evidence: Horizon tribes, Unity moods, Smart Zones. https://blog.playstation.com/2021/11/22/horizon-forbidden-west-an-authentic-world/
6. **Short, archetype-based barks and NPC-to-NPC chatter, with enough variety not to repeat.** Evidence: GTA V dialogue analysis; Oblivion's repeating conversations; Itsuno on Pawns. https://gamedeveloper.com/design/breaking-down-gta-v-s-pedestrian-dialogue-system-an-analysis-with-speculative-examples
7. **Group scenes with roles and sync points** (two or three NPCs, a main role, spectators). Evidence: Smart Zones. https://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter11_Smart_Zones_to_Create_the_Ambience_of_Life.pdf
8. **Gaze toward the player and events.** Weak evidence: one thesis and one study, only seen in search results. Cheap to build, so worth trying. Verify against a source before relying on it.
9. **Entry and exit transitions plus motion warping to the object**, so a small set of clips fits any chair or counter. Evidence: Shroff's three-clip coverage and per-frame delta alignment to a target. https://www.gameaipro.com/GameAIPro2/GameAIPro2_Chapter36_Realizing_NPCs_Animation_and_Behavior_Control_for_Believable_Characters.pdf
10. **Visible "progress without ending"** (long loops, two-state pauses) for workers. https://www.gamedeveloper.com/marketing/adding-texture-to-the-people-and-places-of-horizon-forbidden-west

**Plain statement on fine object manipulation.** No source I read names exact hands on a tankard or pulling out chairs as a main driver of aliveness. The sources that analyse failure (Warpefelt, Sogn, Weber) name awareness, connection to the world and reactions. The one explicit manipulation example (Rockstar's hip-opened door) is described as months of polish at the best-funded animation team in the industry. In this evidence it is late polish. Entry to and exit from an activity matter more than the loop itself, but even there only Shroff gives concrete content-saving numbers.

## Not found

- A first-hand Rockstar talk on RDR2 scenarios or ambient animation counts (only press quotes and fan docs).
- GTA V's actual scenario file format (only GTA IV's, via a fan wiki).
- CD Projekt first-hand material on Cyberpunk 2.0 crowd changes. The PC Gamer pages came back as headline or contents only.
- A Piranha Bytes interview on Gothic routines; any first-hand Kenshi, Mount & Blade, Outward or Stardew source.
- Ubisoft Unity / Syndicate, Naughty Dog TLOU2 ambient, Avalanche, Sucker Punch talk contents (GDC Vault is members-only).
- Skubch's "Ambient Interactions" Game AI Pro chapter (URL guess returned 404).
- A study that experimentally ranks ingredients by perceived believability. Closest: Warpefelt's black-box study of immersion breaks (counts, not a ranking of positives).
- Source for foot-sliding, synchronised idles or frozen stares as top failure causes.
- The GamesRadar "deceptively complex art of just standing around" article body, and the 2026 Rob Nelson interviews (bodies truncated or 403).
