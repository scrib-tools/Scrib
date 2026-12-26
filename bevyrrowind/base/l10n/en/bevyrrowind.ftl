# Bevyrrowind's UI strings (builtin mod `bevyrrowind`, locale en). The keybinds screen labels each
# action with the Fluent message `keybind-<context>-<action>` (sf_ui keymap convention); a
# translation ships `l10n/<locale>/bevyrrowind.ftl` with the same ids.
# Names follow Morrowind's own Controls menu where it has the control (Move Forward, Activate,
# Run, Sneak, Jump, Toggle POV), modern wording otherwise.

## Gameplay (controls.rs)
keybind-gameplay-move_forward = Forward
keybind-gameplay-move_back = Back
keybind-gameplay-move_left = Left
keybind-gameplay-move_right = Right
keybind-gameplay-move = Move
keybind-gameplay-look = Look around
keybind-gameplay-zoom = Zoom
keybind-gameplay-jump = Jump
keybind-gameplay-sprint = Dodge (tap) or sprint (hold)
keybind-gameplay-sneak = Sneak
keybind-gameplay-walk = Walk
keybind-gameplay-use = Activate
keybind-gameplay-use_secondary = Second action
keybind-gameplay-toggle_view = First or third person
keybind-gameplay-zoom_hold = Change view (tap) or zoom (hold)
keybind-gameplay-inventory = Inventory
keybind-gameplay-character = Character
keybind-gameplay-journal = Journal
keybind-gameplay-attack = Attack
keybind-gameplay-heavy_attack = Heavy attack
keybind-gameplay-guard = Guard
keybind-gameplay-ready_weapon = Draw or sheathe weapon
keybind-gameplay-cast = Cast spell
keybind-gameplay-next_spell = Next spell
keybind-gameplay-whistle = Whistle for your mount
keybind-gameplay-lock_on = Lock on
keybind-gameplay-quicksave = Quick save
keybind-gameplay-quickload = Quick load

## Interaction list (open while Activate is held)
keybind-interact_list-scroll = Scroll
keybind-interact_list-next = Next choice
keybind-interact_list-previous = Previous choice
keybind-interact_list-back = Close the list
keybind-interact_list-point = Point

## Quick replies (mw_rpg_bevy dialogue/replies.rs; sf_rpg_ui REPLY_ACTIONS)
keybind-quick_replies-reply_1 = First answer
keybind-quick_replies-reply_2 = Second answer
keybind-quick_replies-reply_3 = Third answer
keybind-quick_replies-reply_4 = Fourth answer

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
dialogue-standing = Disposition { $value }/{ $highest }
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
keybind-ui-nav_up = Up
keybind-ui-nav_down = Down
keybind-ui-nav_left = Left
keybind-ui-nav_right = Right
keybind-ui-nav_stick = Move
keybind-ui-scroll_stick = Scroll
keybind-ui-confirm = Select
keybind-ui-back = Back
keybind-ui-tab_prev = Previous tab
keybind-ui-tab_next = Next tab
keybind-ui-context_1 = First extra action
keybind-ui-context_2 = Second extra action
keybind-ui-context_3 = Third extra action
keybind-ui-context_4 = Fourth extra action
keybind-ui-switch_view = Switch view
keybind-ui-open_menu = Menu
keybind-ui-open_map = Map

## Options screen (sf_ui settings; pause_menu.rs). Pages `set-page-<page>`; the framework's audio
## page labels each bus `set-audio-<bus>-volume` / `-muted` (sf_ui `AUDIO_BUSES`).
set-page-audio = Sound
set-audio-master-volume = Master volume
set-audio-music-volume = Music
set-audio-sfx-volume = Effects
set-audio-voice-volume = Voices
set-audio-ambience-volume = Ambience
set-audio-ui-volume = Menus
set-audio-movie-volume = Videos
## Descriptions (`<label>-desc`), shown in the options screen's description pane.
set-audio-master-volume-desc = How loud the whole game is. At 0 it is silent.
set-audio-music-volume-desc = How loud the music is.
set-audio-sfx-volume-desc = Fights, spells, footsteps and doors.
set-audio-voice-volume-desc = What people say.
set-audio-ambience-volume-desc = Wind, water, crowds and animals.
set-audio-ui-volume-desc = Clicks and other sounds of the menus.
set-audio-movie-volume-desc = The intro and other videos.

## The options screen's description pane (sf_ui_screens `ScreenLabels`; pause_menu.rs).
options-restart = Applies after restart
options-default = Default
## Settings that wait for Apply: the footer's buttons, leaving without applying, the countdown after Apply.
options-apply = Apply
options-revert = Revert
options-confirm-leave = Discard the changes you haven't applied?
options-confirm-keep = Keep these settings? Reverting in { $seconds } s
options-keep = Keep

## The interface page: the intro videos choice (sf_ui `INTRO_VIDEOS_KEY`; options `-<id>`).
set-page-interface = Interface
set-intro-videos = Intro videos
set-intro-videos-first_launch = First start only
set-intro-videos-always = Always
set-intro-videos-off = Off
set-intro-videos-desc = The videos before the main menu.
set-inventory-cell = Item size
set-inventory-cell-desc = How large items are shown in your inventory. Smaller shows more at once.

