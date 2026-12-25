//! What feet sound like (superfargoth `docs/specs/step-sounds.md`): the `sf.audio.step` records on the bodies near the listener, again
//! when a dev build reloads its records.
//!
//! - An animated body steps on its clips' `SoundGen` keys (the graph's `footstep` events, the payload is the record's event word),
//!   a mover without an animator on a [`StrideTimer`].
//! - `audio.step.enabled` (off): the ground (the surface under the body, `water` for feet in it), the loudness by speed, landings
//!   (`land`) and swimming strokes; a sneaking body is as quiet as `audio.step.sneak_volume` says. Off, a step is its footwear's sound at full volume, as before.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{debug, info, warn};
use bevy_math::Vec3;
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use bevy_audio::SpatialListener;
use mw_audio::Footwear;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_anim_bevy::AnimEvent;
use sf_audio::{
    Foot, STEP_ENABLED, STEP_LAND_FULL_MPS, STEP_LAND_MIN_MPS, STEP_LOUD_MPS, STEP_QUIET_MPS, STEP_QUIET_VOLUME, STEP_RANGE_M, STEP_SNEAK_VOLUME, Step,
    StepParams, StepRows, StrideTimer,
};
use sf_audio_bevy::{AudioBank, AudioCues, AudioSystems, PlaySound, PlaySoundScaled, SoundAt};
use sf_character_bevy::ViewArms;
use sf_controller_bevy::{Locomotion, Mover, MoverMode, Surfaces};
use sf_records::RecordDb;
use sf_swim_bevy::swim::InWater;
use sf_tunables_bevy::TunablesAppExt;

/// Per-frame travel above this is a teleport or an origin shift, not a step.
const STEP_JUMP_M: f32 = 3.0;

/// The event word of a landing.
const LAND: &str = "land"; // content: code (format word)
/// The ground of feet that stand in water.
const WATER: &str = "water"; // content: code (format word)

/// The table and how it is played.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct StepAudio {
    pub on: bool,
    pub params: StepParams,
    pub rows: StepRows,
}

/// The systems that play steps.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StepSystems;

/// A walking body's footsteps: a mover's or an action body's (the player, fighters). The distance ones are a mover's
/// without an animator.
#[derive(Component, Default)]
pub struct Footsteps {
    timer: StrideTimer,
    last: Option<Vec3>,
    /// How fast it falls, m/s; 0 on the ground.
    fall_mps: f32,
    pub footwear: Footwear,
}

pub(super) fn add(app: &mut App, db: &RecordDb) {
    let rows = load(db, app.world().resource::<AudioCues>(), app.world().resource::<AudioBank>());
    app.insert_resource(StepAudio { on: STEP_ENABLED.default_value(), rows, ..StepAudio::default() });
    let _ = app.add_tunable(&STEP_ENABLED).bind_resource(|s: &mut StepAudio, v| s.on = v);
    let _ = app.add_tunable(&STEP_QUIET_MPS).bind_resource(|s: &mut StepAudio, v| s.params.quiet_mps = v);
    let _ = app.add_tunable(&STEP_LOUD_MPS).bind_resource(|s: &mut StepAudio, v| s.params.loud_mps = v);
    let _ = app.add_tunable(&STEP_QUIET_VOLUME).bind_resource(|s: &mut StepAudio, v| s.params.quiet_volume = v);
    let _ = app.add_tunable(&STEP_LAND_MIN_MPS).bind_resource(|s: &mut StepAudio, v| s.params.land_min_mps = v);
    let _ = app.add_tunable(&STEP_LAND_FULL_MPS).bind_resource(|s: &mut StepAudio, v| s.params.land_full_mps = v);
    let _ = app.add_tunable(&STEP_RANGE_M).bind_resource(|s: &mut StepAudio, v| s.params.range_m = v);
    let _ = app.add_tunable(&STEP_SNEAK_VOLUME).bind_resource(|s: &mut StepAudio, v| s.params.sneak_volume = v);
    app.add_systems(Update, (reload.run_if(resource_exists_and_changed::<LiveRecords>), add_footsteps).before(StepSystems))
        .add_systems(Update, (anim_footsteps, footsteps, landings).in_set(StepSystems).before(AudioSystems));
}

