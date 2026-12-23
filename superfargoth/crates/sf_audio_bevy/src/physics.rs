//! The physics bridge (`physics` feature): the active world's `PhysicsEvent::Contact` reports of
//! the frame become [`ContactSound`] messages, positioned in the listener's frame (relative to
//! the floating origin's cell, as `GlobalTransform` is). Behind a feature so the audio plugin
//! builds and tests without the physics stack; the app turns it on and adds
//! [`PhysicsAudioPlugin`], before or after the physics plugin: in an app without physics it does nothing.

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use sf_audio::ContactSample;
use sf_physics_bevy::sf_physics::{BodyKind, Layer, PhysicsEvent};
use sf_physics_bevy::{Physics, PhysicsEvents, PhysicsSystems};
use sf_world_bevy::WorldOrigin;
use sf_world_bevy::coords::origin_relative;

use crate::{AudioSystems, ContactSound, ImpactsOn};

/// Feeds the physics contact reports to the audio plugin (add both).
pub struct PhysicsAudioPlugin;

impl Plugin for PhysicsAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ContactSound>().add_systems(
            Update,
            contact_sounds
                .after(PhysicsSystems::WriteBack)
                .before(AudioSystems)
                .run_if(resource_exists::<Physics>)
                .run_if(resource_equals(ImpactsOn(true))),
        );
    }
}

/// The limbs of a limp or falling body: soft, and dozens of contacts a second. What touches them is silent too, whichever of the
/// two reports the contact.
const SOFT: Layer = Layer::RAGDOLL.union(Layer::POWERED);

