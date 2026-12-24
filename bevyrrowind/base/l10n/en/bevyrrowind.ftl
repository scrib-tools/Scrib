# Bevyrrowind's UI strings (builtin mod `bevyrrowind`, locale en). The keybinds screen labels each
# action with the Fluent message `keybind-<context>-<action>` (sf_ui keymap convention); a
# translation ships `l10n/<locale>/bevyrrowind.ftl` with the same ids.
# Names follow Morrowind's own Controls menu where it has the control (Move Forward, Activate,
# Run, Sneak, Jump, Toggle POV), modern wording otherwise.

## Gameplay (controls.rs)
keybind-gameplay-move_forward = Move Forward
keybind-gameplay-move_back = Move Back
keybind-gameplay-move_left = Move Left
keybind-gameplay-move_right = Move Right
keybind-gameplay-move = Move
keybind-gameplay-look = Look
keybind-gameplay-zoom = Camera Zoom
keybind-gameplay-jump = Jump
keybind-gameplay-sprint = Dodge / Sprint
keybind-gameplay-sneak = Sneak
keybind-gameplay-walk = Walk
keybind-gameplay-use = Activate
keybind-gameplay-use_secondary = Activate Secondary
keybind-gameplay-toggle_view = Toggle POV
keybind-gameplay-zoom_hold = Toggle POV (tap), Zoom (hold)
keybind-gameplay-inventory = Inventory
keybind-gameplay-character = Character
keybind-gameplay-journal = Journal
keybind-gameplay-attack = Attack
keybind-gameplay-heavy_attack = Heavy Attack
keybind-gameplay-guard = Guard
keybind-gameplay-ready_weapon = Ready Weapon
keybind-gameplay-cast = Cast Spell
keybind-gameplay-next_spell = Next Spell
keybind-gameplay-lock_on = Lock On
keybind-gameplay-quicksave = Quicksave
keybind-gameplay-quickload = Quickload

## Interaction list (open while Activate is held)
keybind-interact_list-scroll = List Scroll
keybind-interact_list-next = List Next
keybind-interact_list-previous = List Previous
keybind-interact_list-back = Close List
keybind-interact_list-point = List Pointer

## Quick replies (mw_rpg_bevy dialogue/replies.rs; sf_rpg_ui REPLY_ACTIONS)
keybind-quick_replies-reply_1 = Reply 1
keybind-quick_replies-reply_2 = Reply 2
keybind-quick_replies-reply_3 = Reply 3
keybind-quick_replies-reply_4 = Reply 4

## Dialogue (mw_rpg_bevy dialogue/words.rs; sf_rpg_ui OptionLabels; the interjection line also
## sf_ui_screens ScreenLabels). A check's odds band, its tags, and line templates.
dialogue-odds-impossible = Impossible
dialogue-odds-unlikely = Unlikely
dialogue-odds-even = Even
dialogue-odds-likely = Likely
dialogue-odds-certain = Certain
dialogue-check-failed = Failed
dialogue-check-one-chance = One chance
dialogue-req-have-need = { $name } { $have }/{ $need }
dialogue-req-need = { $name } -/{ $need }
dialogue-check-score = { $stat } { $have }/{ $dc }
dialogue-check-odds = { $stat }: { $band } { $percent }%
dialogue-interjection = { $skill } - { $text }
# How much the speaker likes you, beside its bar under the name (the words of sf_ui_screens ScreenLabels).
dialogue-standing = { $value }/{ $highest }
dialogue-persuasion-odds = { $percent } %
dialogue-subtitle = { $name }: { $text }
dialogue-item-added = { $item } has been added to your inventory.
dialogue-item-added-many = { $count } { $item } have been added to your inventory.
dialogue-item-removed = { $item } has been removed from your inventory.
dialogue-item-removed-many = { $count } { $item } have been removed from your inventory.
journal-day = { $date } { $month } (Day { $day })
journal-track = Track this quest
journal-untrack = Stop tracking
journal-tracked = { $quest } (tracked)

## Menus (sf_ui_bevy UI actions)
keybind-ui-nav_up = Menu Up
keybind-ui-nav_down = Menu Down
keybind-ui-nav_left = Menu Left
keybind-ui-nav_right = Menu Right
keybind-ui-nav_stick = Menu Navigate
keybind-ui-scroll_stick = Menu Scroll
keybind-ui-confirm = Select
keybind-ui-back = Back
keybind-ui-tab_prev = Previous Tab
keybind-ui-tab_next = Next Tab
keybind-ui-context_1 = Menu Action 1
keybind-ui-context_2 = Menu Action 2
keybind-ui-context_3 = Menu Action 3
keybind-ui-context_4 = Menu Action 4
keybind-ui-switch_view = Switch View
keybind-ui-open_menu = Menu
keybind-ui-open_map = Map

## Options screen (sf_ui settings; pause_menu.rs). Pages `set-page-<page>`; the framework's audio
## page labels each bus `set-audio-<bus>-volume` / `-muted` (sf_ui `AUDIO_BUSES`).
set-page-audio = Audio
set-audio-master-volume = Master Volume
set-audio-master-muted = Mute All
set-audio-music-volume = Music Volume
set-audio-music-muted = Mute Music
set-audio-sfx-volume = Effects Volume
set-audio-sfx-muted = Mute Effects
set-audio-voice-volume = Voice Volume
set-audio-voice-muted = Mute Voice
set-audio-ambience-volume = Ambience Volume
set-audio-ambience-muted = Mute Ambience
set-audio-ui-volume = Menu Volume
set-audio-ui-muted = Mute Menus
set-audio-movie-volume = Movie Volume
set-audio-movie-muted = Mute Movies
## Descriptions (`<label>-desc`), shown in the options screen's description pane.
set-audio-master-volume-desc = The loudness of every sound in the game.
set-audio-master-muted-desc = Silences every sound in the game.
set-audio-music-volume-desc = The loudness of the music.
set-audio-music-muted-desc = Silences the music.
set-audio-sfx-volume-desc = The loudness of combat, spells, footsteps and other world sounds.
set-audio-sfx-muted-desc = Silences combat, spells, footsteps and other world sounds.
set-audio-voice-volume-desc = The loudness of spoken dialogue and greetings.
set-audio-voice-muted-desc = Silences spoken dialogue and greetings.
set-audio-ambience-volume-desc = The loudness of wind, water, crowds and other background sounds.
set-audio-ambience-muted-desc = Silences wind, water, crowds and other background sounds.
set-audio-ui-volume-desc = The loudness of menu clicks and interface sounds.
set-audio-ui-muted-desc = Silences menu clicks and interface sounds.
set-audio-movie-volume-desc = The loudness of the intro and other videos.
set-audio-movie-muted-desc = Silences the intro and other videos.

