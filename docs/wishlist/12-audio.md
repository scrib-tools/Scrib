# 12 Audio: propagation, occlusion, music systems, ambience, voice, mixing

Written 2026-11-27. Voice acting, barks, subtitles and lip sync are mostly in 11; AI hearing as behaviour in 07; surface
and material rules in 09; engine audio of vehicles in 06; audio settings screens and accessibility in 13; authoring
tools in 14. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass (presence and
wiring read or grepped, not run or heard), `D` = docs only. Web sources marked **U** were read as search summaries only.

## Top of the art

- **Cyberpunk 2077:** an acoustic graph generated and streamed over the open world, used for occlusion and for AI
  perception ([Bielawski, GDC](https://gdcvault.com/play/1029282/Populating-the-World-With-an), U; a
  [survey](https://eprints.whiterose.ac.uk/id/eprint/232212/1/SurveyFinal_ReComments_final.pdf) describes voxel nodes and
  pathfinding, U). Music and mix are driven by a decoupled state-based system
  ([GDC session](https://schedule.gdconf.com/session/mixing-music-and-mods-cyberpunk-2077-audio-technical-pipelines/899640), U);
  custom triggering of sounds and reverb ([interview](https://www.asoundeffect.com/cyberpunk-2077-sound/), U).
- **GTA VI:** more than 800 songs on bespoke radio stations, in vehicles and on headphones on foot
  ([NPR](https://www.npr.org/2026/11/24/nx-s1-6052997/gta-vi-radio-music-discovery),
  [Clash](https://www.clashmusic.com/features/every-radio-station-and-song-in-grand-theft-auto-vi/), U); an adaptive
  original score beside the radio ([RouteNote](https://licensing.routenote.com/blog/gta-vi-soundtrack-music-radio-stations/), U).
  Nothing found on its spatial audio tech.
- **RDR2:** separate narrative, free-roam interactive and licensed scores, with 192 interactive mission tracks
  ([Wikipedia](https://en.wikipedia.org/wiki/Music_of_Red_Dead_Redemption_2), U).
- **KCD2:** an in-house Sequence Music Engine: segment-based music resequenced from game variables
  ([GDC session](https://schedule.gdconf.com/session/from-sibelius-to-game-crafting-adaptive-music-for-kingdom-come-deliverance/915597),
  [interview](https://gamemusic.net/jan-valta-and-adam-sporka-we-decided-to-sit-down-and-implement-our-own-technology-for-adaptive-music/), U).
- **TotK:** a "physics system for sound": sounds derived from how rigid bodies move, their size and material, under
  shared loudness rules ([GDC 2024](https://schedule.gdconf.com/session/tunes-of-the-kingdom-evolving-physics-and-sounds-for-the-legend-of-zelda-tears-of-the-kingdom/903317),
  [recap](https://gamedeveloper.com/audio/tears-of-the-kingdom-s-sound-designers-unintentionally-made-a-physics-engine-for-sound-), U).
- **Crimson Desert:** reviews praise ambience and audio design, one finds the score forgettable
  ([PC Gamer](https://www.pcgamer.com/games/action/crimson-deserts-soundtrack-is-criminally-inoffensive-but-that-hasnt-stopped-one-song-from-driving-me-insane),
  [RPGFan](https://www.rpgfan.com/review/crimson-desert/), U). Pearl Abyss's audio tech was not found in a primary source.
- **Battlefield 6:** new acoustics systems presented at GDC 2026
  ([session](https://schedule.gdconf.com/session/the-acoustics-of-battlefield-6/914997), U; contents not read).
- **Middleware and engines:** Wwise Spatial Audio rooms and portals give diffraction, transmission and spatialised
  room reverb, plus reverb zones ([Audiokinetic](https://audiokinetic.com/en/blog/rooms-and-portals-with-wwise-spatial-audio), U).
  UE5 MetaSounds are DSP graphs, Quartz gives sample-accurate timing, and a cheap async trace does default occlusion
  ([Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/audio-in-unreal-engine-5), U). Project Acoustics
  bakes wave propagation; its source-access pilot takes no new partners
  ([Microsoft](https://learn.microsoft.com/en-gb/gaming/acoustics/what-is-acoustics), U).
- **Loudness:** Sony's ASWG-R001 targets -24 LUFS on home platforms, -18 on portables, -1 dBTP
  ([interview](https://designingsound.org/2012/07/30/video-games-and-loudness-standards-interview-with-sonys-garry-taylor/), U).
- **Open and Rust:** `bevy_seedling` **0.9.0 for Bevy 0.20 was released 2026-11-24** (MIT/Apache, Firewheel 0.15;
  low-pass effects, optional HRTF and LUFS analyser:
  [manifest and README](https://github.com/CorvusPrudens/bevy_seedling/tree/v0.9.0), read). Firewheel ships
  convolution, freeverb and filter nodes ([node sources](https://github.com/BillyDM/firewheel/tree/main/crates/firewheel-nodes/src),
  file list read). It says it is planned for upstreaming into Bevy ([docs](https://docs.rs/firewheel/latest), U). Steam
  Audio is reported Apache-2.0, with Rust bindings (`audionimbus`) offering HRTF, occlusion and reverb
  ([crate](https://docs.rs/crate/audionimbus), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. Spec: `superfargoth/docs/specs/audio.md`.

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| Bus tree, volume sliders, mutes, ducking | Wwise, UE | built | `sf/sf_audio/src/volume.rs`, `sf_audio_bevy/src/settings.rs` | V | no level-following sidechain; speech ducking rule is dev-only | - | |
| Cues: variants, random pitch/volume, instance caps | Wwise, MetaSounds | built | `sf_audio/src/group.rs`, `MAX_ONE_SHOTS` 64 | V | no sequence/switch containers or parameter curves | S | |
| Voice priority and virtualisation | all AAA | missing | over budget is dropped; `emitter_census` counts only | V | cities and fights will lose important sounds | M | |
| Distance attenuation and panning | all | partial | `sf_audio/src/attenuation.rs`, `mw_audio_bevy` `attach_listener` | V | pan only; third-person ears reported in the head (AU-6) | S | |
| HRTF, surround, platform 3D audio | PS5, UE, Wwise | missing | `bevy_audio` (rodio) | V | no height cue or speaker layouts | M | backend |
| Occlusion and obstruction | CP2077, UE, Wwise | missing | none in `sf_audio*` | V | voices and emitters pass through walls | M | DSP, ray query |
| Audible propagation through rooms and portals | CP2077 graph, Wwise | missing | `industry-audit.md` R11 | D | doors do not shape sound | L | occlusion, `sf_nav` |
| Noise propagation for AI hearing | CP2077, KCD2 | partial | `sf/sf_ai_bevy/src/hearing.rs`, `mw_walkers_bevy/src/noise_emitters.rs`, `mw_interaction_bevy/src/noise.rs` | V | closed doors count; inside a space it is a straight line | M | navmesh paths |
| Reverb and acoustic zones | all AAA | missing | | V | caves, halls and streets sound alike | M | DSP |
| Indoor/outdoor snapshot | all | built | `ListenerOutdoors`, set in `mw_doors_bevy` | V | two states; no muffled rain (needs low-pass) | S | DSP |
| Weather beds, thunder delay, region one-shots | RDR2 | built | `sf_audio_bevy/src/weather.rs`, `mw_exterior_bevy/src/exterior.rs:566` | V | no wind or rain per surface and shelter | M | weather map |
| Layered ambience by place, time, biome | RDR2, Crimson Desert | partial | `sf_audio/src/ambience.rs` `AmbienceLayers` | V | only tests set layers; no modern interior or city beds | M | content |
| World emitters (fires, water, machines) | all | built | `mw_audio_bevy` `hook_emitters` | V | scaffold until scripts play loops; no area or spline emitters (rivers, coast) | S | |
| Wildlife and crowd soundscape (walla) | RDR2, GTA VI | missing | | D | settlements are silent beyond emitters | M | 04, 07 |
| Footsteps by animation event | all | partial | `sf_audio/src/footsteps.rs`, `anim_footsteps` | V | surface is boot class only (NPC boots dev-only), not ground material; no cloth or gear foley | M | surface tags |
| Physics impact and slide sounds | TotK, RDR2 | partial | `sf_audio/src/impacts.rs`, `sf_audio_bevy/src/physics.rs` | V | **not wired:** no app adds `PhysicsAudioPlugin` or enables `physics`; no rolling, no content map | S then M | material map |
| Water audio: splash, swim, underwater filter | RDR2, TotK | missing | `mw_audio` maps swim `SNDG` kinds only | V | nothing plays | S/M | 06, DSP |
| Creature sounds | all | partial | `mw_audio` `add_creature_cues`, `creature_cue` | V | cues built, **no caller** | S | creature anim events |
| Combat sounds and threat telegraphs | Elden Ring, KCD2 | specced | `combat.md` C19 | D | nothing until combat | M | Phase 3 |
| Door sounds | all | built | `door_sounds`, `swing_door_sounds` | V | owner-confirmed (IN-33) | - | |
| UI sounds | all | partial | `mw_audio` `UI_SOUNDS` mapped to the UI bus | V | no screen plays them | S | UI events |
| NPC voices and idle chatter | RDR2 | partial | `mw_audio/src/voice.rs`, `VoicePlugin` | V | `dev` feature only; range too short (AU-3); no line of sight | S | owner check |
| Bark priority and overlap control | RDR2, CP2077 | partial | one line per NPC, `SayVoice` | V | no crowd-level limit or priority | M | DQ-25 |
| Movie audio | all | built | `sf/sf_video_bevy/src/control.rs`, Movie bus | V | | - | |
| Mood music, shuffle, crossfade | all | partial | `sf_audio/src/music.rs`, `CombatMusic` | V | nothing sets combat | S | combat |
| Adaptive music: segments, stems, beat sync, stingers | KCD2, CP2077, RDR2 | missing | "no beat-synced transitions" in spec | D | | L | sample-accurate clock |
| Diegetic music: radio, bards, instruments | GTA VI, RDR2, KCD2 | missing | | D | framework seam: station = playlist emitter | M | |
| Vehicle, mount and machine audio | GTA VI, CP2077 | missing | | D | no vehicles yet | L | 06, granular synth |
| DSP effects, master limiter | all | missing | `bevy_audio` has none | V | summed voices can clip; blocks occlusion and reverb | M | backend |
| Loudness target, dynamic range, mono, output device | AAA consoles | missing | only sliders exist | V | no loudness meter or night mode | S/M | DSP, 13 |
| Procedural and synthesised sources | UE MetaSounds, TotK | missing | | D | | L | backend |
| Audio as mod content | Wwise banks | partial | files via `sf_vfs`; `mw_audio` builds bank and cues | V | files override; no record format for cues, surfaces, mixes, music rules | M | `sf_records` |
| Audio debugging and profiling | Wwise profiler | partial | `AudioEvent` plus a log line per start/stop | V | no live voice view, emitter gizmos or meters | S | 14 |
| Co-op voice chat | GTA Online | missing | | D | one listener per peer is decided | M | 15 |

## Christmas list

1. Close a tavern door and the music turns to a muffled thump that leaks from the doorway and the open window.
2. Every space has its own air: cave, canton hall, alley and marsh reverb, derived from geometry at bake time.
3. Materials that speak: any object hit, dropped, dragged or rolled sounds right from material, mass and speed.
4. A score that composes itself on the bar: exploration, tension, combat and aftermath, with regional themes.
5. A living soundscape by hour, weather and wildlife, where birds fall silent when something large approaches.
6. Towns with a hum made of real nearby people at close range and walla beds beyond it.
7. Headphone HRTF that lets you fight an enemy behind you, plus a "see the sound" accessibility overlay.
8. Silt striders, boats and machines with layered engines, strain and creaks driven by physics.
9. Bards and taverns playing real instruments in the world, interruptible, with mod-added songs.
10. A live audio inspector: why a sound is quiet, what occludes it, which voices were dropped and why.

## What's left

1. **Wire what exists (S):** physics impact sounds, UI sounds, creature sounds, listener fix (AU-6), the AU-3 range,
   then voices out of `dev` after the owner hears them. Correct the wiki page, which lists the physics plugin unqualified.
2. **Backend decision:** the spec's blocker ("no 0.20 release") ended 2026-11-24. Write the reuse check again
   (`bevy_seedling`, `bevy_kira_audio`, Steam Audio), measure CPU and compile cost, check mp3 and streaming. New system
   work, so it needs the owner's go.
3. **DSP first uses:** master limiter, occlusion low-pass with budgeted async rays, reverb zones by room, underwater and
   muffled-rain filters. All thresholds as tunables.
4. **One surface material id** shared by footsteps, impacts, particles and decals (09), supplied by records.
5. **Propagation:** reuse the portal and door graph AI hearing already uses for what the player hears; navmesh legs for
   both. Defer baked wave acoustics and ray-traced audio to an Ultra experiment.
6. **With combat:** threat telegraphs, `CombatMusic`, bark priority.
7. **Audio as records:** cues, surface maps, duck rules, ambience layers and music rules authored by any mod.
8. **Then** voice virtualisation (before dense cities), segment-based adaptive music, HRTF, loudness metering.
9. Net-ready: keep audio presentation-only and AI noise on host simulation state, as built.
10. Do not link proprietary middleware (Wwise, FMOD): the licence policy only allows separate vendor plugins for GPU
    runtimes, and Rust options now cover the gap.
