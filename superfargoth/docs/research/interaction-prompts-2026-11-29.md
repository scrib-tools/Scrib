# Contextual interaction prompts: how games present several actions on one object (2026-11-29)

Owner question (2026-11-29): how do modern games filter and present the actions on an object, so the right one is easy
to reach on mouse/keyboard and gamepad? Trigger case: a lit candle you can carry. `E` is "Take", so "Snuff" is never
offered. Behaviour only; no decompiled code or ripped data (reference policy). Tags: **[W]** = from a web source below,
**[M]** = from memory, not verified this session (the web search returned thin material for several games; do not
treat [M] rows as measured). Companion note: `docs/research/gameplay-2026-11-25/gta6.md` (prompt misfires).

## 1. Per game

| Game | What the prompt looks like | Input | How verbs are chosen | Hold / tap | Praised / criticised |
|---|---|---|---|---|---|
| **Cyberpunk 2077** | Icon in world over the object; prompt text near the crosshair when the crosshair is close to the icon; the Native Interactions Framework docs show icon visibility and prompt visibility are separate rules [W 1]. Several choices stack as a short list [M]. | One interact key on PC (hard-wired `F`, rebindable only via an XML file [W 2]); face buttons pick among choices on pad (Game8 lists Square/Triangle/X/O for choosing an action) [W 3]. Mouse wheel iterates option lists in some selectors [W 4]. | Context: object state, crosshair proximity, and a scripted choice list [W 1]; the frame decides what is shown, the player picks by key. | Many pickups and "use" are tap; holds are used for heavier acts (scan, phone) [W 5]. Interact shares a key with reload on PC [W 5]. | Praised: choices visible at once, in-world icons. Criticised: key hard-wired for years [W 2]; crosshair-proximity gating makes small things hard to hit [M]. |
| **Star Citizen** | Hold `F`: "Interaction Mode". A cursor appears, interaction points highlight, left click confirms, release returns to normal play; movement drops to walk speed [W 6]. "Inner Thought" is a wheel of actions around a point (e.g. at a ship entry), chosen with the cursor or mouse wheel [W 7]. | Hold F + mouse; a Game Options toggle changes the key between press-once and hold [W 8]. Binding of the Inner Thought wheel has moved between patches (3.23 PTU moved it to Left Alt + F) [W 9]. | Everything the object offers is shown at once on points; the player aims at one. No ranking; the cost is a mode switch. | Hold = enter mode; tap = nothing special. | Praised: no hidden verbs, a stack of 6+ verbs reads fine. Criticised: slow, a mode for a single door [M]; the wheel is mouse-centric (gamepad is a weak spot) [M]. |
| **Red Dead Redemption 2** | Prompt in the lower right of the target or at the crosshair: key glyph + verb, with the secondary verb(s) stacked above it. Shops, saloons, lawmen and random encounters all use proximity-gated prompts [W 10]. | Pad: one button for the primary (hold-to-act in many cases: the Polycount thread notes hold inputs replaced confirm pop-ups) [W 11]; a second button for the alternative (e.g. loot vs. pick up vs. skin) [M]. "Tap Assist" turns taps into holds and back as an accessibility setting [W 12]. | Distance and angle change which prompt wins; players report a different prompt when angle or distance shifts [W 10]. Aim (L2) is the "social" mode: hold aim to focus a character, then greet / antagonise get their own buttons [M, partly W 13]. | Tap = fast primary; hold = longer variant ("loot all", carry) [M]. | Praised: weight and diegesis. Criticised: slow animations on every pickup; wrong target when two things overlap [M]. |
| **Kingdom Come: Deliverance 2** | Bottom-right corner icon shows "a few options to choose from" [W 14]. Hold prompts for eating, haggling (hold `X` opens the haggling screen) [W 14]. | PC key per option (the icon lists them), pad face buttons; persuasion types shown as icons [W 14]. | Context plus skills; options appear only when valid (steal, pickpocket, lockpick need conditions). | Hold = commit to a longer or riskier act. | Players report accidental actions when two objects overlap [M]. |
| **Starfield** | Bottom-centre glyph + name; pick-up/steal and "hold to move" variants. | `E` tap = activate/use, `E` hold = pick up and move an item (Hold E on PC, Hold A on Xbox) [W 15]. | One primary, hold for the alternative. | The same key means tap and hold in different places; players complain they stand up from the pilot seat when they wanted to hail, and a mod makes steal require hold to prevent accidents [W 15]. | **The cautionary tale: inconsistent tap/hold semantics and an unprotected steal** [W 15]. |
| **Skyrim** (+ mods) | Centre prompt: `[E] Take` / `Activate` + object name. One activate verb per object; others reach through menus (container) or perks. Locked/empty states have little visual signal. | `E` / pad `A`. | One verb by record class; scripts replace it. | Tap only (hold of `E` is a pickup "grab and move" for physics objects) [M]. | Heavily modded: Simple Activate SKSE adds state icons (locked, empty) and hides the key [W 16]; ImmersiveActivate decluttering; More Immersive Activations rewrites labels per context ("Forge" not "Activate") [W 16]; "Use or Take" style mods exist because one verb is too few for books and similar items [W 16]. Proof that the single-verb model has a long-term demand for a second verb. |
| **Baldur's Gate 3** (pad) | Controller mode carries commands in radial wheels: RB opens a command menu of four wheels [W 17]; the user can set their own wheel layout. | Pad: radials; cursor mode on a stick. | Player sets layout; the wheel adapts to the situation. | Hold-to-open, release-to-pick. | Praised: works on pad, no action bar. Criticised: the radial is "cumbersome", disarm/rearm rewrites the layout so muscle memory breaks, stutter when opened, "manual setup is a pain" [W 17]. Lesson: radials only help when slots are stable. |
| **The Last of Us Part II** | Single verb prompt near the object (`Press ... to pick up`). | Pad. | One verb per object by design. | **Accessibility is the model:** every button hold can become a toggle, and every rapid press a hold, as separate per-action options (listen mode, sprint, aim, melee combos, repeated-press prompts) [W 18]. | Praised industry-wide for this; the per-action choice, not a global one. |
| **Death Stranding** | Prompt appears on approach; carrying changes what is offered (cargo vs. pick up). | Pad: prompts on face buttons; L2/R2 hold carry cargo. | By state: carrying, vehicle, structure. | Hold to confirm/carry [M]. | Criticised for prompt clutter; praised for state-based filtering [M]. |
| **Elden Ring** | Prompt text near the centre-bottom: `A Use` with the item name; chest opens, ladders, fog gates all use one context button. | One context button (`E` / `A` on pad) shared with other actions (the same button serves pickup, ladder, door) [M]. | Strict proximity and facing; the nearest valid wins; the pad `A` button doubles as the "interact" and "gesture" buttons. | Tap only; no hold except for specific confirm UI. | Criticised for the pickup/other-action collision: you pick up an item when you wanted to talk or flip a lever [M]. |
| **Hitman (WoA)** | A small white outlined square near an interactable that morphs into a button prompt naming the action when you are closer [W 19]. | Pad / KB: one key for press-or-hold per verb: "hold when prompted" for pick-up and use-item [W 19]. IOI had to fix a PC conflict where redecorate and nearby-item prompts shared a key (softlock) by remapping to `Q` [W 19]; on pad, Instinct (hold) and Reload (press) share a button, with a setting to invert which needs a hold [W 19]. | Many verbs per object (disguise, poison, pick up, hide a body); the nearest in front wins, with several keys per target [M]. | Hold for risky or slow acts; tap for the basic. | A critic: players "hunt for prompts" rather than act by instinct [W 19]. |
| **Morrowind / OpenMW** | Crosshair tooltip with the object name and value; one `Activate` verb per object: take, open, talk, sit does not exist. Alt-activate (`Alt + activate`) on a container does a different thing (take all?) in later builds [M]. | `Space` (activate) | By record class. One verb. | Tap. | The opposite pole: the verbs a candle could have are all reached by other means (drop, use item, spell) [M]. |

