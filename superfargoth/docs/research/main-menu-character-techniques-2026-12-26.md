# Main menu showing the player's character where they saved: research (2026-12-26)

Tags: [O] opened in this run; [S] search summary only. Nexus and the Valve wiki returned HTTP 403, so their pages are [S].

## Answer
- No public mod or engine sample found that does the whole thing (own character, at the save's place, live). Closest: PanoramaResume (live place), Character Select (live characters, fixed lobby).
- Recommended shape (our inference from the sources): load the save's place once behind the menu with simulation held; Continue releases it and moves the camera. Bridge with a still taken at saving.

## Mods
Skyrim
- Character Select, GPL-3.0-or-later, C++ [O: https://github.com/mattski5543/skse_charselect @21ac240]. Live characters from saves as temporary NPCs in a chosen lobby cell, NOT the save's place. Runs console `coc <cell>` as a throwaway game (src/Lobby.cpp:2099); blocks saving (src/Lobby.cpp:255); reads only .ess headers, latest per character from file names (docs/DEVELOPMENT.md; location string at src/SaveIndex.cpp:220); records each look (RaceMenu preset, face tint, outfit) in a sidecar file at save and load (docs/DEVELOPMENT.md, Sidecar). Leaving the lobby resets records it must repair (docs/SAVE_SAFETY.md): a warning against a "fake game" behind the menu.
- Menu Studio (185362), GPL-3.0 [O: https://github.com/maartenharms/menu-studio @832b4d8]: backdrop and lights around the character in in-game menus, not the title menu.
- Phantasm, MIT [O: https://github.com/Severause/Phantasm @120a86f]: live render-to-texture or still of actors for other mods' pages.
- 160669 "Locations of Skyrim - Main Menu Video": a different location video each launch, not the save [S: https://www.nexusmods.com/skyrimspecialedition/mods/160669].
- "Main Menu Save Game Background": picture from the latest save [S: https://www.nexusmods.com/skyrimspecialedition/mods/168366]. MMDR: Continue card with save screenshot [S: https://www.nexusmods.com/skyrimspecialedition/mods/30810]. Licences and sources unconfirmed.

Morrowind
- OpenMW plays video/menu_background.bik behind the menu, no cell [O: https://github.com/OpenMW/openmw/blob/8c10c83dbb/apps/openmw/mwgui/mainmenu.cpp lines 46, 112]; GPL-3.0.
- Found menu replacers are videos or images [S: https://modding-openmw.com/mods/vvardenfell-animated-main-menu/ , https://www.nexusmods.com/morrowind/mods/47895]. No MWSE live-cell menu found.

Minecraft
- PanoramaResume [O: https://github.com/Dominos111G/PanoramaResume @281a417], LICENSE "All rights reserved": ideas only. Despite the name it opens the last-played world (WorldPreloader.java:220-225), covers loading, waits for chunks, then keeps it paused (mixin/PauseFreezeMixin.java), HUD hidden, first person (BackgroundWorld.java). Takes damage during warm-up: freezes at once (WorldPreloader.java:132). Quick Play releases it with no load screen (README). Asks consent first.
- ImmersivePanoramas, MIT [O: https://github.com/tiimonn/ImmersivePanoramas @5a2558f]: six faces at disconnect by turning the player's camera, async GPU readback (PanoramaCapture.java:36-211); copies the last frame to show during saving (FrozenWorldRenderer.java:32-55).
- Last Horizon, MIT [O: https://github.com/thirdwick/panorama-mod @58e402b]: six faces on quit; waits 5 frames per face for visibility to settle; HUD, player and hand excluded; no capture on crash or kill (README).

Other games: A Link Between Worlds' title background shows the last save's area; GTA V shows the last played character [S: https://tvtropes.org/pmwiki/pmwiki.php/Main/EvolvingTitleScreen]. Same page is reported to say this of Kingdom Come: Deliverance II [S]. Nothing found for Fallout 4, Witcher 3, Cyberpunk, Oblivion Remastered, Starfield, Stardew.

## Engine technique
- Unreal World Partition: put a streaming source at the destination, wait for Is Streaming Completed, move the player, disable the source [O: https://dev.epicgames.com/documentation/unreal-engine/world-partition-in-unreal-engine].
- Unreal seamless travel is non-blocking, via a small transition map so two big maps are never both held [O: https://dev.epicgames.com/documentation/unreal-engine/travelling-in-multiplayer-in-unreal-engine].
- Lyra has a dedicated front-end map, L_LyraFrontEnd, not the save's place [S: https://dev.epicgames.com/documentation/unreal-engine/lyra-sample-game-in-unreal-engine].
- Unity: LoadSceneAsync with allowSceneActivation=false holds at 0.9 and stalls later async operations [O: https://docs.unity.com/en-us/engine/current/script-reference/unityengine/asyncoperation/allowsceneactivation].
- Source: `map_background <map>` loads a real map behind the menu; scripts/ChapterBackgrounds.txt ties maps to chapters, used once unlocked; with all unlocked one is random [S: https://developer.valvesoftware.com/wiki/Menu_Background_Map]. The client checks IsLevelMainMenuBackground() to branch (e.g. skips view fade) [O: https://github.com/ValveSoftware/source-sdk-2013 @20709ee, src/game/client/cdll_util.cpp:1173, in_main.cpp:959]; Source SDK licence, do not port.

## Picture techniques
- Last-frame copy at save/quit (ImmersivePanoramas above): cheapest; correct only for that camera and aspect.
- Cubemap: allows a slow turn, but the character must be drawn separately (or baked in) and there is no parallax.
- 2.5D (still plate plus live 3D avatar): about 30% less power than a 3D menu in Microsoft's case studies; avatar lighting must match the plate, plate cannot move [O: https://learn.microsoft.com/en-us/xbox/sustainability/xbox-game-energy-efficiency-essentials].
- iOS may show its suspend snapshot instead of the launch screen [S: https://developer.apple.com/design/human-interface-guidelines/launching]; Xbox Quick Resume stores the suspended game on the SSD [S: https://www.gamesradar.com/xbox-quick-resume].
- Depth-parallax: no source found.
- Traps (our inference): hour, weather, exposure/eye adaptation, TAA/GI history not converged, resolution/aspect, FOV, UI in the capture, mods or settings changed since, older save without a picture, crash leaving a stale one. Store camera pose, time, weather, exposure and save id with the picture; cross-fade only once streaming and history have settled.

## Motion, contrast, energy
- XAG 117: moving content behind text needs a way to disable it and to pause or hide it [O: https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/117 (archived; newer at docs.xbox.com)].
- WCAG 2.2.2: motion that starts automatically, lasts over 5 s, beside other content, needs pause/stop/hide unless essential [O: https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html].
- XAG 102: text 4.5:1, large text 3:1 (large = 36 px at 1080p PC, 52 px console), high-contrast mode 7:1; over non-solid backgrounds measure against the worst area [O: https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/102].
- Energy checklist [O, link above]: menus 30 Hz (slow interaction) or 60 Hz (snappy), no need for 120; pause menus rarely over 30; internal resolution 10-20% lower, UI native; lower more after idle (e.g. 30 s, 1 min); low-power on controller disconnect; player-facing Power Saving Mode on by default.

## Not confirmed
What Source, Bethesda or id switch off in menu scenes; any GDC talk on this; Unreal last-frame loading screen practice; KCD2; depth parallax; content of Nexus pages.
