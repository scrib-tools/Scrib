# Map as a world object: research (2026-12-16)

Scope: the map is a paper object the character takes out; the player reads, pans, zooms and pins on it, in third and
first person, mouse and keyboard or gamepad. Our data design (`superfargoth/docs/specs/map.md`: `MapReveal` fog, baked
tile pyramid, live labels, `PinBook`, `MapView` view-model) stays; only the presentation is open. Evidence labels:
**opened** = page read in this run; **snippet** = only a search-result summary, unverified; **not found**.

## Short answer

1. Every shipped "map in hands" game that players praise (Firewatch, Far Cry 2) keeps the world visible and time
   running, and opens the map instantly. RDR2, the biggest open-world reference, is the opposite: a pause menu, and its
   own press calls that a missed chance (opened).
2. The recurring failure of held maps is readability, not looks: small text, glare, slow opening. The usual cure is a
   "lean-in" (camera closes on the page) plus a plain-screen fallback. We found no engine-level study of it; evidence is
   reviews and forum threads.
3. Recommended presentation: **hold-and-lean-in**. Idle: paper in hand, world visible, time runs, big labels only.
   Lean-in (one button): the camera moves to a near-flat page that fills ~70-90% of the screen; pan, zoom, pins happen
   there. A "plain screen" option shows the same UI tree on the window. One UI tree, three targets.
4. Render the existing map UI tree to an image and put it on the paper mesh. Bevy 0.20.1 has this as a stock example
   (`render-ui-to-texture`), including a virtual pointer driven by a mesh ray hit's UV. Gamepad needs no ray: the stick
   moves the virtual pointer directly.
5. Direct sampling in a custom paper material is the better *pixel* result (our mip/aniso control, no UI camera), but
   we would redraw labels, pins and picking by hand. Keep it as an upgrade for the lean-in only if the texture path
   blurs under DLSS in our measurement. No evidence either way for DLSS exists in the sources: this is a measurement
   task, not a decision.
6. Opening/closing with **no new clip**: camera-attached paper with a short ease-in (no hands) is the only fully clipless
   option; Minecraft Bedrock shows what players say about it when hands are missing (a floating map; bug reports).
7. Morrowind: the box map was a paper fold-out; no in-game map object exists; nothing sourced on in-game paper guides.

## 1. Shipped in-world maps

