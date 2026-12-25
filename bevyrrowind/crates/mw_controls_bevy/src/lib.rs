//! The player's gameplay actions in the player's keymap (ROADMAP 2.1b; superfargoth `ui.md`
//! "As built (U6)"): every gameplay input is a rebindable `sf_ui_bevy::UiKeymap` action in the
//! `gameplay` context (profile table `[bindings.gameplay]`), its scope linked to `HUD_SCOPE`
//! (open menu / map live beside play), so one keybinds screen and one profile cover UI and play.
//! `player.rs` and the use context here spawn their `bevy_enhanced_input` bindings from it, and
//! respawn them when it changes (a rebind applies at once).
//!
//! - **Keyboard and mouse** (the owner's modern defaults): WASD move, mouse look, wheel zoom,
//!   Space jump, Left Shift dodge / sprint (tap rolls, hold sprints), Left Ctrl sneak, Caps Lock walk
//!   (held; the walk/run key of Morrowind and Skyrim; Alt stays free for the scene panels' Alt+N; a light analog stick walks by itself), E use, Tab
//!   first/third person, left mouse attack, right mouse guard (held: Elden Ring, Dark Souls III,
//!   Skyrim, Mordhau on PC; combat C2b), R heavy attack (it had the right mouse until the guard),
//!   F ready weapon (Morrowind's), Q the prompt's second verb (Use Secondary), the middle mouse button
//!   lock-on (Elden Ring, Dark Souls III on PC; Q was lock-on before `IN47c`).
//! - **Gamepad** (modern action-RPG convention; combat C1b, owner 2026-10-27): left stick move, right
//!   stick look, South (A / Cross) jump, West (X / Square) use, East (B / Circle) dodge / sprint
//!   (Dark Souls, Elden Ring), right bumper attack, right trigger heavy attack (R1 / R2), left bumper
//!   guard (L1, Elden Ring), left trigger cast, left-stick click sneak, d-pad up first/third
//!   person (tap, on release) and zoom (held, with the right stick), d-pad right Use Secondary, d-pad left next spell, d-pad down ready weapon, right-stick
//!   click lock-on (Elden Ring's R3). Every button is taken: while mounts are on, next spell held whistles (`mw_player_bevy` `whistle`). What has no button of its own is in the pause
//!   menu (`ui-adapter.md` "Gamepad in play").
//! - **Hold or toggle.** Sprint, sneak and walk hold by default (owner rule: everything holds); each can
//!   switch to toggle per action (`sf_ui::PressMode`, profile `press = "toggle"`, the keybinds
//!   screen's Hold/Toggle cell). Toggle is `bevy_enhanced_input`'s `Toggle` condition on the
//!   action, so the action layer only ever sees a held state.
//! - **Use** lives on its own context entity ([`UseControls`]), because activation also works
//!   in free-camera mode, where there is no player body; `scripts.rs` reads [`use_pressed`];
//!   crates below this one (doors) read [`UsePressed`], published from it each frame.
//! - **Contextual actions** (superfargoth `interaction-actions.md` "Bindings", `IN47c`): Use and Use
//!   Secondary share the use context; their edges and Hold/Toggle cells reach the interaction host
//!   as [`sf_player_bevy::InteractButtons`] each frame (the gesture reads the modes, so neither gets a toggle
//!   condition). The verb list has its own context ([`sf_player_bevy::InteractListControls`]: wheel, arrows, d-pad
//!   up/down, Escape / East back), active only while [`sf_player_bevy::InteractListOpen`], above the UI's priority,
//!   consuming its inputs.
//! - **Keys that open a window or save** have a context of their own ([`sf_ui_bevy::GameKeys`]): live while a menu is open,
//!   with the keys the window leaves, so the same key closes the screen; at rest while a key is being chosen.
//!   - **Inventory** (I as Skyrim, The Witcher 3, Cyberpunk 2077, Baldur's Gate 3; gamepad North, Y / Triangle, as Fallout 4's
//!     Pip-Boy: Select is the framework's `ui.open_map`, Tab is first/third person here): `inventory_ui.rs` reads
//!     [`inventory_pressed`].
//!   - **Journal** (J, Morrowind's; no gamepad default, the pause menu opens it): `mw_rpg_bevy` `dialogue/journal_open.rs`
//!     reads [`JournalAction`].
//!   - **Quicksave / quickload** (F5 / F9, no gamepad default): `saves.rs` reads [`QuickSaveAction`] / [`QuickLoadAction`].
//! - **Keybinds screen** (dev): F10 opens the stock `sf_ui_screens` keybinds screen (every
//!   context) and closes it; Back closes it too. Bindings save into the selected mod profile
//!   (`profiles/<name>.toml`) when the menu closes (`sf_ui_bevy` `sync_profile`).
//! - Dev keys outside the keymap: F11 player / free camera (`player::TOGGLE_KEY`), F10 here.

use bevy_app::{App, PostUpdate, PreUpdate, Startup, Update};
use bevy_camera_controller::free_camera::FreeCamera;
use bevy_ecs::prelude::*;
use bevy_ecs::system::EntityCommands;
use bevy_enhanced_input::prelude::*;
use bevy_input::{ButtonInput, keyboard::KeyCode};
use bevy_log::warn;
pub use mw_game_core::player::UsePressed;
use sf_player_bevy::{InteractKeys, ListControl, RebindInteract, UseAction, add_interact_controls, spawn_interact_controls};
use sf_ui::{ActionDef, ActionRef, Keymap, L10nSource, LanguageIdentifier, Layer, Localizer, PressMode};
use sf_ui_bevy::{
    GameKeys, HUD_SCOPE, ScreenStackRes, Spare, UiKeymap, UiLocalizer, UiProfile, UiRegistryRes, bind_action, keymap_bindings,
};
pub use sf_ui_screens::open_options::KEYBINDS_SCREEN;
use sf_ui_screens::open_options::open_keybinds;

