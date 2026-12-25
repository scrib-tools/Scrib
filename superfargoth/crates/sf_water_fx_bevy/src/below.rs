//! What floats and rises under water (`water-below-life.md`): the specks round the eye, the bubbles of the bodies the host lists
//! ([`Divers`]) and the columns under the falls ([`FallSpray`]), by the rules of the record ([`sf_fx::Below`]). Presentation only. It
//! asks for effects while the eye is under water ([`EyeMedium`]) and is otherwise still: the bodies alone are followed over it too, so
//! that an eye which goes under after them sees the air they took down.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec3};
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use sf_coords::WorldPos;
use sf_fx::{Below, DiveCue, DiveKind, Diver, DiverNow, FxKey, FxPlace, FxRequest, PlayFx};
use sf_fx_bevy::FxSystems;
use sf_records::RecordId;
use sf_render_order_bevy::EyeMedium;
use sf_water_bevy::WaterCamera;

use crate::FallSpray;

/// One body in the water as it is drawn now; places in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct DiverBody {
    /// The same one next frame.
    pub key: u64,
    pub mouth: DVec3,
    /// Hands and feet, in the same order every frame.
    pub limbs: Vec<DVec3>,
    /// Height of the water over it.
    pub surface: f64,
    /// The share of its breath it has left, 0 to 1. `None`: it needs none, and breathes out nothing.
    pub air: Option<f32>,
    /// How large its body is against a person's: its bubbles are as much larger.
    pub girth: f32,
}

/// The rules, which the host keeps here for as long as anything is to be seen under water, and the bodies in the water of this frame.
/// It fills the list before [`BelowSystems::Step`], which leaves it empty. A body that is not listed is forgotten.
#[derive(Resource, Clone, Debug, Default)]
pub struct Divers {
    pub rules: Option<Arc<Below>>,
    pub bodies: Vec<DiverBody>,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BelowSystems {
    /// In `PostUpdate`; what is asked for plays in the same frame.
    Step,
}

/// Specks and bubbles under water, for a host that gives the rules.
pub struct BelowPlugin;

impl Plugin for BelowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Divers>().init_resource::<Runs>().add_message::<FxRequest>().add_systems(
            PostUpdate,
            step.in_set(BelowSystems::Step)
                .before(FxSystems::Run)
                .run_if(|divers: Res<Divers>, eye: Option<Res<EyeMedium>>, runs: Res<Runs>| !divers.bodies.is_empty() || !runs.idle() || divers.rules.is_some() && eye.is_some()),
        );
    }
}

/// What is followed, and what plays.
#[derive(Resource, Debug, Default)]
struct Runs {
    divers: HashMap<u64, Diver>,
    /// Air taken down that no eye has seen yet, and how many seconds it still waits.
    waiting: Vec<(PlayFx, f32)>,
    /// The specks: round which eye.
    drift: Option<(RecordId, Entity)>,
    plumes: HashSet<Entity>,
}

impl Runs {
    fn idle(&self) -> bool {
        self.divers.is_empty() && self.waiting.is_empty() && self.drift.is_none() && self.plumes.is_empty()
    }
}

fn key_of(of: &impl Hash) -> FxKey {
    let mut h = std::hash::DefaultHasher::new();
    ("sf_water_fx_bevy.below", of).hash(&mut h);
    FxKey(h.finish())
}

fn drift_key() -> FxKey {
    key_of(&"drift")
}

/// Under the surface there: what rises stops at it, a ground whose up points down.
fn under(surface: DVec3) -> Option<(WorldPos, Vec3)> {
    Some((WorldPos::from_f64(surface), Vec3::NEG_Y))
}

