//! A model's emitters as standing effects: the same as the CPU path in count, life, extent and colour; what stays there; the switch.

use mw_nif::anim::{Controller, Target};
use mw_nif::glam::{Affine3A as NifAffine, Quat as NifQuat, Vec3 as NifVec3, Vec4 as NifVec4};
use mw_nif::particles::{EmitFrom, Simulation};
use sf_tunables_bevy::{SetBy, Tunables};

use super::*;
use crate::particles::{ActorEmitter, ParticleBuffers, ParticleEmitter, ParticleMaterial, ParticleRange};

/// A made-up torch flame: out of a flat box, up, pulled sideways, tinted over its life.
fn flame() -> ParticleSystem {
    ParticleSystem {
        emitter_transform: NifAffine::from_scale_rotation_translation(NifVec3::splat(1.5), NifQuat::from_rotation_z(0.6), NifVec3::new(0.1, 0.4, -0.2)),
        timing: Timing { stop: 1.0, ..Timing::default() },
        auto_play: true,
        max_particles: 60,
        birth_rate: 30.0,
        lifespan: 0.8,
        lifespan_variation: 0.6,
        speed: 1.0,
        speed_variation: 0.4,
        declination: 0.1,
        declination_variation: 0.3,
        planar_angle: 0.5,
        planar_angle_variation: 1.2,
        emitter_box: NifVec3::new(0.3, 0.05, 0.2),
        initial_color: NifVec4::ONE,
        initial_size: 0.12,
        modifiers: vec![
            Modifier::PlanarGravity { acceleration: NifVec3::new(0.8, 0.3, 0.0) },
            Modifier::GrowFade { grow: 0.2, fade: 0.3 },
            Modifier::Color(Curve::linear([(0.0, NifVec4::new(1.0, 0.8, 0.2, 0.0)), (0.3, NifVec4::ONE), (1.0, NifVec4::new(0.5, 0.1, 0.0, 0.0))])),
        ],
        ..Default::default()
    }
}

fn adds() -> StandardMaterial {
    StandardMaterial { alpha_mode: AlphaMode::Add, ..default() }
}

fn made(system: &ParticleSystem, material: &StandardMaterial) -> Result<StandingFx, Refusal> {
    convert(system, material, Some("fx/made_up.dds".to_owned()), None, 50.0)
}

fn emitter(fx: &StandingFx) -> EmitterDef {
    let FxSource::Made(effect) = &fx.effect else { panic!("made here") };
    effect.emitters[0].clone()
}

/// Numbers in `[0, 1)`, evenly spread and the same in every run.
struct Dice(u64);

impl Dice {
    #[allow(clippy::cast_precision_loss)] // 24 bits
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        ((self.0 ^ (self.0 >> 29)) >> 32 & 0xFF_FFFF) as f32 / (1u64 << 24) as f32
    }

    fn between(&mut self, (from, to): (f32, f32)) -> f32 {
        from + (to - from) * self.roll()
    }
}

fn along(keys: &[(f32, [f32; 4])], t: f32) -> Vec4 {
    let after = keys.iter().position(|k| k.0 >= t).unwrap_or(keys.len() - 1);
    let (a, b) = (keys[after.saturating_sub(1)], keys[after]);
    Vec4::from(a.1).lerp(Vec4::from(b.1), ((t - a.0) / (b.0 - a.0).max(1e-5)).clamp(0.0, 1.0))
}

