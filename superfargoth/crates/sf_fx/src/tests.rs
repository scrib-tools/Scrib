use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use super::*;

/// The example of `particles.md`, word for word.
const EXAMPLE: &str = r#"[define(kind: "sf.fx.effect", id: "ember_puff", value: (max_distance_m: 60, emitters: [(
  spawn: Burst(40), // Rate(per_s) | PerMetre(n)
  shape: Cone(radius: 0.1, angle_deg: 35), // Point | Sphere(radius: r) | Disc(radius: r) | Box(half: (x, y, z)); +Y = dir
  speed: (1.0, 4.0), life_s: (0.4, 0.9), gravity: 0.3, drag: 1.5, wind: 0.0,
  size_m: [(0.0, 0.06), (1.0, 0.0)], // (life 0-1, value), up to 4 keys
  color: [(0.0, (1.0, 0.8, 0.4, 1.0)), (1.0, (0.9, 0.2, 0.0, 0.0))], // linear
  blend: Add, // Blend
  light: Glow(nits: 600, on_screen: 1.0), // Lit; emitters.md
  facing: Velocity, stretch_s: 0.02, // Camera
  texture: None, capacity: 64, inherit_tint: true, inherit_size: true,
)]))]"#;

fn read(texts: &[&str]) -> (RecordDb, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let mut errors = Vec::new();
    for text in texts {
        errors.extend(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.iter().map(ToString::to_string));
    }
    (db, errors)
}

fn example() -> EffectDef {
    read(&[EXAMPLE]).0.get::<EffectDef>(&RecordId::new("ember_puff")).unwrap().clone()
}

fn emitter(spawn: Spawn) -> EmitterDef {
    EmitterDef { spawn, ..example().emitters.remove(0) }
}

#[test]
#[allow(clippy::float_cmp)] // read as written
fn example_reads() {
    let (db, errors) = read(&[EXAMPLE]);
    assert!(errors.is_empty(), "{errors:?}");
    let mut library = Library::default();
    assert_eq!(library.refill(&db), Vec::<String>::new());
    let def = library.get(&RecordId::new("Ember_Puff")).unwrap();
    let e = &def.emitters[0];
    assert_eq!((def.max_distance_m, e.spawn, e.shape), (60.0, Spawn::Burst(40), Shape::Cone { radius: 0.1, angle_deg: 35.0 }));
    assert_eq!((e.color.len(), e.color[1].1), (2, [0.9, 0.2, 0.0, 0.0]));
    assert_eq!((e.blend, e.light, e.facing, e.texture.as_deref()), (Blend::Add, Light::Glow { nits: 600.0, on_screen: 1.0 }, Facing::Velocity, None));
    assert!(def.ends() && e.most() == 40);

    // The least a file can say, the other shapes, a picture; and a patch from another file.
    let short = r#"[
        define(kind: "sf.fx.effect", id: "made_up_dust", value: (emitters: [
            (spawn: Rate(20), life_s: (1, 2), size_m: [(0, 0.5)], color: [(0, (1, 1, 1, 0.2))]),
            (spawn: PerMetre(3.5), shape: Box(half: (1, 2, 3)), life_s: (1, 2), size_m: [(0, 0.5)], color: [(0, (1, 1, 1, 0.2))], texture: "fx/puff.png",
             erode: (cell_m: 0.12, rise_m_s: 1.5, bend: 0.3, feather: 0.2), core: (1, 0.8, 0.3), cover: 0.4, facing: Upright, tall: 2, lean: 0.05),
        ])),
        patch(kind: "sf.fx.effect", id: "ember_puff", set: { "max_distance_m": 25.0 }),
    ]"#;
    let (db, errors) = read(&[EXAMPLE, short]);
    assert!(errors.is_empty(), "{errors:?}");
    library.refill(&db);
    let dust = library.get(&RecordId::new("made_up_dust")).unwrap();
    assert_eq!((dust.emitters[0].light, dust.emitters[0].shape, dust.emitters[0].most()), (Light::Lit, Shape::Point, 40));
    assert_eq!((dust.emitters[1].shape, dust.emitters[1].texture.as_deref()), (Shape::Box { half: [1.0, 2.0, 3.0] }, Some("fx/puff.png")));
    let said = |e: &EmitterDef| (e.erode, e.core, e.cover);
    assert_eq!(said(&dust.emitters[0]), (None, None, None));
    assert_eq!(said(&dust.emitters[1]), (Some(Erode { cell_m: 0.12, rise_m_s: 1.5, bend: 0.3, feather: 0.2 }), Some([1.0, 0.8, 0.3]), Some(0.4)));
    let stands = |e: &EmitterDef| (e.facing, e.tall, e.lean, e.feels_wind());
    assert_eq!(stands(&dust.emitters[0]), (Facing::Camera, 1.0, 0.0, false));
    assert_eq!(stands(&dust.emitters[1]), (Facing::Upright, 2.0, 0.05, true));
    assert_eq!(dust.check(), Ok(()));
    assert!(!dust.ends());
    assert_eq!(library.get(&RecordId::new("ember_puff")).unwrap().max_distance_m, 25.0);
}