## The display page (superfargoth/base/framework/ui/display.ron; mw_exterior_bevy display_page.rs).
set-page-display = Display
set-window-mode = Window mode
set-window-mode-borderless = Borderless
set-window-mode-windowed = Windowed
set-window-mode-desc = Borderless fills the monitor. Windowed plays in a window you can move and resize.
set-monitor = Monitor
set-monitor-auto = Automatic
set-monitor-desc = Which monitor the game is on. Automatic leaves it to the system.
set-monitor-single = Only one monitor is connected.
set-resolution = Window size
set-resolution-auto = Automatic
set-resolution-desc = In pixels. Automatic picks one that suits the monitor.
set-resolution-borderless = Borderless always fills the monitor.
set-vsync = Vertical sync
set-vsync-desc = Keeps the picture from tearing. Off reacts a little faster.

## The gameplay page (sf_combat_bevy settings.rs, C28c / C30a): difficulty, assists, the enemy bars.
set-page-gameplay = Gameplay
set-combat-rules = Combat rules
set-combat-rules-morrowind = Morrowind
set-combat-rules-modern = Modern
set-combat-rules-desc = Morrowind counts damage as the original did, but a blow that touches always lands; Modern counts it in a newer way.
set-damage-slider = Damage difficulty
set-damage-slider-desc = Higher: enemies hurt you more and you hurt them less.
set-combat-difficulty = Enemy attacks
set-combat-difficulty-story = Story
set-combat-difficulty-normal = Normal
set-combat-difficulty-hard = Hard
set-combat-difficulty-desc = How many enemies attack at once and how fast; with Modern combat rules also how much blows hurt.
set-combat-assist-slow-windups = Slower enemy attacks
set-combat-assist-slow-windups-desc = You get more time to see a blow coming.
set-combat-assist-wide-parry = Easier parrying
set-combat-assist-wide-parry-desc = A block raised a little early or late still parries.
set-combat-assist-early-buffer = Early presses count
set-combat-assist-early-buffer-desc = A button pressed just before the last move ends still does its move.
set-combat-hud-enemy-bars = Enemy health bars
set-combat-hud-enemy-bars-desc = Above the enemy you fight, and at the bottom of the screen for a boss.
set-combat-hud-poise = Enemy stagger bar
set-combat-hud-poise-desc = A bar under the health bar. When it is full, the enemy staggers.

## The player's view (base/ui/options.ron; tunables `camera.look.*`, `camera.fov_deg`).
set-mouse-sensitivity = Mouse sensitivity
set-mouse-sensitivity-desc = How fast the mouse turns the view.
set-stick-sensitivity = Controller sensitivity
set-stick-sensitivity-desc = How fast the right stick turns the view.
set-invert-y = Invert Y-axis
set-invert-y-desc = Moving the mouse or the stick up looks down.
set-fov = Field of view
set-fov-desc = How much you see at once, in degrees from top to bottom.
set-head-bob = Head bob
set-head-bob-desc = How much your steps and landings move the view in first person. 0 % keeps it still.

## Automatic saves (base/ui/options.ron; tunables `save.*`).
set-autosave-interval = Autosave every (minutes)
set-autosave-interval-desc = Counts the time you play. 0 turns it off.
set-autosave-travel = Autosave after travel
set-autosave-travel-desc = When you come through a door or end a journey.
set-autosave-rest = Autosave after rest
set-autosave-rest-desc = When you finish resting or waiting.
set-autosave-exit = Save on quit
set-autosave-exit-desc = Also when you go back to the main menu.
set-hud-arrange = Arrange the HUD
set-hud-arrange-desc = Move the parts of the HUD, make them larger or smaller, or hide them.
set-stuck = I am stuck
set-stuck-desc = Puts you on the nearest free ground. Not in a fight, seated or climbing.
set-prepare-again = Prepare the world again
set-prepare-again-desc = The game restarts and looks over the world it prepared. Missing or outdated parts are made again. You can stop at any time.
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
# The options' own headings (`set-group-<id>`, the groups of `records/option_pages.ron`).
set-group-preset = Overall
set-group-screen = Screen
set-group-quality = Detailed settings
set-group-details = Extras
set-group-volume = Volume
set-group-keys = Keys and buttons
set-group-view = Camera
set-group-pad = Controller
set-group-fight = Combat
set-group-saves = Saving
set-group-help = Help
set-group-reading = Reading
set-group-hud = HUD
set-group-edges = Screen effects
set-group-menu = Menus
set-page-controls = Controls
set-keybinds = Key bindings
set-keybinds-desc = Which key or button does what.
set-feature-groundcover-enabled = Grass and flowers
set-feature-groundcover-enabled-desc = Grass, ferns and flowers on the ground.
set-feature-sky-froxels-enabled = Volumetric fog
set-feature-sky-froxels-enabled-desc = Rays of sun, and lamps that light up the fog.
set-feature-water-caustics = Water caustics
set-feature-water-caustics-desc = The pattern that waves throw on what lies under water.
set-feature-water-shafts = Underwater light rays
set-feature-water-shafts-desc = Beams of sunlight when you dive.
set-feature-water-lens = Water drops on screen
set-feature-water-lens-desc = For a few seconds after you come up from the water.
set-sun-glare = Sun glare
set-sun-glare-desc = The bright glow around the sun.
set-sun-glare-strength = Sun glare strength
set-sun-glare-strength-desc = How bright the glow around the sun is.
set-skin = Skin
set-skin-natural = Natural
set-skin-painted = Painted
set-skin-desc = Painted has a warmer glow on skin and brighter eyes.