## The options screen's description pane (sf_ui_screens `ScreenLabels`; pause_menu.rs).
options-restart = Applies after restart
options-default = Default
## Settings that wait for Apply: the footer's buttons, leaving without applying, the countdown after Apply.
options-apply = Apply
options-revert = Revert
options-confirm-leave = You have changes that are not applied. Leave without them?
options-confirm-keep = Keep these settings? Reverting in { $seconds } s
options-keep = Keep

## The interface page: the intro videos choice (sf_ui `INTRO_VIDEOS_KEY`; options `-<id>`).
set-page-interface = Interface
set-intro-videos = Intro Videos
set-intro-videos-first_launch = First Launch Only
set-intro-videos-always = Always
set-intro-videos-off = Off
set-intro-videos-desc = Whether the studio and intro videos play when the game starts.
set-inventory-cell = Inventory Item Size
set-inventory-cell-desc = How big the squares of the inventory are. Smaller squares show more items at once.

## The display page (superfargoth/base/framework/ui/display.ron; mw_exterior_bevy display_page.rs).
set-page-display = Display
set-window-mode = Window Mode
set-window-mode-borderless = Borderless
set-window-mode-windowed = Windowed
set-window-mode-desc = Borderless fills the monitor. Windowed plays in a window you can move and resize.
set-monitor = Monitor
set-monitor-auto = Automatic
set-monitor-desc = The monitor the game is shown on. Automatic leaves that to the system, and stands in for a monitor that is not connected.
set-monitor-single = Only one monitor is connected.
set-resolution = Window Size
set-resolution-auto = Automatic
set-resolution-desc = The size of the window, in pixels. Automatic picks one that suits the monitor, and stands in for a size that does not fit it.
set-resolution-borderless = Only for Windowed. Borderless always has the size of the monitor.
set-vsync = Vertical Sync
set-vsync-desc = Shows only whole pictures, in step with the monitor. Off answers a little faster, but the picture can tear.

## The gameplay page (sf_combat_bevy settings.rs, C28c / C30a): difficulty, assists, the enemy bars.
set-page-gameplay = Gameplay
set-combat-difficulty = Combat Difficulty
set-combat-difficulty-story = Story
set-combat-difficulty-normal = Normal
set-combat-difficulty-hard = Hard
set-combat-difficulty-desc = How hard enemies hit and how fast they strike. Story is gentle, Hard is unforgiving.
set-combat-assist-slow-windups = Slower Enemy Wind-ups
set-combat-assist-slow-windups-desc = Enemy attacks aimed at you start more slowly, giving you longer to react.
set-combat-assist-wide-parry = Wider Parry Window
set-combat-assist-wide-parry-desc = Parrying is more forgiving: a block raised a little early or late still counts.
set-combat-assist-early-buffer = Early Input Buffer
set-combat-assist-early-buffer-desc = A button pressed just before a move is ready is kept and used the moment it can.
set-combat-hud-enemy-bars = Enemy Health Bars
set-combat-hud-enemy-bars-desc = Shows a health bar over the enemy you fight, and a named bar at the bottom for bosses.
set-combat-hud-poise = Enemy Poise Meter
set-combat-hud-poise-desc = Shows how close an enemy is to being staggered, under its health bar.

## The player's view (base/ui/options.ron; tunables `camera.look.*`, `camera.fov_deg`).
set-mouse-sensitivity = Mouse Sensitivity
set-mouse-sensitivity-desc = How fast the mouse turns the view.
set-stick-sensitivity = Controller Sensitivity
set-stick-sensitivity-desc = How fast the controller's look stick turns the view.
set-invert-y = Invert Up and Down
set-invert-y-desc = Moving the mouse or the look stick up looks down.
set-fov = Field of View
set-fov-desc = How much you see at once, in degrees from the top to the bottom of the picture.

## Automatic saves (base/ui/options.ron; tunables `save.*`).
set-autosave-interval = Autosave Every (Minutes)
set-autosave-interval-desc = Minutes of play between automatic saves. 0 turns the timed saves off.
set-autosave-travel = Autosave on Travel
set-autosave-travel-desc = Saves when you arrive through a door or a journey.
set-autosave-rest = Autosave on Rest
set-autosave-rest-desc = Saves when you finish resting or waiting.
set-autosave-exit = Save on Quit
set-autosave-exit-desc = Saves when you quit or go back to the main menu.
set-hud-arrange = Arrange the HUD
set-hud-arrange-desc = Move the parts of the HUD, make them larger or smaller, or hide them.
set-stuck = I am stuck
set-stuck-desc = Puts you on the nearest free ground. Not in a fight, seated or climbing.
set-prepare-again = Prepare the world again
set-prepare-again-desc = The game closes and starts again on the screen that prepares the world. There you can have it all looked over: what is missing, or was made from files that have changed since, is made anew; the rest is kept. You can also stop, or start without it: what is prepared now stays usable.
load-player-unread = This version cannot read your character's name and race. They stay in your saves.

## Skills raised by use (mw_player_bevy skill_use.rs; a quiet toast).
skill-raised = Your { $skill } skill increased to { $level }.

## Gear worn out in a fight or by bashing comes off (mw_rpg_bevy wear.rs).
item-broken = { $name } is broken.

