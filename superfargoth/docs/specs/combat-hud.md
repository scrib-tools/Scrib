# Combat HUD: enemy bars (C30)

Status: spec (C30-S, 2026-12-01). Lane roadmap `docs/roadmaps/combat.md` row C30; review row "Enemy health / stagger HUD"
in `docs/research/gameplay-2026-11-30/combat-review.md`. Build rows C30a-b below.

## Goal

The player reads the fight without numbers: the health of the enemy they are fighting, the boss's health on a wide bar,
and, as an option, how close an enemy is to a stance break (poise). Everything here is **presentation**: it reads
`Combatant` state after the combat step and never feeds gameplay (CONTRIBUTING "Net-ready": presentation never feeds
gameplay). Damage numbers stay out (parked by the owner, combat-review.md row "Enemy health").

## Canonical technique

- **Target bar**: one small bar for the enemy in focus, drawn over that enemy in screen space. Focus = the lock-on
  target; with no lock, the last enemy the player struck at, shown for a while, then faded out (OpenMW's enemy bar:
  the victim of the player's last attack in reach, set before the hit roll so a miss counts too, `npc.cpp:604-606`
  melee and `combat.cpp:240` projectile, shown `fNPCHealthBarTime` seconds and faded over `fNPCHealthBarFade`,
  `hud.cpp:568-599`, OpenMW `d8a961c6`).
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
| Elden Ring | "Enemy HP" is a HUD element; lock-on marker on the target | not on the HUD page | not on the HUD page | eldenring.wiki.gg/wiki/HUD (Bandai Namco starter guide); lock-on bar "above the enemy's head" realsport101 (U) |
| Sekiro | posture bar "above the enemy" (health placement: U) | U | posture bar, colour expands toward break | Activision support, game mechanics |
| Cyberpunk 2077 | bar appears and disappears with the player's actions | separate large bar | none | gamepressure UI guide (U); Steam guide (U) |
| OpenMW / Morrowind | one HUD bar: the last enemy hit, timed fade | none | none | `hud.cpp` `d8a961c6` |
| Accessibility | HUD elements can be hidden one by one; contrast on any background | | | EA Veilguard accessibility page; Xbox XAG 102 |

RDR2 and KCD2: no enemy bar source found this run (dropped, not assumed). Gaps: none of these sources gives timings;
every time below is `Guess`, calibrated in play.

## Design

### View-model (`sf_combat_bevy::bars`, Bevy-free functions + one resource)

`EnemyBars` (resource, rebuilt every frame in `PostUpdate`, read by the nodes only):
- `target: Option<TargetBar { entity, health, trail, poise: Option<f32>, alpha }>`: fractions 0..1.
- `boss: Option<BossBarView { entity, name: String, health, trail, poise: Option<f32> }>`.

Rules, per local player (the first `PlayerControls` fighter; co-op later gives each viewport its own):
1. **Focus**, first match wins:
   a. the player's `LockOn` target if it is a `Combatant` (third person only: first person has no hard lock,
      `sf_camera::lockon::BreakReason::View`, soft aim instead);
   b. the soft-aim target of the player's running swing (`FightState.swing` → `SwingState.aim`, a `TargetId` mapped to
      its entity through `ActionCharacter.id`), so first person gets the bar on the enemy it swings at, hit or miss (the
      OpenMW "attack in reach" rule, both views);
   c. the defender of the player's last `sf_combat_bevy::HitLanded` message (entities; read in `PostUpdate` with a
      `MessageReader`, never `CombatData.events`, which keeps only the last tick's events and loses a frame's earlier
      ticks).
   b and c are held `combat.hud.target.hold_s` (s, 0-10, Guess 3.0) after the swing ends or the hit lands, then faded
   linearly over `combat.hud.target.fade_s` (s, 0-3, Guess 0.5): `alpha` = 1, then down to 0, then none. A new swing
   or hit restarts the hold. A locked target has `alpha` 1 while locked.