#[test]
fn bad_values_are_refused() {
    let refused = |change: &dyn Fn(&mut EffectDef), says: &str| {
        let mut def = example();
        change(&mut def);
        let why = def.check().expect_err(says);
        assert!(why.contains(says), "{why} for {says}");
    };
    assert_eq!(example().check(), Ok(()));
    refused(&|d| d.emitters.clear(), "no emitters");
    refused(&|d| d.max_distance_m = f32::NAN, "max_distance_m");
    refused(&|d| d.emitters[0].drag = -1.0, "drag");
    refused(&|d| d.emitters[0].gravity = f32::NAN, "gravity");
    refused(&|d| d.emitters[0].life_s = (0.0, 0.0), "life_s");
    refused(&|d| d.emitters[0].speed = (3.0, 1.0), "speed");
    refused(&|d| d.emitters[0].size_m = vec![(0.0, 1.0); 5], "5 keys");
    refused(&|d| d.emitters[0].color.clear(), "0 keys");
    refused(&|d| d.emitters[0].color[0].1[2] = f32::INFINITY, "color");
    refused(&|d| d.emitters[0].size_m = vec![(0.6, 1.0), (0.2, 1.0)], "rise");
    refused(&|d| d.emitters[0].capacity = 4097, "capacity");
    refused(&|d| d.emitters[0].capacity = 8, "does not fit");
    refused(&|d| d.emitters[0].spawn = Spawn::Rate(0.0), "above 0");
    refused(&|d| d.emitters[0].shape = Shape::Cone { radius: 0.0, angle_deg: 200.0 }, "180");
    refused(&|d| d.emitters[0].shape = Shape::Landing { half_m: -1.0, on: On::Ground, angle_deg: 0.0 }, "half_m");
    refused(&|d| d.emitters[0].shape = Shape::Landing { half_m: 1.0, on: On::Edge, angle_deg: 200.0 }, "180");
    refused(&|d| d.emitters[0].light = Light::Glow { nits: -5.0, on_screen: 0.0 }, "nits");
    let erode = Erode { cell_m: 0.1, rise_m_s: 1.0, bend: 0.2, feather: 0.1 };
    for (bad, says) in [
        (Erode { cell_m: 0.0, ..erode }, "erode cell_m"),
        (Erode { cell_m: -0.1, ..erode }, "erode cell_m"),
        (Erode { cell_m: f32::NAN, ..erode }, "erode cell_m"),
        (Erode { rise_m_s: -1.0, ..erode }, "erode rise_m_s"),
        (Erode { bend: f32::INFINITY, ..erode }, "erode bend"),
        (Erode { feather: f32::NAN, ..erode }, "erode feather"),
    ] {
        refused(&|d| d.emitters[0].erode = Some(bad), says);
    }
    refused(&|d| d.emitters[0].core = Some([1.0, -0.1, 0.0]), "core");
    refused(&|d| d.emitters[0].core = Some([1.0, f32::NAN, 0.0]), "core");
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        refused(&|d| d.emitters[0].tall = bad, "tall");
    }
    refused(&|d| d.emitters[0].lean = -0.1, "lean");
    refused(&|d| d.emitters[0].lean = f32::NAN, "lean");
    for bad in [-0.1, 1.1, f32::NAN] {
        refused(&|d| d.emitters[0].cover = Some(bad), "cover");
    }
    // Smoke rises.
    let mut up = example();
    up.emitters[0].gravity = -0.2;
    assert_eq!(up.check(), Ok(()));

    // A word nobody knows is an error at its line; the rest of the file applies.
    let (db, errors) = read(&[&format!("{}, {}", EXAMPLE.strip_suffix(']').unwrap(), EXAMPLE.strip_prefix('[').unwrap().replace("ember_puff", "other").replace("drag", "dragg"))]);
    assert_eq!((errors.len(), db.len::<EffectDef>()), (1, 1), "{errors:?}");
    assert!(errors[0].contains("dragg"), "{errors:?}");

    // One that goes bad keeps its last good self, one that was never good is not there, one that is gone is gone.
    let mut library = Library::default();
    library.refill(&read(&[EXAMPLE]).0);
    let good = library.clone();
    let bad = EXAMPLE.replace("drag: 1.5", "drag: -1.5");
    let said = library.refill(&read(&[&bad, &bad.replace("ember_puff", "never_good")]).0);
    assert_eq!((said.len(), &library), (2, &good), "{said:?}");
    library.refill(&read(&[]).0);
    assert!(library.is_empty());
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn per_metre_ignores_frame_rate() {
    let def = EmitterDef { life_s: (0.1, 0.2), capacity: 4096, ..emitter(Spawn::PerMetre(7.0)) };
    let born = |hz: u32| {
        let mut emission = Emission::default();
        // 3 s at 12 m/s.
        (0..3 * hz).map(|_| emission.tick(&def, 1.0, 1.0 / hz as f32, 12.0 / hz as f32)).sum::<u32>()
    };
    for hz in [20, 60, 144, 1000] {
        assert!(born(hz).abs_diff(252) <= 1, "{hz} Hz: {}", born(hz));
    }
    // Standing still there is none; by the second it comes all the same.
    let mut still = Emission::default();
    assert_eq!((0..100).map(|_| still.tick(&def, 1.0, 0.1, 0.0)).sum::<u32>(), 0);
    let mut by_time = Emission::default();
    let rate = EmitterDef { spawn: Spawn::Rate(30.0), ..def };
    assert!((0..100).map(|_| by_time.tick(&rate, 2.0, 0.1, 0.0)).sum::<u32>().abs_diff(600) <= 1);
}

