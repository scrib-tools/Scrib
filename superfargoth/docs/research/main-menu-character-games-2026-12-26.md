# Main menu showing your character and where you are (research, 2026-12-26)

Tags: **[O]** page opened (text read through a fetch tool that summarises, so check quotes before republishing). **[S]** search summary only. "My inference" is not sourced.

## 1. Arc Raiders

**No source says the menu shows the area where the character is.** As far as found, it is a fixed hub home screen (Speranza), not your last location.

- Speranza "is currently only available to see in menus" [O: https://www.gamingbible.com/news/arc-raiders-speranza-walkable-hub-499553-20260120]. The main hub is where you pick the map to deploy to and recruit raiders [O: https://arcraiders.wiki/wiki/Speranza].
- A player: "immediately greeted by your character, looking super cool in what I'm guessing is an orange suit"; Play, Fill Squad and Workshop entries [O: https://www.lemon8-app.com/@sincerelyteetech/7569275910927499806?region=us].
- The menu shows your character in a busy market scene; switching tabs moves the view around the town square [S: https://www.destructoid.com/arc-raiders-has-brought-back-a-long-forgotten-game-feature-and-im-delighted/, refused fetching].
- The home screen has a live background with raiders in it: fix for "a Raider could pop in and out of the home screen background" [O: https://arcraiders.com/news/cold-snap-patch-notes].
- "Updated the lighting in the Outpost and main menu" [O: https://arcraiders.com/news/live-update-2-9-0].
- Scrappy has a "Scrappy screen" [O: cold-snap notes]; his colours are customised in the Raider tab [S: https://arcraiders.wiki/wiki/Customization].
- Loading/queue: players reported an "In Queue" box with no timer [S: https://allthings.how/arc-raiders-matchmaking-update-how-playstyle-based-lobbies-work-now/, https://www.notebookcheck.net/Arc-Raiders-surpasses-350-000-players-on-Steam-even-as-users-face-major-server-queue-and-matchmaking-issues.1154666.0.html].
- **Unconfirmed:** exact equipped gear (vs outfit only), squad mates standing in the scene, camera, change with progress, Scrappy in the home scene, matchmaking visuals, new-player state.

## 2. Games that do something of the kind

TV Tropes refused fetching; its entries are [S] from https://tvtropes.org/pmwiki/pmwiki.php/Main/EvolvingTitleScreen ("TVT").

| Game | What is shown | Source |
|---|---|---|
| Kingdom Come 2 | "different live environments displayed depending on Henry's location" | [O: https://gamerant.com/things-kingdom-come-deliverance-did-better-than-sequel/] |
| XCOM 2 | one of your soldiers with last-worn gear and customisation; scenery from the mission tileset if saved in a mission | [S: TVT] |
| Zelda: A Link Between Worlds | area of the latest save; no save: around Link's House | [S: TVT, https://zeldawiki.wiki/wiki/Title_Screen] |
| Just Cause 3 | Rico resting in the last-save region; Continue makes him stand up as the HUD appears | [S: TVT] |
| Meitou (open-source Kenshi client) | opt-in: world streams around the title view nearest your squad | [O: https://github.com/VlcekM/MeitouClient/pull/2423] |
| MGS V | hospital bed first; after unlock, Snake in the ACC, time of day from your last visit | [S: TVT, https://metalgear.fandom.com/wiki/Title_screen] |
| Cyberpunk 2077 | changes at story points (e.g. V's apartment); not your live state | [S: TVT, https://www.resetera.com/threads/your-favourite-dynamic-evolving-title-screens-potential-spoilers.724218/ (opened: says it follows the main plot)] |
| GTA V | the protagonist you played last | [S: TVT] |
| Crusader Kings III | your character, spouse and heir | [S: TVT] |
| The Last of Us 2 | foggy boat; after completion, beached boat in sunshine | [S: https://press-start.com.au/news/playstation/2020/06/27/the-last-of-us-part-ii-ending-and-post-credits-start-screen-explained/] |
| Half-Life 2 | background map follows chapter; random after completion | [S: https://steamcommunity.com/app/220/discussions/0/1752394169964659953/] |
| Portal 2 | background follows chapter, "like a bookmark" | [O: https://thegamecampaign.wordpress.com/2025/07/04/my-10-favorite-main-menus-in-gaming/] |
| Diablo 4 (before 2.0) | your classes standing round a campfire; later removed | [O: https://www.pcgamesn.com/diablo-4/character-selection-screen] |
| Valheim (mods) | up to four characters at a fire in real gear | [S: https://github.com/imdizmo/Campfire] |
| Red Dead 2 | no classic menu; continues the last save (no character menu) | [S: https://support.rockstargames.com/en-US/articles/6uGDRhTgmiKyLWqqgyjmUO/continuous-loading-screen-when-selecting-story-in-red-dead-redemption-2, forum-based] |

## 3. Loading, no save, odd saves

- **Half-Life 2:** a static image shows until the background BSP has loaded [S: https://developer.valvesoftware.com/wiki/Menu_Background_Map].
- **Meitou:** reads only the Continue save at boot (about 50 ms for 9 MB, author's figure); picks the nearest of 40 authored views, else the region's, else a default; corrupt saves refused cleanly and the default kept [O: PR 2423].
- **Just Cause 3:** the menu pose flows into play [S: TVT].
- **No save:** Zelda shows Link's House [S]. MGS V first play is the hospital [S]. Others unconfirmed.
- **Save during a mission:** XCOM 2 uses the mission tileset [S].
- **Unconfirmed for all:** dead or endangered save, night, dungeon, several characters in one world menu.

## 4. Praise and complaints

Arc Raiders menu cost:
- "150-200fps while idle in the menus and cooking my gpu like im still in game is excessive"; "GPU shouldn't be hot in the menus"; one report of crashes on an overclocked card [O: https://steamcommunity.com/app/1808500/discussions/0/669474225528431002/].
- The other way round: "set to 30fps to lower GPU load... no options to change this?"; "It should only go to 30 fps if you're alt tab" [O: https://steamcommunity.com/app/1808500/discussions/0/569298022367830559/].
- "turn down Main Menu sounds... to not get a headache" [O: https://steamcommunity.com/app/1808500/discussions/0/807970695358187162/].

Elsewhere:
- New World's unlimited menu fps was blamed for dead RTX 3090s; Amazon capped it. The cause was not independently confirmed [S: https://www.tomshardware.com/news/new-world-rtx-3090-death-patch-fix].
- KCD2: New Game at the top cost a player a 7-hour save [O: https://gamerant.com/kingdom-come-deliverance-2-main-menu-problem/].
- Spoilers: Xenoblade DE's cleared title screen [S: https://gamefaqs.gamespot.com/boards/272738-xenoblade-chronicles-definitive-edition/78772863]; FFXIV's auto-playing title cutscene [S: https://forum.square-enix.com/ffxiv/threads/239823].
- Attachment: players asked Blizzard to "revert this change" to the campfire; others preferred the new screen [O: https://us.forums.blizzard.com/en/d4/t/removing-the-campfire-from-the-home-screen-is-a-mistake/190137].
- No coil whine or "Continue waits for the 3D menu" complaint found.

## 5. Design notes (my inference)

Cap menu fps with a setting; show a still until the world is ready; make Continue work at once; keep a default scene for no save or unreadable save; put Continue first and New Game away from it.

## Not confirmed

Witcher 3, Elden Ring, Dark Souls, Baldur's Gate 3, KCD1, Hogwarts Legacy, Assassin's Creed, Ghost of Tsushima, Horizon, God of War (only: Kratos stands at the tree on the menu [S: https://twitter.com/manfightdragon/status/1251830767354671104]), Uncharted 4, Death Stranding, Days Gone, Dragon's Dogma 2 (load options only [S]), Monster Hunter, Path of Exile 2, Destiny 2, Warframe (forum report that login showed a stock Excalibur [S: https://forums.warframe.com/topic/1322922-logging-into-warframe-doesnt-really-feel-great-anymore-i-mean-the-login-process/]), Fallout, Skyrim, Starfield, Enshrouded, Minecraft, No Man's Sky, Subnautica 2, Resident Evil, Crysis.
