//! The player's live numbers, from the tunables store to whoever uses them: one system for the player cameras (the eye and
//! its feel layers, the view settings, the aim), one for the bodies (the turn with the view, the shared Dodge / Sprint
//! button). Their tunables are declared beside what they do: [`crate::fp_eye`], [`crate::fp_feel`], [`crate::player_view`],
//! [`crate::aiming`], [`crate::dodge_sprint`]. The store is read when it changed, not every frame.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_combat::sf_tunables::{Def, Type};
use sf_action::{SPRINT_ON_PRESS, TAP_HOLD_S, TapHold, VIEW_SPRINT_CONE_DEG, VIEW_TURN_LIMIT_DEG};
use sf_action_bevy::{ActionCharacter, ActionSystems, PlayerInput};
use sf_camera::eye::{OWN_EYE, RIG};
use sf_camera::player::{INVERT_Y, ZOOM_STICK_RATE, ZOOM_TAP_S};
use sf_camera::{AimParams, EyeParams, FeelParams, LookSpeed, TalkParams};
use sf_camera_bevy::{CameraSystems, LookInput, PlayerCamera};
use sf_console_bevy::sf_tunables_bevy::Tunables;

/// A module's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Eye,
    Feel,
    View,
    Aim,
    TapHold,
}

/// Whose numbers are kept up: a module that is not in the app leaves its own as they are.
#[derive(Resource, Default)]
pub(crate) struct Parts(Vec<Part>);

fn has(parts: Option<&Parts>, part: Part) -> bool {
    parts.is_none_or(|p| p.0.contains(&part))
}

/// How often the store was read, by [`tune`] and by [`tune_bodies`].
#[cfg(test)]
#[derive(Resource, Default)]
pub(crate) struct StoreReads(pub(crate) usize, pub(crate) usize);

/// Keeps `part` up; the first one brings the two systems.
pub(crate) fn add(app: &mut App, part: Part) {
    if let Some(mut parts) = app.world_mut().get_resource_mut::<Parts>() {
        parts.0.push(part);
        return;
    }
    app.insert_resource(Parts(vec![part]))
        .add_systems(Update, tune.run_if(due).before(CameraSystems::Fov))
        .add_systems(FixedUpdate, tune_bodies.before(ActionSystems::Sample));
}

fn read<T>(tunables: Option<&Tunables>, def: &'static Def<T>) -> T
where
    T: for<'v> Type<Read<'v> = T> + Sync,
{
    tunables.and_then(|t| t.id_of(def).ok().map(|id| t.read(id))).unwrap_or(def.default_value())
}

/// A revision of the store (`None`: there is no store).
#[derive(PartialEq)]
struct Seen(Option<u64>);

/// The store changed since the last run, or a camera came (also the first run, with or without a store).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn due(tunables: Option<Res<Tunables>>, new: Query<(), Added<PlayerCamera>>, mut seen: Local<Option<Seen>>) -> bool {
    let revision = Some(Seen(tunables.map(|t| t.revision())));
    let changed = *seen != revision;
    *seen = revision;
    changed || !new.is_empty()
}