## 2. Patterns that recur

1. **One primary verb, chosen automatically; the rest one gesture away.** The prompt on screen shows the single "best"
   verb with its key. Everything else is reached by (a) a second key shown next to it (RDR2, Cyberpunk, KCD2, Hitman),
   (b) hold-to-reveal a list or a wheel (Star Citizen's Interaction Mode, BG3's radial), or (c) a modifier. Nobody ships
   "tap and the game decides" without a second route for the other verbs. **Skyrim's single verb is the standard that
   modders keep trying to escape** [W 16].
2. **Tap = the primary, hold = the variant or the commit.** Hold is used (a) for a heavier or riskier version of the same
   act (pick up vs. steal; carry vs. take; RDR2's loot), (b) to confirm something that would be a pop-up (RDR2 [W 11],
   KCD2 [W 14]), (c) to open a list (Star Citizen). Double-tap is rare and mostly avoided for interaction (TLOU2 treats
   rapid press as the thing to convert into hold [W 18]).
3. **Filter by what is valid, then rank.** Verbs that cannot succeed are hidden or greyed (a locked chest hides `Open`
   and shows `Unlock`), by: object state, distance, facing and the player's inventory/skills (lockpick, key), and combat
   (no looting while in combat; a drawn weapon changes the verbs). Prompts that show a refused verb confuse players.
