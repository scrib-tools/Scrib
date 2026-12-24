//! The spellmaking screen (`docs/specs/crafting-adapter.md` "Spellmaking"): `sf_ui_screens::compose_screen` over the session
//! of [`super::spellmaking`], on top of the conversation it was opened from. The world goes on, as in any conversation
//! (`records/screens.ron`).
//!
//! - **Opens** with a session, **closes** with it: a bought spell, goodbye, walking away, a fight, a load.
//! - **Leaving** the screen by any other way (the stack cleared) ends the session. Nothing was paid, the draft is gone.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ComposeScreen, ComposeScreenEvent, ScreenSystems};

use super::Rpg;
use super::spellmaking::{Maker, SpellmakingRequest, apply_requests, asks, model, open};
use crate::effects::MwEffectsRes;
use crate::window_work::WindowWork;

/// The screen's id.
pub const SPELLMAKING: &str = "spellmaking";

/// From `spellmaking::add`.
pub(super) fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.add_message::<ComposeScreenEvent>();
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<Rpg>);
    app.add_systems(
        Update,
        (
            forward.after(ScreenSystems::Input).before(apply_requests).in_set(WindowWork::SpellRequests),
            (follow, refresh).chain().after(open).after(apply_requests).before(ScreenSystems::Sync).in_set(WindowWork::Spellmaking),
        )
            .run_if(ready),
    );
}

/// What the player did → requests.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn forward(
    mut events: MessageReader<ComposeScreenEvent>,
    screens: Query<&UiScreenRoot>,
    rpg: Res<Rpg>,
    magic: Option<Res<MwEffectsRes>>,
    mut out: MessageWriter<SpellmakingRequest>,
) {
    for event in events.read().filter(|e| screens.get(e.screen).is_ok_and(|root| root.0.as_str() == SPELLMAKING)) {
        if let Some(request) = rpg.making().zip(magic.as_ref()).and_then(|(making, fx)| asks(making, &fx.0, &event.intent)) {
            out.write(request);
        }
    }
}

/// The screen and the session open and end together (module docs). `shown`: the session's screen was opened.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(mut commands: Commands, mut rpg: ResMut<Rpg>, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>, mut shown: Local<bool>) {
    match (rpg.making().is_some(), stack.0.is_open(SPELLMAKING)) {
        (true, false) if !*shown => match stack.0.push(&registry.0, SPELLMAKING) {
            Ok(_) => _ = commands.spawn((UiScreenRoot(SPELLMAKING.into()), ComposeScreen::default())),
            Err(e) => {
                warn!("spellmaking screen: {e:?}");
                rpg.making = None;
            }
        },
        (true, false) => rpg.making = None,
        (false, true) => _ = stack.0.close(SPELLMAKING),
        _ => {}
    }
    *shown = rpg.making().is_some();
}

/// The open screen follows the session, the gold and the sheets.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(maker: Maker, mut screens: Query<(&UiScreenRoot, &mut ComposeScreen)>) {
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == SPELLMAKING) {
        if let Some(model) = model(&maker)
            && screen.model != model
        {
            screen.model = model;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{AssetPlugin, MinimalPlugins};
    use bevy_ecs::schedule::Schedules;

    use super::*;

    /// The game registers every dialogue system, whatever is switched off: an order that closes a circle would stop it at
    /// launch. The other tests here run a few of them only.
    #[test]
    fn the_whole_dialogue_registers_without_a_circle() {
        let db = crate::effects::test_records::spell_db(&[]);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy_input::InputPlugin));
        crate::dialogue::add(&mut app, Some(db.clone()), None, None);
        crate::stats::add(&mut app, Some(db));
        assert!(app.world().contains_resource::<Rpg>(), "the dialogue is on");
        app.finish();
        let mut update = app.world_mut().resource_mut::<Schedules>().remove(Update).expect("the game's frame");
        update.initialize(app.world_mut()).expect("no circle");
        // The check sees one: the screen's systems the other way round.
        update.add_systems((|| {}).after(ScreenSystems::Sync).before(open));
        assert!(update.initialize(app.world_mut()).is_err());
    }
}