| Game | Opens / time | Pan, zoom, pins, position | Praise / complaint |
|---|---|---|---|
| **Firewatch** | Henry takes it out; held in front of the player; the player can keep moving (opened: [Screen Rant](https://screenrant.com/red-dead-redemption-2-map-firewatch-immersive/), [Game Developer](https://gamedeveloper.com/design/how-firewatch-s-ui-enhances-player-immersion)). Opens "instantly in front of your eye", no menu ([indieklem](https://indieklem.substack.com/p/19-the-diegetic-dilemma-benefits), opened). | No pan or zoom: a fixed paper map; Henry draws paths and circles on it as the game goes (Game Developer). A red current-location dot exists and can be switched off in Gameplay Settings ([DualShockers](https://www.dualshockers.com/campo-santo-releases-printable-firewatch-maps-for-cooperative-playthrough-or-your-wall/), snippet). | Praised: sells forest immersion "much better than an HUD map". Admitted: navigation is harder than with a non-diegetic map (Game Developer). The dot toggle shows the studio kept an accessibility escape. |
| **Far Cry 2** | Paper map and GPS held in real time (snippet: PC Gamer "I loved the actual map and GPS you hold up in real-time"; [GamesRadar](https://gamesradar.com/top-7-amazing-video-game-maps-do-more-just-show-way-go/2) "orienteering-simulator"). Pause behaviour: not found. | Markers and player position on the map (Wikipedia mirror, snippet). Players mark guard posts on it (Slashdot comment, snippet). | Praised for immersion; a [Giant Bomb user review](https://giantbomb.com/user-reviews/id/19210/potential-not-fully-realised) (snippet) calls the hands-only navigation "boring". |
| **Metro 2033 / Exodus** | Map is a menu-opened in-universe map (snippet, GamesRadar tips: "pressing the view button will pull up your in-universe map"). Objective direction is a compass on the wrist; player aligns a red arrow with the marker (Steam thread, snippet, community). Whether you can walk with the map: not found. Per [indieklem](https://indieklem.substack.com/p/19-the-diegetic-dilemma-benefits) (opened) Metro only appears in a caption grouping it with Firewatch, Far Cry, Sea of Thieves. | n/a | The wrist compass is the in-world part that is documented; the map itself is not shown to be a held object by anything I opened. |
| **Sea of Thieves** | Map *table* is a station: you interact to take control; others can watch but not move it; control frees after 2 min idle (opened: [wiki.gg Map Tables](https://seaofthieves.wiki.gg/wiki/Map_Tables)). The ship's own path and position show on it. | Directional controls pan, scroll zooms, primary click draws a circle (max 10 per player, same page). A 26-cell alphanumeric grid. | Held voyage and treasure maps: not found. |
| **RDR2** | **Pause-menu screen**; pauses; holding Options opens it directly, one press needs several menu steps (opened: Screen Rant). Fog by exploration (snippet, [Push Square / Kotaku](https://www.pushsquare.com/guides/red-dead-redemption-2-how-to-instantly-open-the-map)). Satchel and paper maps as in-hand objects: not found (the search returned nothing). | Cursor pan/zoom, waypoint, GPS line (our own spec table, memory there; not re-verified). | Screen Rant: menu access is "more of a time inconvenience" (30 s to find a trapper while hunting) and argues a Firewatch-style map "could've been implemented". |
| **Kingdom Come 1 and 2** | Held-map behaviour: not found. Our own earlier research saw a KCD2 hand-drawn stash map as a held illustration with 3-4 labels and one route ([inventory-ui-games-2026-12-15.md](inventory-ui-games-2026-12-15.md), "Diegetic books and maps", our screenshots). Design stance: no minimap, no markers over NPCs ([GamesRadar](https://www.gamesradar.com/uk/kingdom-come-deliverance-historically-accurate-skyrim), snippet). | n/a | Players debate a minimap; a mod removes you from the map when used (PC Gamer mods list, snippet). |
| **Skyrim mods** | Flat paper-map retextures replace the 3D map but stay a menu (Flat World Map Framework; snippet, Nexus). Real held maps exist for **VR**: "NavigateVR - Skyrim Paper Map" ([Nexus 189773](https://www.nexusmods.com/skyrimspecialedition/mods/189773), 403 on fetch, snippet only), and a craftable equippable map (snippet). Details: not found. | n/a | n/a |
| **The Forest / Sons of the Forest** | The Forest: a paper map item (not verified). Sons: a handheld **GPS tracker** with a screen that has an area light so it glows; zoom levels remembered; shows position and orientation; the map aligns to your facing (opened: [wiki.gg](https://sonsoftheforest.wiki.gg/wiki/GPS_Tracker)). Pan and held-while-moving: the page does not say. | Markers only through placed GPS locators (same page). | Steam threads complain the tracker removes the stranded feeling (snippet: [Steam](https://steamcommunity.com/app/1326470/discussions/0/3770113150039818261)). |
| **Miasmata** | Hand-made map built by triangulating landmarks with a compass (fan wiki, snippet: [Miasmata wiki](https://miasmata.fandom.com/wiki/Miasmata_Wiki?oldid=4995)). | You draw it yourself. | A GOG thread shows players struggling with triangulation (snippet). No formal review found. |
| **Minecraft** | Map is a held item, two-handed in first person; off-hand item hidden (snippet only: [Mojang MCPE-158064](https://bugs.mojang.com/browse/MCPE-158064) family, not opened). | Zoom is crafting-time, not in-hand. | Bug reports: hands disappear, or the map floats without hands when the camera tilts down (snippet). Useful for us: the failure of a no-hands held prop is known and reported. |
| **Outward** | Only a headline opened: PC Gamer "Outward's useless map is its best feature"; body text was cut off, so mechanics **not found**. | | |
| **Indiana Jones and the Great Circle** | Map shown tied to objectives: quest markers appear only with the map out (snippet, Roger Ebert review; page 403). | Player cursor in real time (Sportskeeda, snippet). | Notebookcheck (snippet): "borderline novelty item" for navigation. Physical held look: not found. |

Reading across: the games with the strongest praise for held maps are *low-information* (Firewatch, KCD2 stash map).
High-information maps (RDR2, Witcher-class) all use a screen. Our map is high-information (fog, 10x worlds, pins), so the
lean-in is what makes it usable.

## 2. Readability and speed

- Slow access is the single complaint in the opened evidence: RDR2's menu path (Screen Rant, opened).
- Instant open is the single praise for Firewatch (indieklem, opened). Quick-open is therefore a requirement.
- Illegible small text is a documented, general game problem: [Kotaku](https://kotaku.com/the-problems-with-illegible-text-in-video-games-and-som-1825018305),
  [Xbox accessibility guideline 101](https://devdocs.xbox.com/gaming/accessibility/xbox-accessibility-guidelines/101) which
  also names situational cases (far screen, small display) (snippets). A GTA IV player said he stopped playing because he
  kept leaning toward the screen to read map text (snippet, same search) - this is the argument for a built-in lean-in.
- Diegetic UI trades accessibility for immersion; indieklem recommends few diegetic elements and testing (opened).
- Night and darkness, ultrawide, handheld screens specifically for held maps: **not found**. Sons' tracker carries its own
  light (opened), which is the one shipped answer to "dark" we found.
- The usual answers, as far as the sources show: instant open (Firewatch), a light that belongs to the object (Sons),
  an off switch for the dot (Firewatch settings), closing in on the page (our inference, supported only by the GTA IV
  lean-in complaint). Treat the lean-in as design, not as an industry standard.

## 3. Opening animation, hands, walking, attack

- Firewatch, Far Cry 2: the map is held while you move (opened/snippet); Minecraft holds it in both hands. Attack handling:
  **not found** for all of them. A common minimal rule we can adopt without evidence: any damage, attack input or draw
  weapon closes it.
- Options with no new clip: (a) camera-attached paper that eases up from the bottom of the screen, no hands: cheapest, but
  the Minecraft reports show the "floating map" complaint; (b) first-person only hands pose from an existing clip: needs a
  check in our clip set (not done here); (c) third person: the character keeps an idle or walk with the existing held-item
  upper-body pose, and the paper is the **same** camera-attached quad (it is the player's view, not a prop on the body).
  Option (c) is what keeps one logic for both views, as the owner asked.
- Whether our clip set has a usable "hold paper" or "read" pose: not checked.

## 4. Render to texture versus sampling in the material

Render-to-texture (RTT): the UI tree is drawn by its own camera into an image, the image is the paper's base texture.
Sampling: a custom paper material reads map tiles and the fog mask, pins are quads or decals.

Quality issues found (all forum or snippet, no official fix):
- Unreal: world-space widgets go through the same temporal AA as everything else and blur; other AA methods "work fine";
  3D widgets use linear sampling without mipmaps, so aliasing appears when the on-screen size is far from the texture size;
  the usual fix is matching one widget pixel to one screen pixel (snippets from [UE forum: 3D widget blurred with TAA](https://forums.unrealengine.com/t/3d-widget-is-blurred-using-temporal-aa/375246),
  [TSR artifacts on widget components](https://forums.unrealengine.com/t/displaying-dynamic-text-in-the-word-widget-components-and-tsr-artifacts/2615730)).
- Unity: world-space canvas text is blurry; advice is a large canvas scaled down, a bigger point size, and noting TAA softens
  all ([Unity forum](https://discussions.unity.com/t/ugly-text-on-world-space-canvas/621908), snippets).
- NVIDIA: DLSS wants a UI colour buffer and a HUD-less colour buffer; wrong inputs give UI flicker and ghosting
  ([DLSS 4.5 UI guidelines](https://forums.developer.nvidia.com/t/dlss-4-5-ui-guidelines/357117), snippet). A world-space
  UI inside the 3D scene is *not* a HUD layer: it is upscaled with the scene. Motion vectors of a held mesh with a
  text texture are a risk (our inference).
- Dead Space (the best-known in-world UI): design talks exist ([GDC Vault](https://gdcvault.com/play/1018819/Crafting-Destruction-The-Evolution-of)),
  but I found nothing on whether it was render-to-texture. **Not found.** The Division and Unreal widget-component docs:
  **not found** beyond the forum threads above.

Consequences for us:
- RTT texture from Bevy has **one mip level and the default sampler** (`Image::new_target_texture`: `mip_level_count: 1`,
  `ImageSampler::Default`; `bevy_image-0.20.1/src/image.rs:1253-1283`; sampler anisotropy default 1, `:893`). Mips and
  anisotropy must be added by us (or avoided by keeping texel:pixel near 1:1 in the lean-in view).
- Lean-in is the fix for most RTT issues: a near-flat, screen-facing page means near 1:1 texels, small motion, easy exposure.
- Sampling wins on sharpness and cost control, loses on reuse: labels (live text, declutter, localisation) would need a
  separate path. Keep it as the fallback for the lean-in view if RTT fails the owner's look.
- Exposure and night: paper lit by the scene gets the night's exposure and goes dark. A page-local light or an unlit
  emissive paper in lean-in are the options (Sons does the light, opened). Which one looks right is the owner's call.

## 5. Bevy 0.20.1 specifics (repo's Cargo.lock: `bevy_ui`, `bevy_picking` 0.20.1; sources in the registry)

- **UI to an image:** a camera with `RenderTarget::Image(ImageRenderTarget)` (`bevy_camera-0.20.1/src/camera.rs:893-910`;
  `ImageRenderTarget { handle, scale_factor }` at `:987`); root `Node` gets `UiTargetCamera(Entity)`
  (`bevy_ui-0.20.1/src/ui_node.rs:3408`); without it the default UI camera is used (`:3403-3450`).
  Layout size comes from the camera's target (`ComputedUiRenderTargetInfo`, `ui_node.rs:3500-3525`).
- **The stock example** ([bevy.org render-ui-to-texture](https://bevy.org/examples/ui-user-interface/render-ui-to-texture/),
  opened; version of the page not stated, 0.20.1 not confirmed): 512x512 `Image::new_target_texture`, a `Camera2d` with
  `order: -1`, `UiTargetCamera`, the image as `base_color_texture` of a cube, a custom pointer id, and a system
  `drive_diegetic_pointer` in `First`/`PickingSystems::Input` that ray-casts with `MeshRayCast`, reads `hit.uv`, multiplies
  by the texture size, and writes `PointerInput` moves plus button presses. Its own comment: Bevy cannot know how to map
  a mouse input to the UI texture. The UV mapping is per face of the cube; ours is one plane.
- **Pieces that exist in 0.20.1:** `MeshRayCast` hit has `uv: Option<Vec2>`
  (`bevy_picking-0.20.1/src/mesh_picking/ray_cast/intersections.rs:23`); `PointerInput` is a public `Message`
  (`pointer.rs:284`); `PointerLocation` holds a `Location { position, target: NormalizedRenderTarget }`
  (`pointer.rs:206-231`); `PointerId::Custom(Uuid)` exists (`pointer.rs:39`). `ui_picking` matches a pointer to a
  camera by its render target, so a pointer whose location target is the image hits our UI on that image
  (`bevy_ui-0.20.1/src/picking_backend.rs:102-140`). Gamepad: write the same `PointerInput` from the stick, no ray.
- **`ViewportNode`** is the reverse (a 3D camera shown in a UI node; forwards pointer from the node into the camera's
  image; `bevy_ui-0.20.1/src/widget/viewport.rs:43-130`). It is for the future local map, not for this.
- **Limits:** one mip level by default; `HitData` has no UV field, only `position` and `extra` (`backend.rs:135-160`),
  so the UV comes from `MeshRayCast` directly, not from the generic pointer hit; text sharpness under DLSS/TAA is not
  covered by any Bevy doc I read.
- **Crates:** [`bevy_world_space_ui`](https://docs.rs/bevy_world_space_ui) 0.19.0 (2026-06-21), MIT OR Apache-2.0, targets
  `bevy ^0.19` (crates.io API, opened); API has `WorldSpaceUiRoot`, `WorldSpaceUiSurface`. **No 0.20 release found**, so it is
  a reference to read, not a dependency. `bevy_moon` 0.1.0: repository points to an unrelated project; ignore. The
  older `bevy_mod_picking` is archived.

## 6. Morrowind side

- The 2002 box included a paper fold-out map (eBay and a map dealer's listing, snippets: [Curtis Wright](https://curtiswrightmaps.com/?p=22756)).
  A cloth version: a forum answer says it does not believe one existed ([GameBanshee](https://gamebanshee.com/forums/viewtopic.php?p=1085582), snippet).
- The in-game map is a menu with local and global maps; ours is `map.md` "Adapter contract" (memory of OpenMW there is the
  spec's, not re-verified here).
- UESP "Morrowind:Maps" returned 403; the in-game paper guides and map mods: **not found**. The Morrowind Prophecies is the
  official strategy guide (UESP, snippet).

## Options

| Option | Who ships it | Good | Bad | Cost for us |
|---|---|---|---|---|
| Pause-menu screen map | RDR2 (opened) | Reads well, simple | Breaks the owner's "map is an object" goal; slow access is the one complaint | Already in spec; near zero |
| Held paper, fixed page, world visible | Firewatch (opened) | Instant, immersive, praised | No pan/zoom/pins; harder navigation (admitted) | Low, but fits a small map only |
| Held map + GPS-style screen with light | Sons of the Forest (opened), Far Cry 2 (snippet) | Light solves darkness | Complaints it removes exploration | Medium |
| Map table station | Sea of Thieves (opened) | Pan/zoom/pins in a fixed place, others watch | Not a carried object | Low as a later add-on |
| **Hold + lean-in, RTT of our UI tree** | none found as a whole; parts from Firewatch + Bevy example | One UI tree for paper, lean-in and plain screen; works in both views; mouse and pad | RTT blur/mips under DLSS unmeasured; no hand clip | Medium: UI camera, paper mesh, virtual pointer, lean-in camera |
| Lean-in with direct sampling in paper material | none found | Sharpest, no UI camera | Redo labels, pins, picking by hand | High |
| Plain-screen option (same tree, window target) | Firewatch's dot toggle is the same kind of escape (snippet) | Accessibility, handhelds | A second look to keep honest | Very low (target change) |

## Open points

- DLSS/TAA behaviour of text on a texture-mapped paper in Bevy: measure in a test scene (owner looks; no agent verdict).
- Existing clip for holding paper: not checked.
- Metro, Kingdom Come, RDR2 satchel maps, Outward, Indiana Jones held behaviour: not found in opened sources.
