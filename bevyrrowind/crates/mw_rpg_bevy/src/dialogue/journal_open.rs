//! What opens and closes the journal: the `journal` action of the player's keymap (J; no pad button, the player can bind
//! one) and the pause menu's Journal entry ([`JournalOpen`], the way in on a pad). The action lives on the use context, so
//! the same key closes the open journal; Back closes it too, through the screen stack. It opens at its newest spread.
//!
//! With `journal.hand.enabled` on it opens as a book in the player's hands ([`JOURNAL_PAGE`] on the `sf.interact.page` record
//! [`JOURNAL`], `sf_held_page_bevy`), and time runs on. Where the hands can't hold one, and with the switch off, it is the
//! window ([`JOURNAL`]), which pauses the game.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::{Action, ActionEvents};
use bevy_input::prelude::*;
use bevy_log::prelude::*;
use bevy_ui::UiTargetCamera;
use mw_controls_bevy::JournalAction;
use mw_game_core::player::{PlayerBody, PlayerMode};
use sf_camera_bevy::PlayerCamera;
use sf_held_page_bevy::HeldPages;
use sf_records::RecordId;
use sf_rpg_ui::{Alphabet, JOURNAL_IN_HAND, JournalScreen};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{JournalUi, ScreenSystems};

use super::{JournalSeenStore, menu_open, shift, talk_requests};

/// The journal's screen over the whole window; also the id of the page record.
pub const JOURNAL: &str = "journal";
/// The journal's screen on a page in the hands.
pub const JOURNAL_PAGE: &str = "journal_page";

/// `journal.hand.enabled`.
#[derive(Resource, Default)]
struct InHand(bool);

/// Asks for the journal (the pause menu's Journal entry). Nothing opens while another menu is open.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct JournalOpen;

/// Registers the host (called by [`super::add`]).
pub fn add(app: &mut App) {
    app.init_resource::<InHand>();
    let _ = app.add_tunable(&JOURNAL_IN_HAND).bind_resource(|s: &mut InHand, v| s.0 = v);
    app.add_message::<JournalOpen>().init_resource::<JournalSeenStore>().add_systems(
        Update,
        toggle.after(talk_requests::talk_on_request).before(ScreenSystems::Spawn).run_if(resource_exists::<UiRegistryRes>),
    );
}

/// The action opens the journal when no other menu is open and closes it when it is; an ask only opens. A press with Shift
/// held is the development key on the same letter (`mw_walkers_bevy` `walkers.rs` `gizmos`), not the journal's.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn toggle(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    actions: Query<&ActionEvents, With<Action<JournalAction>>>,
    mut asks: MessageReader<JournalOpen>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    seen: Res<JournalSeenStore>,
    in_hand: Res<InHand>,
    mode: Option<Res<PlayerMode>>,
    mut pages: HeldPages,
    bodies: Query<Entity, With<PlayerBody>>,
    cameras: Query<(Entity, &PlayerCamera)>,
) {
    let asked = asks.read().count() > 0;
    let pressed = actions.iter().any(|e| e.contains(ActionEvents::START)) && !shift(&keys);
    if let Some(open) = [JOURNAL, JOURNAL_PAGE].into_iter().find(|id| pressed && stack.0.is_open(id)) {
        stack.0.close(open);
    } else if (pressed || asked) && !menu_open(&stack) {
        // The free camera is nobody's eyes.
        let playing = mode.is_none_or(|m| m.on);
        let reader = || cameras.iter().find_map(|(eye, c)| bodies.get(c.follow).ok().map(|body| (body, eye)));
        let page = (in_hand.0 && playing).then(reader).flatten().and_then(|(body, eye)| pages.take(body, eye, &RecordId::new(JOURNAL), JOURNAL_PAGE));
        if let Some(page) = page {
            let root = (UiScreenRoot(JOURNAL_PAGE.into()), JournalUi::book(newest(&seen)), UiTargetCamera(page.camera));
            commands.spawn(root);
            push(&mut stack, &registry, JOURNAL_PAGE);
        } else {
            open(&mut commands, &mut stack, &registry, &seen);
        }
    }
}

fn newest(seen: &JournalSeenStore) -> JournalScreen {
    JournalScreen::new(Alphabet::default(), 2, seen.0.clone())
}