## The graphics page (mw_exterior_bevy graphics_page.rs, tunables T5d): the overall preset and its
## groups (keys `sf.graphics_preset`, `sg.*`); options `-<level>`, `custom` shown when the values
## match no level.
-graphics-extremely_low = Extremely Low
-graphics-low = Low
-graphics-medium = Medium
-graphics-high = High
-graphics-ultra = Ultra
-graphics-custom = Custom
set-page-graphics = Graphics
set-graphics-preset = Graphics Preset
set-graphics-preset-extremely_low = { -graphics-extremely_low }
set-graphics-preset-low = { -graphics-low }
set-graphics-preset-medium = { -graphics-medium }
set-graphics-preset-high = { -graphics-high }
set-graphics-preset-ultra = { -graphics-ultra }
set-graphics-preset-custom = { -graphics-custom }
set-graphics-preset-desc = Sets every group below at once. Reads Custom once a group differs. Texture resolution, view distance and global illumination change after a restart; the rest at once.
set-graphics-view-distance = View Distance
set-graphics-view-distance-extremely_low = { -graphics-extremely_low }
set-graphics-view-distance-low = { -graphics-low }
set-graphics-view-distance-medium = { -graphics-medium }
set-graphics-view-distance-high = { -graphics-high }
set-graphics-view-distance-ultra = { -graphics-ultra }
set-graphics-view-distance-custom = { -graphics-custom }
set-graphics-view-distance-desc = How far detail reaches: level of detail, small-object culling and the distant land. The distant land's reach changes after a restart.
set-graphics-shadows = Shadows
set-graphics-shadows-extremely_low = { -graphics-extremely_low }
set-graphics-shadows-low = { -graphics-low }
set-graphics-shadows-medium = { -graphics-medium }
set-graphics-shadows-high = { -graphics-high }
set-graphics-shadows-ultra = { -graphics-ultra }
set-graphics-shadows-custom = { -graphics-custom }
set-graphics-shadows-desc = Sun shadow cascades and reach, soft shadows, lamp shadows and contact shadows.
set-graphics-lighting = Lighting
set-graphics-lighting-extremely_low = { -graphics-extremely_low }
set-graphics-lighting-low = { -graphics-low }
set-graphics-lighting-medium = { -graphics-medium }
set-graphics-lighting-high = { -graphics-high }
set-graphics-lighting-ultra = { -graphics-ultra }
set-graphics-lighting-custom = { -graphics-custom }
set-graphics-lighting-desc = Ambient occlusion and global illumination. Global illumination changes after a restart.
set-graphics-post = Post-processing
set-graphics-post-extremely_low = { -graphics-extremely_low }
set-graphics-post-low = { -graphics-low }
set-graphics-post-medium = { -graphics-medium }
set-graphics-post-high = { -graphics-high }
set-graphics-post-ultra = { -graphics-ultra }
set-graphics-post-custom = { -graphics-custom }
set-graphics-post-desc = Bloom and the anti-aliasing and upscaling mode.
set-graphics-textures = Textures
set-graphics-textures-extremely_low = { -graphics-extremely_low }
set-graphics-textures-low = { -graphics-low }
set-graphics-textures-medium = { -graphics-medium }
set-graphics-textures-high = { -graphics-high }
set-graphics-textures-ultra = { -graphics-ultra }
set-graphics-textures-custom = { -graphics-custom }
set-graphics-textures-desc = Texture resolution and relief (parallax) on surfaces. Texture resolution changes after a restart.
set-graphics-effects = Effects
set-graphics-effects-extremely_low = { -graphics-extremely_low }
set-graphics-effects-low = { -graphics-low }
set-graphics-effects-medium = { -graphics-medium }
set-graphics-effects-high = { -graphics-high }
set-graphics-effects-ultra = { -graphics-ultra }
set-graphics-effects-custom = { -graphics-custom }
set-graphics-effects-desc = Weather on surfaces: puddles, and dry ground where roofs and trees shelter it.
set-graphics-water = Water
set-graphics-water-extremely_low = { -graphics-extremely_low }
set-graphics-water-low = { -graphics-low }
set-graphics-water-medium = { -graphics-medium }
set-graphics-water-high = { -graphics-high }
set-graphics-water-ultra = { -graphics-ultra }
set-graphics-water-custom = { -graphics-custom }
set-graphics-water-desc = The quality of the water surface.
set-graphics-sky = Sky
set-graphics-sky-extremely_low = { -graphics-extremely_low }
set-graphics-sky-low = { -graphics-low }
set-graphics-sky-medium = { -graphics-medium }
set-graphics-sky-high = { -graphics-high }
set-graphics-sky-ultra = { -graphics-ultra }
set-graphics-sky-custom = { -graphics-custom }
set-graphics-sky-desc = Cloud detail.

## Graphics > Advanced (mw_exterior_bevy advanced_page.rs, MF-6): one row per player feature switch,
## generated. A row's label is `set-feature-<switch name, dots and underscores as dashes>` (and
## `-desc`) when given here, else the switch's own label and its tunable's help.
set-page-graphics_advanced = Advanced
set-feature-preset = Preset
set-feature-needs = Needs
set-feature-terrain-blend-enabled = Blend objects into the ground
set-feature-terrain-blend-enabled-desc = Rocks, walls and trees fade softly into the ground where they touch it. Costs some speed.
set-feature-terrain-detail-enabled = Ground relief
set-feature-terrain-detail-enabled-desc = Stones and ruts in the ground close to you stand out instead of looking flat. Costs some speed. Works only with ground textures that come with height maps.

## Save/load screen (mw_saves_bevy menu.rs; fields after OpenMW's savegame dialog). The default
## name is OpenMW's "Day 24 - 16 Last Seed 7 p.m."; reasons `saves-reason-<SaveReason token>`.
saves-reason-quick = Quicksave
saves-reason-auto = Autosave
saves-reason-exit = Exit save
saves-reason-guestleft = Guest left
saves-untitled = Save { $n }
saves-damaged = Damaged save
saves-newer = Save from a newer version
saves-reason-manual = Save
saves-name = { $place } ({ $date })
saves-name-unread = { $kind } { $n }
## A save that does not load: gone past for an older one, offered another for, or refused.
saves-fell-back-damaged = Your newest save is damaged: { $name }. Loaded instead: { $instead }.
saves-fell-back-newer = Your newest save was made by a newer version of the game: { $name }. Loaded instead: { $instead }.
saves-fell-back-other = Your newest save can't be loaded: { $name }. Loaded instead: { $instead }.
saves-fell-back-more = { $n ->
    [one] One more save between them can't be loaded either.
   *[other] { $n } more saves between them can't be loaded either.
}
saves-none = There is no save to load.
saves-no-quick = There is no quicksave to load.
saves-none-loads = None of your saves can be loaded. The newest is { $name }. Nothing was deleted.
saves-no-quick-loads = Your quicksaves can't be loaded. Choose another save from the menu.
saves-load-instead = This save is damaged. Load { $instead } instead?
saves-refused-damaged = This save is damaged, and there is no other one to load in its place.
saves-refused-newer = This save was made by a newer version of the game. Update the game to load it.
saves-refused-other = This save can't be loaded: { $error }
saves-default-name = Day { $day } - { $date } { $month } { $hour } { $half }
saves-am = a.m.
saves-pm = p.m.
## The chosen save's facts: each name stands before its value.
saves-fact-character = Character
saves-fact-level = Level
saves-fact-date = Date
saves-fact-played = Time played
saves-fact-saved = Saved
saves-played = Played { $time }
saves-stamp = { $date } UTC
saves-duration-hour = { $n } h
saves-duration-minute = { $n } min
saves-duration-second = { $n } s
saves-cant-save = Can't save now
saves-cant-load = Can't load during a transition
saves-delete-failed = Delete failed: { $error }
saves-delete-older-left = Deleted, but its older copy is still there: { $error }
mw-month-0 = Morning Star
mw-month-1 = Sun's Dawn
mw-month-2 = First Seed
mw-month-3 = Rain's Hand
mw-month-4 = Second Seed
mw-month-5 = Midyear
mw-month-6 = Sun's Height
mw-month-7 = Last Seed
mw-month-8 = Hearthfire
mw-month-9 = Frostfall
mw-month-10 = Sun's Dusk
mw-month-11 = Evening Star