#[test]
fn a_burst_goes_off_once_and_nothing_passes_its_capacity() {
    let def = emitter(Spawn::Burst(40));
    let mut burst = Emission::default();
    assert!(!burst.is_over(def.spawn));
    assert_eq!((burst.tick(&def, 0.5, 0.016, 0.0), burst.tick(&def, 0.5, 0.016, 0.0)), (20, 0));
    assert!(burst.is_over(def.spawn) && burst.alive() == 20);
    burst.age(0.8);
    assert_eq!(burst.alive(), 20, "the longest life is 0.9 s");
    burst.age(0.1);
    assert_eq!(burst.alive(), 0);
    // More than the record says never means more than it has room for.
    assert_eq!(Emission::default().tick(&def, 4.0, 0.016, 0.0), 64);
    let full = EmitterDef { capacity: 10, ..emitter(Spawn::Rate(1000.0)) };
    let mut emission = Emission::default();
    for _ in 0..200 {
        emission.tick(&full, 1.0, 0.01, 0.0);
        assert!(emission.alive() <= 10);
    }
    assert!(emission.alive() > 0);
}

#[test]
fn budget_drops_far_small_old() {
    let load = |size_m, distance_m, age_s, particles| Load { size_m, distance_m, age_s, particles };
    let running = [load(1.0, 10.0, 0.0, 100), load(1.0, 50.0, 0.0, 100), load(0.1, 10.0, 0.0, 100), load(1.0, 10.0, 5.0, 100)];
    let over = |instances, particles| Budget { instances, particles }.over(&running);
    assert_eq!(over(4, 400), Vec::<usize>::new());
    // Small, then far, then of two equals the old one.
    assert_eq!(over(1, 400), [2, 1, 3]);
    assert_eq!(over(4, 250), [2, 1]);
    assert_eq!(over(0, 400).len(), 4);
    assert_eq!(Budget { instances: 1, particles: 1 }.over(&[load(1.0, 0.0, 0.0, 1)]), Vec::<usize>::new(), "right at the eye");
}

