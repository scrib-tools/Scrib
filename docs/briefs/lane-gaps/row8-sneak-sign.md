# Row 8: a sign that says if the sneaking player is seen (LW12)
**Goal.** While sneaking, one small eye on the HUD: hidden, noticed, seen. Read in code, nothing run; guesses marked (G).
Already decided by the owner (2026-11-25, `DECISIONS.md:1956`): one Skyrim-style eye, **no markers per person**.

## State (23 December)
**Slice 1 is built and tested headless, not wired into the game:** `Exposure` and `AwarenessBand::exposure()` (in `sf_ai`, since
`mw_player_bevy` does not know `sf_crime`), `StealthEyePlugin` with `StealthEyeView` (`sf_ui_screens/src/stealth_eye.rs`, not in `HudView`: the level
changes every frame), theme rules. It stands ABOVE the crosshair, since the prompt and the bow's ring are below and around it
(decided by the agents, owner to confirm). **Next:** slice 2: add the plugin in `mw_player_bevy/src/hud.rs` `add`, its `TUNABLES` to the `CATALOG`, the
switch `ui.stealth.enabled` (off), the shared observer rule and `stealth_eye.rs`; then slice 3 (scene, option row, spec and wiki).

## Now
- **Meters exist.** Each observer holds an `AwarenessMeter` (level 0-1, band `Unaware, Curious, Suspicious, Searching, Alerted`,
  `sf_ai/src/perception.rs:54`), fed by real sight, light and hearing. The concealment formula is the stealth seam
  (`sf_crime/src/stealth.rs`, asked by `sf_ai_bevy/src/detection.rs`).
- **The sum exists, unused:** `player_detection(meters, player) -> PlayerDetection { level, band }` (`perception.rs:936`): the max over
  observers. A search finds no caller outside its crate; `sf_ai_bevy/src/sight.rs:4` only mentions it.
- **`StealthView` and the eye exist only in specs:** `crime.md:466` (Unaware = Hidden; Curious, Suspicious, Searching = Caution;
  Alerted = Detected), `ai.md:472` (allies do not count; presentation smooths, never feeds back), row LW12 in `docs/roadmaps/crime.md:130`.
- **The rule that counts observers exists**: `mw_player_bevy/src/sneak_use.rs`: player sneaks and does not swim; observers are living, not
  `Dormant`, not siding with the player (`screen_edges.rs:72` `sides_with_host`); `observer_notice` (`:88`) gives noticed or avoided.
- **HUD:** S = `sf_ui_screens/src/hud.rs` (`HudScreen`, model with `crosshair`), filled by `drive_hud` (`mw_player_bevy/src/hud.rs:160`).

## The trap
An **unconcerned** observer's meter never rises (`ai.awareness.unconcerned_cap`; `sneak_use.rs` header). A shopkeeper looking
straight at the player stays `Unaware`, so `PlayerDetection.band` alone would show "hidden" **in plain view**. Morrowind's icon would
not. So: an unconcerned observer with sight contact inside `skill_use.sneak_contact_s` counts as **seen**, as `observer_notice` already
rules for the Sneak skill. The eye and the skill must share that function: never "hidden" while no skill is earned for it.

## Shipped games
- **OpenMW `4e718b5`** (opened this run), `mwmechanics/actors.cpp:1948-2018` `updateSneaking`: icon shown **only while sneaking and not
  detected**; one aware observer in range and line of sight is enough; re-decided every `fSneakUseDelay`. Two states, no level.
- Skyrim (one graded eye): from our spec's comparison (`crime.md:546`), not opened this run. Per-enemy arcs (other stealth
  games) are ruled out by the owner.

## Change
**Engine**
1. `sf_crime/src/stealth.rs`: `Exposure { Hidden, Caution, Detected }` and `exposure_of(band)` (the table above), Bevy-free. The
   `sneaking` flag stays with the caller.