## HUD (mw_player_bevy hud.rs): bar labels `hud-bar-<id>` (Morrowind's own names), use prompt
## verbs `hud-use-<verb>`.
hud-bar-health = Health
hud-bar-magicka = Magicka
hud-bar-fatigue = Fatigue
hud-bar-breath = Breath
hud-use-talk = Talk
hud-use-open = Open
hud-use-open-owned = Open owned
hud-use-use = Use
hud-use-read = Read
hud-use-take = Take
hud-use-take-owned = Steal
hud-use-carry = Carry
hud-use-throw = Throw
hud-use-put-down = Put down
hud-use-pick = Pick lock
hud-use-probe = Disarm trap
hud-use-ring = Ring
hud-use-unpack = Unpack
hud-use-drink = Drink
hud-use-fill-a-bottle = Fill a bottle
hud-use-cook = Cook
hud-use-pray = Pray

## Main menu (mw_exterior_bevy main_menu.rs): entries `main-menu-<id>`, in Morrowind's order
## (OpenMW mwgui/mainmenu.cpp).
main-menu-continue = Continue
main-menu-new = New Game
main-menu-load = Load Game
main-menu-options = Options
main-menu-quit = Quit

## Pause menu (sf_ui_screens pause_menu.rs):
## the entry back to the front end and its question.
pause-main-menu = Main menu
pause-level-up = Level up
pause-character = Character
pause-magic = Magic
pause-journal = Journal
pause-rest = Rest / Wait
stuck-not-now = Not now. Stand up, climb down or end the fight first.
stuck-no-place = No free ground found near here.
pause-confirm-main-menu = Return to the main menu? Unsaved progress will be lost.
pause-confirm-main-menu-saves = Return to the main menu? Your game is saved first.
pause-confirm-quit = Quit the game? Unsaved progress will be lost.
pause-confirm-quit-saves = Quit the game? Your game is saved first.
## Why a use was refused (mw_rpg_bevy use_outcome.rs).
use-refused-locked = It is locked.
use-refused-trap = A trap went off.
use-refused-unpaid = You do not have what this needs.
use-refused-move-seated = Stand up first.
use-refused-climb-carrying = You need both hands to climb. Put it down first.
use-refused-climb-in-use = Someone is on it already.
use-refused-climb-climbing = Not while you are climbing.
use-refused-move-in-use = Someone is using it.
use-refused-move-heavy = It is too heavy to move.
use-refused-move-stuck = It does not move.
## The touch lab's objects (records/touch.ron): a name is `object-` and the def's id.
object-touch-bell = Bell
object-touch-ladder = Ladder
object-touch-supplies = Supply crate
object-touch-basin = Basin
object-touch-cookpot = Cookpot
object-touch-shrine = Shrine
object-touch-lever = Lever
object-touch-gate = Gate
object-touch-button = Button
object-touch-stuck-lever = Rusty lever
object-touch-mat = Sleeping mat
object-touch-brewing-table = Brewing table
object-touch-drumble = Drumble
object-touch-knocking-board = Knocking board
object-touch-wash-stand = Wash stand
touch-bell-rung = The bell rings out.
touch-supplies-taken = You take a bottle, scrib jelly and bonemeal.
touch-basin-drunk = Cool water. You feel less tired.
touch-basin-filled = You fill the bottle.
touch-cookpot-cooked = The brew thickens into a potion.
touch-shrine-prayed = You feel blessed.
touch-shrine-blessed = You are still blessed. Come back later.
touch-wash-stand-washed = You wash your hands and face.
touch-wash-stand-clean = You have only just washed.
touch-stuck-lever-stuck = The lever has rusted in place. It does not move.

## Notices while leaving (mw_exterior_bevy leave.rs).
leave-saving = Saving...
leave-not-saved = Your game could not be saved. Leave again to go without saving.
leave-went-unsaved = Your game was not saved when you left.
# A save or a door leads to a place no loaded mod has: back at the main menu (mw_exterior_bevy phase.rs).
place-gone = The place to load is not in the loaded content (is a mod missing?); your saves are unchanged.

## After a crash (mw_exterior_bevy crash_report.rs)
crash-report-found = The game stopped unexpectedly last time. A report is at { $path }

## Death screen (sf_ui_screens death_screen.rs).
death-title = You have died
death-load-recent = Load the most recent save
death-respawn = Come back
death-choose-save = Choose a save

## Loading screen (mw_exterior_bevy loading_screen.rs): the hint while the first load compiles the
## known shaders (pipeline-warmup.md W7; a first launch or a new graphics driver).
loading-shaders = Preparing shaders: { $count } left