/// One particle of `fx` at a moment of its steady state, in the particle node's space: `sf_fx_bevy`'s `init.wgsl` (its born burning
/// branch) and `update.wgsl`, in Rust. Place, card width, colour.
fn particle(fx: &StandingFx, dice: &mut Dice) -> (Vec3, f32, Vec4) {
    let e = emitter(fx);
    let Shape::Aimed { half, tilt_deg, turn_deg } = e.shape else { panic!("aimed") };
    let at = Vec3::from_array(half) * Vec3::from_array(std::array::from_fn(|_| dice.roll() * 2.0 - 1.0));
    let (tilt, round) = (dice.between(tilt_deg).to_radians(), dice.between(turn_deg).to_radians());
    let way = Vec3::new(tilt.sin() * round.cos(), tilt.cos(), -tilt.sin() * round.sin());
    let v = fx.turn * way * dice.between(e.speed);
    let life = dice.between((e.life_s.0 * e.life_s.0, e.life_s.1 * e.life_s.1)).sqrt();
    let age = dice.roll() * life;
    let place = fx.offset + fx.turn * at + v * age + 0.5 * (fx.turn * Vec3::from_array(e.pull)) * age * age;
    let mut wide = e.size_m[0].1;
    for (part, s) in [(age, e.grow_s), (life - age, e.fade_s)] {
        if s > 0.0 {
            wide *= (part / s).clamp(0.0, 1.0);
        }
    }
    (place, wide, along(&e.color, age / life))
}

/// Mean and spread of what the particles are like.
#[derive(Default)]
struct Tally {
    n: f32,
    sum: [f32; 8],
    squares: [f32; 8],
}

impl Tally {
    fn add(&mut self, at: Vec3, wide: f32, color: Vec4) {
        let v = [at.x, at.y, at.z, wide, color.x, color.y, color.z, color.w];
        self.n += 1.0;
        for (i, v) in v.into_iter().enumerate() {
            self.sum[i] += v;
            self.squares[i] += v * v;
        }
    }

    fn mean(&self) -> [f32; 8] {
        self.sum.map(|s| s / self.n)
    }

    fn spread(&self) -> [f32; 8] {
        let mean = self.mean();
        std::array::from_fn(|i| (self.squares[i] / self.n - mean[i] * mean[i]).max(0.0).sqrt())
    }
}

/// Both paths have as many alive, as old, in the same place, as large and of the same colour.
#[test]
fn an_effect_is_what_the_simulation_does() {
    let still = ParticleSystem { modifiers: Vec::new(), planar_angle_variation: std::f32::consts::PI, speed: 0.1, ..flame() };
    let smoke = ParticleSystem { lifespan: 3.0, lifespan_variation: 2.0, birth_rate: 8.0, declination: -0.4, emitter_transform: NifAffine::IDENTITY, ..flame() };
    for (name, system) in [("flame", flame()), ("to all sides, some backwards", still), ("smoke", smoke)] {
        let fx = made(&system, &adds()).unwrap();
        let def = emitter(&fx);
        let (mut old, mut alive, mut frames) = (Tally::default(), 0.0, 0.0);
        let mut simulation = Simulation::new(7);
        simulation.prewarm(&system, 0.0, None);
        // Moments a fifth of a second apart, in small steps: the closed form has none.
        for step in 0u32..60_000 {
            simulation.step(&system, 0.004, true, system.emitter_transform, &[]);
            if step.is_multiple_of(50) {
                frames += 1.0;
                for p in &simulation.particles {
                    alive += 1.0;
                    old.add(Vec3::from_array(p.position.to_array()), 2.0 * p.size, Vec4::from_array(p.color.to_array()));
                }
            }
        }
        let alive = alive / frames;
        assert!((def.steady() - alive).abs() < 0.05 * alive, "{name}: {} alive, the simulation has {alive}", def.steady());
        assert_eq!(def.life_s, (system.lifespan, system.max_lifetime()), "{name}");
        let (mut new, mut dice) = (Tally::default(), Dice(3));
        for _ in 0..60_000 {
            let (at, wide, color) = particle(&fx, &mut dice);
            new.add(at, wide, color);
        }
        // Of a particle's way, card and colour: within 4 % of the extent or of the whole range.
        let reach = old.spread()[..3].iter().copied().fold(0.0, f32::max);
        let whole = [reach, reach, reach, 0.24, 1.0, 1.0, 1.0, 1.0];
        for (what, a, b) in [("mean", old.mean(), new.mean()), ("spread", old.spread(), new.spread())] {
            for i in 0..8 {
                assert!((a[i] - b[i]).abs() < 0.04 * whole[i], "{name}: {what} {i}: {} is {} in the simulation\n{a:?}\n{b:?}", b[i], a[i]);
            }
        }
    }
}

