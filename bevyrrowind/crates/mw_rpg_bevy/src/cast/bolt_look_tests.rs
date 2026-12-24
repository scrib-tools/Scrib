//! What is spawned for a flying spell, headless, on the rig of [`super::bolts_tests`]: made-up records, models in memory, no
//! picture. How it looks nobody has judged here.

#![allow(clippy::float_cmp)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, FixedUpdate, TaskPoolPlugin};
use bevy_asset::io::memory::{Dir, MemoryAssetReader};
use bevy_asset::io::{AssetSourceBuilder, AssetSourceId, Reader};
use bevy_asset::{AssetApp, AssetLoader, AssetPlugin, Assets, LoadContext};
use bevy_camera::visibility::RenderLayers;
use bevy_color::{Color, LinearRgba};
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_math::Vec3;
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use bevy_world_serialization::{WorldAsset, WorldAssetRoot};
use big_space::prelude::CellCoord;
use mw_assets::LightCalibration;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::MwEffects;
use mw_world::{LightAnimation, LightInfo};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::projectile::{Impacts, PROJECTILE_KIND, ProjectileSpec};
use sf_combat_bevy::projectile::{ClearProjectiles, ProjectileSpawned, Projectiles};
use sf_controller::forward;
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordId};
use sf_shots_bevy::look::{FlightBody, Warned};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, SubtreeLayers, WorldspaceRegistry, from_grid};
use tes3::esp::{EffectId, MagicEffect, MagicEffectData, Static};

use super::bolt_look::BoltLook;
use super::bolts::DEFAULT_BOLT;
use super::bolts_tests::{A_WHOLE_FLIGHT, Rig, Wall, at, space};
use crate::effects::MwEffectsRes;
use crate::effects::test_records::TARGET_SPELL;

/// The made-up bolt static, and its model as the asset server is asked for it.
const STATIC: &str = "vfx_test_comet";
const MODEL: &str = "meshes/t/comet.nif";
/// Its colour in the record.
const VIOLET: (i32, i32, i32) = (102, 51, 255);
/// 0.25 m a tick.
const SPEED: f32 = 15.0;
const RADIUS: f32 = 0.2;

/// Reads any `.nif` as an empty model.
#[derive(bevy::reflect::TypePath)]
struct EmptyModels;

/// Assets with an empty model at each of `models`, and the worldspace `here` to draw in.
pub(crate) fn drawable(app: &mut App, models: &[&str], here: &WorldspaceId) {
    let files = Dir::default();
    for model in models {
        files.insert_asset_text(Path::new(model), "");
    }
    let source = AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: files.clone() }));
    app.add_plugins(TaskPoolPlugin::default()).register_asset_source(AssetSourceId::Default, source).add_plugins(AssetPlugin::default());
    app.init_asset::<WorldAsset>().init_asset::<Mesh>().init_asset::<StandardMaterial>().register_asset_loader(EmptyModels);
    app.init_resource::<WorldspaceRegistry>();
    WorldspaceRegistry::ensure_in(app.world_mut(), here);
}

impl AssetLoader for EmptyModels {
    type Asset = WorldAsset;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, _: &mut dyn Reader, (): &(), _: &mut LoadContext<'_>) -> Result<WorldAsset, std::io::Error> {
        Ok(WorldAsset::new(World::new()))
    }

    fn extensions(&self) -> &[&str] {
        &["nif"]
    }
}

/// Every launch so far.
#[derive(Resource, Default)]
struct Launches(usize);

/// The game's records of the spell's one effect: its bolt static and colour, and the static's model.
pub(super) struct Look {
    pub(super) bolt: &'static str,
    pub(super) mesh: &'static str,
    pub(super) colour: (i32, i32, i32),
}

pub(super) const COMET: Look = Look { bolt: STATIC, mesh: "t\\Comet.nif", colour: VIOLET };

impl Rig {
    /// A rat 10 m ahead, a loaded worldspace, assets with [`MODEL`] in them, and `look`'s records.
    pub(super) fn drawn(look: &Look, rat: Vec3) -> Self {
        let mut rig = Self::new(TARGET_SPELL, rat);
        drawable(&mut rig.app, &[MODEL], &space("here"));
        rig.app.init_resource::<Launches>();
        rig.app.add_systems(FixedUpdate, |mut m: MessageReader<ProjectileSpawned>, mut n: ResMut<Launches>| n.0 += m.read().count());

        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        db.register_serde::<ProjectileSpec>(PROJECTILE_KIND).unwrap();
        let src = db.add_source("test", &[]);
        let effect = MagicEffect {
            effect_id: EffectId::DrainAttribute,
            bolt_visual: look.bolt.into(),
            data: MagicEffectData { speed: 1.0, color: look.colour, ..MagicEffectData::default() },
            ..MagicEffect::default()
        };
        db.define(src, RecordId::new("drainattribute"), effect).unwrap();
        db.define(src, RecordId::new(STATIC), Static { id: STATIC.into(), mesh: look.mesh.into(), ..Static::default() }).unwrap();
        let flight = ProjectileSpec { radius: RADIUS, speed: (SPEED, SPEED), gravity_scale: 0.0, drag: 0.0, life_s: 2.0, owner_grace_s: 0.25, impact: Impacts::default() };
        db.define(src, RecordId::new(DEFAULT_BOLT), flight).unwrap();
        rig.app.insert_resource(MwEffectsRes(Arc::new(MwEffects::from_db(&db)))).insert_resource(LiveRecords(Arc::new(db)));
        rig.ticks(2);
        rig
    }

