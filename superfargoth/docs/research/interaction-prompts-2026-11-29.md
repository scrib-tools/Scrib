# Contextual interaction prompts: several actions on one object (2026-11-29, sourced pass)

Question (owner 2026-11-29): how do modern games filter and present the actions on an object so the right one is
easy to reach on mouse/keyboard and gamepad? Trigger case: a lit candle you can carry; `E` is "Take", so "Snuff" is
never offered. This is the second pass. **Rule (owner 2026-11-29): every claim below comes from a page read in this
run; nothing from memory.** Where a claim rests on a search-result excerpt because the page itself blocked the fetch
(Nexus, Steam, Medium), it says "search excerpt". Claims that found no source were deleted. Behaviour only; no
decompiled code or ripped data (reference policy). Fetched 2026-11-29.

## 1. Per game

### Cyberpunk 2077
- **Keys.** PC bindings list: Primary Interaction `F`, Secondary Interaction `R`, and Previous/Next Item (Secondary)
  `Q` / `E` ([keybinds.io](https://www.keybinds.io/games/cyberpunk-2077), a fan-run keybind site, not official). So the game has a second interaction key
  next to the first.
- **Lists.** A CD Projekt forum thread (search excerpt) says `Q` and `E` scroll the selection in a multi-item
  container, so binding interact to `E` makes it scroll and then loot the wrong item
  ([forum](https://forums.cdprojektred.com/index.php?threads/looting-bug-loot-is-not-selecting-the-highlighted-option.11121445/)).
  Game8 (search excerpt) says to pick the action with Square, Triangle, X or O on PlayStation
  ([game8](https://game8.co/games/Cyberpunk-2077/archives/393158)).
- **Prompt vs icon.** The modding docs (search excerpt) say interactions control the world icon they show and when
  the prompt itself shows; icon visibility depends on crosshair proximity
  ([Red Modding wiki](https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/native-interactions-framework/interaction-settings)).
- **Holds.** An accessibility write-up lists the hold lengths: phone 0.5 s on `T`, leaving a car holds `F` for a full
  second, heavy attack 0.3 s or more, Upgrade/Disassemble hold-only in menus; aim, sprint and crouch can be switched
  from hold to toggle, but "how long you have to hold a key cannot be changed in the menus at all"
  ([Open Assistive Tech](https://www.openassistivetech.org/cyberpunk-2077-without-hands/)).
- Criticism: the interact key is hard-wired to `F` in the input files (GOG forum, search excerpt:
  [post](https://www.gog.com/forum/cyberpunk_2077/interact_key_hardlocked_to_f/post4)).

### Star Citizen (interaction mode, inner thought)
- Holding `F`: "a contextual cursor will appear in the centre of the screen", walking speed only, "Releasing [F] will
  always immediately return to natural gameplay"; near an interaction point an inner-thought prompt appears softly and
  goes away if you move off or lose line of sight; "the ellipse below the text indicates that secondary options are
  available", reached with the cursor or mouse wheel ([Alpha 3.0.0 notes](https://api.star-citizen.wiki/comm-links/16349)).
- Keybind page: Interaction Mode `F` / pad `Y`, "Tap quickly to perform first option"; Activate Inner Thought is the
  right mouse button; Game Options has a toggle that changes the interaction key "between press once and hold",
  default off ([starcitizen.tools Game_Options](https://starcitizen.tools/Game_Options)).

### Red Dead Redemption 2
- A controls table: weapon pickup is a tap (`L1`/`LB`/`Tab`) and holding the same button opens the weapon wheel, which
  is why players think the prompt is broken; looting a body is `Triangle`/`Y`; collectibles and searching furniture are
  holds (`Square`/`X`); the weapon prompt appears when close enough and names the weapon
  ([How To Video Game](https://howtovideogame.com/red-dead-redemption-2-pick-up-weapons-how/)).
- A Polycount thread notes hold inputs are used a lot in AAA games and guesses they replace a confirm pop-up
  (search excerpt: [thread](https://polycount.com/discussion/226812/press-and-hold-input-in-aaa-games-anything-to-do-with-performance)).
  Rockstar's support page documents a "Tap Assist" accessibility setting (search excerpt:
  [article](https://support.rockstargames.com/articles/iHuafuI6D4LVge59s82oh/enabling-the-tap-assist-accessibility-settings-in-red-dead-redemption-2)).

### Kingdom Come: Deliverance 2
- Pickpocketing: look at the NPC's pouch, "a Rob option will appear", and you "hold the Rob button (E on PC)"
  ([Beebom](https://beebom.com/how-to-pickpocket-in-kingdom-come-deliverance-2/)). A second guide (search excerpt)
  says the icon in the bottom right "gives you a few options to choose from" and haggling opens with a hold of `X`
  ([Deltia](https://deltiasgaming.com/kingdom-come-deliverance-2-how-to-use-the-user-interface/)).
- Player reports (search excerpts): a prompt appears but does nothing, and some objects cannot be used with certain
  weapons equipped ([Steam thread](https://steamcommunity.com/app/1771300/discussions/0/601895917151395092/?ctp=30)).
  Reviews say there is no dedicated accessibility menu ([TechRadar](https://www.techradar.com/gaming/kingdom-come-deliverance-2-review)).

### Death Stranding
- "Interaction - you often have to hold down the button." The options include **Minimum Button Hold Duration**,
  "the amount of time required to register a given action as holding the button instead of pressing it", default 1
  ([GamePressure](https://www.gamepressure.com/death-stranding/controls/z1cc8c)). The HUD menu lets players pick
  visual markers, command prompts or object icons, and a Button Press option replaces held quick-time events
  ([Can I Play That?](https://caniplaythat.com/2019/12/22/death-stranding-accessibility-review/)).

### Elden Ring
- One "Event Action" button for examine, open and pick up (`E` / Triangle / `Y`), separate from Use Item (`R` /
  Square / `X`); the same button, held, is also a modifier: with a direction it picks a pouch slot, with a weapon
  button it switches one- and two-handed grip ([Eldenpedia Controls](https://eldenring.wiki.gg/wiki/Controls)).

### Starfield (search excerpts)
- Pick up and move an item is Hold `E` / Hold `A` ([Shacknews](https://shacknews.com/article/136877/starfield-pc-keybindings-controls)).
- The StarUI HUD mod describes an "accidental steal protection" that blocks the take button when it would be a steal
  (one revision: hold to steal, a later one: only while sneaking), and a separate mod adds a steal confirmation
  prompt ([StarUI HUD](https://www.nexusmods.com/starfield/mods/3444), [Theft Confirmation](https://www.nexusmods.com/starfield/mods/5637)).
  Players on Steam complain that `E` taps in some places and holds in others
  ([thread](https://steamcommunity.com/app/1716740/discussions/0/4035850170396894842), excerpt only; the page
  blocked our fetch).

### Skyrim and its mods (search excerpts; Nexus blocks fetches)
- Dynamic Activation Key adds a modifier (Shift by default) so one activate button does a second thing, inspired by
  "Read or Take" (read a book vs take it); examples: open vs lock a door, use vs pick up
  ([DAK](https://www.nexusmods.com/skyrimspecialedition/mods/96273)). Do The Thing: hold activate one second or more
  to use or pick up without the inventory ([page](https://www.nexusmods.com/skyrimspecialedition/mods/37382)). A
  companion mod notes two mods that both bind Sneak + DAK on doors conflict
  ([Wintersun](https://www.nexusmods.com/skyrimspecialedition/mods/182806)). Simple Activate SKSE adds colours for
  locked and empty states ([page](https://nexusmods.com/skyrimspecialedition/mods/56767)); "No Loot During Combat"
  exists as a mod, so the base game allows it ([page](https://www.nexusmods.com/skyrimspecialedition/mods/173769?tab=posts)).

### Baldur's Gate 3 (pad; search excerpts, player complaints are anecdotal)
- Controller play replaces the action bar with several radial menus (RB opens a command menu of four wheels)
  ([RPG Fan](https://www.rpgfan.com/feature/baldurs-gate-iii-on-console-is-good-enough/),
  [UX Design Bootcamp](https://bootcamp.uxdesign.cc/bridging-the-gap-overhauling-console-experience-in-baldurs-gate-3-43ef3578791b)).
  Complaints: a re-arm changes the layout so muscle memory breaks, stutter on opening, manual setup is a pain
  ([Steam threads](https://steamcommunity.com/app/1086940/discussions/0/4289187252714137439)).

### The Last of Us Part II
- "Individual options to change every button hold into a toggle, and every rapid press into a hold", per action:
  Listen Mode, Sprinting, Crafting, Backpack Weapon Swap, Melee Combos, Aiming Mode; full remap including touch pad
  swipes; no hold-time setting is described ([Naughty Dog](https://www.naughtydog.com/blog/THE_LAST_OF_US_PART_II_ACCESSIBILITY_FEATURES_DETAILED)).

### Hitman (World of Assassination)
- A small white outlined square near an interactable becomes a button prompt that names the action up close; one
  object can support several interactions (a heater's valve can be loosened, then the heater shot)
  ([Superjump](https://www.superjumpmagazine.com/hitman-system-driven-design-and-patio-heaters/)).
- Patch notes: on PC the redecorate and nearby-item prompts used the same key and could softlock, so redecorate moved
  to `Q` ([IOI May 2023](https://ioi.dk/hitman/patch-notes/2023/hitman-woa-may-patch-notes)); on a pad Instinct (hold)
  and Reload (press) share a button, so an option inverts which one needs the hold
  ([IOI Oct 2022](https://ioi.dk/hitman/patch-notes/2022/october-patch-notes)).

### Morrowind / OpenMW
- Source read at `apps/openmw/mwclass/light.cpp` (GitLab master, behaviour only): activating a light does nothing if
  the inventory window is not allowed, fails if the light is not carryable, otherwise runs the default item
  activation (take); the file defines no alternative activation verb; "use" equips it into the left-carry slot
  ([file](https://gitlab.com/OpenMW/openmw/-/raw/master/apps/openmw/mwclass/light.cpp)). Docs list a tooltip delay
  setting and an NPC-ownership tooltip cue
  ([OpenMW docs 0.44](https://openmw.readthedocs.io/_/downloads/en/openmw-0.44.0/pdf/), search excerpt).

## 2. Patterns that recur (all from the sources above)

1. **A second route exists next to the first verb.** Cyberpunk binds a second interaction key; Star Citizen shows an
   ellipsis for secondary options and a quick tap runs the first; Skyrim players built DAK and Do The Thing to get one;
   Hitman objects carry several verbs.
2. **Hold is for the heavier or riskier variant, and it stays consistent.** KCD2 pickpocketing, Starfield steal
   protection, RDR2 collectibles; the complaints are about inconsistency (Starfield) and a hold that clashes with a tap
   on the same button (RDR2 weapon wheel vs pickup).
3. **Never put two prompts on one key.** Hitman's softlock fix; Cyberpunk `E` scrolling loot when bound to interact.
4. **State shown with the prompt.** Skyrim's locked/empty colours; Death Stranding's choice of markers vs icons;
   Cyberpunk's icon-at-range then prompt.
5. **Accessibility is per action and covers holds.** TLOU2, The Long Dark ("Accessible interactions" converts every
   press-and-hold into press-to-toggle: [GAG](https://gameaccessibilityguidelines.com/the-long-dark-accessible-interactions/)),
   Sea of Thieves ("Reduce Hold to Interact", "Toggle Radial Menus", "Sticky Radial Items":
   [GameAccess](https://gameaccess.info/sea-of-thieves-accessibility-features/)), Rainbow Six and GTA options listed in
   a search excerpt.
6. **Radials work for stable sets, lists for changing sets.** BG3 complaints are about layout instability; a design
   write-up opens an interaction radial on holding right click over an object (boombox example) and puts the common
   action in the inner ring ([ss3d](https://ss3d.gitbook.io/design/basic-game-mechanics/user-interface/game/radial-menu));
   a Bethesda tracker thread (search excerpt) argues a radial is limited by directions and suggests a list with an
   optional radial ([T63097](https://feedback.bistudio.com/T63097)); a UX essay says marking menus suit fixed item
   sets, not dynamic ones ([Big Medium](https://bigmedium.com/ideas/radial-menus-for-touch-ui.html), excerpt).

## 3. Reuse check (rule 0), crates fetched 2026-11-29

- **bevy_enhanced_input**: crates.io API: max version 0.27.2 (2026-10-26), 0.27.0 (2026-10-14), 0.26.0 (2026-06-19);
  MIT OR Apache-2.0 ([crates.io API](https://crates.io/api/v1/crates/bevy_enhanced_input)). README table: Bevy 0.20 =
  0.27, 0.19 = 0.26 ([README](https://raw.githubusercontent.com/simgine/bevy_enhanced_input/master/README.md)). The
  0.27.0 docs list a `bevy ^0.20` dependency and condition modules `hold` (`Hold::new(secs)`), `pulse`, `down`,
  `press`, `release`, `tap`, `toggle`, `chord`, `combo`, `cooldown`, `hold_and_release`, `flick`, `block_by`
  ([docs.rs](https://docs.rs/bevy_enhanced_input/0.27.0/bevy_enhanced_input/condition/index.html)).
  **Already in our workspace**: root `Cargo.toml` pins `bevy_enhanced_input = "0.27"`; `mw_controls_bevy` already
  uses `PressMode::Hold` and `Toggle` and a per-control hold/toggle setting; the UI router gives one context per screen
  (`docs/wiki/engine/ui-and-menus.md`). No new dependency needed.
- **leafwing-input-manager**: crates.io: 0.22.0 (2026-10-15), MIT OR Apache-2.0
  ([API](https://crates.io/api/v1/crates/leafwing-input-manager)); README maps Bevy 0.20 to 0.22
  ([README](https://raw.githubusercontent.com/Leafwing-Studios/leafwing-input-manager/main/README.md)); chords and
  clash strategies documented; no hold or tap condition appears in the README (not verified elsewhere). Not needed.
- Bevy engine UI pieces: not re-researched in this pass (no source read); our own UI stack is in
  `docs/wiki/engine/ui-and-menus.md`.

## 4. Our system today (read from our docs)

- Spec `superfargoth/docs/specs/interaction.md` ("Point index and focus"): `rank_verbs` sorts by `VerbDef.priority`;
  focus shows the first; holding interact for `interact.focus.hold_s` (0.35 s) "lists the rest"; the target is frozen
  while held. Core `list_open` and shell `FocusState::list_open()` exist and are tested; **no game code reads
  `list_open`** (grep: only `sf_interaction*` and their tests).
- Adapter (`interaction-adapter.md`): a carryable `LIGH` has "take; snuff / relight", Take first (the wiki says "a
  carryable keeps Take"); `bash` is `BASH_PRIORITY`, "last on the hold list".
- Controls (`mw_controls_bevy`): `E` use; sprint and sneak hold by default, each can toggle.

Gaps against section 2: no second route in the game; the list is invisible and undiscoverable; no hold ring; no
second-key hint; costly verbs share the cheap input; no per-action hold/toggle for interaction; no verb-state icon.

## 5. Decisions from the literature

The model is the owner's accepted one: `E` = top verb, second key shown on the prompt, hold `E` = verb list with a
hold ring, hold-to-commit for costly verbs, hide invalid verbs, per-action hold/toggle, no radial. Each decision
below has its evidence and a default. Numbers marked **ours** are a choice inside the cited bounds, not a published
standard; they go in `tunables.md` as `Guess`.

| # | Question | Decision | Evidence | Default |
|---|---|---|---|---|
| 1 | Second key on the prompt, or list only? | **Show it on the prompt.** A quick tap runs the first, a second key the next verb, the list holds the rest. | Cyberpunk binds Secondary Interaction (keybinds.io); Star Citizen taps the first option and shows an ellipsis for more; Skyrim modders added a second key (DAK); Hitman moved a clashing prompt to its own key. | Secondary = `Q`, never the same key as another prompt. Shown only when a second valid verb exists. |
| 2 | Steal an owned item: tap, hold, separate key? | **Hold ring on the same verb slot as Take's secondary.** Never a tap. | KCD2 pickpocket is "Hold the Rob button"; Starfield modders added hold-to-steal and a confirm prompt against accidental steals; XAG 107 treats a required hold as a barrier (its example: "hold down the right trigger for 3 seconds to open a door") and asks for an alternative, so the hold comes with the per-action toggle/press setting (see 6). | Hold 1.0 s (**ours**; Cyberpunk car exit 1 s, tomj essay: 1-1.5 s for reversible acts), release cancels. |
| 3 | Gamepad: second verb on a face button or list only? | **Both.** Second verb on a free face button, the rest via the list; all of it usable with single, non-simultaneous presses. | Cyberpunk lets pad players pick with face buttons (Game8); XAG 107: UIs navigable "by using single, non-simultaneous key presses", no multi-button holds; Elden Ring's hold+direction pouch is the pattern XAG says to avoid. | Second verb on a face button not used on foot (decide at build time from the pad map). |
| 4 | List: select on release or confirm press? | **Hold opens, release confirms the highlighted row; cancel = highlight none or Back. Accessible mode: press to open, press to confirm.** | Star Citizen: hold `F`, release returns to play, toggle press-once option; Sea of Thieves ships "Toggle Radial Menus" (press once to open, again to confirm) and "Sticky" items; XAG: provide a cancel before activation and act on release. | Hold-to-open; toggle off; list rows in a fixed order by verb class so positions are stable (BG3 complaint). |
| 5 | How many verbs on screen? | **2 on the prompt, the list scrolls, no radial.** | Game Developer: one primary, one state change, one contextual action per hand (`gamedeveloper.com/design/designing-game-controls`); Hodent: limit simultaneous elements, but no number found; Hitman: several verbs per object; radial write-ups: radial for fixed sets, list for dynamic ones. | 2 on prompt (primary + secondary); list unbounded but scrolls. **No published cap found**, so the cap is ours: warn above 6 rows. |
| 6 | Hold time and per-action hold/toggle? | **Per-action setting (hold / toggle / one press) and an adjustable hold time, as player settings.** | TLOU2 and The Long Dark per-action conversion; Sea of Thieves "Reduce Hold to Interact" (its worst case is a 3 s hold); XAG feature tag: "a hold is any input with a required duration", e.g. open a container; alternatives: single press, toggle, or double-tap; XAG 107 gives no acceptable hold length: it cites a 3 s hold as a barrier and lists "long press (less than 3 seconds)" only as an alternative pointer/touch input (checked 2026-11-29); Death Stranding exposes a minimum hold duration (default 1); Cyberpunk's holds are 0.3-1 s and fixed, which Open Assistive Tech lists as a barrier. | List-open hold 0.35 s (current `interact.focus.hold_s`; Cyberpunk holds start at 0.3 s); commit hold 1.0 s; both in a 0.1-2.0 s range, under XAG's 3 s. |
| 7 | In combat, hide pickup/use or keep all? | **Keep valid verbs; do not hide by combat state by default.** Make it a tunable so a pack can add a rule. | Skyrim allows looting in combat (a mod exists to block it); no shipped standard found for hiding verbs in combat; KCD2 reports show weapon-state gating that players call bugs. Evidence is weak: this is a default, not a standard. | Off. Hide only verbs that fail their `requires` or claim check (the prompt already never offers a refused use). |

Three more rules the sources support: (a) bind interact and secondary to different keys from list scrolling (Cyberpunk
`Q`/`E` loot-scroll complaint); (b) show state on the prompt (lit, locked, owned) as an icon, not only a verb word
(Skyrim modders' colours, Death Stranding's marker choice); (c) activation on release with a cancel path for every hold
(XAG 107, Sea of Thieves).

### Candle, concretely
Lit candle: `E Take` and `Q Snuff` on the prompt; unlit: `E Take`, `Q Light`; hold `E` lists Take, Snuff/Light, Use,
Carry, Bash (the rest). An owned candle: `Take` becomes a hold ring (steal).

## Sources not usable and dropped
No source was found for: Cyberpunk's exact multi-option prompt layout, RDR2's greet/antagonise prompt mapping, KCD2
accessibility hold options, Death Stranding's prompt per object, any Hodent number of options, any platform-holder
(PlayStation or Xbox) acceptable hold-duration value (XAG 107 names none; an earlier reading of its "less than 3 seconds" as one was wrong), and Bevy 0.20 built-in UI/input
facts. Those rows or claims from the first pass were removed.

## Sources (fetched this run unless marked)
- XAG 107: https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/107
- Xbox Accessibility Feature Tags 2.0.1 ("Playable without Button Holds"): https://learn.microsoft.com/en-us/xbox/accessibility/accessibility-feature-tags
- Game Accessibility Guidelines, avoid holds (intermediate, motor): http://gameaccessibilityguidelines.com/avoid-provide-alternatives-to-requiring-buttons-to-be-held-down
- Hold-to-confirm duration essay: https://tomj.pro/why-holding-buttons-is-superior-to-confirmation-dialogs-in-ux-design/
- Game Developer, designing game controls: https://gamedeveloper.com/design/designing-game-controls
- Search-excerpt only (page blocked fetch): Steam, Nexus, Medium, Game8, Rockstar, GOG, CDPR forum, Polycount, Bethesda tracker, Big Medium.
