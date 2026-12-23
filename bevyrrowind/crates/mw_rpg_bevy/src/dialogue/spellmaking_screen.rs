//! The spellmaking screen (`docs/specs/crafting-adapter.md` "Spellmaking"): `sf_ui_screens::compose_screen` over the session
//! of [`super::spellmaking`], on top of the conversation it was opened from. The world goes on, as in any conversation
//! (`ui/screens.ron`).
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

/// The screen's id.
pub const SPELLMAKING: &str = "spellmaking";

/// From `spellmaking::add`.
pub(super) fn add(app: &mut App) {
    crate::magic_window::add_screens(app);
    app.add_message::<ComposeScreenEvent>();
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<Rpg>);
    app.add_systems(
        Update,
        (
            forward.after(ScreenSystems::Input).before(apply_requests),
            (follow, refresh).chain().after(open).after(apply_requests).before(ScreenSystems::Sync),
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