/// The gameplay keymap context (and profile table).
pub const CONTEXT: &str = "gameplay";
/// Opens / closes the keybinds screen (dev; outside the keymap).
pub const KEYBINDS_KEY: KeyCode = KeyCode::F10;

/// The player's rebindable gameplay actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    /// Keys for the move stick, one direction each (rebindable separately, as PC games do).
    MoveForward,
    MoveBack,
    MoveLeft,
    MoveRight,
    /// The move stick on a gamepad.
    Move,
    Look,
    Zoom,
    /// Gamepad: tap switches first and third person, hold and the look stick zooms (`sf_camera_bevy::CameraZoomHold`).
    ZoomHold,
    Jump,
    /// Dodge / Sprint on one button (combat-adapter.md "C1b"): tap rolls on release, hold sprints
    /// (`sf_action_bevy::PlayerAction::DodgeSprint`). Keeps the `sprint` name (saved profiles).
    Sprint,
    Sneak,
    /// Walk instead of jog (`sf_action_bevy::PlayerAction::Walk`). Keyboard only: a stick has the range.
    Walk,
    /// Tap = the prompt's primary verb, hold = the verb list (interaction-actions.md, IN47); its
    /// Hold/Toggle cell is the list mode (the gesture reads it: no toggle condition on the action).
    Use,
    /// The prompt's secondary verb; hold commits a verb that must be committed (Take of an owned
    /// item); its Hold/Toggle cell is the commit mode.
    UseSecondary,
    ToggleView,
    Inventory,
    /// Open / close the character window. Unbound until the player binds it.
    Character,
    /// Open / close the journal.
    Journal,
    /// Light attack (`ActionClass::Light`); only with the weapon drawn (sheathed it does nothing).
    Attack,
    /// Heavy attack (`ActionClass::Heavy`, Elden Ring's R2).
    HeavyAttack,
    /// Guard while held (`ActionClass::Guard`, Elden Ring's L1; combat C2b); only with the weapon
    /// drawn.
    Guard,
    /// Ready / sheathe the weapon (Morrowind's F).
    ReadyWeapon,
    /// Casts the readied spell or power (`ActionClass::Cast`).
    Cast,
    /// Readies the next spell of the book.
    NextSpell,
    /// Whistle for the mount ridden last (superfargoth `mounts.md`).
    Whistle,
    /// Lock on to the best target, or release it (combat.md "Lock-on and camera").
    LockOn,
    /// Save / load the quick slot (`saves.rs`).
    QuickSave,
    QuickLoad,
}

impl Control {
    pub const ALL: [Control; 28] = [
        Control::MoveForward,
        Control::MoveBack,
        Control::MoveLeft,
        Control::MoveRight,
        Control::Move,
        Control::Look,
        Control::Zoom,
        Control::ZoomHold,
        Control::Jump,
        Control::Sprint,
        Control::Sneak,
        Control::Walk,
        Control::Use,
        Control::UseSecondary,
        Control::ToggleView,
        Control::Inventory,
        Control::Character,
        Control::Journal,
        Control::Attack,
        Control::HeavyAttack,
        Control::Guard,
        Control::ReadyWeapon,
        Control::Cast,
        Control::NextSpell,
        Control::Whistle,
        Control::LockOn,
        Control::QuickSave,
        Control::QuickLoad,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Control::MoveForward => "move_forward",
            Control::MoveBack => "move_back",
            Control::MoveLeft => "move_left",
            Control::MoveRight => "move_right",
            Control::Move => "move",
            Control::Look => "look",
            Control::Zoom => "zoom",
            Control::ZoomHold => "zoom_hold",
            Control::Jump => "jump",
            Control::Sprint => "sprint",
            Control::Sneak => "sneak",
            Control::Walk => "walk",
            Control::Use => "use",
            Control::UseSecondary => "use_secondary",
            Control::ToggleView => "toggle_view",
            Control::Inventory => "inventory",
            Control::Character => "character",
            Control::Journal => "journal",
            Control::Attack => "attack",
            Control::HeavyAttack => "heavy_attack",
            Control::Guard => "guard",
            Control::ReadyWeapon => "ready_weapon",
            Control::Cast => "cast",
            Control::NextSpell => "next_spell",
            Control::Whistle => "whistle",
            Control::LockOn => "lock_on",
            Control::QuickSave => "quicksave",
            Control::QuickLoad => "quickload",
        }
    }

    pub fn id(self) -> ActionRef {
        ActionRef::new(CONTEXT, self.name())
    }

    /// The definition with its defaults (module docs).
    pub fn def(self) -> ActionDef {
        let name = self.name();
        let button = |defaults: &[&str]| ActionDef::button(CONTEXT, name, defaults.iter().copied());
        let keys = |key: &str| button(&[key]).slots(2, 0);
        match self {
            Control::MoveForward => keys("key:KeyW"),
            Control::MoveBack => keys("key:KeyS"),
            Control::MoveLeft => keys("key:KeyA"),
            Control::MoveRight => keys("key:KeyD"),
            Control::Move => ActionDef::stick(CONTEXT, name, ["stick:Left"]),
            Control::Look => ActionDef::stick(CONTEXT, name, ["mouse_motion", "stick:Right"]).slots(1, 1),
            Control::Zoom => button(&["mouse_wheel"]).slots(1, 0),
            // A pad's alone: it needs the look stick beside it. Tap and hold on one button as OpenMW's view button.
            Control::ZoomHold => button(&["pad:DPadUp"]).slots(0, 1),
            Control::Jump => button(&["key:Space", "pad:South"]),
            Control::Sprint => button(&["key:ShiftLeft", "pad:East"]).press(PressMode::Hold),
            Control::Sneak => button(&["key:ControlLeft", "pad:LeftThumb"]).press(PressMode::Hold),
            Control::Walk => keys("key:CapsLock").press(PressMode::Hold),
            Control::Use => button(&["key:KeyE", "pad:West"]).press(PressMode::Hold),
            // Q (interaction-actions.md R1); DPadRight, the one single button free on foot (R3).
            Control::UseSecondary => button(&["key:KeyQ", "pad:DPadRight"]).press(PressMode::Hold),
            // On press. A pad taps `ZoomHold`; the player can bind a pad button of its own here.
            Control::ToggleView => button(&["key:Tab"]),
            Control::Inventory => button(&["key:KeyI", "pad:North"]),
            // No default: a new key is the owner's decision. The pause menu opens the window; the player can bind one.
            Control::Character => button(&[]),
            // J is Morrowind's. No pad button is free: the pause menu opens it there; the player can bind one.
            Control::Journal => button(&["key:KeyJ"]),
            // Left mouse; the right bumper (souls-likes' R1 light attack).
            Control::Attack => button(&["mouse:Left", "pad:RightTrigger"]),
            // R: the right mouse went to the guard (C2b). Elden Ring PC puts heavy on Shift + left,
            // but Shift is dodge / sprint here. The right trigger (R2).
            Control::HeavyAttack => button(&["key:KeyR", "pad:RightTrigger2"]),
            // Right mouse, the left bumper (L1): the souls-likes' and first-person melee games' guard.
            // Held; toggle is the player's setting.
            Control::Guard => button(&["mouse:Right", "pad:LeftTrigger"]).press(PressMode::Hold),
            // F is Morrowind's; the last d-pad direction free on foot (ui-adapter.md "Gamepad in play").
            Control::ReadyWeapon => button(&["key:KeyF", "pad:DPadDown"]),
            // X casts what is readied, Z readies the next (effects-adapter.md A5b): both free on foot, under the left
            // hand. On a pad the left trigger, Skyrim's left-hand cast.
            Control::Cast => button(&["key:KeyX", "pad:LeftTrigger2"]),
            Control::NextSpell => button(&["key:KeyZ", "pad:DPadLeft"]),
            // A key of its own (owner 2026-12-25); H as Red Dead Redemption 2 on PC. No pad button is free: next spell held.
            Control::Whistle => button(&["key:KeyH"]),
            // The wheel click (Elden Ring, Dark Souls III on PC; Q went to Use Secondary, `IN47c`);
            // R3 on a pad.
            Control::LockOn => button(&["mouse:Middle", "pad:RightThumb"]),
            // F5 / F9 as Skyrim, Fallout 4, The Witcher 3 (and Morrowind); no gamepad default.
            Control::QuickSave => button(&["key:F5"]),
            Control::QuickLoad => button(&["key:F9"]),
        }
    }
}