set-page-graphics = Graphics
set-graphics-preset = Quality
set-graphics-preset-extremely_low = { -graphics-extremely_low }
set-graphics-preset-low = { -graphics-low }
set-graphics-preset-medium = { -graphics-medium }
set-graphics-preset-high = { -graphics-high }
set-graphics-preset-ultra = { -graphics-ultra }
set-graphics-preset-custom = { -graphics-custom }
set-graphics-preset-desc = Sets all the detailed settings at once.
set-graphics-view-distance = View distance
set-graphics-view-distance-extremely_low = { -graphics-extremely_low }
set-graphics-view-distance-low = { -graphics-low }
set-graphics-view-distance-medium = { -graphics-medium }
set-graphics-view-distance-high = { -graphics-high }
set-graphics-view-distance-ultra = { -graphics-ultra }
set-graphics-view-distance-custom = { -graphics-custom }
set-graphics-view-distance-desc = How far away things are still drawn in detail.
set-graphics-shadows = Shadows
set-graphics-shadows-extremely_low = { -graphics-extremely_low }
set-graphics-shadows-low = { -graphics-low }
set-graphics-shadows-medium = { -graphics-medium }
set-graphics-shadows-high = { -graphics-high }
set-graphics-shadows-ultra = { -graphics-ultra }
set-graphics-shadows-custom = { -graphics-custom }
set-graphics-shadows-desc = How sharp shadows are and how far away they are drawn.
set-graphics-lighting = Lighting
set-graphics-lighting-extremely_low = { -graphics-extremely_low }
set-graphics-lighting-low = { -graphics-low }
set-graphics-lighting-medium = { -graphics-medium }
set-graphics-lighting-high = { -graphics-high }
set-graphics-lighting-ultra = { -graphics-ultra }
set-graphics-lighting-custom = { -graphics-custom }
set-graphics-lighting-desc = Light that bounces off walls, and soft shade in corners.
set-graphics-post = Anti-aliasing and bloom
set-graphics-post-extremely_low = { -graphics-extremely_low }
set-graphics-post-low = { -graphics-low }
set-graphics-post-medium = { -graphics-medium }
set-graphics-post-high = { -graphics-high }
set-graphics-post-ultra = { -graphics-ultra }
set-graphics-post-custom = { -graphics-custom }
set-graphics-post-desc = Smooth edges, and the glow around bright light.
set-graphics-textures = Textures
set-graphics-textures-extremely_low = { -graphics-extremely_low }
set-graphics-textures-low = { -graphics-low }
set-graphics-textures-medium = { -graphics-medium }
set-graphics-textures-high = { -graphics-high }
set-graphics-textures-ultra = { -graphics-ultra }
set-graphics-textures-custom = { -graphics-custom }
set-graphics-textures-desc = How sharp surfaces are up close.
set-graphics-effects = Effects
set-graphics-effects-extremely_low = { -graphics-extremely_low }
set-graphics-effects-low = { -graphics-low }
set-graphics-effects-medium = { -graphics-medium }
set-graphics-effects-high = { -graphics-high }
set-graphics-effects-ultra = { -graphics-ultra }
set-graphics-effects-custom = { -graphics-custom }
set-graphics-effects-desc = Puddles in the rain, and dry ground under roofs and trees.
set-graphics-water = Water
set-graphics-water-extremely_low = { -graphics-extremely_low }
set-graphics-water-low = { -graphics-low }
set-graphics-water-medium = { -graphics-medium }
set-graphics-water-high = { -graphics-high }
set-graphics-water-ultra = { -graphics-ultra }
set-graphics-water-custom = { -graphics-custom }
set-graphics-water-desc = How detailed the surface of the water is.
set-graphics-sky = Sky
set-graphics-sky-extremely_low = { -graphics-extremely_low }
set-graphics-sky-low = { -graphics-low }
set-graphics-sky-medium = { -graphics-medium }
set-graphics-sky-high = { -graphics-high }
set-graphics-sky-ultra = { -graphics-ultra }
set-graphics-sky-custom = { -graphics-custom }
set-graphics-sky-desc = How detailed the clouds are.

