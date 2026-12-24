//! The nearest free place to stand around a body that cannot get out of where it is ("I am stuck"). The navmesh says where
//! one can walk, the physics whether the body fits there and whether an open way leads there. Asked once per press, so it has
//! no system and costs nothing otherwise.

use bevy_app::App;
use bevy_ecs::prelude::Resource;
use glam::Vec3;
use sf_controller::{GroundProbe, MoverParams, ground_at, open_way, stands_on};
use sf_coords::WorldPos;
use sf_nav::{AgentClassId, NavBackend, QueryFilter};
use sf_tunables::{AnyDef, Def, Lifetime, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, WorldspaceId};

/// `nav.free_place.least_m`: [`FreePlaceSettings::least_m`].
pub const FREE_PLACE_LEAST_M: Def<f32> = def!(float "nav.free_place.least_m" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("A stuck body is put at least this far from where it was")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `nav.free_place.most_m`: [`FreePlaceSettings::most_m`].
pub const FREE_PLACE_MOST_M: Def<f32> = def!(float "nav.free_place.most_m" = 15.0)
    .range(1.0, 50.0)
    .unit(Unit::Meters)
    .help("A free place for a stuck body is looked for up to this far around it")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `nav.free_place.drop_m`: [`FreePlaceSettings::drop_m`].
pub const FREE_PLACE_DROP_M: Def<f32> = def!(float "nav.free_place.drop_m" = 3.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("A stuck body may be put this far below where it was, never more than a step above")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `nav.free_place.again_s`: [`FreePlaceSettings::again_s`].
pub const FREE_PLACE_AGAIN_S: Def<f32> = def!(float "nav.free_place.again_s" = 60.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("A stuck body freed again within this time, near where it was put, goes back to where it came in")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&FREE_PLACE_LEAST_M, &FREE_PLACE_MOST_M, &FREE_PLACE_DROP_M, &FREE_PLACE_AGAIN_S];

/// Circles around the body, and points along them, this far apart, meters.
// tunables: const (about a body's width)
const STEP_M: f32 = 0.75;
/// Room the body gets beside its own width, meters.
// tunables: const (more than the mover's skin, so that it does not touch at once)
const ROOM_M: f32 = 0.05;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct FreePlaceSettings {
    pub least_m: f32,
    pub most_m: f32,
    pub drop_m: f32,
    /// Real seconds; the host's matter, [`nearest_free_place`] does not read it.
    pub again_s: f32,
}

/// What lies between the body and a place it may be put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// An open way leads there ([`open_way`]).
    Open,
    /// Anything, walls too: for a body with no way out of where it is, a last resort.
    Any,
}

impl Default for FreePlaceSettings {
    fn default() -> Self {
        Self {
            least_m: FREE_PLACE_LEAST_M.default_value(),
            most_m: FREE_PLACE_MOST_M.default_value(),
            drop_m: FREE_PLACE_DROP_M.default_value(),
            again_s: FREE_PLACE_AGAIN_S.default_value(),
        }
    }
}

/// Registers the settings (a host that offers the way out calls it).
pub fn add(app: &mut App) {
    app.init_resource::<FreePlaceSettings>();
    let _least = app.add_tunable(&FREE_PLACE_LEAST_M).bind_resource(|s: &mut FreePlaceSettings, v| s.least_m = v);
    let _most = app.add_tunable(&FREE_PLACE_MOST_M).bind_resource(|s: &mut FreePlaceSettings, v| s.most_m = v);
    let _drop = app.add_tunable(&FREE_PLACE_DROP_M).bind_resource(|s: &mut FreePlaceSettings, v| s.drop_m = v);
    let _again = app.add_tunable(&FREE_PLACE_AGAIN_S).bind_resource(|s: &mut FreePlaceSettings, v| s.again_s = v);
}

/// The navmesh to ask, for one kind of body.
#[derive(Clone, Copy)]
pub struct WalkMesh<'a> {
    pub nav: &'a dyn NavBackend,
    pub class: AgentClassId,
    pub filter: &'a QueryFilter,
}

/// The body to put somewhere: its measures, what it stands on, and `blocked(middle, radius, half)`: whether an upright capsule
/// there overlaps something solid (a cast does not tell).
pub struct StuckBody<'a, P: GroundProbe + ?Sized> {
    pub feet: WorldPos,
    pub params: &'a MoverParams,
    pub probe: &'a P,
    pub blocked: &'a dyn Fn(WorldPos, f32, f32) -> bool,
}

impl<P: GroundProbe + ?Sized> StuckBody<'_, P> {
    /// The body fits at `feet`, on flat ground. Its lowest part, a step high, may be in the ground's unevenness.
    pub fn fits(&self, feet: WorldPos) -> bool {
        let radius = self.params.radius + ROOM_M;
        let (low, high) = (self.params.step_up, self.params.height);
        let half = ((high - low) * 0.5 - radius).max(0.0);
        stands_on(self.probe, feet, self.params) && !(self.blocked)(feet.offset(Vec3::Y * f32::midpoint(low, high)), radius, half)
    }
}

/// The nearest place [`FreePlaceSettings`] allows: on the navmesh where there is one near, with room for the body, and a
/// [`Way`] to it. Places at the body's height come before lower ones.
pub fn nearest_free_place<P: GroundProbe + ?Sized>(
    body: &StuckBody<'_, P>,
    space: &WorldspaceId,
    mesh: Option<WalkMesh<'_>>,
    way: Way,
    settings: &FreePlaceSettings,
) -> Option<WorldPos> {
    let FreePlaceSettings { least_m, most_m, drop_m, .. } = *settings;
    let step_up = body.params.step_up.max(ROOM_M);
    let on_mesh = |m: &WalkMesh<'_>, at: WorldPos, extent: Vec3| m.nav.nearest(&Location::new(space.clone(), at), m.class, extent, m.filter).map(|n| n.loc.pos);
    // A place whose mesh is not there (not baked, not loaded) is judged by its ground alone.
    let mesh = mesh.filter(|m| on_mesh(m, body.feet, Vec3::new(most_m, drop_m.max(step_up), most_m)).is_some());
    let levels = [(0.0, step_up), (-(step_up + drop_m) * 0.5, ((drop_m - step_up) * 0.5).max(0.0))];
    for (middle, half) in levels {
        let mut radius = least_m.max(STEP_M);
        while radius <= most_m {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a hundred points at most")]
            let points = (std::f32::consts::TAU * radius / STEP_M).ceil() as u16;
            for i in 0..points {
                let (sin, cos) = (std::f32::consts::TAU * f32::from(i) / f32::from(points)).sin_cos();
                let over = body.feet.offset(Vec3::new(sin * radius, middle, cos * radius));
                let place = match &mesh {
                    Some(m) => on_mesh(m, over, Vec3::new(STEP_M * 0.5, half, STEP_M * 0.5)),
                    None => Some(over),
                };
                let Some(at) = place.and_then(|p| ground_at(body.probe, p)) else { continue };
                let away = body.feet.delta_f32(at);
                let allowed = away.x.hypot(away.z) >= least_m - 1e-3 && away.y <= step_up && away.y >= -drop_m;
                if allowed && body.fits(at) && (way == Way::Any || open_way(body.probe, body.feet, at, body.params, drop_m)) {
                    return Some(at);
                }
            }
            radius += STEP_M;
        }
    }
    None
}