/// Registers the gameplay and list actions in `keymap` and links the gameplay scope to the HUD's.
pub fn register(keymap: &mut Keymap) {
    let defs = Control::ALL.map(Control::def).into_iter().chain(ListControl::ALL.map(ListControl::def));
    for def in defs {
        if keymap.def(&def.id).is_none() {
            keymap.register(def).expect("gameplay defaults are valid");
        }
    }
    keymap.link_scopes(CONTEXT, HUD_SCOPE);
}

/// The UI actions plus the gameplay actions at their defaults (tests, here and in the app; the app
/// registers into `UiKeymap`).
pub fn keymap() -> Keymap {
    let mut keymap = sf_ui_bevy::ui_keymap();
    register(&mut keymap);
    keymap
}

/// `control`'s keymap bindings and hold / toggle condition on the action entity `action` ([`sf_ui_bevy::bind_action`]).
pub fn bind(
    commands: &mut Commands,
    keymap: &Keymap,
    control: Control,
    action: Entity,
    modify: impl FnMut(&Binding, &mut EntityCommands<'_>),
) {
    bind_action(commands, keymap, &control.id(), action, modify);
}

/// The use action started this frame.
pub fn use_pressed(actions: &Query<&ActionEvents, With<Action<UseAction>>>) -> bool {
    actions.iter().any(|e| e.contains(ActionEvents::START))
}

/// Context of the keys that open a window or save ([`GameKeys`]).
#[derive(Component, Debug, Default)]
struct WindowControls;

/// Open / close the inventory (live while a menu is open).
#[derive(InputAction)]
#[action_output(bool)]
pub struct InventoryAction;

/// The inventory action started this frame.
pub fn inventory_pressed(actions: &Query<&ActionEvents, With<Action<InventoryAction>>>) -> bool {
    actions.iter().any(|e| e.contains(ActionEvents::START))
}

/// Open / close the character window (live while a menu is open).
#[derive(InputAction)]
#[action_output(bool)]
pub struct CharacterAction;

/// Open / close the journal (live while a menu is open).
#[derive(InputAction)]
#[action_output(bool)]
pub struct JournalAction;

/// Quicksave (`saves.rs`).
#[derive(InputAction)]
#[action_output(bool)]
pub struct QuickSaveAction;

/// Quickload (`saves.rs`).
#[derive(InputAction)]
#[action_output(bool)]
pub struct QuickLoadAction;

/// After `dialogue::add` (it adds `SfUiPlugin` when the run has records): the gameplay actions
/// in the keymap (inserted here when there is no UI), the profile's bindings, the use context,
/// rebinding, and F10 for the keybinds screen.
pub fn add(app: &mut App) {
    if !app.is_plugin_added::<EnhancedInputPlugin>() {
        app.add_plugins(EnhancedInputPlugin);
    }
    app.init_resource::<UiKeymap>();
    if !app.world().contains_resource::<UiLocalizer>() {
        app.insert_resource(strings());
    }
    let profile = mw_boot_bevy::mods::bindings_profile();
    let world = app.world_mut();
    let mut keymap = world.resource_mut::<UiKeymap>();
    register(&mut keymap.0);
    if let Some((_, profile)) = &profile {
        for issue in keymap.0.load_from(profile) {
            warn!("bindings: {}: {}", issue.action, issue.message);
        }
    }
    mw_boot_bevy::ui_screens::add(app);
    let world = app.world_mut();
    if let Some((dir, profile)) = profile
        && world.contains_resource::<UiRegistryRes>()
        && !world.contains_resource::<UiProfile>()
    {
        world.insert_resource(UiProfile { profile, dir: Some(dir), dirty: false, last_error: None });
    }
    add_use(app);
    app.add_systems(Update, (free_camera_keys, toggle_keybinds));
}

/// The use context (spawned at startup, respawned on a rebind) and [`UsePressed`] from it.
fn add_use(app: &mut App) {
    add_interact_controls(app, interact_keys());
    app.init_resource::<UsePressed>()
        .add_systems(Startup, |mut commands: Commands, keymap: Res<UiKeymap>| spawn_use(&mut commands, &keymap.0))
        .add_systems(PreUpdate, publish_use.after(EnhancedInputSystems::Update))
        .add_systems(Update, rebind_use)
        .add_input_context::<WindowControls>()
        .add_systems(PostUpdate, bind_windows);
}

/// [`UsePressed`] for this frame (crates below this one read it: doors).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn publish_use(uses: Query<&ActionEvents, With<Action<UseAction>>>, mut pressed: ResMut<UsePressed>) {
    pressed.0 = use_pressed(&uses);
}