fn push(stack: &mut ScreenStackRes, registry: &UiRegistryRes, id: &str) {
    if let Err(e) = stack.0.push(&registry.0, id) {
        warn!("journal: {e:?}");
    }
}

/// Puts the journal's window on the stack.
pub(super) fn open(commands: &mut Commands, stack: &mut ScreenStackRes, registry: &UiRegistryRes, seen: &JournalSeenStore) {
    commands.spawn((UiScreenRoot(JOURNAL.into()), JournalUi::new(newest(seen))));
    push(stack, registry, JOURNAL);
}

#[cfg(test)]
#[path = "journal_page_tests.rs"]
mod page_tests;

#[cfg(test)]
mod tests {
    //! The host with the real input, UI and controls; keys and pad buttons are pressed on their devices.
    use bevy::input::gamepad::{Gamepad, GamepadButton};
    use bevy::prelude::{AssetPlugin, ImagePlugin, InteractionPlugin, MinimalPlugins, PickingPlugin, TransformPlugin};
    use mw_controls_bevy::Control;
    use sf_ui::Device;
    use sf_ui_bevy::UiKeymap;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
            .add_plugins((bevy::text::TextPlugin, bevy::ui::UiPlugin, bevy::input::InputPlugin, PickingPlugin, InteractionPlugin))
            .add_plugins((bevy_enhanced_input::prelude::EnhancedInputPlugin, sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin))
            .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()));
        add(&mut app);
        mw_controls_bevy::add(&mut app);
        app.finish();
        (0..3).for_each(|_| app.update());
        app
    }

    fn is_open(app: &App) -> bool {
        app.world().resource::<ScreenStackRes>().0.is_open(JOURNAL)
    }

    fn press(app: &mut App, held: &[KeyCode], key: KeyCode) {
        let set = |app: &mut App, key, down: bool| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            if down { keys.press(key) } else { keys.release(key) }
            app.update();
        };
        for key in held {
            set(app, *key, true);
        }
        set(app, key, true);
        set(app, key, false);
        for key in held {
            set(app, *key, false);
        }
        app.update();
    }

    #[test]
    fn j_opens_and_closes_the_journal() {
        let mut app = app();
        press(&mut app, &[], KeyCode::KeyJ);
        assert!(is_open(&app));
        press(&mut app, &[], KeyCode::KeyJ);
        assert!(!is_open(&app), "the same key closes it");
    }

    /// Shift+J is a development key: it neither opens the journal nor closes an open one, on either Shift.
    #[test]
    fn shift_j_opens_no_journal() {
        let mut app = app();
        for held in [KeyCode::ShiftLeft, KeyCode::ShiftRight] {
            press(&mut app, &[held], KeyCode::KeyJ);
            assert!(!is_open(&app), "{held:?}+J opened it");
        }
        press(&mut app, &[], KeyCode::KeyJ);
        press(&mut app, &[KeyCode::ShiftLeft], KeyCode::KeyJ);
        assert!(is_open(&app), "Shift+J closed it");
    }

    /// The journal has no pad button until the player binds one; that one opens and closes it. An ask over an open menu
    /// opens nothing.
    #[test]
    fn a_pad_button_the_player_binds_opens_and_closes_the_journal() {
        let mut app = app();
        assert!(app.world().resource::<UiKeymap>().0.defaults(&Control::Journal.id(), Device::Gamepad).is_empty());
        app.world_mut().resource_mut::<UiKeymap>().0.set(&Control::Journal.id(), Device::Gamepad, &["pad:Mode"]).expect("binds");
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        (0..2).for_each(|_| app.update());
        let tap = |app: &mut App| {
            for down in [true, false] {
                let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
                if down { pad.digital_mut().press(GamepadButton::Mode) } else { pad.digital_mut().release(GamepadButton::Mode) }
                pad.analog_mut().set(GamepadButton::Mode, if down { 1.0 } else { 0.0 });
                app.update();
            }
        };
        tap(&mut app);
        assert!(is_open(&app));
        app.world_mut().write_message(JournalOpen);
        app.update();
        assert_eq!(app.world_mut().query::<&JournalUi>().iter(app.world()).count(), 1, "asked for while it is open");
        tap(&mut app);
        assert!(!is_open(&app));
    }
}