## Inventory, Carry view (mw_rpg_bevy inventory_ui.rs; records/inventory.ron): the verbs of the footer, the sort
## orders, the framework's Equipped tab (the others are GMSTs) and the stats.
inventory-verb-equip = Equip
inventory-verb-wear = Wear
inventory-verb-hold = Hold
inventory-verb-drop = Drop
inventory-verb-drink = Drink
inventory-verb-eat = Eat
inventory-verb-read = Read
inventory-verb-recharge = Recharge an item
inventory-verb-mix = Mix
inventory-verb-repair = Repair
inventory-verb-take-off = Take off
inventory-verb-sort = Sort
inventory-verb-see-all = See all
inventory-verb-clear-fit = Show all
inventory-fit-only = Only what fits
inventory-empty = Nothing here
inventory-view-wear = Character
inventory-view-carry = Bag
inventory-wear-nothing = Nothing to wear here
inventory-slot-all = All
inventory-slot-helmet = Head
inventory-slot-cuirass = Chest
inventory-slot-left-pauldron = Left shoulder
inventory-slot-right-pauldron = Right shoulder
inventory-slot-left-gauntlet = Left hand
inventory-slot-right-gauntlet = Right hand
inventory-slot-greaves = Legs
inventory-slot-boots = Feet
inventory-slot-shirt = Shirt
inventory-slot-pants = Trousers
inventory-slot-skirt = Skirt
inventory-slot-robe = Robe
inventory-slot-amulet = Neck
inventory-slot-left-ring = Left ring
inventory-slot-right-ring = Right ring
inventory-slot-belt = Belt
inventory-slot-carried-right = Weapon
inventory-slot-carried-left = Shield or light
inventory-slot-ammunition = Arrows and bolts
inventory-tab-all = All
inventory-tab-equipped = Worn
inventory-sort-type = Type
inventory-sort-name = Name
inventory-sort-value = Value
inventory-sort-weight = Weight
inventory-stat-damage = Damage
inventory-stat-armor = Armor
inventory-stat-condition = Condition
inventory-weight = Weight
container-take-all-owned = Steal all
container-owned = { $name } (owned)
inventory-value = Value
inventory-owner = Owner
self-repair-refuse-combat = You can't repair while enemies are fighting you
inventory-refuse-nothing = Nothing to do with it here
inventory-refuse-cannot = You can't use this
inventory-refuse-broken = It is broken and has to be repaired first
inventory-refuse-drop = You can't drop this
inventory-refuse-no-room = There is no ground here to put it on
inventory-refuse-no-model = It would lie there unseen and could not be picked up again
set-theme = Interface theme
set-theme-desc = How menus and the HUD are drawn. Mods can add more themes. A theme whose mod is missing shows as Classic until the mod is back.
theme-morrowind = Classic
theme-quiet = Quiet
theme-not-installed = { $name } (not installed)
set-text-size = Text size
set-text-size-desc = How big the text of the menus, the books and the HUD is drawn. Books get more pages when it grows.
set-interface-size = Interface size
set-interface-size-desc = How big the menus and the HUD are drawn, with their text. In a small window it grows only as far as it fits.
set-hud-layout = HUD layout
set-hud-layout-default = Standard
set-hud-layout-desc = Where the parts of the HUD stand. Mods can add more layouts. What you moved yourself stays where you put it.
hud-layout-not-installed = { $name } (not installed)
hud-part-bars = Health, magicka and fatigue
hud-part-compass = Compass
hud-part-prompt = Action prompt
hud-part-marks = Status notes
hud-part-quest = Followed quest
hud-part-replies = Replies
hud-part-toasts = Messages and subtitles
hud-part-boss = Boss health
hud-part-target = Enemy health
hud-part-crosshair = Crosshair
hud-layout-not-read = Your HUD layout could not be read. The standard one shows, and your file is kept.
hud-edit-part = Part
hud-edit-size = Size
hud-edit-opacity = Opacity
hud-edit-shown = Shown
hud-edit-visible = Yes
hud-edit-hidden = hidden
hud-edit-reset = Reset part
hud-edit-reset-all = Reset all
hud-edit-undo = Undo
hud-edit-keep = Keep
hud-edit-back = Back
hud-edit-confirm-reset = Put every part back where it was at first?
hud-edit-confirm-leave = Leave without keeping your changes?
hud-edit-fixed = This part cannot be moved
hud-edit-not-written = Your layout could not be saved. Try Keep again, or go back without it.
hud-edit-hint-hold = Move
hud-edit-hint-move = Directions: move
hud-edit-hint-let-go = Let go
hud-edit-hint-put-back = Put back
hud-edit-hint-part = Other part
hud-edit-hint-grid = Grid
set-menu-look = Main menu style
set-menu-look-classic = Classic
set-menu-look-modern = Modern
set-menu-look-desc = Classic shows Morrowind's button pictures over its menu video or picture. Modern shows large text, the save Continue opens, and a background of its own.
set-menu-background = Main menu background
set-menu-background-automatic = Automatic
set-menu-background-drawn = Drawn
set-menu-background-original = Original
set-menu-background-desc = Automatic shows a picture or video that is sharp enough, else a plain drawn background. Original shows the game's own, however small.
set-reduce-motion = Reduced motion
set-reduce-motion-desc = Menus fade briefly instead of moving
set-edges-sprint = Sprint blur
set-edges-sprint-desc = Blurs the edges of the picture while you sprint in first person
set-edges-hurt = Damage at the screen edges
set-edges-hurt-desc = Red on the side a blow came from, and a faint red at low health
set-rumble = Controller vibration
set-rumble-desc = The controller shakes on hits, heavy rolls and hard landings
set-edges-hidden = Hidden effect
set-edges-hidden-desc = Darkens the edges of the picture while you sneak unseen

# Why a trip on a travel provider's list cannot be bought
travel-refused-hostiles = Not while enemies are hunting you
travel-refused-operator-absent = Nobody is here to take you
travel-refused-teleport-blocked = Something prevents travel
travel-refused-no-travel = There is no way there from here
travel-refused-undiscovered = You don't know this place yet
travel-refused-needs = You don't have what this trip asks for
travel-refused-cannot-afford = You can't afford this trip
travel-refused-not-aboard = Your party is not all here
travel-refused-unavailable = This trip is not available

# Rest and wait (the rest screen, mw_rpg_bevy rest.rs)
reading-prev = Previous
reading-next = Next
reading-take = Take
reading-take-owned = Steal
reading-close = Close

rest-title = Rest or wait
rest-heading = It is { $time }
rest-note-sleep = You can rest here, or only let the time pass.
rest-note-wait-only = You cannot sleep here. You can only wait.
rest-refused-ground = You cannot rest while swimming or in the air.
rest-refused-enemies = You cannot rest with enemies nearby.
rest-rest = Rest
rest-wait = Wait
rest-ok = OK
rest-hours = { $hours ->
    [one] { $hours } hour
   *[other] { $hours } hours
}
rest-until = { $hours ->
    [one] { $hours } hour, until { $time }
   *[other] { $hours } hours, until { $time }
}