2. **Dead**: a focus whose health is 0 shows empty for the rest of its hold, then goes (a lock already breaks on death:
   `BreakReason::Lost`, the lock's candidates skip dead fighters, `sf_combat_bevy/src/lock.rs:150`).
3. **Trail**: on a drop, `trail` stays at the old fraction for `combat.hud.trail.delay_s` (s, 0-2, Guess 0.6) after the
   latest drop, then falls at `combat.hud.trail.rate` (fraction/s, 0.1-5, Guess 0.6) to health; a rise (healing) moves
   `trail` with health at once. Kept per entity while it is the focus or the boss.
   **Taken** (2026-12-24, owner: a player must know when a blow hit): a landed blow of the player that took health lights
   exactly the part it took, `taken: Option<Taken { from, to, light }>`, at its tick: `combat.hud.taken.hold_s` (s, 0-2,
   Guess 0.45), then a fade into the trail over `.fade_s` (s, 0-1, Guess 0.15). The trail waits for the longer of its own
   delay and the light. Without a lock the struck one has the bar while it is lit, though the swing was aimed at another
   (both struck: the one aimed at); a bar that was not up takes the health before from `HitLanded.damage`. Nothing is lit
   by a miss, a blow that took nothing, one a guard held (what came through moves bar and trail; a guard is not a hit), or a
   loss without a blow of the player. Switch `combat.hud.taken.enabled`, on. The aim may still bring the bar up (1b).
4. **Boss**: a fighter with `BossBar { name, engaged }` (component, content-set; C31 `Encounter` will set `engaged`
   from its trigger and reset) and `engaged` and alive. The nearest engaged one to the player wins. The boss never also
   shows as the target bar (one readout per enemy).
5. **Poise**: `Some(1 - cur / max)` when the setting is on and the fighter has a pool (`Vitals.poise`), else `None`; a
   broken pool reads 1 until it refills (`FightState::poise_broken(now)`, `now` = the `ActionTick` resource).
6. **Enemy bars off** (setting): `target` and `boss` are always `None`.

### Settings (data, the C28c pattern)

Two `ui.setting` rows on the Gameplay page, group `hud`, owner `sf` (`sf_combat_bevy::settings::records`):
`sf.combat_hud_enemy_bars` (bool, default on), `sf.combat_hud_poise` (bool, default off: the stance meter is the
option the review row asks for). Read into a `CombatHudSettings` resource by the same bridge as the difficulty.

### Nodes (`sf_combat_bevy::bars` plugin)

- Target bar: one node tree (track, trail fill, health fill, optional poise strip) placed above the focus's
  `Lockable::aim_height` + `combat.hud.target.above_m` (m, 0-2, Guess 0.6) through the player camera, as the marker
  (`project_marker`); hidden behind the camera or off screen. Constant pixel size, the same in third and first person.
- Boss bar: name text (`BossBar.name`, already localized by the content, as `HudBar.label`) over a wide bar at the
  bottom centre (`UiTargetCamera` = the player camera).
- Order: the view-model system runs in `PostUpdate` before the node system, which runs where the marker does (after
  transform propagation and the camera update, before the UI layout).
- The lit part: a node `taken` over both fills, standing out of the bar by `EnemyBarStyle::taken_out` (2 px), named
  `#sf-enemy-<target|boss>-taken` for themes; its colour is the poise strip's pale white until a theme has one.
- Look: `EnemyBarStyle` (colours, sizes in logical px: layout consts, not tunables), copying the HUD bar colours when
  the host tags a template node, as `LockMarkerTemplate`.

## Interfaces

`sf_combat_bevy::bars`: `EnemyBars`, `TargetBar`, `BossBar` (component `BossBar { name, engaged }` and view struct
`BossBarView`), `CombatHudSettings`, `EnemyBarsPlugin`, `EnemyBarStyle`; pure `trail_step(trail, health, since_drop,
dt, &TrailTuning) -> f32` and `focus_alpha(since_hit, &TargetTuning) -> Option<f32>`.

## Tests

Exact (headless app, fixed `dt`):
- Lock on a fighter at 60/100: `target.health` = 0.6, `alpha` = 1. Unlock: no target (no hit yet).
- First person (no lock): a swing whose `SwingState.aim` is the fighter shows it at `alpha` 1 while the swing runs, a
  miss included; held and faded as a hit after the swing ends. Lock + soft aim on another fighter: the lock wins.
- Two `HitLanded` in one frame (two fixed ticks): the later defender is the focus (messages, not `CombatData.events`).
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

`level-sparring` (the dummy is a hostile, `Lockable` `Combatant` that refills at 0, `mw_player_bevy/src/dummy.rs:11-13`):
a key marks the dummy as a boss (engaged on / off), a key toggles the poise meter, the view key, one key line, a
confirmation of each press. The lab already binds K N L U M J I; the new keys avoid those and the game's bindings
(BG-94). Questions, in third and first person: does the bar over the dummy show how much each hit took (trail)? Does it
go away a few seconds after you stop hitting it (unlocked in third person; first person has no lock)? Does the boss bar
read at a glance at the bottom? With the poise meter on, can you tell a break is close? Reachability: a headless test
spawns the `level-sparring` arm and proves the dummy is a `Combatant` the player can lock and hit (the `EnemyBars`
target is set).

## Review (C30-R, 2026-12-01)

Checked against the code and the sources: first person has no hard lock (`BreakReason::View`), so focus gained the
soft-aim swing target (rule 1b) for view parity and the OpenMW "attack in reach, miss included" rule (`npc.cpp:604-606`
sets the enemy before the hit roll); hits come from the `HitLanded` message (entities), not `CombatData.events` (last
tick only); `poise_broken` takes the `ActionTick`; the presentation rule is CONTRIBUTING's, not combat.md's; unsourced
Elden Ring / Sekiro boss-bar cells became "not on the page" / U; `BossBarView` named apart from the `BossBar` component.

## Build plan

- **C30a** view-model: `bars.rs` resource + rules 1-6 + pure helpers + tunables `combat.hud.*` + the two settings rows and
  bridge. Tests: all above but the nodes.
- **C30b** nodes + `level-sparring` keys + CB-18 registered (reachability test). Test: node visibility follows
  `EnemyBars` (hidden with none, shown with alpha), sanity only for the look.

## As built (C30a, 2026-12-01)

`sf_combat_bevy/src/bars.rs`: `EnemyBarsPlugin`, `update_enemy_bars` (PostUpdate) with rules 1-6 as designed; the clock
is `ActionTick` (a pause doesn't fade a bar; exact per tick); the local player is the `PlayerControls` combatant with the
lowest id. The `combat.hud.target.*` / `combat.hud.trail.*` tunables and the pure `focus_alpha` / `trail_step` live in
`sf_combat::hud` (beside `combat.feel.*`; no new dependency), re-exported by `bars`. Settings rows in
`settings::records` (group `hud`), `hud_from_settings` before the view-model. Not yet in the game: C30b adds the plugin
with the nodes. Tests: `tests_bars.rs` (all "Tests" but nodes), `tests_settings.rs` (rows, same-frame change).

## As built (C30b, 2026-12-01)

`sf_combat_bevy/src/bar_nodes.rs` (added by `EnemyBarsPlugin`): one hidden root per bar (`EnemyBarNode`: track, trail and
health fills, poise strip, boss name `Text`), drawn from `EnemyBars` in `PostUpdate` after the view-model, before the UI
layout; the target bar is projected above the aim point + `combat.hud.target.above_m` through the first active
`PlayerCamera` (`project_marker`), its colours carry the fade. `EnemyBarStyle` (logical px, colours) is set by the host;
the HUD-template copy is not built (the HUD bars' fill colours are themed widgets with no node to copy). Game:
`mw_player_bevy::combat` adds the plugin; `dummy::DummyBoss` marks sparring dummies as an engaged `BossBar`; lab keys
V (boss) and Z (poise meter). Owner check CB-18.