#[test]
fn what_the_format_cannot_say_stays_on_the_cpu() {
    let of = |change: &dyn Fn(&mut ParticleSystem)| {
        let mut system = flame();
        change(&mut system);
        made(&system, &adds()).map(|_| ())
    };
    assert_eq!(of(&|_| ()), Ok(()));
    assert_eq!(of(&|s| (s.emit_start, s.emit_stop) = (0.2, 0.5)), Err(Refusal::Window));
    assert_eq!(of(&|s| s.emit_from = EmitFrom::Nodes { along_bones: true }), Err(Refusal::Nodes));
    assert_eq!(of(&|s| s.animated_emitter = true), Err(Refusal::Moves));
    assert_eq!(of(&|s| s.modifiers.push(Modifier::SphericalGravity { center: NifVec3::ZERO, strength: 1.0, decay: 0.0 })), Err(Refusal::Spherical));
    assert_eq!(of(&|s| s.emitter_transform = NifAffine::from_scale(NifVec3::new(-1.0, 1.0, 1.0))), Err(Refusal::Mirrored));
    let many = |s: &mut ParticleSystem| {
        s.modifiers = vec![Modifier::Color(Curve::linear((0u8..9).map(|i| (f32::from(i) / 8.0, NifVec4::ONE))))];
    };
    assert!(matches!(of(&many), Err(Refusal::Effect(why)) if why.contains("9 keys")));
    assert!(matches!(of(&|s| s.birth_rate = 0.0), Err(Refusal::Effect(_))));
    assert!(matches!(of(&|s| s.max_particles = 5000), Err(Refusal::Effect(_))));
    assert_eq!(convert(&flame(), &adds(), None, None, 50.0), Err(Refusal::Picture));
    assert_eq!(made(&flame(), &StandardMaterial { alpha_mode: AlphaMode::Multiply, ..default() }), Err(Refusal::Mode));
}

#[test]
fn it_glows_by_its_class_and_takes_the_materials_colour() {
    let light = |material: &StandardMaterial, terms| emitter(&convert(&flame(), material, Some("a.dds".to_owned()), terms, 50.0).unwrap()).light;
    let terms = Terms { scale: 4.0, weight: 0.25, self_lit: false, tint: [1.0; 3] };
    assert_eq!(light(&adds(), Some(terms)), Light::Glow { nits: 1.0, on_screen: 3.0 });
    assert_eq!(light(&adds(), None), Light::Glow { nits: 0.0, on_screen: 1.0 });
    let smoke = StandardMaterial { alpha_mode: AlphaMode::Blend, base_color: Color::linear_rgba(0.5, 1.0, 1.0, 0.5), ..default() };
    assert_eq!(light(&smoke, None), Light::Lit);
    assert_eq!(light(&StandardMaterial { unlit: true, ..smoke.clone() }, None), Light::Glow { nits: 0.0, on_screen: 1.0 });
    let e = emitter(&made(&flame(), &smoke).unwrap());
    assert_eq!((e.blend, e.color[1]), (Blend::Blend, (0.3, [0.5, 1.0, 1.0, 0.5])));
    let spins = ParticleSystem { local_space: true, modifiers: vec![Modifier::Rotation { speed: std::f32::consts::PI }], ..flame() };
    let e = emitter(&made(&spins, &smoke).unwrap());
    assert_eq!((e.start_deg, e.clings), ((0.0, 360.0), true));
    assert!((e.spin_deg_s - 180.0).abs() < 1e-3);
}