## Graphics > Advanced (mw_exterior_bevy advanced_page.rs, MF-6): one row per player feature switch,
## generated. A row's label is `set-feature-<switch name, dots and underscores as dashes>` (and
## `-desc`) when given here, else the switch's own label and its tunable's help.
set-page-graphics_advanced = Advanced
set-feature-preset = Preset
set-feature-needs = Needs
set-feature-terrain-blend-enabled = Terrain blending
set-feature-terrain-blend-enabled-desc = Rocks, walls and trees fade into the ground where they touch it.
set-feature-terrain-detail-enabled = Ground relief
set-feature-terrain-detail-enabled-desc = Stones and ruts near you stand out. Needs ground textures with height maps, and some speed.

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
saves-fell-back-damaged = Your newest save ({ $name }) is damaged. Loaded { $instead } instead.
saves-fell-back-newer = Your newest save ({ $name }) was made by a newer version of the game. Loaded { $instead } instead.
saves-fell-back-other = Your newest save ({ $name }) can't be loaded. Loaded { $instead } instead.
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
saves-cant-load = Can't load right now. Try again in a moment.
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
hud-use-open-owned = Open (not yours)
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
# The game's name, large over the entries.
main-menu-title = Morrowind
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
pause-rest = Rest or wait
pause-others = Play together
stuck-not-now = You can't do this while seated, climbing or fighting.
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
use-refused-ride-carrying = Put down what you are carrying first.
use-refused-ride-riding = Not while you are riding.
ride-no-room = There is no room to get off here.
ride-no-mount = You have no mount to call.
ride-too-far = Your mount does not hear you.
ride-no-way = Your mount cannot get to you.
use-refused-move-in-use = Someone is using it.
use-refused-move-heavy = It is too heavy to move.
use-refused-move-stuck = It does not move.
## The touch lab's objects (records/touch.ron): a name is `object-` and the def's id.
object-touch-bell = Bell
object-fire-crate = Crate
object-fire-pit = Fire pit
object-fire-lamp = Lamp
object-touch-ladder = Ladder
object-mount-strider = Strider
object-mount-hauler = Hauler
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
leave-not-saved = Your game could not be saved. Choose it again to leave without saving.
leave-went-unsaved = Your game was not saved when you left.
# A save or a door leads to a place no loaded mod has: back at the main menu (mw_exterior_bevy phase.rs).
place-gone = Could not load: this place is not in the game. A mod may be missing. Your saves are unchanged.

## After a crash (mw_exterior_bevy crash_report.rs)
crash-report-found = The game stopped unexpectedly last time. A report is at { $path }

## Death screen (sf_ui_screens death_screen.rs).
death-title = You have died
death-load-recent = Load last save
death-respawn = Respawn
death-choose-save = Choose a save

## Loading screen (mw_exterior_bevy loading_screen.rs): the hint while the first load compiles the
## known shaders (pipeline-warmup.md W7; a first launch or a new graphics driver).
# What it says else; with the place's name when a journey leads there.
loading = Loading
loading-place = Loading { $place }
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
inventory-view-wear = Equipment
inventory-view-carry = Inventory
inventory-wear-nothing = Nothing you carry fits here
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
inventory-tab-equipped = Equipped
inventory-sort-type = Type
inventory-sort-name = Name
inventory-sort-value = Value
inventory-sort-weight = Weight
inventory-stat-damage = Damage
inventory-stat-armor = Armor
inventory-stat-condition = Condition
inventory-weight = Weight
container-take-all-owned = Steal all
container-owned = { $name } (not yours)
inventory-value = Value
inventory-owner = Owner
self-repair-refuse-combat = You can't repair while enemies are fighting you
inventory-refuse-nothing = You can't use this here
inventory-refuse-cannot = You can't use this
inventory-refuse-broken = It is broken and has to be repaired first
inventory-refuse-drop = You can't drop this
inventory-refuse-no-room = There is no room to drop it here
inventory-refuse-no-model = You can't drop this. It would be lost.
set-theme = Theme
set-theme-desc = How menus and the HUD look. Mods can add more.
theme-morrowind = Classic
set-frames = Frames
set-frames-default = Standard
set-frames-desc = Around windows, boxes and buttons. Quiet and Classic keep their own.
frames-original = Original
frames-closest = Redrawn
frames-grey = Redrawn, black and white
theme-quiet = Quiet
theme-golden = Golden
theme-not-installed = { $name } (not installed)
set-text-size = Text size
set-text-size-desc = Menus, books and the HUD.
set-interface-size = Interface size
set-interface-size-desc = Menus and the HUD, with their text.
set-hud-layout = HUD layout
set-hud-layout-default = Standard
set-hud-layout-desc = Where the parts of the HUD stand. What you moved yourself stays there.
set-talk-layout = Conversation layout
set-talk-layout-desc = Where the words and topics stand while you talk to someone.
talk-layout-column = Column
set-type-keys = On-screen keyboard
set-type-keys-desc = The order of the letters when you type with a controller.
hud-layout-not-installed = { $name } (not installed)
hud-part-bars = Health, magicka and fatigue
hud-part-compass = Compass
hud-part-prompt = Action prompt
hud-part-marks = Status notes
hud-part-quest = Tracked quest
hud-part-replies = Quick answers
hud-part-toasts = Messages
hud-part-subtitles = Subtitles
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
hud-edit-confirm-reset = Reset every part of the HUD to its default? Your layout changes will be lost.
hud-edit-confirm-leave = Leave without keeping your changes?
hud-edit-fixed = This part cannot be moved
hud-edit-not-written = Your layout could not be saved. Try Keep again, or go back without it.
hud-edit-hint-hold = Move
hud-edit-hint-move = Directions: move
hud-edit-hint-let-go = Let go
hud-edit-hint-put-back = Cancel move
hud-edit-hint-part = Change part
hud-edit-hint-grid = Grid
set-menu-look = Main menu style
set-menu-look-classic = Classic
set-menu-look-modern = Modern
set-menu-look-desc = Classic has Morrowind's own buttons and video.
set-menu-background = Main menu background
set-menu-background-automatic = Automatic
set-menu-background-drawn = Drawn
set-menu-background-original = Original
set-menu-background-desc = Original shows Morrowind's own picture, however small it is.
set-reduce-motion = Reduced motion
set-reduce-motion-desc = Menus fade instead of moving.
set-edges-sprint = Sprint blur
set-edges-sprint-desc = Blurs the edges of the picture while you sprint in first person.
set-edges-hurt = Damage indicator
set-edges-hurt-desc = The edge glows on the side a blow came from, and faintly at low health.
set-rumble = Vibration
set-rumble-desc = On hits, heavy rolls and hard landings.
set-edges-hidden = Sneak indicator
set-edges-hidden-desc = The edges darken while you sneak unseen.

