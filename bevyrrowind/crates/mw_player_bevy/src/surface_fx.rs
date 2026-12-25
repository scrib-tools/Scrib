//! What a swing that meets a wall, a tree or a rock shows (superfargoth `docs/specs/particles.md` "Who asks") and sounds like: one effect
//! per swing, at the contact, out of the surface, and its cues on whoever swung (at arm's length). Which: the surface's `sf.fx.surface`
//! record (`base/records/surface_fx.ron`) and its `sf.combat.surface_sound` (`blow_sounds.ron`), read from the live records at every
//! blow. Presentation only, and nobody looks for a wall while neither is on (`fx.enabled` and `fx.hits.enabled`, `combat.sound.enabled`).
//!
//! A blow on a breakable object (`sf_interaction_bevy` `BlowLanded`: a swing, an arrow, a throw) shows the record named by what the object
//! is made of. A fixed one is a wall to the swing as well: whose body the swing met at the contact tells, and the object's own effect stays, its sound too (`mw_audio_bevy` `impacts`).
//!
//! A level's object names its surface, a model has it by its textures (`mw_walkers_bevy::texture_surfaces`); the rest and the terrain are
//! `default`.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_combat::sounds::SurfaceSoundDef;
use sf_combat_bevy::BlowSounds;
use sf_combat_bevy::swing_world::{SwingMetWorld, SwingWorldPlugin, SwingWorldSystems};
use sf_console_bevy::sf_tunables_bevy::Tunables;
use sf_controller::{GroundProbe, ProbeQuery};
use sf_controller_bevy::Surfaces;
use sf_fx::{FX_ENABLED, FxPlace, FxRequest, PlayFx, SurfaceFx};
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{BLOW_LAYERS, BashSystems, BlowLanded, BlowSystems};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_records::{RecordDb, RecordId};
use sf_world::PlacementId;

use crate::hit_feel::{HitsShow, add_switch};

/// Ticks an object's own effect stands for the swing that struck it: the swing may meet it as a wall some ticks later.
// tunables: const (memory, not feel: longer than a swing's window, shorter than two swings)
const STRUCK_TICKS: u8 = 30;
/// Before and behind a contact its body is looked for.
// tunables: const (contact slop)
const TOUCH_M: f32 = 0.05;

/// The records the game was started with; [`LiveRecords`] go before them.
#[derive(Resource)]
struct Loaded(Arc<RecordDb>);

/// Effects of swings against the ground `G`.
pub(crate) fn add<G: GroundProbe + Resource>(app: &mut App, db: Option<Arc<RecordDb>>) {
    let Some(db) = db else { return };
    add_switch(app);
    app.add_plugins(SwingWorldPlugin::<G>::default())
        .insert_resource(Loaded(db))
        .init_resource::<Surfaces>()
        .add_message::<FxRequest>()
        .add_message::<BlowLanded>()
        .add_message::<PlaySound>()
        .init_resource::<BlowSounds>()
        .configure_sets(FixedUpdate, SwingWorldSystems.run_if(|on: Told| on.looks()))
        .add_systems(FixedUpdate, show.after(SwingWorldSystems).after(BlowSystems).before(BashSystems::Hits));
}

/// Who is told of a wall.
#[derive(SystemParam)]
struct Told<'w> {
    tunables: Option<Res<'w, Tunables>>,
    hits: Res<'w, HitsShow>,
    sounds: Res<'w, BlowSounds>,
}

impl Told<'_> {
    /// `fx.enabled`, which who draws the effects registers: without that nobody would answer.
    fn drawn(&self) -> bool {
        self.hits.0 && self.tunables.as_ref().is_some_and(|t| t.id_of(&FX_ENABLED).is_ok_and(|id| t.read(id)))
    }

    fn looks(&self) -> bool {
        self.sounds.0.on || self.drawn()
    }
}

/// The cues of a blow on the surface `name`: its own record's, else the default's.
fn cues<'a>(db: &'a RecordDb, name: &str) -> &'a [String] {
    [name, sf_fx::DEFAULT].iter().find_map(|n| db.get::<SurfaceSoundDef>(&RecordId::new(n))).map_or(&[], |s| s.hit.as_slice())
}

/// The effect of a blow on something made of `material`: the record whose name's tag that is, else the default's.
fn of_material(db: &RecordDb, material: Option<TagId>) -> Option<&RecordId> {
    let named = material.and_then(|m| db.iter::<SurfaceFx>().map(|(id, _)| id.as_str()).find(|name| TagId::of(name) == m));
    SurfaceFx::hit(db, named.unwrap_or(sf_fx::DEFAULT))
}

/// Whether the fixed thing met at `m` is one of `struck`. Asked before the tick's damage: what it broke still stands.
fn is_struck(m: &SwingMetWorld, struck: &[(PlacementId, u8)], physics: &Physics, streaming: &PhysicsStreaming) -> bool {
    let world = physics.worlds.active().and_then(|ws| Some((ws, physics.world(ws)?)));
    world.is_some_and(|(ws, world)| {
        let ray = ProbeQuery::ray(m.point.offset(m.normal * TOUCH_M), -m.normal, 2.0 * TOUCH_M);
        let met = world.probe(BLOW_LAYERS).cast(&ray).map(|(body, _)| body);
        met.is_some() && struck.iter().any(|(p, _)| streaming.body(ws, *p) == met)
    })
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn show(
    (mut met, mut landed): (MessageReader<SwingMetWorld>, MessageReader<BlowLanded>),
    told: Told,
    (loaded, live): (Res<Loaded>, Option<Res<LiveRecords>>),
    surfaces: Res<Surfaces>,
    bodies: (Option<Res<Physics>>, Option<Res<PhysicsStreaming>>),
    mut struck: Local<Vec<(PlacementId, u8)>>,
    (mut out, mut heard): (MessageWriter<FxRequest>, MessageWriter<PlaySound>),
) {
    struck.retain_mut(|(_, left)| {
        *left -= 1;
        *left > 0
    });
    if met.is_empty() && landed.is_empty() {
        return;
    }
    let drawn = told.drawn();
    let db = live.as_ref().map_or(&loaded.0, |l| &l.0);
    let mut play = |effect: Option<&RecordId>, point, normal| {
        out.write_batch(effect.filter(|_| drawn).map(|e| PlayFx { dir: normal, ..PlayFx::new(e.clone(), FxPlace::World(point)) }.into()));
    };
    for l in landed.read() {
        struck.push((l.placement, STRUCK_TICKS));
        play(of_material(db, l.material), l.point, l.normal);
    }
    for m in met.read() {
        let own = bodies.0.as_ref().zip(bodies.1.as_ref()).is_some_and(|(physics, streaming)| is_struck(m, &struck, physics, streaming));
        if own {
            continue;
        }
        let name = surfaces.0.name(m.surface);
        play(SurfaceFx::hit(db, name), m.point, m.normal);
        if told.sounds.0.on {
            heard.write_batch(cues(db, name).iter().map(|c| PlaySound { cue: RecordId::new(c), at: SoundAt::Entity(m.attacker) }));
        }
    }
}
