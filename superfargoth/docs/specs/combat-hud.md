# Combat HUD: enemy bars (C30)

Status: spec (C30-S, 2026-12-01). Lane roadmap `docs/roadmaps/combat.md` row C30; review row "Enemy health / stagger HUD"
in `docs/research/gameplay-2026-11-30/combat-review.md`. Build rows C30a-b below.

## Goal

The player reads the fight without numbers: the health of the enemy they are fighting, the boss's health on a wide bar,
and, as an option, how close an enemy is to a stance break (poise). Everything here is **presentation**: it reads
`Combatant` state after the combat step and never feeds gameplay (combat.md "Co-op": presentation never feeds
gameplay). Damage numbers stay out (parked by the owner, combat-review.md row "Enemy health").

## Canonical technique

- **Target bar**: one small bar for the enemy in focus, drawn over that enemy in screen space. Focus = the lock-on
  target; with no lock, the last enemy the player hit, shown for a while, then faded out (OpenMW's enemy bar: the
  victim of the player's last hit, `npc.cpp:606` melee and `combat.cpp:240` projectile, shown `fNPCHealthBarTime`
  seconds and faded over `fNPCHealthBarFade`, `hud.cpp:568-599`, OpenMW `d8a961c6`).
- **Damage trail**: a second, lighter fill behind the health fill that holds where health was, then catches up, so a
  hit's size reads at a glance (the Souls bars: "the red bar goes down first with a snappy movement, and then the yellow
  bar lingers before catching up", Unreal forum thread, U).
- **Boss bar**: a wide bar with the boss's name at the bottom centre, separate from the target bar, while the fight is
  on (Cyberpunk: "a separate large red health bar appears during boss fights", gamepressure UI guide, U).
- **Poise meter** (option): a thin bar under the health bar that fills as poise is spent and is full at the break,
  as Sekiro's posture gauge ("indicated by a bar above the enemy ... the coloration of the bar expands as Posture gets
  closer to breaking", Activision support, Sekiro game mechanics).

## Reuse check

- **Bevy 0.20**: `bevy_ui` nodes, placed in screen space from the camera projection, exactly as the lock-on marker
  already does (`sf_combat_bevy/src/marker.rs`: one node per frame through the player camera, `PostUpdate` after
  transform propagation, hidden behind the camera or off screen, same in both views). No world-space UI in Bevy.
- **Our UI**: `sf_ui_screens` `StatBar` / `spawn_bar` (`widgets.rs:448`) and `HudView` bars (`hud.rs`) draw the
  player's own bars on the HUD screen; the enemy bars are not HUD-screen rows (they follow an entity or appear with a
  boss), so they are nodes of their own, styled like the HUD's bars through a style resource (the marker's
  `LockMarkerStyle` pattern).
- **Crates**: `bevy_health_bar3d` 3.11.1 (MIT/Apache, updated 2026-11-22, crates.io API read 2026-12-01) depends on
  `bevy ^0.19` with `bevy_render`: not on our Bevy, and world-space bars scale with distance, where a screen-space bar
  keeps its size in both views. Own code, small.

## Industry comparison

| Game | Enemy bar | Boss bar | Stance | Source |
|---|---|---|---|---|
| Elden Ring | "Enemy HP" is a HUD element; lock-on marker on the target | wide bar | none shown | eldenring.wiki.gg/wiki/HUD (Bandai Namco starter guide); lock-on bar "above the enemy's head" realsport101 (U) |
| Sekiro | health + posture bar above the enemy | boss bars same, top | posture bar, expands toward break | Activision support, game mechanics |
| Cyberpunk 2077 | bar appears and disappears with the player's actions | separate large bar | none | gamepressure UI guide (U); Steam guide (U) |
| OpenMW / Morrowind | one HUD bar: the last enemy hit, timed fade | none | none | `hud.cpp` `d8a961c6` |
| Accessibility | HUD elements can be hidden one by one; contrast on any background | | | EA Veilguard accessibility page; Xbox XAG 102 |

RDR2 and KCD2: no enemy bar source found this run (dropped, not assumed). Gaps: none of these sources gives timings;
every time below is `Guess`, calibrated in play.

## Design

### View-model (`sf_combat_bevy::bars`, Bevy-free functions + one resource)

`EnemyBars` (resource, rebuilt every frame in `PostUpdate`, read by the nodes only):
- `target: Option<TargetBar { entity, health, trail, poise: Option<f32>, alpha }>`: fractions 0..1.
- `boss: Option<BossBar { entity, name: String, health, trail, poise: Option<f32> }>`.