    fn drawn_ahead(look: &Look) -> Self {
        Self::drawn(look, forward(0.0) * 10.0)
    }

    fn all<C: Component + Clone>(&mut self) -> Vec<C> {
        self.app.world_mut().query::<&C>().iter(self.app.world()).cloned().collect()
    }

    fn entities(&mut self) -> usize {
        self.app.world_mut().query::<Entity>().iter(self.app.world()).count()
    }

    /// The one look in the air.
    fn look(&mut self) -> Entity {
        self.app.world_mut().query_filtered::<Entity, With<BoltLook>>().single(self.app.world()).expect("one look")
    }

    /// Its position and its transform.
    fn seen(&mut self) -> (WorldPos, Transform) {
        let look = self.look();
        let e = self.app.world().entity(look);
        (from_grid(e.get::<CellCoord>().unwrap(), e.get::<Transform>().unwrap()), *e.get::<Transform>().unwrap())
    }

    /// Where the one flight is between its last two ticks, by the clock, and its direction; and how far between.
    fn flight(&self) -> (WorldPos, Vec3, f32) {
        let alpha = self.app.world().resource::<Time<Fixed>>().overstep_fraction();
        let flights = &self.app.world().resource::<Projectiles>().0;
        let (_, p) = flights.iter().next().expect("one flight");
        (p.pos.offset(-p.vel / 60.0 * (1.0 - alpha)), p.vel.normalize(), alpha)
    }

    /// Asserts that every flight has one look and nothing else has one.
    fn one_look_each(&mut self, what: &str) -> usize {
        let (flying, looks) = (self.flying(), self.all::<BoltLook>().len());
        assert_eq!((looks, self.all::<FlightBody>().len(), self.all::<PointLight>().len()), (flying, flying, flying), "{what}");
        flying
    }

    fn violet() -> [f32; 3] {
        [102.0 / 255.0, 51.0 / 255.0, 1.0]
    }
}

fn set(rig: &mut Rig, id: &str, value: &str) {
    rig.app.world_mut().write_message(SetTunable::new(id, value.to_owned(), SetBy::Console));
    rig.ticks(1);
}

#[test]
fn a_flight_has_the_effects_model_and_light_in_its_worldspace() {
    let mut rig = Rig::drawn_ahead(&COMET);
    assert_eq!(rig.one_look_each("before the cast"), 0);
    rig.cast();
    assert_eq!(rig.one_look_each("in the air"), 1);
    let entry = rig.app.world().resource::<WorldspaceRegistry>().get(&space("here")).unwrap();
    let models: Vec<_> = rig.all::<WorldAssetRoot>().iter().map(|m| m.0.path().unwrap().to_string()).collect();
    assert_eq!(models, [MODEL]);
    assert_eq!(rig.all::<FlightBody>(), [FlightBody::Model]);
    assert_eq!(rig.all::<SubtreeLayers>(), [SubtreeLayers(entry.layers().content())]);

    let look = rig.look();
    let e = rig.app.world().entity(look);
    assert_eq!(e.get::<ChildOf>().unwrap().parent(), entry.root);
    assert_eq!(e.get::<RenderLayers>(), Some(&entry.layers().light()));
    let light = e.get::<PointLight>().unwrap();
    let info = LightInfo { color: Rig::violet(), radius: 0.94, animation: LightAnimation::Steady, fire: false };
    let lamp = LightCalibration::default().point_light(&info);
    assert_eq!((light.color, light.intensity, light.range), (lamp.color, lamp.intensity, lamp.range));
    assert!(!light.shadow_maps_enabled);
    assert!(rig.app.world().resource::<Warned>().0.is_empty());
}