/// This frame's contact reports as [`ContactSound`]s. Dynamic bodies are keyed (rate limits and
/// slide loops are per moving body); fixed, held and kinematic ones count as world geometry.
#[allow(clippy::needless_pass_by_value)]
pub fn contact_sounds(events: Res<PhysicsEvents>, physics: Res<Physics>, origin: Option<Res<WorldOrigin>>, mut out: MessageWriter<ContactSound>) {
    let Some(world) = physics.worlds.active_world() else { return };
    let cell = origin.map_or(IVec3::ZERO, |o| o.cell);
    for e in &events.0 {
        let PhysicsEvent::Contact { a, b, impulse, speed, slide, point, surfaces, .. } = *e else { continue };
        if [a, b].iter().any(|&id| world.layer(id).is_some_and(|l| l.intersects(SOFT))) {
            continue;
        }
        let moving = |id| matches!(world.kind(id), Some(BodyKind::Dynamic { .. })).then(|| id.to_bits());
        out.write(ContactSound(ContactSample {
            bodies: [moving(a), moving(b)],
            surfaces: surfaces.map(|s| s.0),
            impulse,
            speed,
            slide,
            at: origin_relative(cell, point).to_array(),
        }));
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use bevy_math::Vec3;
    use sf_audio::{ImpactMap, SoundBank, SoundFile};
    use sf_coords::{WorldPos, WorldTransform};
    use sf_records::{RecordDb, RecordId};
    use sf_physics_bevy::sf_physics::{BodyDesc, Layer, PhysicsParams, PhysicsWorlds, ShapeRef, SurfaceId};
    use sf_world::WorldspaceId;

    use super::*;
    use crate::{AudioEvent, ContactAudio, SfAudioPlugin};

    /// A ball dropped on a slab two grid cells east of the world origin: its landing becomes a
    /// `ContactSound` near the listener's frame origin, with its surfaces and its body keyed.
    #[test]
    fn landings_become_contact_sounds_in_the_listener_frame() {
        let cell = IVec3::new(2, 0, 0);
        let base = WorldPos::new(cell, Vec3::ZERO);
        let ws = WorldspaceId::new("test");
        let mut worlds = PhysicsWorlds::default();
        let w = worlds.get_or_create(&ws, base, &PhysicsParams::default());
        let slab = WorldTransform::from_pos(base.offset(Vec3::new(0.0, -0.5, 0.0)));
        w.insert(&BodyDesc::fixed(slab, ShapeRef::Box(Vec3::new(5.0, 0.5, 5.0)), Layer::STATIC).with_surface(SurfaceId(2)));
        let drop = WorldTransform::from_pos(base.offset(Vec3::new(1.0, 1.0, 0.0)));
        let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, drop, ShapeRef::Sphere(0.06), Layer::DEBRIS);
        let ball = w.insert(&BodyDesc { mass: Some(0.3), ccd: true, ..desc }.with_surface(SurfaceId(1)));
        let mut events = PhysicsEvents::default();
        for _ in 0..60 {
            w.step();
            events.0.extend(w.drain_events());
        }
        worlds.set_active(Some(ws));

        let mut app = App::new();
        app.insert_resource(Physics { worlds, params: PhysicsParams::default(), terrain: None })
            .insert_resource(events)
            .insert_resource(WorldOrigin::new(None, cell))
            .add_message::<ContactSound>()
            .add_systems(Update, contact_sounds);
        app.update();
        let sounds: Vec<ContactSound> = app.world_mut().resource_mut::<Messages<ContactSound>>().drain().collect();
        let first = sounds.first().expect("the landing").0;
        assert_eq!(first.bodies, [Some(ball.to_bits()), None]);
        assert_eq!(first.surfaces, [1, 2]);
        assert!(first.speed > 3.0, "{first:?}");
        let at = Vec3::from_array(first.at);
        assert!((at - Vec3::new(1.0, 0.0, 0.0)).length() < 0.1, "{at}");
    }

    /// A room with a floor of `stone`, the sounds of made-up records, and the bridge.
    fn room(on: bool) -> (App, WorldspaceId) {
        const RECORDS: &str = r#"[
            define(kind: "sf.audio.impact", id: "default", value: (hits: [(0.0, "thud")])),
            define(kind: "sf.audio.impact", id: "tin", value: (hits: [(0.0, "clank")])),
        ]"#;
        let mut db = RecordDb::new();
        sf_audio::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        assert!(sf_records::apply_record_file(&mut db, src, RECORDS, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
        let file = |s: &str| (RecordId::new(s), SoundFile { path: format!("{s}.wav"), volume: 1.0 });
        let bank = SoundBank(["thud", "clank"].map(file).into());

        let mut app = App::new();
        app.add_plugins((bevy_time::TimePlugin, sf_tunables_bevy::TunablesPlugin))
            .add_plugins((SfAudioPlugin { bank, playback: false, vfs: None }, PhysicsAudioPlugin));
        // Without physics the bridge does nothing.
        app.update();
        app.world_mut().resource_mut::<ContactAudio>().0.map = ImpactMap::load(&db, |name| u16::from(name == "tin"));
        app.world_mut().resource_mut::<ImpactsOn>().0 = on;

        let ws = WorldspaceId::new("room");
        let mut worlds = PhysicsWorlds::default();
        let w = worlds.get_or_create(&ws, WorldPos::default(), &PhysicsParams::default());
        let slab = WorldTransform::from_pos(WorldPos::default().offset(Vec3::new(0.0, -0.5, 0.0)));
        w.insert(&BodyDesc::fixed(slab, ShapeRef::Box(Vec3::new(5.0, 0.5, 5.0)), Layer::STATIC));
        worlds.set_active(Some(ws.clone()));
        app.insert_resource(Physics { worlds, params: PhysicsParams::default(), terrain: None }).init_resource::<PhysicsEvents>();
        (app, ws)
    }

    /// Drops a box of surface `surface` and layer `layer` from a metre; the cues heard in the next two seconds.
    fn drop_box(app: &mut App, ws: &WorldspaceId, surface: SurfaceId, layer: Layer) -> Vec<String> {
        let at = WorldTransform::from_pos(WorldPos::default().offset(Vec3::Y));
        let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at, ShapeRef::Box(Vec3::splat(0.1)), layer);
        app.world_mut().resource_mut::<Physics>().insert(ws, &BodyDesc { mass: Some(1.0), ..desc }.with_surface(surface));
        let mut heard = Vec::new();
        for _ in 0..120 {
            let events = {
                let mut physics = app.world_mut().resource_mut::<Physics>();
                let w = physics.world_mut(ws).unwrap();
                w.step();
                w.drain_events().collect()
            };
            app.world_mut().resource_mut::<PhysicsEvents>().0 = events;
            app.update();
            let told = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
            heard.extend(told.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, .. } = e { Some(cue.as_str().to_owned()) } else { None }));
        }
        heard
    }

    #[test]
    fn a_dropped_box_plays_its_cue() {
        let (mut app, ws) = room(true);
        let tin = drop_box(&mut app, &ws, SurfaceId(1), Layer::PROP);
        assert!(!tin.is_empty() && tin.iter().all(|c| c == "clank"), "{tin:?}");
        let (mut app, ws) = room(true);
        let nameless = drop_box(&mut app, &ws, SurfaceId::DEFAULT, Layer::DEBRIS);
        assert!(!nameless.is_empty() && nameless.iter().all(|c| c == "thud"), "{nameless:?}");
    }

    #[test]
    fn a_ragdoll_stays_silent() {
        for layer in [Layer::RAGDOLL, Layer::POWERED] {
            let (mut app, ws) = room(true);
            assert_eq!(drop_box(&mut app, &ws, SurfaceId(1), layer), Vec::<String>::new());
        }
    }

    #[test]
    fn off_is_silent() {
        let (mut app, ws) = room(false);
        assert_eq!(drop_box(&mut app, &ws, SurfaceId(1), Layer::PROP), Vec::<String>::new());
        assert_eq!(app.world().resource::<Messages<ContactSound>>().len(), 0, "nothing is even reported");
        // Turned on in the running game: the next one is heard.
        app.world_mut().resource_mut::<ImpactsOn>().0 = true;
        assert!(!drop_box(&mut app, &ws, SurfaceId(1), Layer::PROP).is_empty());
    }
}