Rules, per local player (the first `PlayerControls` fighter; co-op later gives each viewport its own):
1. **Focus**: the player's `LockOn` target if it is a `Combatant`; else the defender of the player's last landed
   `CombatEvent::HitLanded` in `CombatData.events` (any outcome with health damage), kept `combat.hud.target.hold_s` (s, 0-10, Guess 3.0) after that hit,
   then faded linearly over `combat.hud.target.fade_s` (s, 0-3, Guess 0.5): `alpha` = 1, then down to 0, then none.
   A new hit restarts the hold. A locked target has `alpha` 1 while locked.
2. **Dead**: a focus whose health is 0 shows empty for the rest of its hold, then goes (a lock drops on death already).
3. **Trail**: on a drop, `trail` stays at the old fraction for `combat.hud.trail.delay_s` (s, 0-2, Guess 0.6) after the
   latest drop, then falls at `combat.hud.trail.rate` (fraction/s, 0.1-5, Guess 0.6) to health; a rise (healing) moves
   `trail` with health at once. Kept per entity while it is the focus or the boss.
4. **Boss**: a fighter with `BossBar { name, engaged }` (component, content-set; C31 `Encounter` will set `engaged`
   from its trigger and reset) and `engaged` and alive. The nearest engaged one to the player wins. The boss never also
   shows as the target bar (one readout per enemy).
5. **Poise**: `Some(1 - cur / max)` when the setting is on and the fighter has a pool (`Vitals.poise`), else `None`; a
   broken pool reads 1 until it refills (`FightState::poise_broken(now)`).
6. **Enemy bars off** (setting): `target` and `boss` are always `None`.

### Settings (data, the C28c pattern)

Two `ui.setting` rows on the Gameplay page, group `hud`, owner `sf` (`sf_combat_bevy::settings::records`):
`sf.combat_hud_enemy_bars` (bool, default on), `sf.combat_hud_poise` (bool, default off: the stance meter is the
option the review row asks for). Read into a `CombatHudSettings` resource by the same bridge as the difficulty.

### Nodes (`sf_combat_bevy::bars` plugin)

- Target bar: one node tree (track, trail fill, health fill, optional poise strip) placed above the focus's
  `Lockable::aim_height` + `combat.hud.target.above_m` (m, 0-2, Guess 0.6) through the player camera, as the marker
  (`project_marker`); hidden behind the camera or off screen. Constant pixel size, the same in third and first person.
- Boss bar: name text over a wide bar at the bottom centre (`UiTargetCamera` = the player camera).
- Look: `EnemyBarStyle` (colours, sizes in logical px: layout consts, not tunables), copying the HUD bar colours when
  the host tags a template node, as `LockMarkerTemplate`.

## Interfaces

`sf_combat_bevy::bars`: `EnemyBars`, `TargetBar`, `BossBar` (component `BossBar { name, engaged }` and view struct
`BossBarView`), `CombatHudSettings`, `EnemyBarsPlugin`, `EnemyBarStyle`; pure `trail_step(trail, health, since_drop,
dt, &TrailTuning) -> f32` and `focus_alpha(since_hit, &TargetTuning) -> Option<f32>`.

## Tests

Exact (headless app, fixed `dt`):
- Lock on a fighter at 60/100: `target.health` = 0.6, `alpha` = 1. Unlock: no target (no hit yet).
- Player hit with no lock: target = the defender; `alpha` 1 until 3.0 s, 0.5 at 3.25 s, none after 3.5 s; a second hit at
  2 s restarts the hold.
- Trail: 100 → 60 at t0: `trail` 1.0 until 0.6 s, then 1.0 - 0.6 x (t - 0.6) until it meets 0.6; heal 60 → 80: trail 0.8
  at once.
- Boss: two engaged `BossBar` fighters, the nearer is the boss; locking the boss leaves `target` none; `engaged` false
  hides it.
- Poise: setting off → `None`; on, pool 30/40 → 0.25; broken → 1.0.
- Enemy bars off → both none.
- **Never feeds gameplay**: the same scripted duel (`tests.rs` harness) with and without `EnemyBarsPlugin` gives the same
  `CombatData.events` and vitals every tick.

## Owner check (CB-18)

`level-sparring`: a key marks the dummy as a boss (engaged on / off), a key toggles the poise meter, the view key, one key
line, a confirmation of each press. Questions, in third and first person: does the bar over the dummy show how much each
hit took (trail)? Does it go away a few seconds after you stop hitting an unlocked dummy? Does the boss bar read at a
glance at the bottom? With the poise meter on, can you tell a break is close? Reachability: a headless test spawns the
`level-sparring` arm and proves the dummy is a `Combatant` the player can lock and hit (the `EnemyBars` target is set).

## Build plan

- **C30a** view-model: `bars.rs` resource + rules 1-6 + pure helpers + tunables `combat.hud.*` + the two settings rows and
  bridge. Tests: all above but the nodes.
- **C30b** nodes + `level-sparring` keys + CB-18 registered (reachability test). Test: node visibility follows
  `EnemyBars` (hidden with none, shown with alpha), sanity only for the look.