/// `systems` of one model on one particle node each, in an app without a renderer.
fn scene(systems: Vec<ParticleSystem>, controllers: Vec<Controller>, runs: bool) -> (App, Vec<Entity>) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Image>().init_asset::<Mesh>().init_asset::<StandardMaterial>().init_asset::<ParticleMaterial>().init_asset::<NifAnimation>();
    app.init_asset::<bevy::render::storage::ShaderBuffer>();
    app.insert_resource(sf_render_order_bevy::TranslucentFog { volume: Handle::default(), params: sf_render_order_bevy::NO_FOG });
    app.insert_resource(sf_render_order_bevy::TranslucentMedium { texels: Handle::default() }).init_resource::<Tunables>();
    app.init_resource::<ParticleBuffers>().add_observer(crate::particles::release_slot);
    add_tunables(&mut app);
    if runs {
        app.init_resource::<StandingFxRuns>();
    }
    app.add_systems(Update, (switch, refresh, crate::particles::start_particles).chain());
    let picture = app.world().resource::<AssetServer>().load::<Image>("fx/made_up.png");
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color_texture: Some(picture), ..adds() });
    let count = u32::try_from(systems.len()).unwrap();
    let model = NifAnimation { controllers, particles: systems, materials: vec![material] };
    let animation = app.world_mut().resource_mut::<Assets<NifAnimation>>().add(model);
    let nodes = (0..count).map(|i| app.world_mut().spawn((ParticleEmitter { animation: animation.clone(), systems: vec![i] }, Transform::IDENTITY, Visibility::Inherited)).id()).collect();
    (app, nodes)
}

fn set(app: &mut App, name: &str, v: sf_tunables_bevy::sf_tunables::Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.0.id(name).expect("registered");
    tunables.0.set_by(id, v, SetBy::Mod).unwrap();
}

/// How many burn under each node: on the CPU, on the GPU.
fn burning(app: &mut App, nodes: &[Entity]) -> Vec<(usize, usize)> {
    app.update();
    let world = app.world();
    let count = |node: &Entity| {
        let children: Vec<Entity> = world.get::<Children>(*node).map(|c| c.iter().collect()).unwrap_or_default();
        (children.iter().filter(|c| world.get::<ParticleInstance>(**c).is_some()).count(), children.iter().filter(|c| world.get::<StandingFx>(**c).is_some()).count())
    };
    nodes.iter().map(count).collect()
}

/// Off as it comes; on, each goes where it can; back again, nothing is left over.
#[test]
fn the_switch_moves_the_emitters_both_ways() {
    let nodes_of = ParticleSystem { emit_from: EmitFrom::Nodes { along_bones: false }, ..flame() };
    let (mut app, nodes) = scene(vec![flame(), nodes_of], Vec::new(), true);
    let cpu = vec![(1, 0), (1, 0)];
    assert_eq!(burning(&mut app, &nodes), cpu, "off by itself");
    for _ in 0..2 {
        set(&mut app, GPU.name(), true.into());
        assert_eq!(burning(&mut app, &nodes), [(0, 1), (1, 0)]);
        assert_eq!(burning(&mut app, &nodes), [(0, 1), (1, 0)], "once");
        set(&mut app, GPU.name(), false.into());
        assert_eq!(burning(&mut app, &nodes), cpu);
    }
    // Copies share the effect, and the distance reaches what burns.
    set(&mut app, GPU.name(), true.into());
    let twin = app.world().get::<ParticleEmitter>(nodes[0]).unwrap().clone();
    let twin = app.world_mut().spawn((twin, Transform::IDENTITY, Visibility::Inherited)).id();
    assert_eq!(burning(&mut app, &[nodes[0], twin]), [(0, 1); 2]);
    set(&mut app, GPU_DISTANCE.name(), 70.0.into());
    app.update();
    let made: Vec<_> = app.world_mut().query::<&StandingFx>().iter(app.world()).map(|fx| fx.effect.clone()).collect();
    let [FxSource::Made(a), FxSource::Made(b)] = &made[..] else { panic!("{made:?}") };
    assert!(Arc::ptr_eq(a, b));
    assert!((a.max_distance_m - 70.0).abs() < 1e-3);
}