# Why a trip on a travel provider's list cannot be bought
travel-refused-hostiles = You can't travel while enemies are hunting you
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
rest-note-sleep = You can rest or wait here.
rest-note-unsafe = It is not safe here. You may be attacked in your sleep.
rest-note-wait-only = You cannot sleep here. You can only wait.
rest-refused-ground = You cannot rest while swimming or in the air.
rest-refused-enemies = You cannot rest with enemies nearby.
rest-rest = Rest
rest-wait = Wait
rest-ok = OK
rest-visitor-woke = Something wakes you.
rest-visitor-came = Somebody comes near.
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
chargen-step-person = Build
chargen-step-head = Face
chargen-step-hair = Hair
chargen-step-class = Class
chargen-step-birthsign = Birthsign
chargen-step-review = Review
# The creation screen (mw_rpg_bevy::chargen_screen). Records' own names and descriptions are shown as they are.
chargen-question-race = What people do you come from?
chargen-question-sex = Are you a man or a woman?
chargen-question-person = Whose build is yours?
chargen-question-head = Which face is yours?
chargen-question-hair = How do you wear your hair?
chargen-question-class = What is your trade?
chargen-question-birthsign = Under which sign were you born?
chargen-question-review = Is all of this right?
chargen-question-name = What is your name?
# Shaping a person. A person and a slider are records: chargen-person-<id>, chargen-slider-<id>, dashes for underscores.
chargen-shape-from = Start from
chargen-shape-like = A little like
chargen-shape-how-much = How much
chargen-shape-further = Shape further
chargen-shape-part = Part
chargen-shape-own = Morrowind's own look
chargen-shape-now = As you are
chargen-shape-nobody = Nobody
chargen-shape-percent = { $n } %
chargen-part-body = Body
chargen-part-proportions = Proportions
chargen-part-face = Face
chargen-person-hunter = Hunter
chargen-person-smith = Smith
chargen-person-scholar = Scholar
chargen-person-innkeeper = Innkeeper
chargen-person-old-soldier = Old soldier
chargen-person-scout = Scout
chargen-person-guard = Guard
chargen-person-singer = Singer
chargen-person-farmer = Farmer
chargen-person-grandmother = Grandmother
chargen-slider-height = Height
chargen-slider-weight = Weight
chargen-slider-shoulders = Width of the shoulders
chargen-slider-hips = Width of the hips
chargen-slider-legs = Length of the legs
chargen-slider-muscle = Muscle
chargen-slider-build = Build, womanly to manly
chargen-slider-age = Age
chargen-slider-arms-length = Length of the arms
chargen-slider-neck-girth = Thickness of the neck
chargen-slider-chest-girth = Size of the chest
chargen-slider-waist-girth = Size of the waist
chargen-slider-arm-girth = Thickness of the upper arms
chargen-slider-thigh-girth = Thickness of the thighs
chargen-slider-calf-girth = Thickness of the calves
chargen-slider-jaw-width = Width of the jaw
chargen-slider-cheeks-width = Width of the cheeks
chargen-slider-chin-height = Height of the chin
chargen-slider-chin-forward = How far the chin stands out
chargen-slider-nose-width = Width of the nose
chargen-slider-nose-length = Length of the nose
chargen-slider-nose-forward = How far the nose stands out
chargen-slider-mouth-width = Width of the mouth
chargen-slider-lips-height = Fullness of the lips
chargen-slider-brow-height = Height of the brows
chargen-slider-eyes-width = Width of the eyes
chargen-slider-eyes-open = How far the eyes are open
chargen-slider-eyes-apart = Space between the eyes
chargen-go-on = Continue
chargen-confirm = Begin
chargen-confirm-change = Become this character
chargen-note-missing = Still to choose:
# The creation's windows, where the player's game has no text of its own for it.
chargen-window-missing = You still have something to choose here.
chargen-back = Back
chargen-next = Next
chargen-ok = OK
chargen-cancel = Cancel
# Over a question that helps to find a class: which one it is, and how many there are.
chargen-question-of = { $at } of { $count }
chargen-found = Your answers come to:
# What the answers came to is not in the player's data ($pick: its id).
chargen-found-gone = Your answers suggest { $pick }, which this game does not have. Choose another way.
# A class of one's own that could not be kept: the character is not the one that was made.
chargen-class-lost = Your custom class could not be saved, so your character is not the one you made.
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
level-up-mark = Ready to level up
level-up-ready-menu = You are ready to level up. Choose Level up in the menu.
level-up-ready-sleep = You should rest and meditate on what you've learned.
level-up-ready-other = You are ready to level up.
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
stat-personality-about = Raises people's Disposition toward you, which affects what they tell you and what they charge.
stat-luck-about = Helps a little with almost everything you do.
stat-level-about = Raise your major and minor skills to reach the next level.
stat-health-about = How much harm you can take. You die when it reaches zero.
stat-magicka-about = What casting spells uses up. It comes back when you sleep.
stat-fatigue-about = Running, jumping and fighting use it up. The less you have, the worse you do at almost everything.
stat-reputation-about = How well known you are. People who have heard of you have a higher Disposition toward you.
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
lock-uses = { $uses ->
    [one] { $uses } use left
   *[other] { $uses } uses left
}
lock-strain = Strain
lock-hint = Move the mouse to feel for the spot. Hold the left button to turn.
lock-hint-pad = Move the left stick to feel for the spot.