/// What the drawing asks for its bounds: with and without drag they meet.
#[test]
fn how_far_a_particle_gets() {
    let e = |drag| EmitterDef { drag, speed: (0.0, 10.0), life_s: (1.0, 2.0), gravity: 1.0, ..emitter(Spawn::Burst(1)) };
    assert!((e(0.0).flies_m() - 20.0).abs() < 1e-3 && (e(0.0).falls_m() - 19.62).abs() < 1e-3);
    assert!((e(0.006).falls_m() - e(0.004).falls_m()).abs() < 0.1, "no step where the form changes");
    assert!(e(2.0).flies_m() < 5.0 && e(2.0).falls_m() < 9.81);
}

/// Each field by itself: the magic effect's own, else the default's; `none` is an answer, not a gap, and a patch can say it.
#[test]
fn own_record_then_default() {
    use sf_records::{RecordFormat, RecordId, apply_record_file};
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[
        define(kind: "sf.fx.spell", id: "default", value: (cast: "a", trail: "b", burst: "c")),
        define(kind: "sf.fx.spell", id: "made_up", value: (trail: "own", burst: "none")),
        define(kind: "sf.fx.spell", id: "patched", value: (trail: "own")),
        patch(kind: "sf.fx.spell", id: "patched", set: { "cast": "none", "hit": "mine" }),
        define(kind: "sf.fx.spell", id: "typo", value: (trial: "own")),
    ]"#;
    let applied = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert_eq!(applied.errors.len(), 1, "a wrong word is told: {:?}", applied.errors);
    let all = |key: &str| [SpellPart::Cast, SpellPart::Trail, SpellPart::Burst, SpellPart::Hit].map(|p| SpellFx::effect(&db, &RecordId::new(key), p).map(RecordId::as_str));
    assert_eq!(all("unknown"), [Some("a"), Some("b"), Some("c"), None]);
    assert_eq!(all("made_up"), [Some("a"), Some("own"), None, None]);
    assert_eq!(all("patched"), [None, Some("own"), Some("c"), Some("mine")]);
    assert_eq!(SpellFx::effect(&RecordDb::new(), &RecordId::new("made_up"), SpellPart::Cast), None, "no records at all");
}

/// A surface without a record, and a record without the field, are the default's; `none` is an answer.
#[test]
fn a_surface_without_an_answer_is_the_default() {
    let of = |text: &str, name: &str| {
        let (db, errors) = read(&[text]);
        (SurfaceFx::hit(&db, name).map(|id| id.as_str().to_owned()), errors.len())
    };
    let text = r#"[define(kind: "sf.fx.surface", id: "default", value: (hit: "puff")), define(kind: "sf.fx.surface", id: "zorpstuff", value: (hit: "goo")),
        define(kind: "sf.fx.surface", id: "bare", value: ()), define(kind: "sf.fx.surface", id: "still", value: (hit: "none"))]"#;
    let told = ["zorpstuff", "ZorpStuff", "bare", "unknown", "default", "still"].map(|n| of(text, n).0);
    assert_eq!(told.each_ref().map(Option::as_deref), [Some("goo"), Some("goo"), Some("puff"), Some("puff"), Some("puff"), None]);
    assert_eq!(of("[]", "zorpstuff"), (None, 0), "no records at all");
    assert_eq!(of(r#"[define(kind: "sf.fx.surface", id: "typo", value: (hti: "goo"))]"#, "typo"), (None, 1), "a wrong word is told");
}

const WATER: &str = r#"[define(kind: "sf.fx.water", id: "default", value: (max_size: 3.0, splash: [
    (from_j: 100.0, effect: "a_wave"), (from_j: 2.0, effect: "a_drop"), (from_j: 5000.0, effect: "none"),
]))]"#;