4. **Consistency beats variety (Starfield).** If `E` taps in one place and holds in another, players misfire. Hold must
   mean the same family of things everywhere ("the longer or other form of this act"), and a destructive or illegal verb
   (steal, break) should never be on the cheapest input [W 15].
5. **Stable target.** The prompt must not flicker as the player turns; RDR2/GTA-style target changes come from distance
   and angle [W 10]. We already have a stabiliser (`interact.focus.switch_margin`).
6. **Few verbs per object.** In practice shipped prompts show 1 primary + 1-2 alternatives (3 keys on the pad at most);
   wheels/lists carry 4-8 (Star Citizen, BG3). Past about 5, a list with scroll is used, not a wheel. A shared guideline:
   each hand manages about one primary action, one state change and one contextual action [W 20]. For a candle:
   take / snuff-light / (use) is three, which fits.
7. **Gamepad is the harder case.** No cursor, few buttons: so prompts show key glyphs for the direct face buttons, and
   everything else goes to a hold-list navigated with the d-pad/stick (RDR2, BG3). Radials need stable slot positions
   to build muscle memory; BG3's re-layout complaint shows the cost [W 17].
8. **Accessibility.** Every hold must have a toggle or "press instead" setting, per action (TLOU2 [W 18]; RDR2 Tap
   Assist [W 12]; Star Citizen's hold/toggle for its mode [W 8]); all binds remappable (Cyberpunk's hard-wired `F` was a
   long complaint [W 2]); hold time adjustable; prompts with large text (Starfield's small text criticism [W 21]); and
   never use hold as the only route to a verb. A hold-to-confirm ring that fills while held, with a clear cancel by
   release, is the visible form.
9. **Show the state as an icon, not only a word.** Skyrim modders add locked/empty icons [W 16]; Cyberpunk shows an icon
   in the world and the text only when the crosshair is near [W 1]; Hitman shows a small square first [W 19]. A
   two-stage prompt (icon at range, full text close) is the shared pattern and keeps clutter down.

## 3. Reuse check (rule 0): Bevy 0.20 and crates

- **Bevy's own input.** `ButtonInput<KeyCode>`, `Gamepad` components and `GamepadButton` give press/release and raw
  events; there is no tap/hold/chord layer, no remap layer, no action concept in the engine. Bevy 0.20 UI (`bevy_ui`,
  `Node`, `ImageNode`, text) can draw the prompt widget and a hold ring (UI material or a radial-fill shader);
  `bevy_ui_widgets` (headless widgets) covers lists and buttons if we want focus navigation [M; see the `bevy` skill and
  wiki `bevy/` before relying on it].
- **bevy_enhanced_input**: the README compatibility table maps Bevy 0.20 to crate **0.27** (0.19 to 0.26, 0.18 to
  0.21-0.25) [W 22]; licence MIT OR Apache-2.0 [W 22]; observer-based actions with *conditions* (Press, Hold, Tap, Chord
  and others, from its docs [M, verify at docs.rs]), contexts that can be swapped at runtime (an "on foot" vs "in menu"
  context), and mocking inputs. Actively tracking Bevy releases (versions 0.24 to 0.27 in under a year [W 22]). It is the
  closest fit for hold/tap conditions and runtime rebinding.
- **leafwing-input-manager**: Bevy 0.20 maps to **0.22** [W 23]; chords and clash strategies documented; no hold or tap
  condition mentioned in the README (timing comes from `ButtonData` durations [M]); licence not stated on the page (MIT or
  Apache-2.0 historically [M, verify]). Also tracks every Bevy release [W 23].
- **Our own.** We already have the verb ranker, focus stabiliser and `list_open` hold-timer in `sf_interaction` (Bevy-free,
  tested). What is missing is a binding layer for tap/hold/rebinding and the widgets. Recommendation: let one of the two
  crates own the *raw* gestures (tap, hold with duration, double-tap, remap, gamepad glyph lookup), and keep verb
  selection ours (it depends on claims and state, which no input crate knows). The owner's rule "reuse before building"
  and "game logic in Bevy-free crates" fit: the input crate sits in a thin `*_bevy` shell crate, the core only receives
  an `InteractGesture { Tap, HoldStart, HoldComplete, Cancel, Next, Prev }`. Check that a candidate does not drag a second
  Bevy feature set (build-perf rule) before adopting; a `cargo tree` check, no build, is enough to start.
- **Prompt glyphs.** Several crates draw gamepad/keyboard glyphs (Kenney input prompts as assets; `bevy_input_prompts`-like
  crates are small and unmaintained, unverified here [M]); we need only an icon table keyed by device.

## 4. What it means for our system

### Where we are (read lean)
- Spec `superfargoth/docs/specs/interaction.md` (Point index and focus, line ~212): `rank_verbs` returns slot and
  slotless verbs whose claim would not be refused, sorted by `VerbDef.priority`, then def order. **Focus shows the first;
  holding interact for `interact.focus.hold_s` (0.35 s Guess, "RDR2-style hold prompt") lists the rest.** Focus is stable
  (switch margin + dwell, frozen while held). The prompt never offers a refused use (`offered_verbs` = validation).
- Built: core `FocusStabilizer::list_open` and shell `FocusState::list_open()` exist and are tested (`tests_queries.rs`,
  `tests_focus.rs`). **No game code reads `list_open` yet** (`grep list_open` only finds the framework and its tests):
  the game prompt shows the first verb and nothing lists the rest, so the hold-list is a spec, not a feature.
- Adapter (`interaction-adapter.md`, "Activation per record class", "Bashing"): carryable `LIGH` has verbs "take;
  snuff / relight" (Vanilla column) with `Take` winning; `bash` sits at `BASH_PRIORITY = POSE_VERB_PRIORITY - 1` "last on
  the hold list"; Morrowind has one activate; wiki says "a carryable keeps 'Take'".
- So today: one prompt, one verb, a list that nobody draws. That is exactly the candle problem.

### Gaps against the standard
1. **The second route does not exist in the game.** Standard pattern 1 (one visible primary + a reachable alternative).
2. **No second-verb hint on the prompt.** RDR2/KCD2/Cyberpunk show the alternative on the prompt itself; ours hides it
   until a 0.35 s hold, which no player will discover (nothing says "hold for more").
3. **Hold semantic is "show a list", not "do a heavier variant".** Fine for rare verbs, awkward for the common pair
   (take / snuff) where a direct second key is quicker.
4. **Priority is a single number per verb**, used for ranking only. Industry also filters by context (combat, stealth,
   drawn weapon, ownership: stealing is `Take` of an owned item and should not be the cheapest input, pattern 4).
5. **No hold-to-confirm ring**, no toggle/"press instead of hold" setting, no remapping layer for the interact family,
   no gamepad path for the list (stick/d-pad scroll, glyph set).
6. **No sign of state on the prompt** (lit/unlit, locked, owned) apart from the verb word.

### Recommended direction (not a spec)
**Model: primary + secondary + list.** Every focus shows up to two direct verbs, and the list covers the rest.
- **Primary (Interact, tap):** the top-ranked verb, as today. For the lit candle: `E Take`.
- **Secondary (second key, tap), shown on the same prompt:** the next-ranked verb whose class is "alternative to the
  primary": `Q Snuff` (candle lit) / `Q Light` (unlit). On pad, the second face button or `X`/`Y`. Shown only when a second
  valid verb exists. For a plain item, only the primary line appears (no clutter).
- **Hold primary:** opens the full verb list (the existing `list_open`, same 0.35 s but now with a visible ring and a
  hint glyph), scroll with wheel / `W-S` / d-pad, confirm with the primary key or `A`, release-on-select as an option.
  This is where `use`, `bash`, `steal`, `carry` live. An object with 3 verbs or fewer needs no list at all: all three
  are tap keys.
- **Hold as the "commit" for costly verbs, not as a different verb family:** `Steal` (owned item), `Break`, `Bash`,
  `Pick lock` need a hold ring (pattern 2, KCD2/RDR2), so a stray tap never commits a crime (the Starfield lesson [W 15]).
- **Filters before ranking** (pattern 3): state tags (`Lit`, `Locked`, `Owned`), distance and facing (already from
  focus), inventory (key, lockpick), combat/weapon-drawn (hide social and pickup verbs, show `Bash`), then priority.
  Hidden, not greyed, unless a refusal reason helps ("Locked" shown as the state icon, not a verb).
- **Verb cap and slot stability:** at most 2 tap verbs on the prompt and 6 in the list; **verbs keep a fixed slot order
  by class** (take, light/snuff, use, carry, bash, steal) so the list is muscle memory (the BG3 lesson [W 17]); the
  priority order stays for the default choice, not for the list's order.
- **Input rules:** all interaction inputs remappable and in the accessibility group: hold time (`interact.focus.hold_s`
  becomes a player-scope setting, range already 0.1 - 1.5), "hold or toggle", "press-instead-of-hold", per action as in
  TLOU2 [W 18]; the hold ring cancels on release; gamepad and keyboard share one gesture set (`Tap`, `Hold`, `Next`,
  `Prev`, `Cancel`).
- **UI pieces needed:** (1) prompt widget: key glyph + verb word + object name + state icon, two-stage (icon at range,
  text near; Cyberpunk/Hitman pattern 9), with the secondary line below; (2) hold ring widget (radial fill on the key
  glyph); (3) verb list widget (vertical, 3-6 rows, selection highlight, the chosen row's key; works on mouse wheel, stick
  and d-pad); (4) glyph table for kb/m and pad; (5) a refusal toast ("Locked", "Your hands are full").
  No radial wheel for the list: the standard for 3-6 verbs is a list, and wheels need stable slots and a cursor (Star
  Citizen mode is mouse-first; BG3's radials are the pad's weakest point [W 17]).
- **Ownership:** raw gestures from an input crate (`bevy_enhanced_input` 0.27 is the stronger candidate for hold/tap and
  runtime contexts; verify its licence and features at docs.rs and that it adds no second Bevy feature set), verb choice
  stays in `sf_interaction`, widgets in the game UI crate. Adapter data: each `VerbDef` gets a `slot` (fixed order) and a
  `risk` flag (needs hold) next to `priority`.
- **Star Citizen's Interaction Mode** (hold F, free cursor) is a good fit for crowded places (a workbench with ten
  uses), a possible later "deep" mode on top of the list; not needed for the candle.
