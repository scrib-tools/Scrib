# 09 Systemic world and interaction: rules, objects, elements, magic, economy, crafting, ownership and crime

Written 2026-11-27. Destruction physics and vehicles are in 06; NPC daily life, reactions and police in 07; stealth
detection in 08; dialogue and quests in 11; screens in 13. Status: `built` / `partial` / `specced` / `missing`.
Evidence: `V` = seen in code this pass (presence and wiring read or grepped, not run), `D` = docs only.
**Every web source below was read as a search summary only, so all external claims are U** (not read in full).
Little of this area is owner-confirmed in game: the interaction slices are days old and mostly await checks (D).

## Top of the art

- **Zelda BotW:** a "chemistry engine", a rule-based state calculator beside physics: elements (fire, water, ice,
  wind, electricity) change the state of materials and of each other
  ([GamesBeat](https://gamesbeat.com/the-legend-of-zelda-breath-of-the-wild-makes-chemistry-just-as-important-as-physics/),
  [fan analysis](https://saschb2b.github.io/game-mechanics/games/zelda-botw/chemistry-engine), U).
- **Zelda TotK:** non-physics objects were removed so players can attach and build with everything; gates and cogs
  became physics-driven ([GDC 2024 session](https://schedule.gdconf.com/session/tunes-of-the-kingdom-evolving-physics-and-sounds-for-the-legend-of-zelda-tears-of-the-kingdom/903317),
  [Game Developer](https://gamedeveloper.com/programming/how-nintendo-did-the-impossible-with-tears-of-the-kingdom-s-physics-system), U).
- **Far Cry 2:** wind-driven spreading fire that creatures flee
  ([interview](https://gamedeveloper.com/game-platforms/interview-how-i-far-cry-2-i-s-fire-fuels-spreads),
  [account of a cell grid](https://forum.devtalk.com/t/far-cry-how-the-fire-burns-and-spreads-2012/5121), U).
- **Baldur's Gate 3:** ground surfaces that transform: grease ignites, water freezes or carries lightning, water puts
  out fire ([community wiki](https://bg3.wiki/wiki/Environment), U).
- **KCD2:** stolen goods stay marked, fences take them, guards search and confiscate, reputation recovers slowly,
  brands for repeat crime ([crime wiki](https://kingdomcomedeliverance.wiki.fextralife.com/Crime+System),
  [PC Gamer](https://www.pcgamer.com/games/rpg/i-messed-up-so-bad-in-kingdom-come-deliverance-2-that-i-was-literally-branded-a-criminal-and-hours-later-im-still-shunned-by-society/), U);
  hands-on forging (heat, hammer, turn) and a forge-as-home expansion
  ([guide](https://www.destructoid.com/kingdom-come-deliverance-2-blacksmithing-guide-and-tips/),
  [Xbox Wire](https://news.xbox.com/en-us/2025/09/09/kingdom-come-deliverance-2-legacy-of-the-forge-dlc/), U).
- **Crimson Desert:** crops and animals feed cooking and crafting on game time, banking, bounty boards, camp upgrades
  and housing decoration; critics called the systems bloated
  ([review](https://www.khaleejtimes.com/entertainment/gaming/crimson-desert-video-game-review-after-100-hours),
  [review](https://noobfeed.com/reviews/crimson-desert-review), U).
- **RDR2:** a clean kill keeps a pelt's quality; a trapper crafts from what you bring
  ([hunting](https://www.redbull.com/us-en/red-dead-redemption-2-hunting),
  [wiki](https://reddead.fandom.com/wiki/Hunting), U).
- **Cyberpunk 2077 2.0:** loot, items and crafting reworked
  ([patch breakdown](https://pcgamer.com/cyberpunk-2077-2-0-patch-breakdown), details U).
- **GTA VI:** the search found trailer coverage only, no confirmed interaction or economy mechanics
  ([trailer 2](https://www.gematsu.com/2025/05/grand-theft-auto-vi-second-trailer-characters-and-places-detailed), U).
- **UE5:** Smart Objects as reservable use slots
  ([API](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/SmartObjectsModule), U); Gameplay Ability
  System effects with duration, stacking and tags
  ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/gameplay-effects-for-the-gameplay-ability-system-in-unreal-engine), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. IN is `docs/roadmaps/interaction.md`, LW/A `crime.md`,
E/A effects specs. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Objects and interaction

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Smart-object slots, claims, verbs, prompts, activation gates | UE, RDR2 | built | `sf/sf_interaction(_bevy)`, `mw/mw_interaction_bevy` | V | NPCs use no slot (IN8/AI14) | L | AI |
| Seats, beds, lean | RDR2 | partial | `sf_interaction_bevy/src/seat.rs`, `rest.rs` | V | sit failed an owner check, fixed, not re-checked; lie and lean wait on clips | M | anim |
| Swing doors, with sound and saved state | all | built | `sf/sf_interaction/src/door.rs`, `mw_interaction_bevy/src/door*.rs` | V | awaiting owner (IN-33) | S | |
| Carry, drag, throw | TotK, immersive sims | partial | `sf/sf_physics/src/carry.rs`, `mw_walkers_bevy/src/physics.rs` | V | hold-mouse debug driver; no hands, carry class, furniture (IN35, IN6) | M | clips |
| Take items, containers, gold, levelled loot | all | built | `mw/mw_rpg_bevy/src/inventory.rs`, `mw_rpg/src/levelled.rs` | V | loose harvest plants only act as containers | | |
| Equip, drop, weight limit, eat, read | all | partial | `sf_rpg` loadout; `inventory_ui.rs` says not yet | V | only potions can be used | M | 10, 13 |
| Breakables with stages and spilled contents | TotK, RDR2 | built | `sf_interaction/src/destroy.rs`, `mw_rpg_bevy/src/breakable.rs` | V | no debris in game; awaiting owner (06) | M | meshes |
| Impact damage on props, interaction noise heard by NPCs | immersive sims | built | `impact.rs`, `noise.rs`, `mw_interaction_bevy/src/noise.rs` | V | thrown props don't hurt people (IN36) | M | combat |
| Bash locks and crates | Skyrim, KCD2 | partial | `sf_interaction/src/bash.rs` + shell | V | no game blow (IN37c) | S | locks |
| Levers, switches, ladders, workstations | all | specced | IN34, IN43, IN42 | D | script activators only | L | clips, nav |
| Weld, rope, build contraptions | TotK | missing | no spec | D | needs joints, a build UI, net rules | XL | 06 |
| Per-object persistence | Creation Engine | built | `sf/sf_world/src/overlay.rs` | V | | | |
| Reset, respawn, tidy and repair | Skyrim, KCD2 | specced | IN15, AI24, `world-reactions.md` | D | changes last forever | M | clock |
| World-change events for reactions | KCD2, RDR2 | partial | `sf_interaction_bevy/src/world_change.rs` | D | no owners filled, no reader | M | 07 |

### Elements and world rules

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Rule table: element x material -> timed state | BotW | partial | `sf_interaction/src/{rules,states}.rs` | V | no game rule or material records; only tests write `RuleCause` | M | IN41 |
| Fire spread with wind, rain and budgets | Far Cry 2, BotW | partial | `sf_interaction/src/fire.rs` + shell | V | game feeds no weather, wetness, zones or ignition: nothing burns | M | IN41 |
| Flames, smoke, char visuals | Far Cry 2 | missing | host presentation (IN39f) | D/V | fire would be invisible | M | VFX (01) |
| Ground and grass fire, scorch, regrowth | Far Cry 2 | specced | IN40 burn grid | V (absent) | | M | 03 |
| Snuff and relight lamps; darkness matters | Thief | partial | `sf_interaction/src/light.rs`, `mw_interaction_bevy/src/light.rs` | V | **NPC sight ignores a snuffed lamp:** it reads the record's on flag (`mw_walkers_bevy/src/light_inputs.rs:335`), no game code reads `GameplayLights`; awaiting owner; no NPC relights | S | AI sight, AI27 |
| Water wets, douses | BotW | partial | `Wet` state; wetness is a host closure | V | closure unset | S | `sf_surface` |
| Electricity, ice, oil and pools, steam, wind as element | BotW, BG3 | missing | "later rows" in the world-rules spec | D/V | | L | tag grid, water |
| Temperature (cold, heat) on bodies | BotW | missing | no spec | D | | M | weather |

### Magic and effects

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Effect instances, durations, stacking, saves | UE GAS | built | `sf/sf_effects(_bevy)`, `mw/mw_effects` | V | no tags or immunity | | |
| Potions | all | built | `mw_rpg_bevy/src/item_use.rs` | V | no sound | S | |
| Casting | Morrowind | partial | `mw_rpg_bevy/src/cast.rs` | V | console only, self and touch; bolts logged and dropped | M | A5b, C8 |
| Enchanted items, scrolls, ingredients, diseases | Morrowind | specced | E5, A6-A7 | D | | M | equip |
| Magic that changes the world (open, lock, levitate, telekinesis, summon, marks) | BotW, Morrowind | specced | effects-adapter `Request` and magnitude rows | V (absent) | only Invisibility and Chameleon were found consumed | L | 08, locks |
| Spells and elements feed world rules | BotW, BG3 | missing | no `RuleCause` writer from effects | V | a fire spell lights nothing | S | rules |

### Economy and crafting

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Barter, disposition, persuasion, restocking purses | Morrowind | partial | `sf/sf_rpg/src/service/`, `mw_rpg_bevy/src/dialogue/{services,trade_screen}.rs` | V | untested in game | S | owner |
| Training, travel, spell buying, repair | Morrowind, RDR2 | partial | `mw_rpg/src/training.rs`; `travel.md`, `services.md` | V | training only | M | |
| Alchemy, enchanting, soul gems, spellmaking | Morrowind, KCD2 | specced | `crafting.md` CR1-CR4, A0-A8; no `sf_crafting` | V | | L | E5 |
| Recipes, smithing, cooking, upgrades | KCD2, Elden Ring | missing | recipe kind sketched only | D | | L | crafting |
| Gathering, skinning, quality, fishing, farming | RDR2, Crimson Desert | missing | no spec | D | | L | 07 |
| Supply and demand, regional prices, caravans | KCD2-class sims | missing | economy listed as an AI non-goal | D | prices ignore the world | L | AI tiers |
| Housing, camp, upgrades, storage | Crimson Desert, Skyrim | missing | home decorating "much later" (owner) | D | containers only | L | IN6 |
| Needs: rest, hunger, healing by sleep | KCD2 | partial | `sleep` verb logs `RestRequested` | V | no rest or wait menu | S | clock |
| Scripted object behaviour | Creation Engine | partial | `mw/mw_script`, global and local scripts | D/V | `OnActivate` edges (DQ-6), world functions (DQ-7); `Lock`/`Unlock` are not builtins and go unhandled | M | |

### Ownership, locks, crime

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Locks, keys, traps, lockpicking | Skyrim, KCD2 | specced | `crime-locks.md`, LW3, LW11, A0, A5 | V | lock level only feeds nav links; no Use gate for doors or chests | M | A0 |
| Ownership, stolen goods, fences | KCD2 | specced | LW1, A1; `sf_crime` holds stealth only | V | everything is free to take | M | A0 |
| Witnesses, reports, bounty per jurisdiction, arrest, jail | RDR2, KCD2, CP2077 | specced | `crime.md` Stages 3-5 (see 07) | V | | L | AI |
| Pickpocket, trespass, frisk, disguise | KCD2 | specced | LW16-LW20 | D | | M | LW9 |
| Rules as data a mod can add | Creation Engine | partial | `sf_records` values; `rule-hooks.md` (Luau) | D | rule hooks unbuilt, jobs-as-TOML specced | M | mods (14) |

## Christmas list

1. Drop a lantern on spilled oil, watch the fire run with the wind through dry grass, then rain or a water spell puts it
   out and leaves steam and scorch.
2. Lightning in a puddle shocks everyone standing in it; frost makes a walkway over water; armour conducts and wet cloth
   resists flame.
3. Every object has a material that decides its sound, weight, buoyancy, burning, breaking and price, with no
   per-object scripts, and Morrowind's thousands of items get it from one adapter table.
4. Magic as a toolbox: telekinesis lifts the key, levitate crosses the gap, a feather spell floats a crate.
5. Craft with your hands at the same forge, bench and pot the NPC uses, with a quick-craft option.
6. A living market: shortages after bandits cut a road, prices that move, fences who remember you, goods that arrive by
   silt strider.
7. Steal, and the owner notices the gap, accuses with a reason, and the guard searches for that item.
8. A home that is yours: place furniture, store loot, upgrade a camp, have a hired hand work it.
9. Co-op that agrees on every state: one burning table, one claimed chair, one bounty ledger.
10. A mod adds an element, a material, a reaction and a job as data, and watches them in a live rule inspector.

## What's left (priority for this project)

1. **Light up what is built:** IN41 material and rule records, ignition from torches, spells and braziers, wind and
   wetness inputs, then flames and the burn grid (IN39f, IN40). Keep the grid a general tag carrier so oil, ice and
   electricity are new rows, and measure it (IN44).
2. **Locks and ownership** (A0, LW1, LW3, LW6, LW8): until then theft, shops and stealth have no stakes.
3. **Item verbs:** equip, drop, ingredients, books, rest menu. Basic for an RPG and cheap per frame.
4. **Casting in play** (A5b, E5, C8), then world-changing effects and the effect -> rule cause bridge.
5. **Witnesses to jail** (crime Stage 3, with 07), then reset and tidy (IN15, AI24) and NPCs using objects (AI14).
6. **Crafting** (CR1-CR4, alchemy first), then gathering.
7. **Net-ready and mods:** cores are pure, tick-based and host-authoritative; keep new elements, jobs and prices as
   records, never code.
8. **Later, needs an owner go:** economy simulation, smithing and cooking, housing, building contraptions.