/// The builtin mod's English strings below the game's base folder (`bevyrrowind/base/l10n/en/bevyrrowind.ftl`), read at start.
pub const STRINGS_PATH: &str = "l10n/en/bevyrrowind.ftl";

/// The builtin mod's UI strings (`l10n/en/bevyrrowind.ftl`: keybind labels
/// `keybind-<context>-<action>`). TODO(l10n): from every mod's `l10n/<locale>/<mod>.ftl` through
/// `sf_ui_bevy::insert_from_profile` once the app builds its UI state from the loaded profile.
pub fn strings() -> UiLocalizer {
    let en: LanguageIdentifier = "en".parse().expect("valid locale");
    let source = L10nSource {
        mod_id: "bevyrrowind".into(),
        locale: en.clone(),
        path: "l10n/en/bevyrrowind.ftl".into(),
        text: mw_base::GAME.text(STRINGS_PATH),
    };
    let (localizer, issues) = Localizer::build(&[en], &[source], false);
    for issue in issues {
        warn!("ui strings: {}: {}", issue.path, issue.message);
    }
    UiLocalizer(localizer)
}

/// The keymap actions that feed the prompt's two keys.
fn interact_keys() -> InteractKeys {
    InteractKeys { use_key: Control::Use.id(), secondary: Control::UseSecondary.id() }
}

fn spawn_use(commands: &mut Commands, keymap: &Keymap) {
    spawn_interact_controls(commands, keymap, &interact_keys());
}

/// The keys that open a window or save: beside an open window with what it leaves, so the key that opened one closes it.
fn bind_windows(mut keys: GameKeys<WindowControls>) {
    fn action<A: InputAction>(commands: &mut Commands, context: Entity, control: Control) -> (Entity, ActionRef) {
        (commands.spawn((ActionOf::<WindowControls>::new(context), Action::<A>::new())).id(), control.id())
    }
    keys.bind(|_| Some(Spare::OfItsKeys), |commands, context| {
        [
            action::<InventoryAction>(commands, context, Control::Inventory),
            action::<CharacterAction>(commands, context, Control::Character),
            action::<JournalAction>(commands, context, Control::Journal),
            action::<QuickSaveAction>(commands, context, Control::QuickSave),
            action::<QuickLoadAction>(commands, context, Control::QuickLoad),
        ]
    });
}

/// A keymap change respawns the use and list contexts with the new bindings.
fn rebind_use(mut controls: RebindInteract) {
    controls.on_change(spawn_use);
}

/// Free-camera fly-up key when Jump has no keyboard binding (the default Jump key).
pub const FREE_CAMERA_UP: KeyCode = KeyCode::Space;
/// Free-camera fly-down key when Sneak has no keyboard binding (the default Sneak key).
pub const FREE_CAMERA_DOWN: KeyCode = KeyCode::ControlLeft;

/// The first keyboard key bound to `control`, or `fallback`.
fn first_key(keymap: &Keymap, control: Control, fallback: KeyCode) -> KeyCode {
    keymap_bindings(keymap, &control.id())
        .into_iter()
        .find_map(|binding| match binding {
            Binding::Keyboard { key, .. } => Some(key),
            _ => None,
        })
        .unwrap_or(fallback)
}

/// Bevy's free camera flies up / down on the Jump / Sneak keys (its own defaults, E / Q, clash
/// with Use), following rebinds; set when the keymap changes or a free camera appears.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn free_camera_keys(keymap: Res<UiKeymap>, mut cams: Query<&mut FreeCamera>) {
    let changed = keymap.is_changed();
    let mut keys = None;
    for mut cam in &mut cams {
        if !changed && !cam.is_added() {
            continue;
        }
        let (up, down) = *keys.get_or_insert_with(|| {
            (first_key(&keymap.0, Control::Jump, FREE_CAMERA_UP), first_key(&keymap.0, Control::Sneak, FREE_CAMERA_DOWN))
        });
        if cam.key_up != up || cam.key_down != down {
            cam.key_up = up;
            cam.key_down = down;
        }
    }
}

