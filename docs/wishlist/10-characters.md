# 10 Characters: creation, customization, faces, equipment visuals, body variety

Written 2026-11-27. Skin and hair rendering is also listed in 01; face, cloth and hair motion in 05; crowd cost in 04;
equip rules in 09; screens in 13. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code
this pass (presence and wiring read or grepped, not run), `D` = docs only.
**Every web source below was read as a search summary only (the RAGE one comes from our spec's source list), so all
external claims are U** (not read in full).

## Top of the art

- **Dragon's Dogma 2:** a deep creator built from nearly 80 scanned base faces
  ([GamesRadar](https://gamesradar.com/why-is-dragons-dogma-2s-character-creator-so-good-its-director-says-the-rpgs-team-scanned-nearly-80-faces-for-base-head-variations-for-starters), U);
  height and weight change stamina, carry weight and speed
  ([Automaton](https://automaton-media.com/en/news/in-dragons-dogma-2-your-characters-physique-will-affect-the-game/), U).
- **Cyberpunk 2077:** a creator extended in 2.2 with over 100 options (eyes, cyberware, piercings, tattoos, nails)
  ([TechRadar](https://www.techradar.com/gaming/consoles-pc/cyberpunk-2077s-latest-patch-is-now-live-adds-new-character-customization-options-and-a-new-vehicle-paint-job-database), U);
  a wardrobe changes the look without changing stats
  ([GamesRadar](https://gamesradar.com/cyberpunk-2077-wardrobe-transmog), U).
- **Crimson Desert:** fixed heroes, no creator; barber (hair, beard, brows, tattoos) and per-section armour dyes,
  also on mounts ([VGC](https://www.videogameschronicle.com/guide/crimson-desert-how-to-dye-clothes-and-customise-your-character),
  [guide](https://allthings.how/crimson-deserts-appearance-system-barber-shops-dyehouses-and-tattoos-explained/), U).
- **KCD2:** barbers and washing; dirt and blood change how people treat you
  ([barbers](https://pcgamer.com/games/rpg/kingdom-come-deliverance-2-barber-locations-change-hairstyle),
  [washing](https://bo3.gg/games/articles/how-to-wash-clothes-in-kingdom-come-deliverance-2), U). The first game layers
  clothing four deep, and clothing and its state feed charisma
  ([wiki](https://kingdomcomedeliverance.wiki.fextralife.com/Clothing), U).
- **RDR2:** hair and beard grow in stages, weight shifts with food, clothes get dirty, grooming affects NPCs
  ([GamesRadar](https://gamesradar.com/red-dead-redemption-2-maximum-beard-mustache-hair-length),
  [mein-MMO](https://mein-mmo.de/en/red-dead-redemption-2-bart-haar-schmutz,231315), U).
- **RAGE (GTA V):** peds built from 12 component slots, each a mesh plus a texture variation, props apart
  ([FiveM docs](https://docs.fivem.net/docs/scripting-manual/using-new-game-features/collection-based-natives/), U).
- **GTA VI as shown:** a visible advance in hair, skin, sweat and make-up
  ([secondary write-up of Digital Foundry](https://consolepulse.com/multiplatform/gta/news/gta-6-ps5-graphics-digital-foundry-analysis), U).
- **Horizon Forbidden West:** 168 high-quality heads for variety of age, origin and sex
  ([Guerrilla](https://www.guerrilla-games.com/read/creating-the-many-faces-of-horizon-forbidden-west), U).
- **Dragon Age: The Veilguard:** strand hair, over 100 styles at about 50,000 strands, simulated over builds and
  clothes ([EA](https://www.ea.com/technology/news/strand-hair-dragon-age-the-veilguard), U).
- **UE 5:** MetaHuman Creator in the editor with a parametric body
  ([5.6](https://metahuman.com/news/metahuman-leaves-early-access-with-a-feature-packed-new-release), U); Mutable for
  runtime customization, merged meshes and textures
  ([5.8 sample](https://www.unrealengine.com/news/mutable-sample-for-runtime-character-customization-now-updated-for-ue-5-8), U).
- **Crowd faces:** parametric deformation making many faces on one topology and UV layout
  ([SIGGRAPH](https://history.siggraph.org/?p=79498), U).
- **Reusable bodies:** MakeHuman's base mesh and shape targets are CC0
  ([licence](https://static.makehumancommunity.org/about/license.html), U). MetaHumans may now be used in other engines
  but under Epic's own terms ([CG Channel](https://www.cgchannel.com/2025/06/you-can-now-sell-metahumans-or-use-them-in-unity-or-godot/), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Assembly, equipment, performance

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Modular parts on one rig, merged per material off-thread, cached by outfit | UE Mutable | built | `sf/sf_character/src/assemble.rs`, `sf/sf_character_bevy/src/lib.rs` | V | CH-1/3/4 checks deferred | S | owner |
| One shared joint palette, unchanged-skin skip | UE | built | vendored `bevy_pbr` P5, per wiki `characters.md` | D | gain not measured | S | bench |
| Slots with coverage and layers | Creation Engine, RAGE | built | `sf_character/src/{outfit,slots,records}.rs`, `mw/mw_actors/src/{source,equip}.rs` | V | no per-vertex masks under tight items | M | |
| Outfit mesh LOD by distance | UE | partial | LODs cooked, `assemble` takes one; the cache key is **always `lod: 0`** (`sf_character_bevy/src/lib.rs:641`) | V | every NPC draws full detail; `character.md` calls this "match" | S-M | 04 |
| Morph-bearing parts kept apart, shape morphs baked | Mutable, FaceGen | built | `assemble.rs` | V | | | |
| Held items, sheathed mounts, hand lights | all | built | `sf_character_bevy/src/held.rs`, `mw_actors/src/held.rs` | V | no quivers or scabbards (as vanilla) | S | |
| Player's look follows equipment | all | missing | `mw/mw_rpg_bevy/src/inventory_ui.rs:77` "empty until equip lands"; core `sf/sf_rpg/src/equip.rs` | V | no in-game writer of `CharacterState::worn`; the player wears the record's outfit | S-M | 09 |
| NPCs change look: looted, re-equipped, night or rain clothes | KCD2, RDR2 | missing | `worn` is set at spawn only (`mw_exterior_bevy/src/level/actors.rs`) | V | a robbed NPC stays dressed | M | equip |
| Body in first person from the same outfit | KCD2 | built | `mw/mw_player_bevy/src/avatar.rs`, `sf_character_bevy/src/{roles,view_model}.rs` | V | FP-1, FP-1b, FP-2 await owner | S | owner |
| Smooth joints on segmented legacy bodies | modern skinned bodies | partial | `sf_character/src/smooth.rs`, `--bodies smooth`, B key | V | opt-in until it works (owner 2026-10-22); `smooth-bodies.md` still says on by default | M | |
| Cloth robes, skirts, capes | GTA VI, Crimson Desert | partial | `sf_character(_bevy)/src/cloth.rs`, `--cloth robes` | V | authored by default (owner 2026-10-19); capes parked | L | 05 |
| Dyes, tints, wardrobe | Crimson Desert, CP2077 | missing | `TintParams` on the recipe, **read by no renderer code** | V | | M | materials |

### Creation and player appearance

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Character creator: race, sex, head, hair, name | DD2, CP2077 | missing | player = the `player` record (`avatar.rs`); `skip_chargen` scaffold (`mw_rpg_bevy/src/dialogue.rs`) | V | dialogue treats the player as raceless while the body shows the record's race | L | 11, 13; owner go |
| Class and birthsign choice feeding stats and spells | Morrowind | partial | rules in `mw/mw_stats/src/init.rs`, `mw_effects/src/book.rs` | V | no menus or script calls for them | M | creator |
| Face and body sliders | DD2, MetaHuman | partial | `ShapeWeights` baked and cache-keyed | V | no content with shape targets, no UI | L | new heads, bodies |
| Modern head and body packs, classic as default | WISHLIST §15 | missing | groundwork only: skinned import, `sf_character` auto-map, `sf_anim` retarget | D/V | no pack, fitting or switch; armour must fit the new body | XL | assets |
| Appearance saved and replicated | all co-op | missing | per-owner `ext` blobs exist (`sf/sf_save_bevy/src/sections/character.rs`) | V | no appearance writer found in the game crates | S | creator |
| Barber, tattoos, mid-game changes | Crimson Desert, KCD2 | missing | no spec | D | | M | creator |

### Faces, skin, hair, body variety, wear

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Blink and talk morphs | all | partial | `mw/mw_actors_bevy/src/faces.rs` | V | voice never moves mouths; only the dev Y key does (05) | S | 12 |
| Expressions, visemes, high-quality heads | HFW, MetaHuman | missing | | V | vanilla heads have no rig | XL | assets, 05 |
| Skin and eye shading | RAGE, Decima | missing | see 01 | V | | M-L | 01 |
| Card or strand hair | Veilguard, GTA VI | missing | hair is a rigid head part | V | | L-XL | 01, assets |
| Race, sex and beast skeletons, height and weight scale | Creation Engine | built | `mw_actors/src/source.rs` (`npc` recipe) | V | non-uniform root scale only | | |
| Creatures with their own rigs | all | built | `RigRef::Profile`, `mw_actors/src/source.rs` | V | | | |
| Body build changes motion and stats | DD2, RDR2 | missing | | D | | M | 08 |
| Rule-driven NPC appearance variety | RAGE, HFW | missing | recipes come from records | V | needed for anonymous crowds (04) and generated worlds | M | tint |
| Hair growth, weight change | RDR2 | missing | | D | | M | clock |
| Dirt, blood, wetness per character; washing; reactions | KCD2, RDR2 | missing | none in `sf_character(_bevy)`; world weather layer on skins not checked | V | | M-L | 02, 07 |
| Wounds, scars, severed parts | RDR2, CP2077 | missing | | D | | L | 08 |
| Enchantment glow and worn effects | Morrowind | missing | grep found no item glow | V | | S-M | VFX (01) |

## Christmas list

1. A creator with free-form face sculpting, blend between presets, age, scars and voice, live in the game's own light.
2. One parametric body that every outfit fits automatically, thin to heavy, with morph-aware armour and no poke-through.
3. Strand hair that grows, gets cut by a barber, goes lank in rain and moves with wind; cards on lower tiers.
4. Skin with scattering, pores, wrinkles under expression, sweat, flushing, goosebumps, tan and frostbite.
5. Clothes that keep their history: mud to the knee that dries and flakes, blood that washes out, cuts that get patched.
6. Layered dressing with dyes, heraldry and faction colours that guards and shopkeepers react to.
7. A crowd where no two people match, generated from culture, job, wealth and weather rules, at the cost of a few
   cached meshes.
8. Bodies that remember: scars where you were hit, weight from what you ate, a tan from the Ashlands.
9. A mirror, photo mode and co-op that all show the same you; a saved look shares as a few hundred bytes.
10. A mod adds a head, hairstyle, body or dye as data, auto-rigged and auto-fitted at bake, with a live preview.

## What's left (priority for this project)

1. **Outfit LOD** (fast first): measure the ceiling on a crowded street, then pick the cooked LOD by screen size.
2. **Equipment drives the look:** equip verb to `CharacterState::worn` for player and NPCs. The cores exist.
3. **Mouths from voice** (05), then apply `TintParams`; both cheap and visible.
4. **Character shading** (skin, eyes, hair cards) with 01: Bevy, then crates, then our own.
5. **Creator** (owner go; not in Phase 2): data-driven parts, class and birthsign, a saved appearance record, removing
   `skip_chargen`. Appearance is a small record plus a slider vector, so net replication and mods come cheap.
6. **Modern bodies and heads** behind a classic switch: trial CC0 MakeHuman shapes through `ShapeWeights`; MetaHuman's
   own terms make it a poor fit for an open pack (our reading, not legal advice). Owner 2026-12-20: important, plugs into
   the creator (5) as a ready-made parametric human, Morrowind gets it as a replacer. Candidates read 2026-12-20, both
   Apache-2.0 with their model files: Meta's [MHR](https://github.com/facebookresearch/MHR) (full body: 45 identity,
   204 pose, 72 expression parameters, 7 LODs, glTF export) and Google's [GNM Head](https://github.com/google/GNM)
   (head with eyes, teeth, tongue; semantic identity and expression sampling; OpenXR expression mapping; no body, no
   skin textures). [Humanoit](https://github.com/azakhary/humanoit) (MIT editor) is ideas only: its characters are
   MetaHuman under Epic's terms (`docs/packages.md:140`). Open: beast races, elf ears, armour refit, skin, hair.
   Hair physics waits until cloth physics is right (owner 2026-12-20).
7. **Finish or drop smooth bodies**, then dirt, blood and wetness as one per-character surface state.
8. **Later:** NPC variety rules (with anonymous crowds), growth and build, wounds, simulated capes, strand hair.
