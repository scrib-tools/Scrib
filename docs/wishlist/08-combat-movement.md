# 08 Combat, movement, traversal, stealth, game feel

Written 2026-11-27. Animation tech is in 05; swimming physics, mounts and ships in 06; enemy AI, law and companions in
07; locks, theft and crafting in 09; menus and accessibility screens in 13. Status: `built` / `partial` / `specced` /
`missing`. Evidence: `V` = seen in code this pass (presence and wiring read or grepped, not run), `D` = docs only.
**Every web source below was read as a search summary only, so all external claims are U** (not read in full).
Owner-confirmed in game: light attack chain, lock-on, draw/sheathe, sparring hit reactions, spammable roll, sneak
stance, swimming (no swim animation yet), waist mantle with follow-ups (D).

## Top of the art

- **Elden Ring:** hidden enemy poise separate from health, jump attacks that break stance, stealth with a dedicated
  jump button, a mount with a double jump ([stance](https://eldenring.wiki.gg/wiki/Stance),
  [jump](https://gamesradar.com/the-simple-ability-to-jump-could-make-or-break-elden-ring),
  [overview](https://screenrant.com/elden-ring-cool-gameplay-mechanics/), U).
- **Crimson Desert:** gliding, an energy grapple, combo chains into wrestling throws
  ([hands-on](https://press-start.com.au/previews/2026/03/05/crimson-desert-hands-on-preview-the-good-the-rad-and-the-juggly/),
  [combat](https://gurugamer.com/pc-console/crimson-desert-combat-deep-dive-every-mechanic-revealed-26356), U). At
  release critics attacked the controls (too many multi-button moves); early patches fixed jump and dodge response
  ([PC Gamer](https://www.pcgamer.com/games/action/in-crimson-desert-the-true-boss-battle-is-wrangling-its-controls-to-unlock-the-cool-combat-within),
  [Push Square](https://pushsquare.com/news/2026/03/the-jumping-movement-and-attacks-are-way-more-responsive-crimson-desert-ps5-patches-fix-crashes-and-controls), U).
- **KCD2:** directional sword combat cut to fewer directions to be readable, a distinct animation set per weapon class,
  crossbows and early firearms, stealth with poison and bows
  ([weapons](https://www.deepsilver.com/games/kingdom-come-deliverance-ii/news/weapons-and-combat-mechanics-in-kingdom-come-deliverance-2),
  [interview](https://press-start.com.au/features/2024/12/05/we-spoke-to-the-kingdom-come-deliverance-2-team-about-the-brutal-combat-and-living-world/), U).
- **Cyberpunk 2077 2.0:** dash and air dash, katana bullet deflection, new finishers, stamina spent on shooting, melee
  and dashing (not sprinting), vehicle combat
  ([update page](https://cyberpunk.net/en/news/49060/update-2-0),
  [breakdown](https://vulkk.com/2023/09/21/cyberpunk-2077-update-2-0-breakdown-of-all-major-changes-and-new-features/), U).
- **GTA VI** (pre-release reporting): cover that lasts as long as its material, grapples and counters, drive-bys,
  stealth takedowns ([summary](https://allthings.how/gta-6-combat-how-grapples-counters-cover-and-drive-bys-work/), U).
- **AC Shadows:** prone, a physics grappling hook you can swing and assassinate from, silent landings, stance changes
  that never drop you off a roof
  ([Ubisoft](https://www.ubisoft.com/en-us/game/assassins-creed/news/4TA6gKaTvtOC1mOjZIxCZd), U).
- **UE5:** the Game Animation Sample ships motion-matched traversal as an example
  ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/game-animation-sample-project-in-unreal-engine), U);
  Gameplay Cameras puts rigs, transitions and a director in data, reported experimental
  ([docs](https://dev.epicgames.com/documentation/unreal-engine/gameplay-camera-system-overview), U).
- **Reference talks, listings only:** [Ghost of Tsushima melee](https://gdcvault.com/play/1027019/Master-of-the-Katana-Melee),
  [TLOU2 melee AI](https://gdcvault.com/play/1027115/Melee-AI-in-The-Last),
  [God of War combat for a close camera](https://gdcvault.com/play/1026423/Evolving-Combat-in-God-of),
  [50 camera mistakes](https://gdcvault.com/play/1020460/50-Camera) (all U). No public technical source was found for
  TotK's climbing and gliding.

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. C IDs are `docs/roadmaps/combat.md`, AN `anim.md`,
LW `crime.md`, IN `interaction.md`, B `action.md` build plan. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Combat

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Fixed-tick data moves, cancel windows, input buffer | FromSoft | built | `sf/sf_action/src/{step,rule,windows}.rs` | V | | | |
| Melee core: swept hits, stamina, tiers by side, hit-stop | Elden Ring | built | `sf/sf_combat/src/{step,sheet,react,hitstop}.rs`, `mw/mw_player_bevy/src/combat.rs` | V | proven only against the sparring dummy | | |
| Dodge roll with i-frames | Elden Ring | built | `mw_combat` sheet, CB-6 | V | first-person side dash (C18) | S | |
| Lock-on, first-person soft aim | Elden Ring | built | `sf/sf_combat/src/{lock,aim}.rs` | V | flick switch (C4c); soft aim awaits owner | S | |
| Guard | all | partial | `sf_combat` guard, CB-3b | D | jumpy held pose, regen hides the guard break | S | C2b2 |
| Attack clips that look good | all | partial | UAL chain in `mw_combat/data/movesets/sword_1h.ron` | V | owner rejects them; Morrowind clips specced | L | AN32-35 |
| Weapon classes with own movesets | KCD2, Elden Ring | partial | one sheet, `sword_1h.ron` | V | no 2H, spear, fist, axe/blunt | M | C3d |
| Heavy, charged, running, rolling, jump attacks | Elden Ring | specced | C3b, C3c | D | light chain only | M | AN33 |
| Poise and hyper-armour | Elden Ring | specced | C3a; pool field in `fighter.rs`, rules deal 0 | V | every unguarded hit staggers | M | |
| Backstep, knockdown, get-up | all | specced | C2c; `Knockdown` tier exists | V | | M | AN37 |
| Parry, riposte, backstab finishers | Sekiro, Elden Ring | specced | C2d, C2e | D | | M | C3a |
| Kick, hazards, environmental kills | Dark Messiah | specced | C9, C10 | D | | M | C2c, IN28 |
| Non-lethal, yield, mercy | CP2077, KCD2 | specced | C20-C23 | D | | M | C2c, C17 |
| Per-limb hit shapes | KCD2, Elden Ring | partial | `sf_ragdoll` shape bench, held proxies | D | swings hit balls vs a capsule; S1/S2/S5 | M | |
| NPCs and creatures that fight | all | specced | C17, C6a-f (see 07) | V | no placed actor takes a hit | L | |
| Bows, throwing, spell delivery, area, beam | KCD2, Elden Ring | specced | C8a-e; `sf_effects` emits `EffectRequest::Launch` | V | nothing flies | L | S5, effects |
| Guns, recoil, cover | GTA VI, CP2077 | missing | no spec | D | only for modern settings | XL | C8 |
| Grapples, throws, wrestling | Crimson Desert, GTA VI | missing | decision 4 avoids paired clips | D | needs two-body animation | L | AN, ragdoll |
| Co-op hit authority | FromSoft | specced | C7 | D | | L | net |
| Classic dice combat | OpenMW | specced | C5, `CombatRules` seam | V | seam built, rules not | M | C13 |

### Movement and traversal

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Kinematic mover: steps, slopes, coyote and jump buffer, moving bases | all | built | `sf/sf_controller/src/mover.rs` | V | yaw-only bases | | |
| Sneak, walk, run, sprint | all | built | `sf_action/src/step.rs` | V | | | |
| Start, stop, pivot; weight | GASP, RDR2 | partial | `mw_player_bevy/src/feel.rs` | D | near-instant brake, no transition clips | M | 05 |
| Mantle and vault | AC, GASP | partial | `sf_action/src/traversal_rules.ron`, player only | V | vault stall; NPCs can't | M | AI33 |
| Wall brace and stop | GASP | partial | `sf_action/src/brace.rs` | V | awaiting owner | S | |
| Ledge hang, shimmy, ladders | AC, TLOU2 | specced | B3, B4, IN43; probe names `Climb`, no rule | V | rooftops and ladders unusable | L | edge bake |
| Free climbing with stamina | TotK, Crimson Desert | missing | action.md lists wall run as later | D | | L | B3 |
| Slide, dash, air moves | CP2077 | missing | "run + Ctrl slide (later)" in ROADMAP 3.1 | D | | M | clips |
| Glide, grapple, swing | Crimson Desert, TotK, AC | missing | no spec | D | | L | B3 |
| Surface swimming and currents | all | partial | `mw/mw_environment_bevy/src/swim.rs` | V | no swim animation | S | anim |
| Diving and underwater | all | specced | ROADMAP 3.6, `water-underwater.md` | D | | L | 3.7 |
| Fall damage and hard-landing lock | all | specced | action.md Air row; comment in `base_rules.ron` | V | falls are free | S | rules |
| Stats, encumbrance and magic change movement (speed, jump, levitate, slowfall) | Morrowind | missing | `speed_scale`/`jump_scale` seam in `sf_action`; no game code sets it | V | character sheet and spells don't move you | M | rpg, effects |
| Mounts, mounted combat | RDR2, Elden Ring | specced | see 06 (parked) | D | | XL | |

### Camera, stealth, feel

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Third-person rig: arm collision, pivot spring | God of War | built | `sf/sf_camera/src/{orbit,collision}.rs` | V | | | |
| True first person and view model | CP2077, KCD2 | partial | `sf_camera/src/{first_person,view_model}.rs` | V | fixed eye height, view model off, awaiting owner | M | F2 |
| Framed cameras (finishers, paired moves) | God of War | specced | camera.md "Framed cameras" | D | | M | C2e |
| Camera rigs and transitions as moddable data | UE Gameplay Cameras | partial | `RigMode` distances | D | no data-driven director | M | mods |
| Rebinding, gamepad, hold/toggle | all | partial | `mw/mw_controls_bevy`, `sf_ui` keymap | V | keybinds screen opens from Options (F10 too); gamepad glyph icons and a pad-only pass open (13) | S | 13 |
| Combat camera shake and view kick | all | partial | `CameraShake` message in `sf_camera_bevy`; only tests send it | V | C4c lists shake | S | |
| Hit sound, sparks, blood, decals | all | missing | `HitLanded` read only by the dummy's log; no combat slice | V | hits are silent | M | 12, VFX |
| Controller rumble, adaptive triggers | PS5 titles | missing | no use of rumble found; Bevy has a request API (check 0.20) | V | | S | |
| Slow motion (finisher, focus, Sandevistan) | CP2077 | missing | no time scaling found | V | co-op needs a host rule | M | net |
| Difficulty levels, aim assist, combat accessibility | all | partial | shake scale in `comfort.rs`; C6 decision 16 | D | no difficulty setting | M | C6 |
| Light, stance, speed detection | AC Shadows, TLOU2 | built | `sf/sf_crime/src/stealth.rs`, `mw_walkers_bevy/src/visibility.rs` | V | disguise, size, noise factors ignored | S | |
| Detection HUD (sneak eye) | all | specced | LW12 | D | player can't see exposure | S | 13 |
| Silent takedowns and knockouts | Hitman, AC | specced | C2e, C21 | D | | M | C17 |
| Throw to distract | Hitman, TLOU2 | specced | interaction-world-rules.md "Distraction" | D | | M | IN36 |
| Hide in grass, containers; carry and hide bodies | AC, Hitman | missing | no concealment from cover in `stealth.rs`; no body-hiding plan found | V/D | | M | 03, carry |
| Prone | AC Shadows | missing | the stealth rules have `Stance::Prone`; `sf_action` has no prone mode | V | | M | clips |

## Christmas list

1. A sword fight that reads without a HUD: weight, sound, sparks, a short camera kick and controller pulse on every
   contact, and silence on a miss.
2. Every weapon family plays differently, and so does every creature: a spear keeps distance, a mace breaks poise, a
   cliff racer must be knocked out of the air.
3. Physics as a weapon: kick off a bridge, shove into a brazier, drop a lantern on spilled oil, throw the stool.
4. Go anywhere you can see: mantle, hang, shimmy, climb, glide on a levitation spell, dive under a wreck, with no
   invisible walls and followers who manage the same route.
5. Magic as traversal and combat: Morrowind's jump, slowfall, levitate and water walking, feeling modern.
6. A stealth run with no kills: darkness, grass, thrown noise, chokes, carried bodies, and a guard who notices the open
   door.
7. First person as good as third: same fight, a real body, kicks and slides, switch mid-swing.
8. Two players parry, flank and finish together.
9. A pack ships a weapon class, a move, a climbable surface or a camera rig as data, with a live tuning panel and
   frame-by-frame replay.

## What's left (priority for this project)

1. **Make the sword fight look right** (AN32-AN35 Morrowind clips, C2b2, C2c, C3a-d): the core is built, the clips and
   the missing verbs are what the player sees.
2. **Give actors bodies that fight** (C17, then C6), as 07 says.
3. **Add an impact-feedback slice** (hit sound from Morrowind data, shake, rumble, then sparks and blood). No roadmap
   row covers sound or VFX on contact; it is small and cheap per frame.
4. **Parry, finishers, kick, non-lethal** (C2d, C2e, C9, C20, C21), then per-limb shapes before **bows and spells** (C8).
5. **Fall damage and stat/magic-driven movement:** small, and Morrowind characters need them; no lane owns the second.
6. **Traversal:** swim animation, then ladders and ledges (B3, B4), NPC traversal, diving. Decide free climbing, glide
   and slide before the edge bake is designed, as they change what it must store.
7. **Stealth loop:** sneak eye, takedowns, distraction; then cover concealment and bodies.
8. **Net-ready:** commands and serde state already fit; keep hit-stop per character and avoid global slow motion.
9. **Later:** guns and cover, grapples, mounted combat, classic rules.