## Crime (mw_crime_bevy witness.rs)
crime-reported = Your crime has been reported. Bounty: +{ $amount } gold
crime-stolen-refuse = Some of this is stolen, and the merchant will not buy it. Remove it from the offer to continue.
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
character-value-changed = { $value } ({ $by })
character-without-effects = Without effects
character-governed-by = Governing attribute
character-level-ready = You are ready to level up. Select this to begin.
character-next-level = { $picks ->
    [one] The next level raises one of these
   *[other] The next level raises { $picks } of these
}

# Recharging with a soul gem (mw_rpg_bevy::recharge)
recharge-title = Recharge an item
recharge-items = Items to recharge
recharge-about = Each attempt uses up one soul gem.
recharge-act = Recharge
recharge-gem = Soul gem
recharge-soul = Soul of { $soul }, size { $size }
recharge-gems-left = { $count } left
recharge-none = All your items are fully charged.
recharge-done = { $item } got { $points ->
    [one] { $points } point
   *[other] { $points } points
} of charge back.
recharge-failed = Recharge failed. The soul is lost, and { $item } gained no charge.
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
effect-lab-soak = Soak
effect-lab-chill = Chill
word-self = Self
word-bolt = Bolt
word-touch = Touch
word-around = Around you
word-breath = Breath
word-ray = Ray
word-far-off = Far off
word-gathered = Gathered
word-held = Held
word-flame = Flame
word-mend = Mend
word-stronger = Stronger
word-wide = Wide
word-when-struck = When struck
word-drench = Drench
word-frost = Frost
word-sear = Sear
spell-ember-dart = Ember Dart
spell-ember-ring = Ember Ring
spell-ember-breath = Ember Breath
spell-ember-ray = Ember Ray
spell-ember-fall = Ember Fall
spell-great-ember = Great Ember
spell-mending-breath = Mending Breath
spell-ember-ward = Ember Ward
spell-water-dart = Water Dart
spell-frost-dart = Frost Dart
spell-on-fire = On Fire
# Putting a spell together from words.
spellwords-title = Make a spell
spellwords-open = Make a spell
spellwords-about = Put a spell of your own together from words. Making it is free.
spellwords-words = Words you know
spellwords-no-words = You know no words yet.
spellwords-group-travels = How it travels
spellwords-group-casts = How it is cast
spellwords-group-does = What it does
spellwords-group-changes = What changes it
spellwords-group-then = What it waits for
spellwords-spell = Your spell
spellwords-empty = Start with how it travels.
spellwords-entry = { $word }, { $cost } magicka
spellwords-remove = Remove
spellwords-remove-more = { $more ->
    [one] Remove this and 1 more word
   *[other] Remove this and { $more } more words
}
spellwords-done = Done
spellwords-cost = Magicka
spellwords-cast = Casting
spellwords-cast-instant = At once
spellwords-cast-wind-up = After { $seconds } s
spellwords-cast-held = While held, up to { $seconds } s
spellwords-name = Name
spellwords-name-suggested = { $does } { $travels }
spellwords-make = Make the spell
spellwords-close = Close
spellwords-made = { $name } is in your spells.
spellwords-missing-name = Give the spell a name.
spellwords-known = You know this spell already.
spellwords-impossible = This spell cannot be made.
spellwords-need-travels = Start with how it travels.
spellwords-need-does = Add what the spell does.
spellwords-need-does-first = Add what the spell does before you change it.
spellwords-need-released = Add the spell that follows, from how it travels.
spellwords-too-long = A spell has at most { $max } words.
spellwords-too-often = This word fits at most { $max ->
    [one] once
   *[other] { $max } times
} in a spell.
spellwords-too-deep = A spell cannot wait for that again.
spellwords-travels-late = A spell travels in one way only.
spellwords-casts-late = A spell is cast in one way only.
spellwords-unfit = This word does not go with { $word }.
spellwords-no-wait = This word needs more time to wait.
spellwords-endless = This spell would be stronger than magic allows.
spellwords-broken = This word has no power here.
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
item-magic-constant = Constant effect
item-magic-charge = { $how }, charge { $charge }