# Character creation's steps (records/chargen.ron).
chargen-step-name = Name
chargen-step-race = Race
chargen-step-sex = Sex
chargen-step-head = Face
chargen-step-hair = Hair
chargen-step-class = Class
chargen-step-birthsign = Birthsign
chargen-step-review = Review
# The creation screen (mw_rpg_bevy::chargen_screen). Records' own names and descriptions are shown as they are.
chargen-question-race = What people do you come from?
chargen-question-sex = Are you a man or a woman?
chargen-question-head = Which face is yours?
chargen-question-hair = How do you wear your hair?
chargen-question-class = What is your trade?
chargen-question-birthsign = Under which sign were you born?
chargen-question-review = Is all of this right?
chargen-question-name = What is your name?
chargen-go-on = Go on
chargen-confirm = Begin
chargen-confirm-change = Become this character
chargen-note-missing = Still to choose:
# The creation's windows, where the player's game has no text of its own for it.
chargen-window-missing = Something is still to choose here.
chargen-back = Back
chargen-next = Next
chargen-ok = OK
chargen-cancel = Cancel
chargen-found = Your answers come to:
# What the answers came to is not in the player's data ($pick: its id).
chargen-found-gone = Your answers come to { $pick }, which this game does not have. Choose another way.
# A class of one's own that could not be kept: the character is not the one that was made.
chargen-class-lost = Your class could not be saved. You start as someone else.
chargen-text-hint = Type a name, or take a suggested one. Suggestions follow your race and sex.
chargen-suggest = Suggest a name
chargen-sex-female = Female
chargen-sex-male = Male
# A head or hair has no name of its own: its number in the list.
chargen-head-option = Face { $n }
chargen-hair-option = Hair { $n }
chargen-skills = Skills
chargen-gives = Gives
chargen-specialization = Specialization
chargen-attributes = Favoured attributes
chargen-major = Major skills
chargen-minor = Minor skills
chargen-health = Health
chargen-magicka = Magicka
chargen-fatigue = Fatigue
chargen-pools = Body and mind
chargen-start-attributes = Attributes
chargen-best-skills = Best skills
chargen-spells = Spells and powers

# The level-up (mw_rpg_bevy::level_up): the screen, the HUD mark and the one message when it becomes ready.
level-up-heading = Level { $level }
level-up-note = { $left ->
    [0] Confirm to advance.
    [one] Choose 1 more attribute.
   *[other] Choose { $left } more attributes.
}
level-up-row = { $value } → { $next }
level-up-confirm = Confirm
level-up-mark = Ready to advance
level-up-ready-menu = You are ready to advance. Level up from the menu.
level-up-ready-sleep = You should rest and meditate on what you've learned.
level-up-ready-other = You are ready to advance.
stat-strength = Strength
stat-intelligence = Intelligence
stat-willpower = Willpower
stat-agility = Agility
stat-speed = Speed
stat-endurance = Endurance
stat-personality = Personality
stat-luck = Luck
# What a stat does, on the level-up and the character sheet (`stat-<key>-about`). A skill's words are the content's.
stat-strength-about = How hard you hit and how much you can carry. Adds to your fatigue.
stat-intelligence-about = How much magicka you have, and how much of it comes back when you sleep. Helps with brewing potions and recharging magic items.
stat-willpower-about = How surely your spells succeed. Adds to your fatigue.
stat-agility-about = Helps with sneaking and with opening locks. Adds to your fatigue.
stat-speed-about = How fast you move.
stat-endurance-about = How much health each new level gives you, and how quickly fatigue and health come back. Adds to your fatigue.
stat-personality-about = How much people like you. It sways what they tell you and what they charge you.
stat-luck-about = Helps a little with almost everything you do.
stat-level-about = Raise your class's skills to come closer to the next level.
stat-health-about = How much harm you can take. At nothing you die.
stat-magicka-about = What casting spells uses up. It comes back when you sleep.
stat-fatigue-about = Your breath. Running, jumping and fighting use it up. The less you have, the worse almost everything goes.
stat-reputation-about = How well known you are. People who have heard of you like you better.
lock-novice = Novice lock
lock-apprentice = Apprentice lock
lock-adept = Adept lock
lock-expert = Expert lock
lock-master = Master lock
lock-unlocked = The lock opens.
lock-failed = It did not work.
lock-tool-broken = Your tool broke.
lock-impossible = This lock cannot be picked.
lock-disarmed = The trap is disarmed.
lock-trap-sprung = The trap goes off.
lock-forced = The lock gives way.
lock-uses = Uses left:
lock-keys = Move the mouse to feel for the spot. Hold the left button to turn. Esc leaves.

## Crime (mw_crime_bevy witness.rs)
crime-reported = Your crime has been reported. Bounty: +{ $amount } gold
crime-stolen-refuse = Some of this is stolen, and the merchant will not buy it. Take it out of the offer to go on.
crime-stolen-confiscate = You offered stolen goods to their owner, who takes them back.

## Casting (mw_rpg_bevy cast/readied.rs)
spell-readied = { $name }
spell-none = You know no spell you can cast.
spell-no-magicka = You do not have enough magicka.
spell-silenced = You are silenced.
spell-recharging = You have already used that power today.
spell-failed = The spell failed.
item-no-charge = The item does not have enough charge.

# The character window (mw_rpg_bevy::character_sheet; sections: records/character_sheet.ron).
character-condition = Condition
character-attributes = Attributes
character-misc = Miscellaneous skills
character-pool = { $now } / { $max }
character-detail-next = { $percent }% of the way to { $next }
character-detail-level = { $now } of { $total } skill increases towards level { $next }
character-detail-changed = { $value } now, { $base } without effects

# Recharging with a soul gem (mw_rpg_bevy::recharge)
recharge-title = Recharge an item
recharge-items = Items short of charge
recharge-about = Every try spends one gem.
recharge-act = Recharge
recharge-gem = Gem in use
recharge-soul = Soul of { $soul }, size { $size }
recharge-gems-left = { $count } left
recharge-none = None of your items is short of charge.
recharge-done = { $item } got { $points ->
    [one] { $points } point
   *[other] { $points } points
} of charge back.
recharge-failed = That did not work. { $item } got no charge, and the soul is gone.
recharge-last-gem = That was your last %s with this soul.
recharge-refuse-combat = You cannot do that while someone is fighting you.
recharge-refuse-empty = This gem holds no soul.

# The magic window (records/magic_window.ron)
magic-title = Magic
magic-powers = Powers
magic-other = Other spells
magic-items = Magic items
magic-scrolls = Scrolls
magic-charge = { $left } / { $full }
magic-pieces = { $count }
magic-cost = { $cost }
magic-cost-chance = { $cost } · { $chance }%
magic-chance = { $chance }%
magic-head-cost = Cost
magic-head-left = Left
magic-fact-cost = Magicka
magic-fact-chance = Chance to succeed
magic-fact-charge = Charge
magic-fact-pieces = You have
magic-effects = Effects
magic-ready = Ready it
magic-is-ready = Ready to cast.
magic-not-yet = Spells that fly at a target cannot be cast yet.
magic-no-effect = This does nothing yet.
magic-words-off = Spells made of words are switched off.
# Magic made of words (records/magic_words.ron): effects, words, spells.
effect-lab-burn = Burn
effect-lab-mend = Mend
effect-lab-ward = Ward
word-self = Self
word-bolt = Bolt
word-touch = Touch
word-flame = Flame
word-mend = Mend
word-stronger = Stronger
word-wide = Wide
word-when-struck = When struck
spell-ember-dart = Ember Dart
spell-great-ember = Great Ember
spell-mending-breath = Mending Breath
spell-ember-ward = Ember Ward
magic-effect-stat = { $effect }: { $stat }
magic-effect-nothing = { $effect } (does nothing yet)
magic-effect-points = { $points ->
    [one] { $points } point
   *[other] { $points } points
}
magic-effect-range-points = { $low } to { $high } points
magic-effect-percent = { $points } %
magic-effect-range-percent = { $low } to { $high } %
magic-effect-metres = { $points } m
magic-effect-range-metres = { $low } to { $high } m
magic-effect-levels = { $points ->
    [one] { $points } level
   *[other] { $points } levels
}
magic-effect-range-levels = { $low } to { $high } levels
magic-effect-times-int = { $points } times Intelligence
magic-effect-range-times-int = { $low } to { $high } times Intelligence
magic-effect-seconds = for { $seconds } s
magic-effect-area = within { $metres } m
magic-on-self = on yourself
magic-on-touch = on touch
magic-on-target = on a target