/// The highest step the energy reaches, wherever it stands in the file; the fourth root of what it is over, up to the cap.
#[test]
fn a_splash_is_the_last_step_its_energy_reaches() {
    let (db, errors) = read(&[WATER]);
    assert!(errors.is_empty(), "{errors:?}");
    let mut fx = WaterFx::of(&db).unwrap().clone();
    let of = |fx: &WaterFx, j: f32| fx.splash(j).map(|(id, size)| (id.as_str().to_owned(), size));
    let all = |fx: &WaterFx| [1.9, 2.0, 32.0, 99.0, 100.0, 1600.0, 4999.0, 5000.0, 1e9].map(|j| of(fx, j));
    let told = all(&fx);
    let ids: Vec<_> = told.iter().map(|t| t.as_ref().map(|(id, _)| id.as_str())).collect();
    assert_eq!(ids, [None, Some("a_drop"), Some("a_drop"), Some("a_drop"), Some("a_wave"), Some("a_wave"), Some("a_wave"), None, None]);
    for (i, size) in [(1, 1.0), (2, 2.0), (4, 1.0), (5, 2.0)] {
        assert!((told[i].as_ref().unwrap().1 - size).abs() < 1e-5, "{told:?}");
    }
    assert_eq!(of(&WaterFx { max_size: 1.5, ..fx.clone() }, 1600.0), Some(("a_wave".to_owned(), 1.5)));
    fx.splash.reverse();
    assert_eq!(all(&fx), told, "the order in the file does not matter");
    fx.splash.sort_by(|a, b| a.from_j.total_cmp(&b.from_j));
    assert_eq!(all(&fx), told);
}

#[test]
fn no_number_makes_an_endless_splash() {
    let (db, _) = read(&[WATER]);
    let fx = WaterFx::of(&db).unwrap();
    for j in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 0.0] {
        assert_eq!(fx.splash(j), None, "{j} J");
    }
    for from_j in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE] {
        let fx = WaterFx { splash: vec![SplashStep { from_j, effect: RecordId::new("a_drop") }], max_size: 3.0, wade: None, below: None };
        assert!(fx.splash(f32::MAX).is_none_or(|(_, size)| size <= 3.0), "from {from_j} J");
    }
    assert_eq!(WaterFx { max_size: f32::NAN, ..fx.clone() }.splash(50.0), None);
    assert_eq!(WaterFx { splash: Vec::new(), ..fx.clone() }.splash(50.0), None);
    assert!((fall_energy_j(3.0, 4.0) - 24.0).abs() < 1e-5);
    assert_eq!(fx.splash(fall_energy_j(80.0, -9.0)), None, "upward");
}

#[test]
fn a_wrong_splash_record_is_told() {
    for bad in ["max_size: 3.0, splash: [(from_j: 0.0, effect: \"a_drop\")]", "max_size: -1.0, splash: []", "max_size: 3.0, splash: [], splish: 1.0", "max_size: 3.0, splash: [(form_j: 2.0, effect: \"a_drop\")]"] {
        let (db, errors) = read(&[&format!("[define(kind: \"sf.fx.water\", id: \"default\", value: ({bad}))]")]);
        assert_eq!((errors.len(), WaterFx::of(&db)), (1, None), "{bad}: {errors:?}");
    }
}