# The list services (mw_rpg_bevy dialogue/service_list_screen.rs)
service-train-act = Train
service-train-note = Training takes { $n } hours.
service-travel-act = Travel
service-repair-act = Repair
service-spells-act = Buy
service-repair-empty = You have nothing that needs repair.
service-repair-done = { $entry } repaired for { $price }.
service-spells-empty = This person has no more spells to sell you.
service-spells-done = You learned { $entry } for { $price }.

# The map (mw_rpg_bevy::map_ui).
map-pin = Pin
map-unpin = Remove pin
map-pins-full = No more pins fit on the map.
map-none = There is no map of this place.
map-not-baked = This map has not been drawn yet. To draw it, choose "Prepare the world again" in Options.

# Brewing (alchemy_screen.rs). The refusals and the results use the game's own words where its data has them.
alchemy-title = Brew a potion
alchemy-ingredients = Your ingredients
alchemy-matches = Matching ingredients
alchemy-others = Other ingredients
alchemy-slots = In the mortar
alchemy-add = Add
alchemy-remove = Take out
alchemy-no-ingredients = You carry no other ingredients.
alchemy-slot-empty = Empty
alchemy-count = { $count }
alchemy-potion = Potion
alchemy-no-effects = Choose ingredients that have an effect in common.
alchemy-too-weak = Your Alchemy skill is too low for these ingredients.
alchemy-effect-shared = Shared with your choice
alchemy-effects-hidden = { $count ->
    [one] One unknown effect
   *[other] { $count } unknown effects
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
alchemy-full = You can use at most four ingredients.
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
self-repair-nothing = Nothing you carry needs repair.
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
spellmaking-refuse-combat = You can't make spells while enemies are fighting you

# Bows (combat.ranged.enabled)
shot-no-ammo = You have no ammunition equipped
shot-wrong-ammo = This ammunition does not fit your weapon

# The menus' button legend (pad)
legend-select = Select
legend-previous = Previous
legend-next = Next
legend-zoom-in = Zoom in
legend-zoom-out = Zoom out
legend-find-me = Find me
legend-less = Less
legend-more = More
legend-clear = Clear
legend-deal = The deal
legend-move = Move
legend-turn = Turn (hold)
legend-auto = Try your luck
legend-capitals = Capitals
legend-symbols = Symbols
legend-space = Space
legend-delete = Delete
legend-done = Done
legend-type = Type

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
keybinds-press = Press a key or button for { $action }, or wait to keep the old one.
keybinds-conflict = { $input } is already used for { $action }.
keybinds-swap = Swap
keybinds-unbind = Unbind the other
keybinds-keep-both = Keep both
keybinds-cancel = Cancel
keybinds-reset = Reset
keybinds-reset-all = Reset all
keybinds-confirm-reset-all = Set every key and button back to its default?
keybinds-hold = Hold
keybinds-toggle = Toggle
keybinds-unbound = ·
keybinds-kbm = Keyboard and mouse
keybinds-gamepad = Controller
keybinds-needed = { $action } needs at least one key or button.
set-group-bind-walk = Movement
set-group-bind-look = Camera
set-group-bind-hands = Interaction
set-group-bind-fight = Combat and magic
set-group-bind-windows = Windows and saves
set-group-bind-answers = Quick answers
set-group-bind-choices = List of actions
set-group-bind-menus = In menus
inventory-split = Split stack
inventory-split-ok = OK
inventory-money = Gold
container-take-all = Take all
container-take-count = How many?
count-split = How many to split off?
count-drop = How many to drop?
count-take = How many to take?
count-put = How many to put in?
count-of = of { $total }
container-inventory = Inventory
container-verb-take = Take
container-verb-put = Put
container-other-side = Switch side
saveload-save-title = Save game
saveload-load-title = Load game
saveload-save = Save
saveload-load = Load
saveload-delete = Delete
saveload-back = Back
saveload-yes = Yes
saveload-new = New save
saveload-empty = No saves yet.
saveload-damaged = Damaged save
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
setup-never-title = First-time setup
setup-never-note = The world is prepared once from your copy of Morrowind. Your Morrowind folder is not changed.
setup-stopped-note = Finished parts are kept.
setup-changed-title = Your mods have changed
setup-changed-note = Only what changed is prepared again.
setup-again-title = Prepare again
setup-again-note = Checks everything and makes what is missing or out of date.
setup-looked-at = Not found. Looked in:
setup-place = { $origin }: { $path }
setup-place-own = Chosen by you: { $path }
setup-folder-hint = Type or paste the path, drop the folder on the window, or pick it below.
setup-folders-in = In { $path }:
setup-drives = Drives:
setup-no-folders = No folders in { $path }.
setup-more-folders = { $n } more folders. Type the path to reach them.
setup-reading = Reading...
setup-up = { "" }.. up one folder
setup-looking = Checking the folder...
setup-refused = { $path }: { $reason }
setup-incomplete = Not in this copy: { $what }. You can go on, but its content may be missing in the game.
setup-working-title = Preparing the world
setup-stop-note = You can stop or quit at any time. Preparation resumes where it left off.
setup-stopping = Stopping...
setup-left-unknown = Estimating the time left
setup-left-under-one = Less than a minute left
setup-left-one = About a minute left
setup-left-many = About { $n } minutes left
setup-left-most-one = At most a minute left
setup-left-most-many = At most { $n } minutes left
setup-failed-title = A step failed
setup-failed-line = { $step }: { $reason }
setup-failed-note = Finished parts are kept.
setup-finished = Everything is ready
setup-no-folder = There is no such folder.
setup-lacks = { $what } is not in this folder.
setup-broke-off = The step crashed: { $words }
setup-unfinished = The step stopped before it finished.
setup-wrong-step = Error in the list of setup steps: { $words }
setup-no-thread = Could not start: { $words }
setup-wrong-file = Could not read or write a file: { $words }
setup-wrong-records = Could not read the list of setup steps ({ $words }). Reinstalling the game may help.
setup-prepare = Prepare
setup-go-on = Continue
setup-start-without = Start without it
setup-start-anyway = Start anyway
setup-other-folder = Another folder
setup-other-folder-of = Another folder: { $step }
setup-take = Use this folder
setup-keep = Back
setup-skip = Continue without it
setup-stop = Stop
setup-try-again = Try again
setup-quit = Quit

# The start page (sf_ui_screens start_page.rs): its buttons, its status line, how a part stands, the mods page.
start-play = Play
start-prepare = Prepare
start-cancel = Cancel
start-details = Details
start-quit = Quit
start-again = Prepare again
start-retry = Try again
start-leave = Skip for now
start-take-back = Don't skip
start-other-folder = Another folder
start-ready = Ready
start-looking = Checking what is there
start-first = Needs to be prepared once
start-some-missing = Not prepared yet: { $parts }
start-failed-one = Failed: { $part }
start-failed-many = { $n } parts failed
start-changed = The game's files or mods have changed
start-later = Skipped for now: { $parts }
start-percent = { $n } %
start-missing = Not prepared
start-to-check = Not checked
start-waiting = Waiting
start-running = Running
start-done = Ready
start-left = Skipped
start-failed = Failed
start-without = Missing in the game: { $what }
start-more-failures = { $n } more
start-folder-lacks = Not in this folder: { $what }
start-mods = Mods
start-mods-note = If two mods have the same file, the one lower in the list wins.
start-no-mods = The mods folder is empty
start-mods-changed = Unsaved changes
start-mods-prepare = The game has to be prepared for these mods
start-add-mods = Add mods
start-open-folder = Open mods folder
start-reload = Reload
start-undo = Undo changes
start-save = Save
start-save-and-play = Save and play
start-on = On
start-off = Off
start-up = Up
start-down = Down
start-mod-new = New
start-mod-missing = Not in the folder
start-mod-absent = Missing: { $mods }. Add the mod it belongs to.
start-mod-needs = Needs: { $mods }
start-mod-refuses = Conflicts with: { $mods }
start-mod-version = Version { $version }
start-mod-files = Files: { $n }
start-mod-loses = Some files replaced by: { $mods }
start-mod-parts-on = Parts on: { $on } of { $n }
start-mod-shared = Shared files
start-show-parts = Show parts
start-hide-parts = Hide parts
start-mod-ask = Much of this mod may not work.
start-mod-anyway = Switch on anyway
start-add-mods-note = Choose a mod's folder, a folder of mods, or a zip, 7z or rar file. They are copied to the mods folder.
start-no-mod-there = No mod in this folder
start-mods-there = Already in the mods folder: { $mods }
start-mods-refused = Could not add from the mods folder: { $words }
start-mods-unread = Could not read the mod list: { $words }
start-mods-no-game = choose the Morrowind folder first
start-mods-not-saved = Mods not saved: { $words }
start-folder-shut = Could not open the mods folder: { $words }
start-folder-by-hand = Open the mods folder yourself: { $path }
start-megabytes = { $n } MB
start-gigabytes = { $n } GB

# Its steps (records/setup_steps.ron) and where the game was looked for (mw_boot_bevy first_start.rs).
setup-morrowind = Morrowind
setup-morrowind-note = The game needs your own copy of Morrowind. Choose the folder it is installed in.
setup-morrowind-missing = Morrowind.esm
setup-world = The world
setup-world-note = Prepared once from your copy of Morrowind.
setup-origin-given = Given at the start
setup-origin-registry = Installed programs in Windows
setup-origin-steam = Steam
setup-stage-content = Reading the game's files
setup-stage-look = Checking the files
setup-stage-models = Models
setup-stage-places = Ground, people and textures
setup-stage-distance = Distant land, map and water
setup-stage-finish = Saving
setup-part-models = Models
setup-part-ground = Ground
setup-part-paths = Walking paths
setup-part-people = People and animation
setup-part-things = Objects
setup-part-scripts = Scripts
setup-part-textures = Textures
setup-part-scene = World layout
setup-part-distance = Distant land
setup-part-map = Map
setup-part-water = Rivers and seas
setup-without-distance = distant land
setup-without-map = the drawn map
setup-without-water = flowing rivers
