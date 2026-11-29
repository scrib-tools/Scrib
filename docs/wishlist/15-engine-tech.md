# 15 Engine tech: ECS and jobs, GPU-driven rendering, memory, platforms, saves, co-op, determinism

Date 2026-11-27. Our status: **V** = seen in code this pass (paths under `superfargoth/crates` as `sf/`,
`bevyrrowind/crates` as `mw/`), **D** = docs only. Sources marked **U** were read as search summaries or doc-listing
text only (no page fetches this pass), so treat their details as unverified.

## Top of the art

- **CD Projekt (REDengine 4):** a thread-based job system with counters for dependencies, scaled for Night City
  ([GDC 2024, "The Job System in Cyberpunk 2077"](https://gdcvault.com/play/1034296/The-Job-System-in-Cyberpunk), U;
  companion [frame anatomy slides](https://media.gdcvault.com/gdc2024/Slides/GDC+slide+presentations/Tremblay_Charles_Anatomy_of_a.pdf), U).
  Update 2.3 added an Apple-silicon Mac build and FSR 4
  ([patch notes](https://www.cyberpunk.net/en/news/51674/update-2-3-patch-notes), U).
- **Naughty Dog, Bungie:** fiber jobs
  ([GDC 2015](https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin), U) and renderer plus
  visibility run entirely as load-balanced tasks
  ([Destiny, GDC 2015](https://advances.realtimerendering.com/destiny/gdc_2015/Tatarchuk_GDC_2015__Destiny_Renderer_web.pdf), U).
- **Decima:** GPU instance culling over 500K-1.5M static instances at about 1-2 ms (numbers as recorded in
  `docs/wiki/industry/gpu-driven-rendering.md`, GCAP 2017); a long-lived streaming and allocator stack
  ([Streaming the World of HZD](https://www.guerrilla-games.com/read/Streaming-the-World-of-Horizon-Zero-Dawn), U).
- **UE5:** GPUScene and Nanite ([Karis 2021](https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf));
  Iris replication plus World Partition server streaming, with forum bug reports at the seams
  ([knowledge base](https://forums.unrealengine.com/t/knowledge-base-world-partition-server-streaming/688971), U).
- **Asset IO:** DirectStorage 1.4 (public preview 2026-03-11) adds Zstandard on CPU and GPU
  ([Microsoft](https://devblogs.microsoft.com/directx/directstorage-1-4-release-adds-support-for-zstandard/), U).
- **GPU frontier:** work graphs with mesh nodes are a D3D12 preview
  ([Microsoft](https://devblogs.microsoft.com/directx/d3d12-mesh-nodes-in-work-graphs/), U); no shipped game found.
- **Platforms:** Crimson Desert lists a GTX 1060 / 16 GB / 150 GB SSD floor, Mac, and Windows handheld targets
  ([Game Informer](https://gameinformer.com/2026/03/10/crimson-desert-specs-for-pc-console-and-other-platforms-revealed),
  [PC Gamer](https://www.pcgamer.com/hardware/crimson-deserts-updated-system-requirements-look-very-promising-for-any-pc-gamer-and-for-what-must-be-a-first-ever-move-the-devs-have-namechecked-the-rog-xbox-ally-handheld), U).
  GTA VI: PS5 and Xbox Series X|S, dated 2026-11-19 in pre-launch coverage, no PC date
  ([GamesRadar](https://gamesradar.com/gta-6-pc), U). Valve reviews Steam Deck and Steam Machine against largely
  the same criteria ([Steamworks](https://partner.steamgames.com/doc/steamhardware/compat), U).
- **Crash reporting:** out-of-process minidumps are standard, available to Rust through Sentry or the
  `crash-handler` / `minidumper` crates ([Sentry docs](https://docs.sentry.io/platforms/rust/native-crash-reporting/), U).
- **Co-op:** our spec already follows the public references (Source prediction and interpolation, Overwatch ECS
  netcode, Enshrouded's shared world with own characters, `superfargoth/docs/specs/net.md`). No public netcode talk
  was found for Elden Ring Nightreign or Monster Hunter Wilds. Bevy 0.20 shipped 2026-10-08; the newest `lightyear`
  and `bevy_replicon` releases the search found target 0.19 or older
  ([releases](https://github.com/cBournhonesque/lightyear/releases), U).

## Feature table

| Feature | Best in class | Ours | Where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| Multithreaded ECS schedule, pipelined render | CDPR jobs, ND fibers | partial | Bevy stock; `mw/mw_exterior_bevy/src/exterior.rs:373-386` (A/B env switches) | V | frame target open: walk 11.42 ms on 2026-11-16 vs 8.3 (D, ROADMAP 1.22); per-entity x per-view cost | L | 1.22 |
| Background task pools, boosted compile pool | all | built | `sf/sf_world_bevy/src/compile_pool.rs:31`; `AsyncComputeTaskPool` users | V | no per-CPU policy (hybrid cores, 4-core floor) | S | - |
| Frame-budgeted streaming scheduler | Decima, UE | built | `sf/sf_world/src/scheduler.rs:146` | V | multi-stage upload double charge (D, 1.19, latent) | S | area 03 |
| Retained GPU scene, GPU culling, indirect draws | Decima, UE | partial | Bevy MDI and bindless (D); `sf/sf_scene_bevy` draws near statics by default (`exterior.rs:1532-1543`); `NoCpuCulling` opt-in (`:353-357`) | V | CPU visibility per entity per view; wiki and ROADMAP 1.16 still call the scene frozen and opt-in (stale) | L | 1.22 F8 |
| Pipeline precache behind a reveal gate | UE PSO cache | built | `sf/sf_world_bevy/src/reveal.rs:60`, `catalog_warm.rs:109` | V | 10 s cap with warning, not a guarantee | S | - |
| Virtualised geometry, mesh shaders, work graphs | Nanite | missing | Bevy meshlets rejected (audit row 32) | D | no meshlet path; waits on wgpu | XL | wgpu |
| GPU decompression / direct IO | DirectStorage | missing | no code found | V | loads decompress on CPU | L | wgpu; measure first |
| Memory budgets and live VRAM/RAM gauges | UE pools and Insights | partial | cell cache 256 MiB LRU (D, streaming.md); VRAM read by bench via `nvidia-smi` (`sf/sf_diag/src/suite.rs:250`) | V | no global budget, no in-game gauge found, texture streamer S4 not built (D) | M | 1.20 |
| Custom allocator / frame pools | all AAA | missing | no `global_allocator` | V | measure allocation cost before acting | S | profiling |
| Renderer error and device-lost recovery | any shipped PC game | missing | Bevy default quits on any `RenderError` (`superfargoth/vendor/bevy_render/src/error_handler.rs:69-83`); we set no handler | V | driver reset or out of memory ends the game | M | exit save |
| Crash handler and minidumps | all | missing | no panic hook or minidump code | V | a tester's crash leaves only a log | S | - |
| Shipping build and packaging | all | partial | `[profile.dist]` (`Cargo.toml:428`); no script or workflow uses it | V | no package, installer, updater, symbols | M | crash handler |
| Windows PC | all | built | CI on `windows-latest` (`.github/workflows/ci.yml:50`) | V | tuned on one 4060 laptop; no low-end floor | S | - |
| Linux, Steam Deck | Crimson Desert handhelds | partial | Linux paths (`mw/mw_install/src/steam.rs:46`); only the policy job runs on Ubuntu (`ci.yml:192`) | V | never compiled in CI, no Deck preset or run | M | CI job, presets |
| macOS | CP2077 2.3 | missing | no CI, never run (D) | D | unproven | M | Linux first |
| Consoles | RAGE, Decima | missing | - | D | GPL project vs NDA SDKs needs an owner/legal decision; wgpu has no console backend as far as known (U) | XL | decision |
| Versioned, atomic, off-thread saves | all | built | `sf/sf_save/src/container.rs:300`, `fs.rs:196`, `registry.rs:149` | V | no load-side identity check (D) | S | - |
| Save UX: autosave policy, exit save, thumbnails, names, corrupt fallback | all | partial | timer default only (`sf/sf_save_bevy/src/lib.rs:195-204`); no game policy | V | ROADMAP 2.5 list | M | 2.5 |
| Mod-aware saves (diff, sync dialog, clean) | Skyrim-era lesson | specced | unknown sections kept (`DormantSections`); save.md S3 not built | D | removed mod is not reported | M | sf_mods |
| Cloud saves | platforms | missing | spec non-goal (one file per save) | D | Steam Auto-Cloud may need no code (U) | S | Steam |
| 60 Hz gameplay tick, input as commands | Source, Overwatch | built | `sf/sf_action_bevy/src/lib.rs:85-94`, `sf/sf_action/src/ids.rs:6` | V | MWScript stays per frame, host only (spec exception) | - | - |
| Net-ready player identity | UE | partial | `PlayerId`, `PlayerKey` (`sf/sf_ids/src/lib.rs:23,57`); but `HOST_KEY` (`mw/mw_game_core/src/player.rs:60`) and one `PlayerId::new(0)` body | V | local-player split (camera, UI, anchors) unaudited | M | N2 |
| Seeded, order-independent RNG | GGPO-style | partial | `sf/sf_combat/src/rules.rs:224`; no `thread_rng` or `rand::random` in crates | V | no check that proves a tick replays the same | S | test |
| Replication, prediction, hit authority, join, co-op saves | UE Iris | specced | `net.md` N0-N8; no `sf_net` crate | V | whole system, parked [p] | XL | M6/M7, Bevy 0.20 crate |
| Steam lobbies, relay, invites, achievements | platforms | specced | N8 (achievements: none) | D | opt-in game feature only | M | co-op |
| Bit-exact cross-machine determinism | fighting games, lockstep | missing | non-goal (net.md; no `enhanced-determinism`, `Cargo.toml:130`) | V | keep as non-goal | - | - |

## Christmas list

- **A budget board in game:** CPU per thread, GPU per pass, RAM, VRAM and streaming per system, each against a
  declared tunable budget, red when over. CI keeps the history.
- **Never lose a session:** crash handler with minidump and symbolised report, renderer recovery after a driver
  reset, an emergency save, and a "safe preset" restart.
- **Rewind and replay:** record commands plus a periodic snapshot; replay a bug on a developer machine, scrub the
  last minute. The net-ready rules make most of this possible; it also proves them.
- **Scales itself:** first-run hardware probe picks preset, thread counts and texture cap; a Deck preset that holds
  its target out of the box.
- **Suspend anywhere:** save-and-quit in under a second, resume into the same frame, also mid-dialogue.
- **Join a friend from the pause menu:** missing mods fetched by fingerprint, join in progress, host migration by
  handing over the host world save (migration is beyond the spec).
- **A headless world server** from the same binary, for QA bots now and dedicated hosting later (spec non-goal).
- **GPU-driven everything:** retained scene for statics, vegetation, crowds and shadows, then cluster geometry when
  wgpu allows it.

## What's left

1. **CPU frame to 8.3 ms** (ROADMAP 1.22, owner top priority): finish the GPU-driven path where a measurement shows
   it wins; fix the stale wiki and ROADMAP lines on the static scene.
2. **Crash handler, render error handler, exit save** (S+M): cheap, and needed before anyone outside the owner plays.
3. **Close saves** (2.5: autosave policy, exit save, thumbnails, corrupt fallback), then S3 mod diff.
4. **Memory:** in-game RAM/VRAM gauges and budgets, then the texture residency streamer (needed for HD packs).
5. **Keep net-ready honest:** a headless two-run replay check on the fixed tick, and remove single-player constants
   as each system is touched. Much cheaper now than at N2.
6. **Package a `dist` build**, then a Linux CI compile job and one Steam Deck run with a preset.
7. **Co-op N1-N8** when its phase comes; re-check Bevy 0.20 support of `lightyear` / `bevy_replicon` at N1.
8. **Wait and watch:** meshlets, work graphs, GPU decompression (adopt via Bevy/wgpu, patch only on measured need).
9. **Owner decisions:** are Linux/Deck, macOS or consoles targets at all, and what is the minimum PC?