/// Four frames for five ticks: drawn between the ticks, from the first frame on, and turned along the flight.
#[test]
fn it_is_drawn_between_the_ticks_and_faces_along_the_flight() {
    let mut rig = Rig::drawn(&COMET, Vec3::new(30.0, 0.0, 0.0));
    let mut caster = rig.app.world_mut().get_mut::<ActionCharacter>(rig.body).unwrap();
    (caster.command.view.yaw, caster.command.view.pitch) = (0.7, 0.4);
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.25 / 60.0)));
    rig.cast();
    let mut between = 0;
    for frame in 0..40 {
        let ((pos, transform), (expected, dir, alpha)) = (rig.seen(), rig.flight());
        assert!(expected.delta_f32(pos).length() < 1e-3, "frame {frame}: {pos:?}, not {expected:?}");
        assert!((transform.rotation * Vec3::NEG_Z).distance(dir) < 1e-5, "frame {frame}");
        assert!((transform.rotation * Vec3::Y).y > 0.9, "upright");
        between += usize::from((0.2..0.8).contains(&alpha));
        rig.ticks(1);
    }
    assert!(between >= 20, "{between} frames between two ticks");
}

/// From the cell of 256 m around the origin into the next one along +Z.
#[test]
fn it_stays_with_its_flight_over_the_edge_of_a_grid_cell() {
    let mut rig = Rig::drawn(&COMET, Vec3::new(30.0, 0.0, 0.0));
    rig.app.world_mut().get_mut::<ActionBody>(rig.body).unwrap().loco.position = at(Vec3::Z * 126.0);
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.25 / 60.0)));
    rig.cast();
    let mut cells = Vec::new();
    for frame in 0..40 {
        let ((pos, transform), (expected, ..)) = (rig.seen(), rig.flight());
        assert!(expected.delta_f32(pos).length() < 1e-3, "frame {frame}: {pos:?}, not {expected:?}");
        assert!(transform.translation.abs().max_element() <= 128.0, "frame {frame}: in its own cell");
        cells.push(pos.cell.z);
        rig.ticks(1);
    }
    cells.dedup();
    assert_eq!(cells, [0, 1]);
}

#[test]
fn it_is_gone_on_the_tick_its_flight_is_and_leaves_nothing() {
    type Ends<'a> = (&'a str, Vec3, &'a dyn Fn(&mut Rig));
    let ahead = forward(0.0) * 10.0;
    let aside = Vec3::new(30.0, 0.0, 0.0);
    let ends: [Ends; 4] = [
        ("a hit", ahead, &|_| {}),
        ("a wall", aside, &|rig| rig.app.world_mut().resource_mut::<Wall>().0 = Some(5.0)),
        ("expiry", aside, &|_| {}),
        ("a clear", aside, &|rig| {
            rig.app.world_mut().write_message(ClearProjectiles);
        }),
    ];
    for look in [&COMET, &Look { bolt: "", ..COMET }] {
        for (what, rat, end) in ends {
            let mut rig = Rig::drawn(look, rat);
            let before = rig.entities();
            rig.cast();
            assert_eq!(rig.one_look_each(what), 1);
            end(&mut rig);
            let ticks = (0..A_WHOLE_FLIGHT).find(|_| {
                rig.ticks(1);
                rig.one_look_each(what) == 0
            });
            assert!(ticks.is_some(), "{what}: it ends");
            rig.ticks(3);
            assert_eq!(rig.entities(), before, "{what}: nothing left");
            let world = rig.app.world();
            assert_eq!((world.resource::<Assets<Mesh>>().len(), world.resource::<Assets<StandardMaterial>>().len()), (0, 0), "{what}");
        }
    }
}

#[test]
fn a_flight_of_one_tick_never_has_a_look() {
    let mut rig = Rig::drawn_ahead(&COMET);
    rig.app.world_mut().resource_mut::<Wall>().0 = Some(0.1);
    let before = rig.entities();
    rig.cast();
    rig.ticks(5);
    assert_eq!((rig.app.world().resource::<Launches>().0, rig.one_look_each("after")), (1, 0));
    assert_eq!(rig.entities(), before);
    assert!(rig.app.world().resource::<Warned>().0.is_empty(), "it was never looked up");
}

/// No static, a static without a record, one without a model: a ball in the effect's colour, one warning for any number of bolts.
#[test]
fn without_a_model_it_is_a_glowing_ball() {
    for look in [Look { bolt: "", ..COMET }, Look { bolt: "vfx_test_unknown", ..COMET }, Look { mesh: "", ..COMET }] {
        let mut rig = Rig::drawn_ahead(&look);
        rig.cast();
        rig.cast();
        assert_eq!(rig.one_look_each("two balls"), 2);
        assert_eq!((rig.all::<FlightBody>(), rig.all::<WorldAssetRoot>().len()), (vec![FlightBody::StandIn; 2], 0));
        assert_eq!(rig.app.world().resource::<Warned>().0.len(), 1);
        assert_eq!((glow(&mut rig), size(&mut rig)), (expected_glow(4.0), RADIUS));
    }
}