/// A box that aims, a pull, a turning card, seconds of growing: read, and refused when they are no numbers.
#[test]
fn aim_pull_and_spin_read() {
    let text = r#"[define(kind: "sf.fx.effect", id: "flame", value: (max_distance_m: 60, emitters: [(
      spawn: Rate(40), shape: Aimed(half: (0.1, 0.0, 0.1), tilt_deg: (-10, 10), turn_deg: (0, 180)), life_s: (0.5, 1.5), speed: (0.5, 1.0),
      pull: (0.0, 1.0, 0.0), grow_s: 0.2, fade_s: 0.3, start_deg: (0, 360), spin_deg_s: 90, clings: true, capacity: 30,
      size_m: [(0, 0.1)], color: [(0, (1, 1, 1, 0)), (0.1, (1, 1, 1, 1)), (0.2, (1, 1, 1, 1)), (0.3, (1, 1, 1, 1)), (1, (1, 1, 1, 0))],
    )]))]"#;
    let (db, errors) = read(&[text]);
    assert!(errors.is_empty(), "{errors:?}");
    let good = db.get::<EffectDef>(&RecordId::new("flame")).unwrap().clone();
    good.check().unwrap();
    let e = &good.emitters[0];
    // 40 a second for a second on average do not fit 30.
    assert!((e.shape.reach_m() - 0.1414).abs() < 1e-3 && (e.steady() - 30.0).abs() < 1e-3 && (e.flies_m() - (1.5 + 0.5 * 2.25)).abs() < 1e-3, "{} {}", e.steady(), e.flies_m());
    let refused = |change: &dyn Fn(&mut EmitterDef), why: &str| {
        let mut bad = good.clone();
        change(&mut bad.emitters[0]);
        let said = bad.check().unwrap_err();
        assert!(said.contains(why), "{said}");
    };
    refused(&|e| e.pull[1] = f32::NAN, "pull");
    refused(&|e| e.fade_s = -1.0, "fade_s");
    refused(&|e| e.spin_deg_s = f32::INFINITY, "spin_deg_s");
    refused(&|e| e.start_deg.1 = f32::NAN, "start_deg");
    refused(&|e| e.shape = Shape::Aimed { half: [0.0; 3], tilt_deg: (f32::NAN, 0.0), turn_deg: (0.0, 0.0) }, "tilt_deg");
    refused(&|e| e.color = vec![(0.0, [1.0; 4]); 9], "9 keys");
}

const STAND_INS: &str = r#"[
    define(kind: "sf.fx.stand_in", id: "b_all", value: (pictures: ["art/*"], play: [(effect: "haze", height_m: 1.0)])),
    define(kind: "sf.fx.stand_in", id: "a_glimm", value: (pictures: ["art/glimm_?.png", "other.png"], play: [
        (from_m: 2.0, effect: "blaze", height_m: 4.0), (from_m: 0.5, effect: "wick", height_m: 0.25), (from_m: 9.0, effect: "none", height_m: 1.0),
    ])),
]"#;