/// F10 opens the keybinds screen when no other menu is open and closes it when it is.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn toggle_keybinds(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    stack: Option<ResMut<ScreenStackRes>>,
    registry: Option<Res<UiRegistryRes>>,
) {
    let Some(mut stack) = stack else { return };
    if registry.is_none() || !keys.just_pressed(KEYBINDS_KEY) {
        return;
    }
    if stack.0.is_open(KEYBINDS_SCREEN) {
        stack.0.close(KEYBINDS_SCREEN);
        return;
    }
    if stack.0.top(Layer::Menu).is_some() {
        return;
    }
    commands.run_system_cached_with(open_keybinds, None);
}

/// The profile file the bindings save into, reloaded (the app's tests: a restart).
pub fn reload(dir: &std::path::Path, name: &str) -> sf_mods::Profile {
    sf_mods::Profile::load(sf_mods::Profile::path_in(dir, name)).expect("profile reloads")
}

#[cfg(test)]
mod tests {
    use sf_player_bevy::{ButtonEdges, InteractButtons, InteractListOpen};

    use super::*;

    /// The free camera flies up / down on the Jump / Sneak keys (not E / Q) and follows a rebind.
    #[test]
    fn free_camera_follows_jump_and_sneak() {
        let mut app = App::new();
        app.insert_resource(UiKeymap(keymap())).add_systems(Update, free_camera_keys);
        let cam = app.world_mut().spawn(FreeCamera::default()).id();
        app.update();
        let keys = |app: &App| {
            let cam = app.world().get::<FreeCamera>(cam).expect("free camera");
            (cam.key_up, cam.key_down)
        };
        assert_eq!(keys(&app), (KeyCode::Space, KeyCode::ControlLeft));
        app.world_mut()
            .resource_mut::<UiKeymap>()
            .0
            .set(&Control::Jump.id(), sf_ui::Device::Kbm, &["key:KeyR"])
            .expect("rebind jump");
        app.update();
        assert_eq!(keys(&app), (KeyCode::KeyR, KeyCode::ControlLeft));
    }

    /// [`UsePressed`] (what opens doors) follows the Use binding: E by default; once Use is
    /// rebound to F, F does and E doesn't.
    #[test]
    fn use_pressed_follows_the_use_binding() {
        let mut app = App::new();
        app.add_plugins((bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin))
            .insert_resource(UiKeymap(keymap()));
        add_use(&mut app);
        // `EnhancedInputPlugin` creates its context registry in `finish` (`App::run` calls it).
        app.finish();
        app.cleanup();
        app.update();
        let tap = |app: &mut App, key: KeyCode| -> bool {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            let used = app.world().resource::<UsePressed>().0;
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
            app.update();
            assert!(!app.world().resource::<UsePressed>().0, "Use stays pressed after {key:?} is released");
            used
        };
        assert!(tap(&mut app, KeyCode::KeyE), "E (default Use) didn't press Use");
        assert!(!tap(&mut app, KeyCode::KeyF));
        app.world_mut()
            .resource_mut::<UiKeymap>()
            .0
            .set(&Control::Use.id(), sf_ui::Device::Kbm, &["key:KeyF"])
            .expect("rebind use");
        // The use context respawns with the new bindings.
        app.update();
        app.update();
        assert!(!tap(&mut app, KeyCode::KeyE), "E still presses Use after the rebind");
        assert!(tap(&mut app, KeyCode::KeyF), "the rebound key didn't press Use");
    }