/// The emissive colour of the first ball.
fn glow(rig: &mut Rig) -> LinearRgba {
    let handle = rig.all::<MeshMaterial3d<StandardMaterial>>().remove(0);
    rig.app.world().resource::<Assets<StandardMaterial>>().get(&handle.0).unwrap().emissive
}

fn expected_glow(times: f32) -> LinearRgba {
    let [r, g, b] = Rig::violet();
    let c = LinearRgba::from(bevy_color::Srgba::rgb(r, g, b));
    let mut ball = StandardMaterial::default();
    mw_assets::set_emissive(&mut ball, LinearRgba::rgb(c.red * times, c.green * times, c.blue * times));
    ball.emissive
}

/// The radius of the first ball's mesh, to a tenth of a millimetre.
fn size(rig: &mut Rig) -> f32 {
    let handle = rig.all::<Mesh3d>().remove(0);
    let mesh = rig.app.world().resource::<Assets<Mesh>>().get(&handle.0).unwrap();
    let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
    let far = points.iter().map(|p| Vec3::from(*p).length()).fold(0.0, f32::max);
    (far * 1e4).round() / 1e4
}

#[test]
fn a_model_that_does_not_load_becomes_the_ball() {
    let mut rig = Rig::drawn_ahead(&Look { mesh: "t\\not_there.nif", ..COMET });
    let before = rig.entities();
    rig.cast();
    // The load fails on another thread: frames without a tick until it has.
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    for _ in 0..1000 {
        if rig.all::<FlightBody>() == [FlightBody::StandIn] {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        rig.ticks(1);
    }
    assert_eq!(rig.one_look_each("the ball"), 1);
    assert_eq!((rig.all::<FlightBody>(), rig.all::<WorldAssetRoot>().len()), (vec![FlightBody::StandIn], 0));
    assert_eq!((glow(&mut rig), size(&mut rig), rig.app.world().resource::<Warned>().0.len()), (expected_glow(4.0), RADIUS, 1));
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((rig.one_look_each("landed"), rig.entities()), (0, before));
}

#[test]
fn without_a_colour_the_light_is_white() {
    let mut rig = Rig::drawn_ahead(&Look { colour: (0, 0, 0), ..COMET });
    rig.cast();
    rig.cast();
    assert_eq!(rig.all::<PointLight>().iter().map(|l| l.color).collect::<Vec<_>>(), [Color::srgb(1.0, 1.0, 1.0); 2]);
    assert_eq!(rig.app.world().resource::<Warned>().0.len(), 1, "once for two bolts");
}

#[test]
fn the_tunables_change_the_next_bolt() {
    let mut rig = Rig::drawn_ahead(&Look { bolt: "", ..COMET });
    set(&mut rig, "magic.bolt.light.radius_m", "2");
    set(&mut rig, "magic.bolt.ball.glow", "9");
    rig.cast();
    let light = rig.all::<PointLight>().remove(0);
    let calibration = LightCalibration::default();
    assert_eq!((light.intensity, light.range), (calibration.lumens_per_radius_sq * 4.0, calibration.reach(2.0).unshadowed));
    assert_eq!(glow(&mut rig), expected_glow(9.0));
    rig.ticks(A_WHOLE_FLIGHT);
    set(&mut rig, "magic.bolt.light.radius_m", "0");
    rig.cast();
    assert_eq!((rig.flying(), rig.all::<FlightBody>().len(), rig.all::<PointLight>().len()), (1, 1, 0), "0: no light");
}

/// A worldspace is only let go once nothing is under its root (`WorldspaceRegistry::release_in`): leaving it takes the look
/// away on the next tick. A root gone all the same takes the look along, and nothing panics.
#[test]
fn a_worldspace_the_player_left_is_not_held_by_a_look() {
    let mut rig = Rig::drawn_ahead(&COMET);
    rig.cast();
    let gone = |rig: &mut Rig| WorldspaceRegistry::release_in(rig.app.world_mut(), &space("here"));
    assert!(!gone(&mut rig), "a bolt flies there");
    rig.app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(space("there"));
    rig.ticks(1);
    assert!(gone(&mut rig));

    let mut rig = Rig::drawn_ahead(&COMET);
    rig.cast();
    let root = rig.app.world().resource::<WorldspaceRegistry>().get(&space("here")).unwrap().root;
    rig.app.world_mut().entity_mut(root).despawn();
    assert_eq!((rig.flying(), rig.all::<BoltLook>().len(), rig.all::<FlightBody>().len()), (1, 0, 0));
}
