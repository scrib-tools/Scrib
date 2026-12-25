# NeoGen "Morrowind Remaster": what Scrib could take (studied 2026-12-25)

## What it is
A free, closed-source DLL dropped next to the original `Morrowind.exe` (1.6.0.1820) that hooks the 2002 engine and, per the
author, moves it from Direct3D 8 to Direct3D 11. One download, about 47 MB zip (size from the HTTP header; not downloaded).
Uses the game's own textures and models, processed at run time. Author: "NeoGen Gaming Studio", posts written in the first
person, apparently one person (inference). Released a day before the announced December 24.

- Page: https://www.neogen-gaming.com/morrowind-remaster/
- Install and versions: https://www.neogen-gaming.com/how-to-install-game-remasters/
- FAQ: https://www.neogen-gaming.com/game-remaster-faq/
- "Just drop the one dll": https://www.youtube.com/watch?v=zbR93N2um-Y
- D3D11, Nexus removal, `threadforge.log`: https://www.youtube.com/@NeoGenGamingStudio/posts
- Bug and post boards of the Morrowind remaster: empty on 2026-12-25 (.../morrowind-remaster/bugs/, /posts/)
- Not stated: system requirements, how the textures or meshes are processed, whether AI is used. Claim only: "Even an IBM
  thinkpad can work" (https://www.youtube.com/watch?v=N9DA9C99xCs).
- Performance and look claims: none measured or judged here.

## Licence: what may be taken
- Nothing. No licence or terms page found; "Can I share a remaster or put it in a mod pack? Not without permission";
  "Is the source code available? Not yet." (FAQ). No public repository found. Ideas only.
- Nexus removed the uploads "an hour later" and asked for source code (author's own post). Reason not confirmed by Nexus.
- Price free, no donations. Needs an owned copy of the game.
- Grass: based on Aesthesia Groundcover by Rytelier, "used with permission" (page). Not verifiable. The mod's own terms
  (archived 2026-06-08 copy of https://www.nexusmods.com/morrowind/mods/46377 on web.archive.org): use and modify in your
  mods with credit; not in other games without permission; no redistribution on sites or in packs without permission.
  So Scrib may read a user's installed copy, never ship it.
- Whether the DLL contains MGE XE or MWSE code (their licences) is unchecked.

## Worth taking, ranked (all ideas; no code or asset)

| # | What (their claim) | Scrib today | Gain | Size |
|---|---|---|---|---|
| 1 | Grass out of the box, from a known grass mod (Aesthesia) | OpenMW `groundcover=` plugins are only specified: `bevyrrowind/docs/specs/groundcover-adapter.md:29-30`, GC-5 `superfargoth/docs/specs/groundcover.md:334`; no `groundcover=` in `bevyrrowind/crates/*/src` | players' installed grass mods work; a real test of mod support | medium |
| 2 | Surface detail worked out from the vanilla texture itself ("what it is made of"), 4x finer, cached | companions come only from texture packs (`docs/wiki/engine/textures.md:5-6`, `:54`); no albedo-to-normal/material or upscale step found in the crates (only a height-from-luma fallback, `sf_surface/src/layer.rs:96`) | un-packed content of any game gets relief and material; could also start the prop remake | large (bake step) |
| 3 | Up to 25x polygons on people, 9x on creatures; seams blended | weights and seams smoothed (`sf_character/src/smooth.rs:1-8`); no subdivision found | round heads and shoulders on legacy bodies | medium |
| 4 | Footprints by walker: paws, claws, boot tread | stamps are ellipses (`sf_surface/src/trail.rs`, "Stamps" bullet in module docs) | visible identity for creatures and races; shape as data | small-medium |
| 5 | Archers and mages use cover | keep-away, attack tokens (`sf_combat/src/tokens.rs:197`), NPC guard/dodge reactions (`superfargoth/docs/specs/combat-npc.md`); no cover behaviour found in `sf_ai*` | smarter ranged fights | medium |
| 6 | Leaves as small curved geometry; falling leaves, needles, snow puffs | wind-driven leaf cards (`sf_bigworld/src/wind_paint.rs:1`); no falling-leaf effect found | falling leaves are a particle file (small); leaf geometry is a bake step (medium) | small / medium |
| 7 | Fur and strand hair, clothes press fur flat | nothing found (grep fur/hair in crates) | look of Khajiit, wolves | large |
| 8 | A hand per button: spell + sword, two weapons, shield on either arm | only an `Offhand` action (`sf_action/src/command.rs:23`) | a combat verb; owner's design call | medium |

Smaller setup ideas: an install table of required game versions; a `debug.txt` in the download saying which log to send;
one log file with a fixed name; per-feature off switches.

## Looks good but we have equal or better (from our docs and code, not from a visual comparison)
- Mist, god rays, lamp glow in fog: analytic fog, valley fog, froxel volume (`docs/wiki/engine/sky-atmosphere-weather.md:71-75`).
- Lamp shadows: budgeted cube maps plus contact shadows (`docs/wiki/engine/shadows.md:58,69-76`); their "two dozen" vs our
  default count not compared.
- Snow and ash on upward surfaces, trails: `sf_surface`, `sf_surface_bevy`.
- Grass parting around walkers: trail-ring press (`sf_groundcover_bevy/src/blade_press.rs`).
- Rain rings on water and puddles (`sf_water_bevy/src/rain.rs:2`); water wakes in `sf_water_fx_bevy` (not checked in game).
- Turning that takes time: turn rates (`sf_controller/src/motion.rs:79`) and turn clips.
- Shader warm-up: automatic reveal gate (`docs/wiki/engine/pipeline-warmup.md`); theirs asks for 5 minutes on the menu plus
  a restart.
- Parallax: ours exists; ledger 2026-12-20 found legacy Morrowind models unsuited to it (`docs/ledger/textures.md`).

## Not checked
Zip contents; the videos' pictures; their frame rates; MWSE compatibility claim; object-to-soil blending in our running game
(`sf_scene_bevy/src/residency.rs:500` has a terrain-blend pass; bake-side blending was removed, `sf_lod/src/bake.rs:432`);
spell visuals on bodies (frost crust, shield shells) against our `sf_fx` / `mw_fx_bevy`.