# An item's magic in its description: how it is cast, then the effects (magic-effect-*)
item-magic-once = Cast once, then used up
item-magic-strike = Cast when it strikes
item-magic-use = Cast when used
item-magic-constant = Works while worn
item-magic-charge = { $how }, charge { $charge }

# The list services (mw_rpg_bevy dialogue/service_list_screen.rs)
service-train-act = Learn
service-train-note = Training takes { $n } hours.
service-travel-act = Travel
service-repair-act = Repair
service-spells-act = Buy
service-repair-empty = You have nothing that needs repair.
service-repair-done = { $entry } repaired for { $price }.
service-spells-empty = This person has nothing more to teach you.
service-spells-done = You learned { $entry } for { $price }.

# The map (mw_rpg_bevy::map_ui).
map-pin = Pin
map-unpin = Remove pin
map-pins-full = No more pins fit on the map.
map-none = There is no map of this place.
map-not-baked = This map has not been drawn yet. Close the game and run: bevyrrowind bake --only-map

# Brewing (alchemy_screen.rs). The refusals and the results use the game's own words where its data has them.
alchemy-title = Brew a potion
alchemy-ingredients = Your ingredients
alchemy-matches = Go with your choice
alchemy-others = Other ingredients
alchemy-slots = In the mortar
alchemy-add = Add
alchemy-remove = Take out
alchemy-no-ingredients = You carry no other ingredients.
alchemy-slot-empty = Empty
alchemy-count = { $count }
alchemy-potion = Potion
alchemy-no-effects = Choose ingredients that have an effect in common.
alchemy-too-weak = You are not skilled enough for these.
alchemy-effect-shared = Also in your choice
alchemy-effects-hidden = { $count ->
    [one] One effect you cannot tell yet
   *[other] { $count } effects you cannot tell yet
}
alchemy-chance = { $chance }%
alchemy-name = Name
alchemy-name-unknown = Unknown potion
alchemy-amount = Brew { $count } of { $most }
alchemy-brew = Brew
alchemy-made = Made { $made } of { $tried }.
alchemy-made-none = The brew failed. The ingredients are used up.
alchemy-no-mortar = You need a mortar and pestle.
alchemy-too-few = Choose at least two ingredients.
alchemy-no-name = Give the potion a name.
alchemy-nothing-in-common = These ingredients have no effect in common.
alchemy-full = All four places are taken.
alchemy-impossible = This cannot be brewed.
alchemy-refuse-combat = You can't brew while enemies are fighting you

# Repairing one's own gear (self_repair_screen.rs). The game's own words come first where its data has them.
self-repair-title = Repair
self-repair-about = Every try takes one use of the tool.
self-repair-pieces = Damaged gear
self-repair-fact-condition = Condition
self-repair-condition = { $condition } / { $best }
self-repair-tool = Tool in use
self-repair-tool-none = None
self-repair-tool-state = { $uses-word }: { $uses }, { $quality-word }: { $quality }
self-repair-uses = Uses
self-repair-quality = Quality
self-repair-mended = { $item }: { $result } (+{ $points })
self-repair-missed = { $item }: { $result }
self-repair-success = Repair successful.
self-repair-failed = Repair failed.
self-repair-used-up = Your { $tool } is used up.
self-repair-nothing-left = You have nothing left that needs repair.
self-repair-no-tool = You have no other tool of this kind.
self-repair-impossible = This cannot be repaired.

# Spellmaking (dialogue/spellmaking.rs). The game's own words come first where its data has them.
spellmaking-title = Spellmaking
spellmaking-effects = Effects you know
spellmaking-no-effects = You know no effect that can be put into a spell.
spellmaking-spell = The spell
spellmaking-empty = Choose an effect to begin.
spellmaking-which-skill = Which skill?
spellmaking-which-attribute = Which attribute?
spellmaking-cancel = Cancel
spellmaking-range = Range
spellmaking-range-self = Self
spellmaking-range-touch = Touch
spellmaking-range-target = Target
spellmaking-lowest = Lowest strength
spellmaking-highest = Highest strength
spellmaking-duration = Duration
spellmaking-duration-value = { $seconds } s
spellmaking-area = Area
spellmaking-area-value = { $feet } ft
spellmaking-remove = Remove
spellmaking-done = Done
spellmaking-cost = Magicka
spellmaking-price = Price
spellmaking-chance = Chance
spellmaking-chance-value = { $chance }%
spellmaking-gold = Your gold
spellmaking-name = Name
spellmaking-buy = Buy
spellmaking-close = Close
spellmaking-missing-effect = Choose an effect first.
spellmaking-missing-name = Give the spell a name.
spellmaking-no-cost = This spell would cost nothing to cast.
spellmaking-no-gold = You do not have enough gold.
spellmaking-full = A spell can have no more effects.
spellmaking-twice = That effect is in the spell already.
spellmaking-not-offered = That effect cannot be used.
spellmaking-known = You know this spell already.
spellmaking-impossible = This spell cannot be made.
spellmaking-refuse-combat = Not while enemies are fighting you

# Bows (mw.combat.ranged.enabled)
shot-no-ammo = You have no ammunition equipped
shot-wrong-ammo = This ammunition does not fit your weapon

# The menus' button legend (pad)
legend-select = Select
legend-previous = Previous
legend-next = Next
legend-zoom-in = Zoom in
legend-zoom-out = Zoom out
legend-less = Less
legend-more = More
legend-clear = Clear
legend-deal = The deal
legend-move = Move
legend-turn = Turn (hold)
legend-auto = Try your luck

