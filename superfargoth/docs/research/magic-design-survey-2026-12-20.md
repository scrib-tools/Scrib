# Magic design survey (2026-12-20)

Purpose: input to the owner's magic brainstorm. This collects what shipped games and mods did; it does not design our system.
Source quality: many pages were read through a summarising fetch, and some were search-result summaries only; those are marked
(search). Anything not confirmed is marked "unconfirmed". Developer talks (GDC Vault) could not be opened in this run, so
design intent is mostly from postmortems, interviews and wikis. Pages that failed to load (Hex Casting book, Ars Nouveau wiki
internals, DOS2 wiki tables, thumbsticks GDC summary) are not used.

## Games and mods

### Noita (wands, spell modifiers)
- Core: a wand is a spell queue with stats (capacity, cast delay, recharge, mana max/charge, spells per cast, shuffle). Spells,
  modifiers, multicasts, triggers and timers sit in slots and fire left to right on click; modifiers act on later slots
  ([wiki](https://noita.wiki.gg/wiki/Wands), [GameSpot via search](https://www.gamespot.com/reviews/noita-review/1900-6417589/)).
- Open-ended: designers say the wand system was inspired by deck builders (Dominion): spells are cards moved between wands, "easy in
  theory, but in practice, it creates a lot of interesting situations" ([80.lv](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/)).
  The world is a per-pixel simulation: fire spreads through oil, stops at water, ignited water becomes steam (same source). Enemies
  can use wands. Capacity softcap 26, with rare outliers ([wiki](https://noita.wiki.gg/wiki/Wands)).
- Frustration: strict slot order is hard to discover without guidance (GameSpot, search). Some spells accelerate back to the caster
  ("Noita'd" deaths, [Wikipedia](https://en.wikipedia.org/wiki/Noita_(video_game))). Always-cast spells with limited charges become
  unlimited; negative cast delay or recharge lets stacks of spells be free ([wiki](https://noita.wiki.gg/wiki/Wands)).
- Real time: aim with the mouse, delay and recharge run in parallel, mana gates chains; if mana runs out mid-chain a modifier or
  trigger is skipped and the chain partly fires (wiki). Balance: wand tiers and stat templates by area; permadeath makes broken
  builds a feature, not a bug (unconfirmed as a stated intent).

### Magicka (element combination)
- Core: eight base elements plus steam and ice, queued up to five, then fired; a fixed hierarchy decides spell type
  (shield, projectile, beam, steam, lightning, spray); opposed elements cancel ([Wikipedia](https://en.wikipedia.org/wiki/Magicka),
  [Escapist via search](https://www.escapistmagazine.com/)). Goal: spellcasting that feels like "taming the secret arcane energies"
  instead of draining a mana bar ([postmortem](https://gamedeveloper.com/business/postmortem-arrowhead-game-studios-i-magicka-i-)).
- Open-ended: the combination space is the interface; there is no mana bar, elements "give meaning to each spell, and vary its
  efficiency" (postmortem).
- Frustration and degeneracy: launch bugs; veteran developers advised removing friendly fire and adding spell hotkeys, and the team
  refused both to keep the chaotic feel; balance was tuned by raising spell power and enemy toughness (postmortem). Friendly fire
  is permanently on in the sequel ([search](https://www.gamespot.com/articles/magicka-impressions-first-look/1100-6253064/)).
- Real time: the queueing step takes time and exposes you; co-op chaos is the product.

### Arx Fatalis and Ultima Underworld (runes)
- Arx: the player draws runes in the air with the mouse; a spell works only if the gesture is correct; runes are found or bought and
  combining them unlocks spells. The Xbox port reduced this to d-pad sequences and queued spells (up to three)
  ([Wikipedia](https://en.wikipedia.org/wiki/Arx_Fatalis)). Computer Gaming World called the interface "the most annoying of the year"
  (not stated to be about magic specifically); IGN praised the spell system (same source).
- Underworld: runestones must be found in the world; the player selects a combination to cast; over forty spells, some
  undocumented; separate "mantras" typed at shrines raise skills, and complex mantras are hidden in the game
  ([Wikipedia](https://en.wikipedia.org/wiki/Ultima_Underworld:_The_Stygian_Abyss)).
- Open-ended: discovery by finding runes and experimenting with combinations; the controller port shows the cost of gesture input.

### Divinity: Original Sin 2 and Baldur's Gate 3 (surfaces)
- DOS2: spells create or change surfaces and clouds. Fire on water makes steam (removes Burning); shock on water electrifies the
  surface (Shocked then Stunned); shock on steam makes electrified steam; poison clouds explode with fire; rain or tornado clear
  clouds; blessed steam heals ([GamePressure](https://www.gamepressure.com/originalsinii/environmental-effects-and-combinations/zea274), search).
  Larian says reactivity forces the team to design the world so it comes to life (GameWatcher, search). Larian's design lead says
  BG3's D&D rules pushed systemic interactions into the background and they are returning for the next Divinity
  ([PC Gamer](https://www.pcgamer.com/games/rpg/larian-design-lead-on-divinity-combat-the-big-thing-that-is-coming-back-is-the-elemental-interactions/)).
- BG3 keeps surfaces inside 5e: Create Water makes Water (Wet, puts out fire); Grease burns into Fire or is washed away; Ray of
  Frost freezes water or blood into Ice, which can knock creatures prone; Web burns; Flaming Sphere leaves Fire as it moves
  ([bg3.wiki](https://bg3.wiki/wiki/D%26D_5e_Spell_Changes)).
- Concentration: breaks if the caster falls prone, with no save, so knockdown beats damage; long-duration spells were shortened
  to rounds or until a Long Rest to fit pacing; summons got their own initiative and HP (same wiki). Upcasting adds effects only for
  some spells (Grease has none) ([HyperX and guides, search](https://blog.hyperx.com/article/11050/how-concentration-works-in-baldurs-gate-3)).
- Turn-based, so no cast-time reading; the surface graph is the transferable part. Combat areas are vertically large and
  horizontally small, so ranges were cut to ~18 m (bg3.wiki).

### Zelda BotW and TotK (chemistry engine, Ultrahand, Fuse)
- BotW: Dohta framed physics as a rule-based movement calculator and chemistry as a rule-based state calculator; elements and
  materials interact (fire, water, ice, wind, electricity); puzzles reference real-world behaviour so players solve them by instinct
  ([GamesBeat, Tom's Guide summaries, search](https://gamesbeat.com/the-legend-of-zelda-breath-of-the-wild-makes-chemistry-just-as-important-as-physics/)).
  The team said it is not real chemistry (same search).
- TotK: "create games through multiplication"; Ultrahand grew from vehicle prototypes built from BotW parts; many attach
  combinations were tuned so results do not disappoint; a glue bulge and one consistent attach sound give feedback; Zonai devices
  are household-like objects (a fan) on a battery-style gauge, a "magic-like ability" made intuitive
  ([Nintendo interview](https://www.nintendo.com/sg/interview/totk/04.html)).
- Physics programmer: non-physics objects clashing with Ultrahand objects caused constant bugs; the fix was to make everything
  physics-driven, which also allowed multiple solutions per puzzle ([Shacknews GDC 2024](https://shacknews.com/article/139210/zelda-totk-gdc-2024-panel-recap)).
- Real time: abilities are instant and aimed; limits are stamina, battery and the physical world, not mana.

### Dark Messiah and Dishonored (magic as physics and traversal)
- Dark Messiah: frost freezes enemies (so they break) or the ground (so kicked enemies slide into hazards), fire ignites arrows,
  telekinesis throws boxes and bodies; kicking enemies off cliffs or into fire is the best kill; "Everything has more than one way
  of interacting with everything else"; every build, including mages, still kicks
  ([Game Developer](https://www.gamedeveloper.com/game-platforms/analysis-paradoxes-in-i-dark-messiah-of-might-magic-i-)).
  Complaints: platforming, damage spells that do not scale (GameSpot, search); after Bioshock its prompted environment kills
  felt less brilliant (Trusted Reviews, search).
- Dishonored: powers use mana that partly regenerates (cheap Blink and Dark Vision stay usable, potions gate Possession and Bend
  Time); designers say a player cannot get every power in one run; they researched unexpected power combinations and redesigned levels
  to allow them instead of blocking ([Wikipedia](https://en.wikipedia.org/wiki/Dishonored)). Playtesters treated it as a shooter
  until Blink was added: "transformative" ([GamesRadar, search](https://www.gamesradar.com/dishonoreds-defining-power-was-last-minute-call)).
  Critique: fully upgraded powers can reduce the incentive to explore (Escapist, in the Wikipedia article).

### Elden Ring and Black Myth: Wukong (action-feel magic)
- Elden Ring: spells cost FP; casting also drains some stamina; Mind raises FP; Intelligence, Mind and Dexterity scale spells in
  different ways; more powerful spells take longer to cast and a long cast can get you hit before it finishes; patch 1.04 raised cast
  speed on many spells ([search results](https://pcgamer.com/i-love-elden-rings-sorcery-but-it-might-be-too-good),
  [win.gg](https://win.gg/news/sorcery-is-either-good-or-abysmal-in-elden-ring-heres-why/), [Twinfinite](https://twinfinite.net/news/elden-ring-patch-1-04-notes-reveal-major-rebalancing-of-magic-weapons/)).
  Reception: dominant in exploration and against large or stationary enemies, weaker against fast bosses, with a jagged difficulty
  curve; one analysis argues some bosses are too fast for most spells. Catalysts (staffs, seals) are the casting gate. All search-level.
- Black Myth: spells use mana, one spell per category can be equipped; Immobilize freezes the target; "spirits" are temporary
  transformations that borrow a defeated boss's attack; Rock Solid doubles as the parry; guides favour melee with spell support
  ([search](https://maxroll.gg/black-myth-wukong/guides/black-myth-wukong-spell-guide)). Reviewers say spells are fun alongside melee.

### Dragon's Dogma 2 (casting feel and co-op)
- Casting has chant time; a hit during a channel can cancel it; mages often cannot move while casting; holding the button speeds the
  cast at a stamina cost; Sorcerers trade slower preparation for power; two Sorcerers casting the same spell together shorten the
  cast and can sync for more damage; Silence blocks casting for you and pawns ([search results](https://www.gamepressure.com/dragons-dogma-2/how-to-cast-spells/zd112fc),
  [Deltias](https://deltiasgaming.com/?p=60350)). Developer statements: none found. Pawn casting quirks are from the first game
  (Steam thread, search).

### Avowed (2025)
- Wands for ranged magic, a grimoire in the off hand for higher spells, a sword or gun in the other slot; a spell must first be seen
  in a grimoire; Grimoire Snap is a passive-unlocked buff; magic mixes freely with melee, so the player "never has to compromise"
  ([Sportskeeda](https://sportskeeda.com/esports/avowed-magic-grimoire-wand-guide), [Kotaku](https://kotaku.com/avowed-best-weapon-combos-wand-grimoire-sword-gun-1851766074), search).
  GamesRadar calls it "my favorite [magic combat] in RPG history" (headline only; reasons not read). Spell combination: unconfirmed.

### Skyrim and Oblivion spellmaking, and Skyrim mods
- Skyrim dropped Oblivion's spellmaking for preset spells; no official reason found; fan theories only (unconfirmed)
  ([Game Rant, search](https://gamerant.com/the-elder-scrolls-6-oblivion-skyrim-magic-customization/)).
- Mods: Apocalypse adds 155 spells; Odin is tighter and rebalances vanilla; Mysticism rebalances and fills skill gaps, and overlaps
  with Odin; Arcanum adds an Arcane Escritoire table and plans 300+ spells; Spell Research is a framework where you discover,
  study and write theses on archetypes; Apoapse's Arcana lets you pick up to five archetypes plus a school, aiming style
  (area, self, target, location) and timing (concentration or fire-and-forget); Spellforge changes how spells are acquired
  (forges, resin) ([Nexus pages via search](https://www.nexusmods.com/skyrimspecialedition/mods/54483),
  [Sportskeeda](https://sportskeeda.com/esports/5-essential-spell-mods-expand-skyrim-mage-s-arsenal)). Elemental Destruction (reaperix; Redux by Phenderix)
  adds 29 spells including earth, water and wind destruction that scale with fire, frost and shock perks and resistances, and needs a
  patch for Ordinator perks ([Nexus pages via search](https://www.nexusmods.com/skyrimspecialedition/mods/70585)). Player
  sentiment: only small samples of Steam and Nexus comments; Apocalypse is cited as the obvious spell pack, others as "fun" or
  levelling spells ([Steam comments, search](https://steamcommunity.com/sharedfiles/filedetails/comments/71203601)). Nexus and Reddit
  pages returned 403; what players love or hate in Spell Research and Spellforge: unconfirmed.

### Two Worlds II (spell cards)
- Every spell needs at least one Effect card (element or kind: fire, frost, poison) and one Carrier card (missile, area, enchantment);
  Modifiers add damage, protection, duration or e.g. Ricochet (bounces 1-11 times); spells can be chained at higher mana cost; a base
  amulet is needed; premade "distinguished" spells exist, e.g. Fire Bolt = Fire + Missile + Damage
  ([GamePressure](https://www.gamepressure.com/twoworldsii/magic/z227e4), search summary of its card pages).
- Guinness credits it with 993,654 different spell combinations, counting only combinations with distinct effects (an area, a homing or
  a damage-over-time fireball counts; 20 versus 10 damage does not)
  ([Guinness](https://www.guinnessworldrecords.com/world-records/most-advanced-spell-creation-system-in-a-videogame)).
- Reception: GameTrailers found magic "more involved" and rewarding for specialists; GameSpot called it "fun and flexible"
  ([Wikipedia](https://en.wikipedia.org/wiki/Two_Worlds_II)). Altar and card-learning rules: unconfirmed.

### Ars Magica (tabletop)
- Five Techniques (Creo, Intellego, Muto, Perdo, Rego) times ten Forms (Animal, Auram, Aquam, Corpus, Herbam, Ignem, Imaginem,
  Mentem, Terram, Vim); skill is Technique plus Form, lowest used; spontaneous magic is flexible but weaker, formulaic spells are
  learned and fixed; vis is a physical resource; lab seasons invent spells, and variations of known spells are easier than new ones
  ([Wikipedia](https://en.wikipedia.org/wiki/Ars_Magica)). Twilight/Warping risk: not covered by the source.

### Ars Nouveau and Hex Casting (Minecraft)
- Ars Nouveau (read from source, baileyholl/Ars-Nouveau, main): a spell is an ordered list of glyphs. Exactly one cast method
  ("form": Self, Touch, Projectile, Underfoot, Pantomime) must be the first glyph; then effects (about 70: Ignite, Freeze, Blink,
  Gravity, Summon...) and augments (AOE, Amplify, Pierce, Split, Extend Time, Accelerate...). SpellResolver validates, checks mana, runs
  the cast method, spends mana only on success, then walks the parts in order, giving each effect the augments that follow it as
  SpellStats; event hooks can cancel or stop the chain
  ([SpellResolver](https://raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/src/main/java/com/hollingsworth/arsnouveau/api/spell/SpellResolver.java),
  [StandardSpellValidator](https://raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/src/main/java/com/hollingsworth/arsnouveau/common/spell/validation/StandardSpellValidator.java)).
  Each effect declares its own mana cost (Ignite 15), tier, compatible augments, per-spell augment limits and element school
  ([EffectIgnite](https://raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/src/main/java/com/hollingsworth/arsnouveau/common/spell/effect/EffectIgnite.java)).
  Validators are pluggable: compatibility, augment policy, glyph-occurrence limits, invalid combinations; caps are server config.
  Add-ons register more glyphs (forms, augments, a fourth tier) ([CurseForge](https://www.curseforge.com/minecraft/mc-mods/ars-nouveau), add-on list via search).
  Takeaway: the grammar is small, rules are per-glyph data, validation is separate from execution.
- Hex Casting (read from its book source, FallingColors/HexMod): stack-based; a cast starts with an empty stack; iota types are
  numbers, vectors, booleans, entities, influences (Null, Garbage), patterns, lists; patterns are drawn on a hex grid with a staff;
  casting from items and giving hexes to others is supported ([CurseForge](https://www.curseforge.com/minecraft/mc-mods/hexcasting)).
  Media is the cost: amethyst dust is the unit (shard about 5, charged crystal about 10; an action may consume a whole crystal), and
  when media runs out the spell simply fails. Mishaps are non-fatal: an invalid pattern pushes a garbage iota; too many iotas replaces
  the whole stack with one garbage iota; a math error also costs half the caster's remaining health; one mishap blinds for about a minute;
  an out-of-range vector flings your held items; the book says none is "especially destructive in the long term". Great spells are
  described as legendary and sparsely recorded; no discovery rule in the text read
  ([Hex lang file](https://raw.githubusercontent.com/FallingColors/HexMod/main/Common/src/main/resources/assets/hexcasting/lang/en_us.flatten.json5),
  [mishap entry](https://raw.githubusercontent.com/FallingColors/HexMod/main/Common/src/main/resources/assets/hexcasting/patchouli_books/thehexbook/en_us/entries/casting/mishaps.json)).
  Only the first 100,000 characters of the language file were read.

### Path of Exile (gems)
- Skill gems hold the active skill; support gems (up to 5 per skill in PoE 2, gems carry their own sockets) modify it; GGG says it
  had to add many supports; Wilson says support-gem power creep needed balance changes; community argues supports should be
  divergent rather than pure power ([GamesBeat](https://gamesbeat.com/path-of-exile-interview-an-expedition-into-some-big-changes/),
  [Wowhead](https://wowhead.com/diablo-4/de/news/path-of-exile-2-interview-with-jonathan-rogers-and-jessirocks-343146), search).

### Magicraft (2024) and Spellbreak (2020)
- Magicraft: wands are slots for spells and modifiers triggered left to right; 100+ base abilities; bullets that rebound or pierce;
  complaints of a thin tutorial and damage-locked bosses (secondary) ([PC Gamer](https://www.pcgamer.com/games/roguelike/magicraft-is-like-brotato-mixed-with-hades-where-you-make-up-all-your-guns-as-you-go-along),
  [Wikipedia](https://en.wikipedia.org/wiki/Magicraft), search).
- Spellbreak: six elemental gauntlets, spell (mana) plus sorcery (cooldown); cross-element combos strengthen, add control or
  counter; levitation draws on the same mana pool; shut down in January 2023, community servers continue
  ([Wikipedia](https://en.wikipedia.org/wiki/Spellbreak)). Lunacid: many enemies are weak to magic and elemental damage; Intelligence feeds magic and mana; spells and weapons are found scattered through the world and some are easy to miss ([guide, review via search](https://gamerjournalist.com/best-weapons-in-lunacid/)). Mana restore and casting tools: unconfirmed.

## Patterns

1. **Grammar composition.** Noita and Magicraft (ordered slots, modifiers act on what follows), Magicka (queue of elements), Ars
   Nouveau (glyphs), Skyrim Arcana (archetype + school + aim + timing), PoE (skill + supports), Ars Magica (Technique x Form).
   The recurring split is a small set of verbs/forms times a small set of nouns/elements, plus modifiers.
2. **Systemic world.** Noita, BotW, DOS2/BG3 and Dark Messiah make magic a state change on shared surfaces and objects, so spells
   gain meaning outside damage. Larian says this was sidelined by rule-heavy D&D and is returning. BotW needed everything on one
   physics layer to avoid clashes (Shacknews).
3. **Physics magic.** Telekinesis, freeze-ground-then-kick, Windblast, Ultrahand: magic as a force on the same bodies melee acts on.
4. **Discovery.** Found runes (Arx, Underworld), hidden mantras, journal unlocks (Hex), grimoire sighting (Avowed), research
   theses (Spell Research), seasonal lab work (Ars Magica), Noita secrets. Gating by knowledge instead of level.
5. **Cost and risk.** Wand mana and cast delay (Noita), no mana bar but friendly fire (Magicka), partial regen plus potions
   (Dishonored), FP plus stamina (Elden Ring), concentration breaking (BG3), vis (Ars Magica). Backfire as self-hit is the
   shipped form (Magicka, Noita'd deaths).
6. **Magic beside melee.** Dark Messiah (every build kicks), Avowed (off-hand grimoire, wand, sword, gun), Black Myth (spells
   as parry or buff), Elden Ring (cast time is the vulnerability; fast bosses blunt mages), DD2 (interruptible channels). Magic
   that is also the traversal or defence tool (Dishonored Blink, Rock Solid) gets used.
7. **Open-endedness has a cost.** Unlimited modifier stacking breaks balance (Noita always-cast, negative delay); freedom must come
   with guidance (Noita slot order, Magicraft tutorial); gesture input annoys (Arx). Nintendo tunes the many combinations
   so results do not disappoint; Arkane redesigned levels around power combos instead of patching them out.
8. **Co-op.** Magicka (friendly fire as design), DD2 (paired sorcerers sync), Wizard Wars (friendly fire as tactical choice,
   [search](https://esl.com/article/id-rather-reward-good-teamplay-than-nerf-it-for-the-sake-of-balance-an-interview-with-magicka-wizard-wars-david-nisshagen/)).

## Ideas worth bringing to the brainstorm

1. Spell as data: a small grammar of form (how it travels), effect (what state it changes), modifiers (ordered, act on what
   follows); each word declares its own cost, tier, allowed modifiers and limits, validation is separate from execution; mods add
   words, not code. (Ars Nouveau source, Two Worlds II cards, Noita, Magicraft, Ars Magica)
2. Magic writes into a shared state layer (surfaces, wetness, burning, charge) that all damage and environment also use, so a new
   effect interacts with old ones without special cases. (BotW, DOS2/BG3, Noita)
3. Magic as force on physics bodies, same as melee and props: telekinesis, freeze-and-kick, wind. (Dark Messiah, Ultrahand, Windblast)
4. Spells composed live from a short element queue, with no mana bar and risk from self-hit; a fast, learnable "grip" version of
   spellmaking. (Magicka)
5. Prepared wand/focus items that hold a spell program and run it per cast, with stats for delay, recharge, capacity, so building
   is a loadout game and enemies can use the same items. (Noita, Magicraft, PoE gems)
6. Discovery by finding words (runes, glyphs, tomes) and by research or experiment, not by level. (Arx, Underworld, Spell Research,
   Hex, Ars Magica)
7. Casting is an action with a body: cast time, movement lock and interrupt scale with power, so melee covers the mage and the mage
   covers melee; hold-to-speed-up at a stamina cost. (Elden Ring, DD2, Avowed)
8. Magic doubles as traversal, defence and utility, not only damage, and it is balanced by expanding level design to allow it.
   (Dishonored, Black Myth)
9. Cheap rechargeable verbs plus expensive potion-gated ones, so utility spells stay in constant use. (Dishonored)
10. Co-op: shared effects that combine (paired casters, element mixing on shared surfaces) and friendly fire as a tunable. (Magicka, DD2, BG3)
11. A "free-form" player language as a mod layer (stack or glyph programs) beyond the core grammar, for modders who want to make
    their own system. (Hex Casting, Ars Nouveau, Spellforge/Arcana)
12. Concentration as a limit: sustained spells end when the caster is knocked down or hit, so crowd-control counters magic.
    (BG3, DD2)
13. Cheap, readable failure: mishaps push garbage or clear the stack with a small health or sense penalty, and spells fail when the resource is short, rather than killing the caster. (Hex Casting, Noita partial fire)
14. Anti-degeneracy by design: caps and costs applied per chain, partial firing when resources run out, and an exposed readout of
    why a build works. (Noita wiki rules; PoE support-creep fixes)
15. Cross-wielding: one-hand focus plus weapon, with spell access gated by having seen or learned them. (Avowed, Elden Ring catalysts)

## Open questions
- GDC talks (BotW, Noita, Spellbreak) were not readable; design-intent claims rest on press and wikis.
- Still unconfirmed: Spellforge internals, Spell Research player sentiment, Lunacid mana and casting, Two Worlds II altar and
  card-learning, Hex great-spell discovery rule, Ars Nouveau augment compatibility tables, why Avowed's magic is praised.