fn asked(cue: DiveCue, body: &DiverBody) -> PlayFx {
    let at = DVec3::from_array(cue.at);
    PlayFx { size: cue.size * body.girth, ground: under(at.with_y(body.surface)), ..PlayFx::new(cue.effect, FxPlace::World(WorldPos::from_f64(at))) }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn step(
    time: Res<Time>,
    eye: Option<Res<EyeMedium>>,
    mut divers: ResMut<Divers>,
    mut runs: ResMut<Runs>,
    cameras: Query<(Entity, &GlobalTransform), With<WaterCamera>>,
    falls: Query<(Entity, &FallSpray, &GlobalTransform)>,
    mut out: MessageWriter<FxRequest>,
) {
    let dt = time.delta_secs();
    let bodies = std::mem::take(&mut divers.bodies);
    let runs = &mut *runs;
    let Some(rules) = divers.rules.clone() else {
        for key in runs.drift.take().map(|_| drift_key()).into_iter().chain(runs.plumes.drain().map(|e| key_of(&e))) {
            out.write(FxRequest::Stop(key));
        }
        *runs = Runs::default();
        return;
    };

    let mut before = std::mem::take(&mut runs.divers);
    let mut cues = Vec::new();
    for body in &bodies {
        #[allow(clippy::cast_precision_loss)] // a share
        let mut diver = before.remove(&body.key).unwrap_or_else(|| Diver::new((body.key % 97) as f32 / 96.0));
        let limbs: Vec<[f64; 3]> = body.limbs.iter().map(DVec3::to_array).collect();
        diver.step(&rules, &DiverNow { mouth: body.mouth.to_array(), limbs: &limbs, surface: body.surface, air: body.air }, dt, &mut cues);
        runs.divers.insert(body.key, diver);
        for cue in cues.drain(..) {
            if cue.kind == DiveKind::Plunge && eye.is_none() {
                runs.waiting.push((asked(cue, body), rules.plunge.as_ref().map_or(0.0, |p| p.waits_s)));
            } else if eye.is_some() {
                out.write(asked(cue, body).into());
            }
        }
    }

    let Some(eye) = eye else {
        // Who draws has ended what ran.
        runs.drift = None;
        runs.plumes.clear();
        runs.waiting.retain_mut(|(_, left)| {
            *left -= dt;
            *left > 0.0
        });
        return;
    };
    for (play, _) in runs.waiting.drain(..) {
        out.write(play.into());
    }
    let camera = cameras.iter().next();
    let wanted = camera.zip(rules.drift(eye.sigma_t.element_sum() / 3.0)).map(|((camera, _), effect)| (effect.clone(), camera));
    if wanted != runs.drift {
        match &wanted {
            Some((effect, camera)) => {
                let place = FxPlace::Follow { entity: *camera, offset: Vec3::ZERO };
                out.write(PlayFx { key: Some(drift_key()), ..PlayFx::new(effect.clone(), place) }.into());
            }
            None => _ = out.write(FxRequest::Stop(drift_key())),
        }
        runs.drift = wanted;
    }
    plumes(&rules, camera.map(|(_, at)| at.translation()), &falls, &mut runs.plumes, &mut out);
}

/// A column under every fall near the eye.
fn plumes(rules: &Below, eye: Option<Vec3>, falls: &Query<(Entity, &FallSpray, &GlobalTransform)>, runs: &mut HashSet<Entity>, out: &mut MessageWriter<FxRequest>) {
    let near = |at: &GlobalTransform| eye.is_some_and(|eye| at.translation().distance(eye) < rules.reach_m);
    runs.retain(|e| {
        let stays = rules.plume.is_some() && falls.get(*e).is_ok_and(|(.., at)| near(at));
        if !stays {
            out.write(FxRequest::Stop(key_of(e)));
        }
        stays
    });
    let Some(plume) = &rules.plume else { return };
    for (e, FallSpray(fall), at) in falls {
        if !near(at) || runs.contains(&e) {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let Some((effect, size)) = plume.at(fall.speed as f32) else { continue };
        // Across the way the water leaves the lip, as wide as that.
        #[allow(clippy::cast_possible_truncation)]
        let half = |across: f64| (0.5 * fall.width * across.abs()).max(PLUME_HALF_M) as f32;
        let spread = Vec3::new(half(fall.along.y), 0.05, half(fall.along.x));
        let play = PlayFx {
            size,
            spread: Some(spread),
            ground: under(fall.at),
            key: Some(key_of(&e)),
            ..PlayFx::new(effect.clone(), FxPlace::World(WorldPos::from_f64(fall.at)))
        };
        out.write(play.into());
        #[allow(clippy::cast_possible_truncation)]
        out.write(FxRequest::Amount(key_of(&e), (fall.rate(1.0) as f32).min(plume.max_amount)));
        runs.insert(e);
    }
}

/// Half of how thick a falling sheet is where it goes in, at least, metres.
const PLUME_HALF_M: f64 = 0.25; // tunables: const (maths: a box without thickness shows a line of bubbles)

#[cfg(test)]
#[path = "below_tests.rs"]
mod tests;