2. S `hud.rs`: `HudModel.stealth: Option<StealthEye { exposure, level }>`; `None` = no node shown. One part `sf-hud-stealth`, classes
   `hidden | caution | detected`: an eye shut, half open, open, from a few UI nodes or a picture named by the theme. `level` drives the lid
   between the steps, eased by `ui.stealth.ease_s`. No words. **Shape as well as colour**, so it reads for colour-blind players.
   Colours, size, place: `ui.theme` tokens, fallbacks as the crosshair. Place: just under the crosshair (decided by the agents,
   owner to confirm). It must not cover the use prompt or lane-combat's bow ring.
3. Flicker: going up shows at once; going down waits `ui.stealth.hold_s` (0.5, Guess). The band already has hysteresis.

**Morrowind** (`mw_player_bevy`)
4. Lift the observer loop of `sneak_uses` into one function used by both: it returns the skill's notice **and** the max exposure. New
   `stealth_eye.rs`: runs only while sneaking, after perception (`AiPerceptionSystems`), writes a `StealthEyeState` resource; `drive_hud`
   copies it.
   - Meters: max band over counted observers, `player_detection` over the same filter.
   - Contact by an unconcerned observer: `Detected`.
   - Dead, dormant or siding: out. Nobody near: `Hidden`.
   - **Range:** the skill stops at `fSneakUseDist`, a meter can rise farther (G). For the eye, take a concerned observer's band at
     **any** distance, and contact by unconcerned ones only inside that distance.
5. Option row "Sneak eye" (settings record + Fluent), on by default. Switch `ui.stealth.enabled`: on in the test scene, off in the game
   until the owner passed it (CONTRIBUTING).
Tunables declared, in `CATALOG`, registered by the owning plugin.

**Several observers.** One value = the worst. A guard searching and a blind beggar: caution. One Alerted: detected, whatever the rest. The
one who knew dies or falls asleep: it drops after the hold time. Never average, never the nearest (spec: "Departs", nearest observer).

## Files
`sf_crime/src/stealth.rs`, `sf_ui_screens/src/{hud,widgets,tests}.rs`, `mw_player_bevy/src/{stealth_eye,sneak_use,hud,lib}.rs`, `CATALOG` in
`mw_devtools_bevy/src/perf/tunables.rs`, the theme file and Fluent. Docs: `ui-and-menus.md`, `nav-and-ai.md`, `crime.md` "Prompt and HUD".

## Tests (made-up people, headless)
- `sf_crime`: `each_band_has_its_exposure`.
- `sf_ui_screens`: `no_eye_unless_sneaking`, `the_eye_has_a_class_per_state`, `going_down_waits_going_up_does_not`,
  `a_theme_token_recolours_the_eye`, `a_changed_hold_time_changes_the_wait`.
- `mw_player_bevy`: `alone_the_eye_is_shut`, `a_passer_by_in_plain_view_is_seen_though_its_meter_is_low`, `the_worst_observer_wins`,
  `a_dead_observer_no_longer_counts`, `a_follower_never_opens_the_eye`, `standing_up_hides_the_eye`,
  `the_eye_is_never_shut_when_the_skill_says_noticed` (shared rule), `swimming_shows_no_eye`.

## Slices
1. `Exposure` + the HUD part + tests (engine). 2. Shared observer rule + `stealth_eye.rs` + tests. 3. Test scene `level-sneak-eye` (I found no
sneak or sight level in `base/levels` by name): three made-up people, one facing away, one passer-by, one guard, a wall and a dark corner;
its line in `visual-checks`, option row.

## Risks
- `sneak_uses` runs in `FixedUpdate` and stops when not sneaking: keep its timer exact (its tests must stay green) when lifting the loop.
- Cost: one pass over near actors, only while sneaking. Not measured.
- Co-op: per player key, host-side; only the small state is drawn.
- Classic wants Morrowind's icon only: leave it as a theme and preset choice, do not build it now.
- **Merge:** lane-combat (18 commits ahead) adds its bow ring in S `hud.rs`, `widgets.rs`, `lib.rs`: add the eye as its own function and node.
  No lane has a sneak eye (names and diffs searched).

## Try
The scene: crouch behind the first person (shut); walk into the guard's view (half open, then open); step behind the wall and wait (closes in
steps); stand up (gone).