- **Morrowind classic seam:** the Classic preset shows one verb and no second key (OpenMW's one `Activate`), so the
  second key and the list are the modern-first layer behind the existing seam.

### Open questions for the owner (player terms)
1. Should a second key be shown on the prompt itself (take on `E`, snuff on `Q`), or should everything beyond Take live
   in a hold-list only?
2. Is stealing an owned item a tap, a hold, or a third separate key? (Starfield showed that tap invites accidents.)
3. On gamepad, is the second verb a face button (fast, but the pad has few) or always through the hold-list?
4. Should the held list stay open while the key is held and select on release (fast), or open and wait for a confirm
   press (safer, slower)?
5. How many verbs on one object do you want ever on screen at once (2 on the prompt, up to 6 in the list), and may
   some verbs be hidden unless a mode is on (like Star Citizen's Interaction Mode)?
6. Should the hold time and the hold-or-toggle choice be a settings entry for each action, as in TLOU2?
7. Should combat hide the take/use verbs and show only combat ones (bash, shove), or keep everything?

## Sources
Web material was thin for several games; rows marked [M] in section 1 need a verification pass (videos, GDC Vault).
- [1] https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/native-interactions-framework/interaction-settings
- [2] https://www.gog.com/forum/cyberpunk_2077/interact_key_hardlocked_to_f/post4
- [3] https://game8.co/games/Cyberpunk-2077/archives/393158
- [4] https://nexusmods.com/cyberpunk2077/mods/3060
- [5] https://www.gamepressure.com/cyberpunk-2077/controls/z7c794
- [6] https://starcitizen.tools/Guide:Controls (Interaction Mode text)
- [7] https://api.star-citizen.wiki/comm-links/16349 (Alpha 3.0.0, inner thought prompts)
- [8] https://starcitizen.tools/Game_Options
- [9] https://robertsspaceindustries.com/spectrum/community/SC/forum/4/thread/3-23-ptu-keybind-change-summary
- [10] https://geekchamp.com/?p=682745 (low authority)
- [11] https://polycount.com/discussion/226812/press-and-hold-input-in-aaa-games-anything-to-do-with-performance
- [12] https://support.rockstargames.com/articles/iHuafuI6D4LVge59s82oh/enabling-the-tap-assist-accessibility-settings-in-red-dead-redemption-2
- [13] https://www.primagames.com/games/red-dead-redemption-2/tips/red-dead-redemption-2-controls
- [14] https://deltiasgaming.com/?p=133669 ; https://primagames.com/tips/kingdom-come-deliverance-2-complete-controls-pc-controller
- [15] https://steamcommunity.com/app/1716740/discussions/0/4035850170396894842 ; https://shacknews.com/article/136877/starfield-pc-keybindings-controls
- [16] https://nexusmods.com/skyrimspecialedition/mods/56767 ; https://nexusmods.com/skyrimspecialedition/mods/97729 ; https://www.nexusmods.com/skyrimspecialedition/mods/26272
- [17] https://bootcamp.uxdesign.cc/bridging-the-gap-overhauling-console-experience-in-baldurs-gate-3-43ef3578791b ; https://www.rpgfan.com/feature/baldurs-gate-iii-on-console-is-good-enough/ ; Steam threads (anecdotal)
- [18] https://www.naughtydog.com/blog/THE_LAST_OF_US_PART_II_ACCESSIBILITY_FEATURES_DETAILED ; https://playstation.com/en-us/games/the-last-of-us-part-ii/accessibility/
- [19] https://www.superjumpmagazine.com/hitman-system-driven-design-and-patio-heaters/ ; https://ioi.dk/hitman/patch-notes/2023/hitman-woa-may-patch-notes ; https://ioi.dk/hitman/patch-notes/2022/october-patch-notes
- [20] https://gamedeveloper.com/design/designing-game-controls
- [21] https://gamesradar.com/starfield-is-taking-heat-from-accessibility-advocates-for-its-abysmally-small-ui-text
- [22] https://raw.githubusercontent.com/simgine/bevy_enhanced_input/master/README.md
- [23] https://raw.githubusercontent.com/Leafwing-Studios/leafwing-input-manager/main/README.md