/// An actor's: a torch in a hand goes, as far as its range; one that its animation starts and stops stays, and so does one whose
/// material a controller drives. With nobody to play standing effects all stay.
#[test]
fn what_somebody_steers_stays() {
    let (mut app, nodes) = scene(vec![flame(), flame()], Vec::new(), true);
    set(&mut app, GPU.name(), true.into());
    app.world_mut().entity_mut(nodes[0]).insert((ActorEmitter::default(), ParticleRange(25.0)));
    app.world_mut().entity_mut(nodes[1]).insert(ActorEmitter { emitting: vec![(1, false)] });
    assert_eq!(burning(&mut app, &nodes), [(0, 1), (1, 0)]);
    let FxSource::Made(torch) = app.world_mut().query::<&StandingFx>().single(app.world()).unwrap().effect.clone() else { panic!() };
    assert!((torch.max_distance_m - 25.0).abs() < 1e-3);

    let fades = Controller { target: Target::Alpha { material: 0, curve: Curve::linear([(0.0, 1.0), (1.0, 0.0)]) }, timing: Timing::default(), auto_play: true, random_start: false };
    for (controllers, runs) in [(vec![fades], true), (Vec::new(), false)] {
        let (mut app, nodes) = scene(vec![flame()], controllers, runs);
        set(&mut app, GPU.name(), true.into());
        assert_eq!(burning(&mut app, &nodes), [(1, 0)], "runs {runs}");
    }
}

/// A test level's made-up model comes back as the effect it was written as.
#[test]
fn a_made_up_model_is_the_effect_it_was_written_as() {
    let text = "(emitters: [(spawn: Rate(20.0), shape: Aimed(half: (0.1, 0.0, 0.2), tilt_deg: (-10.0, 30.0), turn_deg: (0.0, 360.0)), speed: (0.5, 1.5), \
        life_s: (0.4, 1.2), pull: (0.0, 1.0, 0.5), size_m: [(0.0, 0.2)], grow_s: 0.1, fade_s: 0.3, \
        color: [(0.0, (1.0, 0.5, 0.2, 0.0)), (0.5, (1.0, 1.0, 1.0, 1.0)), (1.0, (0.2, 0.1, 0.0, 0.0))], blend: Add, capacity: 40, inherit_tint: false)])";
    let written: EffectDef = ron::from_str(text).unwrap();
    let was = &written.emitters[0];
    let is = emitter(&made(&as_model(was).unwrap(), &adds()).unwrap());
    let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
    let Shape::Aimed { half, tilt_deg, turn_deg } = is.shape else { panic!() };
    assert!((Vec3::from_array(half) - Vec3::new(0.1, 0.0, 0.2)).length() < 1e-5 && near(tilt_deg, (-10.0, 30.0)) && near(turn_deg, (0.0, 360.0)));
    assert!(near(is.speed, was.speed) && near(is.life_s, was.life_s) && near(is.size_m[0], was.size_m[0]) && near((is.grow_s, is.fade_s), (0.1, 0.3)));
    assert_eq!((is.spawn, is.pull, &is.color, is.blend, is.capacity), (was.spawn, was.pull, &was.color, was.blend, was.capacity));
    for no in ["spawn: Burst(3)", "drag: 1.0, spawn: Rate(20.0)"] {
        let other: EffectDef = ron::from_str(&text.replace("spawn: Rate(20.0)", no)).unwrap();
        assert!(as_model(&other.emitters[0]).is_err(), "{no}");
    }
}