/// The first record that names the picture, its highest step within reach, as high as the emitter was.
#[test]
fn a_stand_in_goes_by_picture_and_height() {
    let (db, errors) = read(&[STAND_INS]);
    assert!(errors.is_empty(), "{errors:?}");
    let all = StandIns::of(&db);
    let of = |picture: &str, high: f32| match all.pick(picture, high) {
        StandIn::Own => "own".to_owned(),
        StandIn::Nothing => "nothing".to_owned(),
        StandIn::Effect(id, size) => format!("{} {size}", id.as_str()),
    };
    assert_eq!([0.4, 0.5, 1.0, 2.0, 8.0, 9.0].map(|high| of("Art\\GLIMM_1.png", high)), ["own", "wick 2", "wick 4", "blaze 0.5", "blaze 2", "nothing"]);
    assert_eq!([of("art/else.png", 3.0), of("other.png", 1.0), of("unknown.png", 1.0)], ["haze 3", "wick 4", "own"]);
    assert_eq!([0.0, -1.0, f32::NAN, f32::INFINITY].map(|high| of("art/else.png", high)), ["own"; 4]);
    assert_eq!(StandIns::of(&RecordDb::new()).pick("other.png", 1.0), StandIn::Own, "no records at all");
    for wrong in ["height_m: 0.0", "height_m: 1.0, from_m: -1.0", "from_m: 1.0"] {
        let text = format!(r#"[define(kind: "sf.fx.stand_in", id: "wrong", value: (pictures: [], play: [(effect: "x", {wrong})]))]"#);
        assert_eq!(read(&[&text]).1.len(), 1, "{wrong}");
    }
}

#[test]
fn a_flipbook_needs_its_sheet_and_no_noise() {
    let book = Flipbook { columns: 8, rows: 8, per_s: 30.0, motion: 0.1, lit: false };
    let of = |e: EmitterDef| EffectDef { max_distance_m: 10.0, emitters: vec![e] }.check();
    let sheet = || Some("sheet.png".to_owned());
    assert_eq!(of(EmitterDef { flipbook: Some(book), texture: sheet(), ..emitter(Spawn::Burst(1)) }), Ok(()));
    let noise = Some(Erode { cell_m: 0.1, rise_m_s: 0.0, bend: 0.0, feather: 0.0 });
    for (wrong, says) in [
        (EmitterDef { flipbook: Some(book), ..emitter(Spawn::Burst(1)) }, "needs a texture"),
        (EmitterDef { flipbook: Some(book), texture: sheet(), erode: noise, ..emitter(Spawn::Burst(1)) }, "takes one"),
        (EmitterDef { flipbook: Some(Flipbook { rows: 0, ..book }), texture: sheet(), ..emitter(Spawn::Burst(1)) }, "8 x 0"),
        (EmitterDef { flipbook: Some(Flipbook { motion: f32::NAN, ..book }), texture: sheet(), ..emitter(Spawn::Burst(1)) }, "motion"),
    ] {
        assert!(of(wrong).unwrap_err().contains(says), "{says}");
    }
}

/// What lies on the ground is counted for as long as it lies; the words are refused where they cannot be meant.
#[test]
fn what_lies_down_still_counts() {
    let leaf = EmitterDef { life_s: (4.0, 6.0), lies_s: (2.0, 4.0), capacity: 100, ..emitter(Spawn::Rate(2.0)) };
    assert_eq!((leaf.most(), leaf.steady().round(), leaf.longest_s().round()), (20, 16.0, 10.0));
    let mut emission = Emission::default();
    emission.tick(&leaf, 1.0, 1.0, 0.0);
    emission.age(9.9);
    assert_eq!(emission.alive(), 2);
    emission.age(0.2);
    assert_eq!(emission.alive(), 0);

    let of = |e: EmitterDef| EffectDef { max_distance_m: 10.0, emitters: vec![e] }.check();
    let sway = Sway { aside_m: 0.3, every_s: 2.0, tilt_deg: 40.0 };
    assert_eq!(of(EmitterDef { sway: Some(sway), facing: Facing::Tumble, ..leaf.clone() }), Ok(()));
    for (wrong, says) in [
        (EmitterDef { sway: Some(Sway { every_s: 0.0, ..sway }), ..leaf.clone() }, "every_s"),
        (EmitterDef { sway: Some(Sway { aside_m: -1.0, ..sway }), ..leaf.clone() }, "aside_m"),
        (EmitterDef { sway: Some(Sway { tilt_deg: f32::NAN, ..sway }), ..leaf.clone() }, "tilt_deg"),
        (EmitterDef { lies_s: (3.0, 1.0), ..leaf.clone() }, "lies_s goes"),
        (EmitterDef { clings: true, ..leaf }, "clings"),
    ] {
        assert!(of(wrong).unwrap_err().contains(says), "{says}");
    }
}

/// Under water a card is lit by daylight and drawn plainly; an effect is below when all of it is.
#[test]
fn what_is_in_water_is_lit_and_plain() {
    let speck = EmitterDef { in_water: true, light: Light::Lit, ..emitter(Spawn::Burst(1)) };
    let of = |emitters: Vec<EmitterDef>| EffectDef { max_distance_m: 10.0, emitters };
    assert!(of(vec![speck.clone()]).check().is_ok() && of(vec![speck.clone()]).below());
    assert!(!of(vec![speck.clone(), EmitterDef { in_water: false, ..speck.clone() }]).below());
    for (wrong, says) in [
        (EmitterDef { light: Light::Glow { nits: 1.0, on_screen: 0.0 }, ..speck.clone() }, "Glow"),
        (EmitterDef { cover: Some(0.5), ..speck.clone() }, "in_water goes with none"),
        (EmitterDef { core: Some([1.0; 3]), ..speck }, "in_water goes with none"),
    ] {
        assert!(of(vec![wrong]).check().unwrap_err().contains(says), "{says}");
    }
}

/// A flame with depth: what is refused; and what stands is one that stays, in the shape it has half way through its life, only while the
/// switch is on.
#[test]
#[allow(clippy::float_cmp)] // taken over as written
fn a_volume_stays_where_it_stands() {
    let volume = Volume { steps: 32.0, rise_per_s: 5.0, calm: 1.0, fat: 1.0, thick: 0.5, nits: 40.0, on_screen: 6.0 };
    let of = |e: EmitterDef| EffectDef { max_distance_m: 1.0, emitters: vec![e] }.check();
    let fire = EmitterDef { volume: Some(volume), size_m: vec![(0.0, 1.0), (1.0, 3.0)], color: vec![(0.0, [1.0, 0.5, 0.0, 0.0]), (0.4, [1.0, 0.5, 0.0, 1.0]), (0.6, [1.0, 0.7, 0.0, 1.0])], ..emitter(Spawn::Rate(2.0)) };
    assert_eq!(of(fire.clone()), Ok(()));
    let noise = Some(Erode { cell_m: 0.1, rise_m_s: 1.0, bend: 0.1, feather: 0.1 });
    for (wrong, says) in [
        (EmitterDef { volume: Some(Volume { steps: 0.0, ..volume }), ..fire.clone() }, "steps"),
        (EmitterDef { volume: Some(Volume { thick: f32::NAN, ..volume }), ..fire.clone() }, "thick"),
        (EmitterDef { volume: Some(Volume { fat: 0.0, ..volume }), ..fire.clone() }, "fat"),
        (EmitterDef { erode: noise, ..fire.clone() }, "takes one"),
    ] {
        let told = of(wrong).unwrap_err();
        assert!(told.contains(says), "{told}");
    }
    let sparks = emitter(Spawn::Rate(5.0));
    let effect = EffectDef { max_distance_m: 60.0, emitters: vec![fire, sparks.clone()] };
    let on = FlameSettings { volume: true, steps: 0.5, bright: 2.0 };
    assert_eq!(effect.with_depth(&FlameSettings { volume: false, ..on }), None);
    assert_eq!(EffectDef { emitters: vec![sparks.clone()], ..effect.clone() }.with_depth(&on), None);
    let drawn = effect.with_depth(&on).unwrap();
    assert_eq!(drawn.check(), Ok(()));
    let one = &drawn.emitters[0];
    assert_eq!((one.spawn, one.most(), one.steady(), one.facing), (Spawn::Stays, 1, 0.0, Facing::Upright));
    assert_eq!((one.size_m[0].1, one.color.len(), one.color[0].1[3], one.volume.unwrap().steps), (2.0, 1, 1.0, 16.0));
    assert_eq!(one.light, Light::Glow { nits: 80.0, on_screen: 12.0 });
    assert_eq!(drawn.emitters[1], sparks);
    // No file can ask for one that never ends.
    assert!(!read(&[&EXAMPLE.replace("Burst(40)", "Stays")]).1.is_empty());
}

#[test]
fn a_coronet_stands_alone() {
    let coronet = Coronet { tall: 0.7, flare: 0.4, teeth: 9, film: 0.15 };
    let splash = EmitterDef { coronet: Some(coronet), facing: Facing::Camera, ..emitter(Spawn::Rate(2.0)) };
    let said = |e: EmitterDef| EffectDef { max_distance_m: 10.0, emitters: vec![e] }.check();
    assert_eq!(said(splash.clone()), Ok(()));
    for (bad, what) in [
        (EmitterDef { coronet: Some(Coronet { tall: 0.0, ..coronet }), ..splash.clone() }, "tall"),
        (EmitterDef { coronet: Some(Coronet { flare: f32::NAN, ..coronet }), ..splash.clone() }, "flare"),
        (EmitterDef { coronet: Some(Coronet { teeth: 0, ..coronet }), ..splash.clone() }, "teeth"),
        (EmitterDef { coronet: Some(Coronet { film: 1.5, ..coronet }), ..splash.clone() }, "film"),
        (EmitterDef { texture: Some("fx/puff.png".into()), ..splash.clone() }, "texture"),
        (EmitterDef { facing: Facing::Velocity, ..splash.clone() }, "facing"),
        (EmitterDef { soft_m: 0.1, ..splash }, "soft_m"),
    ] {
        let told = said(bad).unwrap_err();
        assert!(told.contains(what), "{what}: {told}");
    }
}