# The fixed words of the engine's screens (sf_ui_screens stock_words.rs has each one's id; those not here are with their
# screen above).
dialogue-goodbye = Goodbye
dialogue-journal-updated = Your journal has been updated.
journal-empty = Nothing written yet.
journal-none = Nothing here yet.
journal-tab-journal = Journal
journal-tab-quests = Quests
journal-tab-topics = Topics
journal-quests-active = Active
journal-quests-finished = Finished
journal-quests-all = All
book-prev = <
book-next = >
keybinds-press = Press an input...
keybinds-conflict = { $input } is also bound to { $action }.
keybinds-swap = Swap
keybinds-unbind = Unbind the other
keybinds-keep-both = Keep both
keybinds-cancel = Cancel
keybinds-reset = Reset
keybinds-reset-all = Reset all
keybinds-hold = Hold
keybinds-toggle = Toggle
keybinds-unbound = -
keybinds-kbm = Keyboard / mouse
keybinds-gamepad = Gamepad
inventory-split = Split stack
inventory-split-ok = OK
inventory-money = Gold
container-take-all = Take all
container-take-count = How many?
container-inventory = Inventory
container-verb-take = Take
container-verb-put = Put
container-other-side = Other side
saveload-save-title = Save game
saveload-load-title = Load game
saveload-save = Save
saveload-load = Load
saveload-delete = Delete
saveload-back = Back
saveload-yes = Yes
saveload-new = New save
saveload-empty = No saves yet.
saveload-damaged = Unreadable
saveload-confirm-overwrite = Overwrite "{ $name }"?
saveload-confirm-delete = Delete "{ $name }"? This cannot be undone.
pause-title = Paused
pause-resume = Resume
pause-save = Save game
pause-load = Load game
pause-options = Options
pause-quit = Quit
pause-no = No
main-confirm-quit = Quit the game?
options-keybinds = Key bindings
options-on = On
options-off = Off
options-reset-page = Reset page
options-confirm-reset-page = Reset the settings on this page to their defaults?
trade-title = Barter
service-price = Price
trade-buying = Buying
trade-selling = Selling
trade-nothing-chosen = Nothing chosen yet.
trade-several = { $name } ({ $n })
trade-not-traded = not traded
trade-all-staged = in the deal
service-your-gold = Your gold
trade-purse = { $n } gold
trade-unlimited = Plenty of gold
trade-you-pay = You pay { $n }
trade-you-receive = You receive { $n }
trade-even = Even trade
trade-reset = Reset
trade-accept = Accept
service-cancel = Cancel
trade-how-many = How many?
trade-not-enough-gold = Not enough gold.
trade-merchant-cant-afford = The merchant can't afford that.
trade-haggle-refused = The merchant refuses your offer.
service-refused = The merchant won't do that.
trade-deal-done = Deal done.
service-confirm-buy = Buy { $entry } for { $price }?
service-bought = { $entry } bought for { $price }.
service-too-expensive = Too expensive
service-hours = { $n } h
service-travel-time = Travel time
service-level = Level
service-level-change = { $from } to { $to }
service-condition = Condition
service-gold-left = Gold left
service-empty = Nothing on offer.
service-close = Close

# What saving and loading say when they are done (mw_saves_bevy lib.rs).
saves-done-quick = Quicksaved
saves-done = Saved
saves-failed = Save failed: { $error }
saves-loaded = Loaded

# The first start (docs/specs/setup.md). The screen's fixed words (sf_ui_screens setup_labels.rs).
setup-never-title = Before the first game
setup-never-note = The game prepares its world once from your installed game. Nothing in that folder is changed.
setup-stopped-note = It goes on where it stopped. What is finished stays.
setup-changed-title = Your mods have changed
setup-changed-note = Only what the change touches is prepared again.
setup-again-title = Prepare again
setup-again-note = Everything is looked over. What is missing, or was made from files that have changed since, is made anew; the rest stays.
setup-looked-at = It was not found. Looked at:
setup-place = { $origin }: { $path }
setup-place-own = Your own choice: { $path }
setup-folder-hint = Type or paste the folder, drop it on the window, or pick it below.
setup-folders-in = In { $path }:
setup-drives = Drives:
setup-no-folders = No folders in { $path }.
setup-more-folders = { $n } more are not shown. Type the folder instead.
setup-reading = Reading...
setup-up = { "" }.. up
setup-looking = Looking at the folder...
setup-refused = { $path }: { $reason }
setup-incomplete = This copy seems incomplete. Not in it: { $what }. You can go on, but what comes from there may be missing in the game.
setup-working-title = Preparing the world
setup-stop-note = You can stop or close the game at any moment. Next time it goes on from here.
setup-stopping = Stopping...
setup-left-unknown = Working out the time left
setup-left-under-one = Less than a minute left
setup-left-one = About a minute left
setup-left-many = About { $n } minutes left
setup-left-most-one = At most a minute left
setup-left-most-many = At most { $n } minutes left
setup-failed-title = One step did not work
setup-failed-line = { $step }: { $reason }
setup-failed-note = What is finished stays.
setup-finished = Everything is ready
setup-no-folder = This folder is not there.
setup-lacks = This is not the right folder: { $what } is not in it.
setup-broke-off = It broke off: { $words }
setup-unfinished = It ended, but not everything was done.
setup-wrong-step = This step is not set up right: { $words }.
setup-no-thread = The system did not let it begin: { $words }
setup-wrong-file = A file could not be read or written: { $words }
setup-wrong-records = The game's own list of what to prepare could not be read ({ $words }). Installing the game again may help.
setup-prepare = Prepare
setup-go-on = Go on
setup-start-without = Start without it
setup-start-anyway = Start anyway
setup-other-folder = Another folder
setup-other-folder-of = Another folder: { $step }
setup-take = Take this folder
setup-keep = Back
setup-skip = Go on without it
setup-stop = Stop
setup-try-again = Try again
setup-quit = Quit

# Its steps (records/setup_steps.ron) and where the game was looked for (mw_boot_bevy first_start.rs).
setup-morrowind = Morrowind
setup-morrowind-note = This game runs on your own copy of Morrowind. Give the folder it is installed in.
setup-morrowind-missing = Morrowind.esm
setup-world = The world
setup-world-note = The land, its models and its paths, made once from your own copy.
setup-origin-given = Given at the start
setup-origin-registry = Windows' list of installed programs
setup-origin-steam = Steam
setup-stage-content = Reading the game's files
setup-stage-models = Models
setup-stage-places = The ground, the people, the textures and everything in its place
setup-stage-distance = The distant land, the map, rivers and seas
setup-stage-finish = Writing it all down