/// The store's values onto the look input and every player camera, written where they differ; no eye and no feel with
/// `camera.fp.rig` off. Nothing else writes these fields in the game.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tune(
    tunables: Option<Res<Tunables>>,
    parts: Option<Res<Parts>>,
    look: Option<ResMut<LookInput>>,
    mut cameras: Query<&mut PlayerCamera>,
    #[cfg(test)] reads: Option<ResMut<StoreReads>>,
) {
    #[cfg(test)]
    if let Some(mut n) = reads {
        n.0 += 1;
    }
    let store = tunables.as_deref();
    let number = |d: &Def<f32>| store.and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let has = |part| has(parts.as_deref(), part);
    if let Some(mut look) = look.filter(|_| has(Part::View)) {
        look.set_if_neq(LookInput(LookSpeed::from_values(number, read(store, &INVERT_Y))));
    }
    let rig = read(store, &RIG);
    let own = read(store, &OWN_EYE);
    let eye = rig.then(|| EyeParams { own, ..EyeParams::from_values(number) });
    let feel = rig.then(|| if own { FeelParams::own_eye(number) } else { FeelParams::from_values(number) });
    let aim = AimParams::from_values(number);
    let talk = TalkParams::from_values(read(store, &sf_camera::talk::ON), number);
    let (fov, rate, tap) = (crate::player_view::fov_deg(store), number(&ZOOM_STICK_RATE), number(&ZOOM_TAP_S));
    for mut cam in &mut cameras {
        if has(Part::Eye) && cam.params.eye != eye {
            cam.params.eye = eye;
        }
        if has(Part::Feel) && cam.params.feel != feel {
            cam.params.feel = feel;
        }
        if has(Part::Aim) && cam.params.aim != aim {
            cam.params.aim = aim;
        }
        if !has(Part::View) {
            continue;
        }
        if cam.params.talk != talk {
            cam.params.talk = talk;
        }
        let zoom = cam.params.zoom;
        if (zoom.stick_rate.to_bits(), zoom.tap_s.to_bits()) != (rate.to_bits(), tap.to_bits()) {
            (cam.params.zoom.stick_rate, cam.params.zoom.tap_s) = (rate, tap);
        }
        if cam.settings.fov_world.to_bits() != fov.to_bits() {
            cam.settings.fov_world = fov;
        }
    }
}

/// What [`tune_bodies`] last read, and at which revision of the store.
#[derive(Clone, Copy)]
pub(crate) struct BodyNumbers {
    revision: Option<u64>,
    cone: f32,
    limit: f32,
    tap_hold: TapHold,
}

/// The store's `move.view.*` into every character's params, and `move.input.*` into every local player's sampler. The store is
/// read when it changed; the characters are compared every tick, before anyone commands them: a fighter
/// (`sf_combat_bevy::npc`) sets a turn limit of its own on the ticks it picks a move, and only for those.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tune_bodies(
    tunables: Option<Res<Tunables>>,
    parts: Option<Res<Parts>>,
    mut characters: Query<&mut ActionCharacter>,
    mut players: Query<&mut PlayerInput>,
    mut last: Local<Option<BodyNumbers>>,
    #[cfg(test)] mut reads: Option<ResMut<StoreReads>>,
) {
    let store = tunables.as_deref();
    let revision = store.map(|t| t.revision());
    let was = *last;
    let now = was.filter(|n| n.revision == revision).unwrap_or_else(|| {
        #[cfg(test)]
        if let Some(n) = reads.as_mut() {
            n.1 += 1;
        }
        BodyNumbers {
            revision,
            cone: read(store, &VIEW_SPRINT_CONE_DEG).to_radians(),
            limit: read(store, &VIEW_TURN_LIMIT_DEG).to_radians(),
            tap_hold: TapHold::tuned(read(store, &TAP_HOLD_S), read(store, &SPRINT_ON_PRESS)),
        }
    });
    *last = Some(now);
    let facing = has(parts.as_deref(), Part::Eye);
    for mut c in characters.iter_mut().filter(|_| facing) {
        if (c.params.view_sprint_cone.to_bits(), c.params.view_turn_limit.to_bits()) != (now.cone.to_bits(), now.limit.to_bits()) {
            (c.params.view_sprint_cone, c.params.view_turn_limit) = (now.cone, now.limit);
        }
    }
    let changed = was.is_none_or(|n| n.tap_hold != now.tap_hold);
    let taps = has(parts.as_deref(), Part::TapHold);
    for mut player in players.iter_mut().filter(|_| taps) {
        if changed || player.is_added() {
            let button = player.dodge_sprint;
            player.sampler.set_tap_hold(button, now.tap_hold);
        }
    }
}