/// Records of a made-up game: its picture is a new effect from 0.5 m on, and nothing from 5 m on.
fn stand_ins(life_s: f32) -> Modern {
    let text = format!(
        r#"[define(kind: "sf.fx.effect", id: "glimm", value: (max_distance_m: 500, emitters: [(spawn: Rate(3), life_s: ({life_s}, {life_s}), size_m: [(0.0, 0.1)],
            color: [(0.0, (1.0, 1.0, 1.0, 1.0))], capacity: 8)])),
        define(kind: "sf.fx.stand_in", id: "glimms", value: (pictures: ["fx/made_*.png"], play: [
            (from_m: 0.5, effect: "glimm", height_m: 0.5), (from_m: 5.0, effect: "none", height_m: 1.0), (from_m: 20.0, effect: "forgotten", height_m: 1.0)]))]"#
    );
    let mut db = sf_records::RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let applied = sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    let mut effects = Library::default();
    assert_eq!(effects.refill(&db), Vec::<String>::new());
    Modern { stand_ins: StandIns::of(&db), effects }
}

/// What a record names burns as its effect, as high as it was, also where the format has no word for the emitter; the rest is as before.
/// The switch, the records and a saved file reach what already burns.
#[test]
fn a_new_effect_stands_in_for_a_models_own() {
    let window = ParticleSystem { timing: Timing { stop: 1.0, ..Timing::default() }, emit_start: 0.2, emit_stop: 0.5, ..flame() };
    let high = |speed: f32| ParticleSystem { speed, ..flame() };
    let nodes_of = ParticleSystem { emit_from: EmitFrom::Nodes { along_bones: false }, ..flame() };
    let (mut app, nodes) = scene(vec![flame(), high(0.1), high(6.0), high(30.0), nodes_of, window], Vec::new(), true);
    app.insert_resource(stand_ins(1.0));
    set(&mut app, STAND_INS.name(), true.into());
    assert_eq!(burning(&mut app, &nodes), [(1, 0); 6], "not without the graphics card's path");
    set(&mut app, GPU.name(), true.into());
    let new = [(0, 1), (0, 1), (0, 0), (0, 1), (1, 0), (0, 1)];
    assert_eq!(burning(&mut app, &nodes), new);
    let life = |app: &App, node: Entity| {
        let world = app.world();
        let fx = world.get::<Children>(node).unwrap().iter().find_map(|c| world.get::<StandingFx>(c)).unwrap().clone();
        (emitter(&fx).life_s.0, fx)
    };
    let (life_s, fx) = life(&app, nodes[0]);
    // 1 m/s for 1.1 s and half a card of 0.24 m; the effect is 0.5 m high.
    assert!((life_s - 1.0).abs() < 1e-6 && (fx.size - 1.22 / 0.5).abs() < 1e-3, "{fx:?}");
    assert!((fx.offset - Vec3::new(0.1, 0.4, -0.2)).length() < 1e-5, "{fx:?}");
    let FxSource::Made(effect) = &fx.effect else { panic!("{fx:?}") };
    assert!((effect.max_distance_m - 200.0).abs() < 1e-3, "no farther than the models' own");
    // Too low for a step, or its effect is not there: the model's own.
    for own in [nodes[1], nodes[3]] {
        assert!((life(&app, own).0 - 0.8).abs() < 1e-3);
    }

    app.insert_resource(stand_ins(2.0));
    assert_eq!(burning(&mut app, &nodes), new);
    assert!((life(&app, nodes[0]).0 - 2.0).abs() < 1e-6, "a saved file");
    set(&mut app, STAND_INS.name(), false.into());
    assert_eq!(burning(&mut app, &nodes), [(0, 1), (0, 1), (0, 1), (0, 1), (1, 0), (1, 0)]);
    assert!((life(&app, nodes[0]).0 - 0.8).abs() < 1e-3 && (life(&app, nodes[0]).1.size - 1.0).abs() < 1e-6);
}