fn load(db: &RecordDb, cues: &AudioCues, bank: &AudioBank) -> StepRows {
    let rows = StepRows::load(db);
    let all = rows.all();
    info!("audio: feet have {} sounds", all.len());
    let missing: Vec<&str> =
        all.into_iter().filter(|c| !cues.0.groups.contains_key(*c) && !bank.0.0.contains_key(*c)).map(sf_records::RecordId::as_str).collect();
    if !missing.is_empty() {
        warn!("audio: sf.audio.step names sounds that are not there: {}", missing.join(", "));
    }
    rows
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn reload(live: Res<LiveRecords>, cues: Res<AudioCues>, bank: Res<AudioBank>, mut steps: ResMut<StepAudio>) {
    steps.rows = load(&live.0, &cues, &bank);
}

/// Kept through a fight: a walker that turns fighter and back swaps its [`Mover`] for an [`ActionBody`] and stays shod.
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn add_footsteps(mut commands: Commands, bodies: Query<Entity, Or<(Added<Mover>, Added<ActionBody>)>>) {
    for e in &bodies {
        commands.entity(e).insert_if_new(Footsteps::default());
    }
}

/// The body whose steps `animator`'s events are: itself or its nearest parent with [`Footsteps`]. A first-person view's
/// own arms ([`ViewArms`]) beside the body are nobody's: their clips step along with the body's.
pub(crate) fn stepper<S>(animator: Entity, parents: &Query<&ChildOf>, arms: &Query<(), With<ViewArms>>, steps: impl Fn(Entity) -> Option<S>) -> Option<S> {
    let mut at = animator;
    loop {
        if arms.contains(at) {
            return None;
        }
        if let Some(s) = steps(at) {
            return Some(s);
        }
        at = parents.get(at).ok()?.parent();
    }
}

/// Plays the rows of the table on a body.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Feet<'w, 's> {
    audio: Res<'w, StepAudio>,
    surfaces: Option<Res<'w, Surfaces>>,
    water: Option<Res<'w, InWater>>,
    listener: Query<'w, 's, &'static GlobalTransform, With<SpatialListener>>,
    characters: Query<'w, 's, &'static ActionCharacter>,
    plain: MessageWriter<'w, PlaySound>,
    scaled: MessageWriter<'w, PlaySoundScaled>,
}

impl Feet<'_, '_> {
    /// Near enough to be heard.
    fn heard(&self, at: Vec3) -> bool {
        self.listener.iter().next().is_some_and(|ear| ear.translation().distance(at) <= self.audio.params.range_m)
    }

    /// `mps`: how fast the body is, or fell.
    fn play(&mut self, body: Entity, loco: &Locomotion, event: &str, wears: Footwear, (mps, volume): (f32, f32)) {
        let wears = Some(wears.word());
        if !self.audio.on {
            for cue in self.audio.rows.cues(&Step { event, wears, ..Step::default() }) {
                self.plain.write(PlaySound { cue: cue.clone(), at: SoundAt::Entity(body) });
            }
            return;
        }
        let sneaks = self.characters.get(body).is_ok_and(|c| c.state.mode.mode == sf_action::Mode::Sneak);
        let volume = if sneaks { volume * self.audio.params.sneak_volume } else { volume };
        if volume <= 0.0 {
            return;
        }
        let ground = if self.water.as_ref().is_some_and(|w| w.0.contains(&body)) {
            Some(WATER)
        } else {
            loco.grounded.and_then(|g| self.surfaces.as_ref().map(|s| s.0.name(g.surface)))
        };
        debug!("audio: {body} {event} on {ground:?} in {wears:?}, {volume:.2} loud");
        for cue in self.audio.rows.cues(&Step { event, ground, wears, mps }) {
            self.scaled.write(PlaySoundScaled { play: PlaySound { cue: cue.clone(), at: SoundAt::Entity(body) }, volume });
        }
    }
}