    /// The contextual-action defaults (interaction-actions.md "Bindings", `IN47c`): Use E / West,
    /// Use Secondary Q / d-pad right, lock-on off Q, the list's keys apart from E and Q; no two
    /// gameplay or HUD actions share a default input.
    #[test]
    fn interact_default_bindings() {
        use sf_ui::Device::{Gamepad, Kbm};
        let keymap = keymap();
        let defaults = |id: ActionRef| (keymap.defaults(&id, Kbm).to_vec(), keymap.defaults(&id, Gamepad).to_vec());
        let owned = |kbm: &[&str], pad: &[&str]| {
            (kbm.iter().map(ToString::to_string).collect::<Vec<_>>(), pad.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        let table = [
            (Control::Use.id(), owned(&["key:KeyE"], &["pad:West"])),
            (Control::UseSecondary.id(), owned(&["key:KeyQ"], &["pad:DPadRight"])),
            (Control::LockOn.id(), owned(&["mouse:Middle"], &["pad:RightThumb"])),
            (ListControl::Scroll.id(), owned(&["mouse_wheel"], &[])),
            (ListControl::Next.id(), owned(&["key:ArrowDown"], &["pad:DPadDown"])),
            (ListControl::Previous.id(), owned(&["key:ArrowUp"], &["pad:DPadUp"])),
            (ListControl::Back.id(), owned(&["key:Escape"], &["pad:East"])),
            (ListControl::Point.id(), owned(&["mouse_motion"], &["stick:Right"])),
        ];
        for (id, expected) in table {
            assert_eq!(defaults(id.clone()), expected, "{id:?}");
        }
        assert_eq!(keymap.press_mode(&Control::Use.id()), Some(PressMode::Hold));
        assert_eq!(keymap.press_mode(&Control::UseSecondary.id()), Some(PressMode::Hold));
        let conflicts = keymap.conflicts();
        assert!(conflicts.is_empty(), "default bindings conflict: {conflicts:?}");
        let mut seen = std::collections::HashMap::new();
        for control in Control::ALL {
            for input in keymap.bound_all(&control.id()) {
                if let Some(other) = seen.insert(input.to_owned(), control) {
                    panic!("{control:?} and {other:?} share {input}");
                }
            }
        }
        for list in ListControl::ALL {
            for input in keymap.bound_all(&list.id()) {
                assert!(!["key:KeyE", "key:KeyQ", "pad:West", "pad:DPadRight"].contains(&input), "{list:?} on {input}");
            }
        }
    }

    /// How a pad reaches a play action that has no pad button of its own (`ui-adapter.md` "Gamepad in play"); `None`: it
    /// must have a default.
    fn other_pad_way(control: Control) -> Option<&'static str> {
        match control {
            Control::MoveForward | Control::MoveBack | Control::MoveLeft | Control::MoveRight => Some("the left stick"),
            Control::Walk => Some("a light left stick"),
            Control::Character => Some("the pause menu's Character entry"),
            Control::Journal => Some("the pause menu's Journal entry"),
            Control::QuickSave | Control::QuickLoad => Some("the pause menu's Save and Load entries"),
            Control::Zoom => Some("the look stick while Zoom (hold) is held"),
            Control::ToggleView => Some("a tap of Zoom (hold)"),
            Control::Whistle => Some("Next spell, held"),
            _ => None,
        }
    }

    /// CHAIN-6: with only a pad, every play action has a button or a stick, or another way that is named.
    #[test]
    fn every_play_action_has_a_pad_way() {
        let keymap = keymap();
        for control in Control::ALL {
            let bound = !keymap.defaults(&control.id(), sf_ui::Device::Gamepad).is_empty();
            match other_pad_way(control) {
                None => assert!(bound, "{control:?} has no pad default and no other way"),
                Some(way) => assert!(!bound, "{control:?} has a pad default now, not only {way}"),
            }
        }
        assert_eq!(keymap.defaults(&Control::ReadyWeapon.id(), sf_ui::Device::Gamepad), ["pad:DPadDown"]);
        assert_eq!(keymap.defaults(&Control::ReadyWeapon.id(), sf_ui::Device::Kbm), ["key:KeyF"], "the key stays");
    }

    /// In play a pad button does one thing: no two gameplay actions, nor one and a HUD action (menu, map), share one.
    #[test]
    fn no_two_pad_defaults_clash_in_play() {
        let keymap = keymap();
        let ids = Control::ALL.map(Control::id).into_iter().chain(sf_ui_bevy::UiAction::HUD.map(sf_ui_bevy::UiAction::id));
        let mut seen = std::collections::HashMap::new();
        for id in ids {
            for input in keymap.defaults(&id, sf_ui::Device::Gamepad) {
                if let Some(other) = seen.insert(input.clone(), id.clone()) {
                    panic!("{id:?} and {other:?} share {input}");
                }
            }
        }
        assert!(seen.contains_key("pad:Start"), "the HUD's own buttons are counted");
    }

    /// An app with the use and list contexts (headless input).
    fn interact_app() -> App {
        let mut app = App::new();
        app.add_plugins((bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin))
            .insert_resource(UiKeymap(keymap()));
        add_use(&mut app);
        app.finish();
        app.cleanup();
        app.update();
        app
    }

    fn press(app: &mut App, key: KeyCode) -> InteractButtons {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        *app.world().resource::<InteractButtons>()
    }

    fn release(app: &mut App, key: KeyCode) -> InteractButtons {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        app.update();
        *app.world().resource::<InteractButtons>()
    }

    /// A tap of Q writes the secondary button's edges (press, held, release), and E the use
    /// button's; neither touches the other.
    #[test]
    fn q_writes_the_secondary_edges() {
        let mut app = interact_app();
        let down = ButtonEdges { down: true, pressed: true, released: false };
        let held = ButtonEdges { down: true, pressed: false, released: false };
        let up = ButtonEdges { down: false, pressed: false, released: true };
        let pressed = press(&mut app, KeyCode::KeyQ);
        assert_eq!((pressed.secondary, pressed.use_btn), (down, ButtonEdges::default()));
        app.update();
        assert_eq!(app.world().resource::<InteractButtons>().secondary, held);
        assert_eq!(release(&mut app, KeyCode::KeyQ).secondary, up);
        app.update();
        assert_eq!(*app.world().resource::<InteractButtons>(), InteractButtons::default());
        let pressed = press(&mut app, KeyCode::KeyE);
        assert_eq!((pressed.use_btn, pressed.secondary), (down, ButtonEdges::default()));
        assert_eq!(release(&mut app, KeyCode::KeyE).use_btn, up);
    }

    /// The list's keys do nothing while the list is closed; open, the arrows move a row and
    /// Escape is Back.
    #[test]
    fn list_keys_live_only_while_open() {
        let mut app = interact_app();
        assert_eq!(press(&mut app, KeyCode::ArrowDown).scroll, 0, "list key live while closed");
        release(&mut app, KeyCode::ArrowDown);
        assert!(!press(&mut app, KeyCode::Escape).back, "back live while closed");
        release(&mut app, KeyCode::Escape);
        app.world_mut().resource_mut::<InteractListOpen>().0 = true;
        app.update();
        assert_eq!(press(&mut app, KeyCode::ArrowDown).scroll, 1);
        assert_eq!(release(&mut app, KeyCode::ArrowDown).scroll, 0);
        assert_eq!(press(&mut app, KeyCode::ArrowUp).scroll, -1);
        release(&mut app, KeyCode::ArrowUp);
        assert!(press(&mut app, KeyCode::Escape).back);
        release(&mut app, KeyCode::Escape);
        app.world_mut().resource_mut::<InteractListOpen>().0 = false;
        app.update();
        assert_eq!(press(&mut app, KeyCode::ArrowDown).scroll, 0, "list key live after it closed");
    }

    /// A row chosen with the D-pad ends there: while the button stays down after the list closed, play does not hear it (D-pad
    /// down draws the weapon). The next press is play's again.
    #[test]
    fn a_d_pad_button_held_as_the_list_closes_does_not_reach_play() {
        use bevy_input::gamepad::{Gamepad, GamepadButton::DPadDown};

        #[derive(Component)]
        struct Play;
        #[derive(InputAction)]
        #[action_output(bool)]
        struct PlayAction;
        #[derive(Resource, Default)]
        struct Heard(usize);
        fn hear(plays: Query<&ActionEvents, With<Action<PlayAction>>>, mut heard: ResMut<Heard>) {
            heard.0 += plays.iter().filter(|e| e.contains(ActionEvents::START)).count();
        }
        let mut app = App::new();
        app.add_plugins((bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin))
            .insert_resource(UiKeymap(keymap()))
            .add_input_context::<Play>()
            .init_resource::<Heard>()
            .add_systems(Update, hear);
        add_use(&mut app);
        app.finish();
        app.cleanup();
        let context = app.world_mut().spawn(Play).id();
        let action = app.world_mut().spawn((ActionOf::<Play>::new(context), Action::<PlayAction>::new())).id();
        app.world_mut().spawn((BindingOf(action), Binding::from(DPadDown)));
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let hold = |app: &mut App, down: bool| {
            let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
            if down { pad.digital_mut().press(DPadDown) } else { pad.digital_mut().release(DPadDown) }
            pad.analog_mut().set(DPadDown, f32::from(u8::from(down)));
            app.update();
        };
        app.world_mut().resource_mut::<InteractListOpen>().0 = true;
        app.update();
        hold(&mut app, true);
        assert_eq!(app.world().resource::<InteractButtons>().scroll, 1, "the list has it");
        app.world_mut().resource_mut::<InteractListOpen>().0 = false;
        (0..20).for_each(|_| app.update());
        assert_eq!(app.world().resource::<Heard>().0, 0, "held after the list closed");
        hold(&mut app, false);
        hold(&mut app, true);
        assert_eq!(app.world().resource::<Heard>().0, 1, "a new press is play's");
    }

    /// BG-105 (IN47h): open, the list pointer reports the mouse's vertical travel (down positive,
    /// px) and the right stick's tilt (up negative); closed, neither.
    #[test]
    fn the_list_pointer_reads_mouse_and_stick_while_open() {
        use bevy_input::gamepad::{Gamepad, GamepadAxis};
        use bevy_input::mouse::MouseMotion;
        let mut app = interact_app();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let moved = |app: &mut App, dy: f32| {
            app.world_mut().write_message(MouseMotion { delta: [0.0, dy].into() });
            app.update();
            *app.world().resource::<InteractButtons>()
        };
        assert!(moved(&mut app, 30.0).point_mouse_px.abs() < f32::EPSILON, "pointer live while closed");
        app.world_mut().resource_mut::<InteractListOpen>().0 = true;
        app.update();
        let b = moved(&mut app, 30.0);
        assert!((b.point_mouse_px - 30.0).abs() < 1e-3, "{b:?}");
        assert!((moved(&mut app, -12.0).point_mouse_px + 12.0).abs() < 1e-3);
        app.world_mut().get_mut::<Gamepad>(pad).expect("pad").analog_mut().set(GamepadAxis::RightStickY, 1.0);
        let b = moved(&mut app, 0.0);
        assert!((b.point_stick + 1.0).abs() < 1e-3, "stick up = previous rows: {b:?}");
    }

    /// A Toggle cell on Use / Use Secondary reaches the gesture as a mode, not as a toggle
    /// condition: the button still reports its own presses.
    #[test]
    fn toggle_cells_are_modes() {
        let mut app = interact_app();
        {
            let mut keymap = app.world_mut().resource_mut::<UiKeymap>();
            keymap.0.set_press_mode(&Control::Use.id(), PressMode::Toggle).expect("use toggles");
            keymap.0.set_press_mode(&Control::UseSecondary.id(), PressMode::Toggle).expect("secondary toggles");
        }
        app.update();
        app.update();
        let pressed = press(&mut app, KeyCode::KeyE);
        assert!(pressed.list_toggle && pressed.commit_press);
        assert!(pressed.use_btn.pressed);
        assert!(release(&mut app, KeyCode::KeyE).use_btn.released, "Use got a toggle condition");
    }

    /// The character window has a row to bind and no default input; what the player binds survives the profile.
    #[test]
    fn the_character_window_is_unbound_until_the_player_binds_it() {
        use sf_ui::Device::{Gamepad, Kbm};
        let id = Control::Character.id();
        let mut keymap = keymap();
        assert_eq!(keymap.bound_all(&id).count(), 0, "no device");
        assert!(keymap.rows(None).iter().any(|r| r.action == id && !r.conflicted && !r.modified));
        keymap.set(&id, Kbm, &["key:KeyP"]).expect("bind a key");
        keymap.set(&id, Gamepad, &["pad:Mode"]).expect("bind a pad button");
        let mut again = super::keymap();
        assert!(again.load_tables(&keymap.to_tables()).is_empty());
        assert_eq!(again.bound_all(&id).collect::<Vec<_>>(), ["key:KeyP", "pad:Mode"]);
        again.reset(&id, None);
        assert_eq!(again.bound_all(&id).count(), 0, "reset unbinds it again");
    }

    /// A profile from before the D-pad had play actions of its own: what the player put on D-pad down or up stays alone
    /// there, drawing the weapon and the zoom wait unbound, and every other row is at its default.
    #[test]
    fn an_old_profile_keeps_its_d_pad_buttons_to_itself() {
        use sf_ui::Device::{Gamepad, Kbm};
        let text = "[bindings.gameplay]\njump = { gamepad = [\"pad:DPadDown\"] }\nsneak = { gamepad = [\"pad:DPadUp\"] }";
        let profile = sf_mods::Profile::from_toml("old", text).expect("a profile");
        let mut keymap = keymap();
        let gave: Vec<_> = keymap.load_from(&profile).into_iter().map(|i| i.action).collect();
        let view: Vec<_> = Control::ALL.map(Control::id).into_iter().filter(|id| keymap.defaults(id, Gamepad).contains(&"pad:DPadUp".to_owned())).collect();
        for id in [Control::ReadyWeapon.id()].iter().chain(&view) {
            assert!(gave.contains(id), "{id} said nothing: {gave:?}");
            assert!(keymap.bound(id, Gamepad).is_empty(), "{id}");
            assert_eq!(keymap.bound(id, Kbm), keymap.defaults(id, Kbm), "{id}");
        }
        assert_eq!(gave.len(), 1 + view.len(), "{gave:?}");
        assert_eq!(keymap.bound(&ListControl::Next.id(), Gamepad), ["pad:DPadDown"], "the list has its own keys");
        for id in [Control::Jump.id(), Control::Sneak.id()] {
            let input = &keymap.bound(&id, Gamepad)[0];
            assert!(keymap.conflicts_of(&id, input).is_empty(), "{id} still shares {input}");
        }
        assert_eq!(keymap.to_tables(), profile.bindings);
        let mut fresh = super::keymap();
        assert!(fresh.load_from(&sf_mods::Profile::from_toml("new", "").expect("empty")).is_empty());
        assert!(fresh.rows(None).iter().all(|r| !r.modified), "an unedited profile is today's bindings");
    }

    /// A key the player is choosing for an action does nothing else meanwhile: F9 did not load a save, nor does the key do its
    /// new work before it was let go.
    #[test]
    fn a_key_that_is_being_chosen_does_nothing_else() {
        use sf_ui::{Device, SlotRef};
        use sf_ui_bevy::{SfUiPlugin, UiRebinder};

        #[derive(Resource, Default)]
        struct Heard([usize; 2]);
        fn hear(saves: Query<&ActionEvents, With<Action<QuickSaveAction>>>, loads: Query<&ActionEvents, With<Action<QuickLoadAction>>>, mut heard: ResMut<Heard>) {
            heard.0[0] += saves.iter().filter(|e| e.contains(ActionEvents::START)).count();
            heard.0[1] += loads.iter().filter(|e| e.contains(ActionEvents::START)).count();
        }
        let mut app = App::new();
        app.add_plugins((bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin, SfUiPlugin))
            .insert_resource(UiKeymap(keymap()))
            .init_resource::<Heard>()
            .add_systems(Update, hear);
        add_use(&mut app);
        app.finish();
        app.cleanup();
        (0..3).for_each(|_| app.update());
        let tap = |app: &mut App, key: KeyCode| {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            (0..5).for_each(|_| app.update());
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
            (0..5).for_each(|_| app.update());
            std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
        };
        let choose = |app: &mut App, control: Control| {
            app.world_mut().resource_scope(|world, mut rebinder: Mut<UiRebinder>| {
                rebinder.start(world.resource::<UiKeymap>(), SlotRef { action: control.id(), device: Device::Kbm, slot: 0 }).expect("it has a slot");
            });
            (0..3).for_each(|_| app.update());
        };
        assert_eq!((tap(&mut app, KeyCode::F5), tap(&mut app, KeyCode::F9)), ([1, 0], [0, 1]));
        choose(&mut app, Control::QuickSave);
        assert_eq!(tap(&mut app, KeyCode::F6), [0, 0], "it was only chosen");
        assert_eq!((tap(&mut app, KeyCode::F5), tap(&mut app, KeyCode::F6)), ([0, 0], [1, 0]), "the new key, not the old one");
        // Taken already, so the player is asked; no save is loaded.
        choose(&mut app, Control::Jump);
        assert_eq!(tap(&mut app, KeyCode::F9), [0, 0], "the key of loading was only chosen");
    }

    /// Every keybinds row (gameplay and UI actions) has a display name in the builtin strings.
    #[test]
    fn every_action_has_a_label() {
        let strings = strings();
        let keymap = keymap();
        let rows = keymap.rows(None);
        assert!(!rows.is_empty());
        for row in rows {
            assert!(strings.0.has(&row.label), "no string for {}", row.label);
        }
        assert_eq!(strings.0.format("keybind-gameplay-move_forward", None), "Forward");
        assert_eq!(strings.0.format("keybind-gameplay-use", None), "Activate");
    }

    /// The key bindings screen's groups (`option_pages.ron`, id `keybinds`): every action stands in one, once, and each has a heading.
    /// The quick replies' actions are `mw_rpg_bevy`'s, tested there.
    #[test]
    fn every_action_stands_in_a_group() {
        let mut db = sf_records::RecordDb::new();
        sf_ui::register_kinds(&mut db).expect("the ui kinds");
        let source = db.add_source("bevyrrowind", &[]);
        let text = mw_base::GAME.text("records/option_pages.ron");
        // Its patches of the framework's own pages find nothing here; the page of the key bindings is its own.
        sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).expect("the file parses");
        let registry = sf_ui::UiRegistry::build(&db).0;
        let groups = &registry.option_page(sf_ui_screens::KEYBINDS_PAGE).expect("the page").def.groups;
        let mut named: Vec<&str> = groups.iter().flat_map(|g| &g.rows).map(String::as_str).filter(|r| !r.starts_with("quick_replies.")).collect();
        named.sort_unstable();
        let mut shipped: Vec<String> = keymap().rows(None).iter().map(|r| r.action.to_string()).collect();
        shipped.sort_unstable();
        assert_eq!(named, shipped);
        let strings = strings();
        for group in groups {
            assert!(strings.0.has(&format!("set-group-{}", group.id)), "no heading for {}", group.id);
        }
    }
}