/// Animated bodies step on their clips' `SoundGen: Left/Right` text keys
/// (`mw_anim::events::FOOTSTEP`, payload the foot), as the graph's leading clip
/// fires them at its playback rate: the sound lands on the plant (AN-3). Only
/// a dominant clip's keys count (weight ≥ 0.5), so a crossfade doesn't step twice.
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn anim_footsteps(
    mut events: MessageReader<AnimEvent>,
    bodies: Query<(Entity, Option<&Mover>, Option<&ActionBody>, &GlobalTransform, &Footsteps)>,
    (parents, arms): (Query<&ChildOf>, Query<(), With<ViewArms>>),
    mut feet: Feet,
) {
    for e in events.read() {
        if &*e.name != mw_anim::events::FOOTSTEP || e.weight < 0.5 {
            continue;
        }
        let Some(foot) = e.payload.as_deref() else { continue };
        let Some((body, mover, action, global, steps)) = stepper(e.entity, &parents, &arms, |b| bodies.get(b).ok()) else { continue };
        let Some(loco) = mover.map(|m| &m.loco).or(action.map(|a| &a.loco)) else { continue };
        let there = match loco.mode {
            MoverMode::Swim { .. } => feet.audio.on,
            _ => loco.grounded.is_some(),
        };
        if there && feet.heard(global.translation()) {
            let mps = loco.motion.velocity.length();
            let volume = feet.audio.params.step(mps);
            feet.play(body, loco, foot, steps.footwear, (mps, volume));
        }
    }
}

/// Movers without an animator: one step per stride of grounded travel
/// (`mw_audio::stride_m` from the speed).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn footsteps(time: Res<Time>, mut movers: Query<(Entity, &Mover, &GlobalTransform, &mut Footsteps)>, mut feet: Feet) {
    let dt = time.delta_secs();
    for (e, mover, global, mut steps) in &mut movers {
        if mover.animator.is_some() {
            continue;
        }
        let pos = global.translation();
        let Some(last) = steps.last.replace(pos) else { continue };
        let travel = (pos - last).with_y(0.0).length();
        if mover.loco.grounded.is_none() || travel < 1e-4 || travel > STEP_JUMP_M || dt <= 0.0 {
            steps.timer.reset();
            continue;
        }
        let Some(foot) = steps.timer.advance(travel, mw_audio::stride_m(travel / dt)) else { continue };
        if feet.heard(pos) {
            let event = if foot == Foot::Left { "left" } else { "right" };
            let volume = feet.audio.params.step(travel / dt);
            feet.play(e, &mover.loco, event, steps.footwear, (travel / dt, volume));
        }
    }
}

/// A body that was in the air and stands is heard, the louder the faster it fell.
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn landings(mut bodies: Query<(Entity, Option<&Mover>, Option<&ActionBody>, &GlobalTransform, &mut Footsteps)>, mut feet: Feet) {
    if !feet.audio.on {
        return;
    }
    for (e, mover, action, global, mut steps) in &mut bodies {
        let Some(loco) = mover.map(|m| &m.loco).or(action.map(|a| &a.loco)) else { continue };
        let on_foot = matches!(loco.mode, MoverMode::Ground);
        if on_foot && loco.grounded.is_none() && !loco.traversing {
            steps.fall_mps = (-loco.vertical_speed).max(0.0);
            continue;
        }
        if steps.fall_mps == 0.0 {
            continue;
        }
        let fell = std::mem::take(&mut steps.fall_mps);
        if let Some(volume) = feet.audio.params.land(fell).filter(|_| on_foot && loco.grounded.is_some() && feet.heard(global.translation())) {
            feet.play(e, loco, LAND, steps.footwear, (fell, volume));
        }
    }
}
