//! Splashes of single drops ([`sf_fx::Coronet`]) and the lamps that light what lands: what of them can be seen, counted on the real
//! renderer; how they look is the owner's.

use sf_fx::Coronet;

use super::*;

/// One that is as high as wide, 2 m at its foot, and stays half way through its life for as long as a test looks.
fn coronet() -> EmitterDef {
    EmitterDef { shape: Shape::Cone { radius: 0.0, angle_deg: 0.0 }, size_m: vec![(0.0, 2.0)], coronet: Some(Coronet { tall: 1.0, flare: 0.3, teeth: 9, film: 0.4 }), ..card(Spawn::Burst(1), GREEN, 4.0) }
}

/// It stands on its place along `dir`, which is at the picture's middle.
fn shot(dir: Vec3, size: &str) -> Shot {
    let mut stage = Stage::new(vec![("it".into(), coronet())]);
    stage.tune("fx.coronet.size", size);
    stage.app.world_mut().write_message(FxRequest::Play(PlayFx { dir, ..PlayFx::new(RecordId::new("it"), FxPlace::World(there(0.0, 0.0))) }));
    stage.wait(1);
    stage.run(75);
    stage.shoot()
}

/// Over its foot and nothing under it; along the way it was asked for; wide open to an eye that looks into it.
#[test]
#[ignore = "needs a GPU adapter"]
fn it_stands_on_its_foot_along_the_way_it_left() {
    let up = shot(Vec3::Y, "1");
    eprintln!("up: lit {}, over {:?}, under {:?}", up.lit(), up.at(0.0, 0.5, 8), up.at(0.0, -0.8, 8));
    assert!(up.lit() > 200 && up.at(0.0, 0.5, 8)[1] > 40, "nothing stands there");
    // Its drum is 2.9 m high; the side near the eye, 8.1 m away, looks 3.6 m high.
    assert_eq!((up.at(0.0, -0.8, 8), up.at(0.0, 3.85, 3)), ([0; 3], [0; 3]));

    let right = shot(Vec3::X, "1");
    assert!(right.at(0.5, 0.0, 8)[1] > 40, "along X");
    assert_eq!(right.at(-0.8, 0.0, 8), [0; 3], "behind its foot");

    // Into it: a ring, its middle clear.
    let into = shot(Vec3::Z, "1");
    let ring = [(1.1, 0.0), (-1.1, 0.0), (0.0, 1.1), (0.0, -1.1)].map(|(x, y)| into.at(x, y, 6)[1]);
    eprintln!("into: ring {ring:?}, middle {:?}", into.at(0.0, 0.0, 6));
    assert!(ring.iter().all(|v| *v > 40), "{ring:?}");
    assert_eq!(into.at(0.0, 0.0, 6), [0; 3]);

    let small = shot(Vec3::Y, "0.5");
    eprintln!("half as large: lit {}", small.lit());
    assert!(small.lit() * 5 < up.lit() * 2 && small.lit() > 30, "{} of {}", small.lit(), up.lit());
}

/// What lands takes a lamp's light by its own distance from it, not one light for all of it; and none without a lamp.
#[test]
#[ignore = "needs a GPU adapter"]
fn what_lands_is_lit_by_the_lamp_beside_it() {
    let splashes = EmitterDef { light: Light::Lit, ..landing_tests::lands(sf_fx::On::Ground, [1.0; 4]) };
    let light = |lamp: bool| {
        let mut stage = landing_tests::stage(vec![("it".into(), splashes.clone())], |_, _| Some(-2.0), None);
        stage.app.insert_resource(GlobalAmbientLight { brightness: 0.0, ..default() });
        if lamp {
            let root = stage.root;
            let shine = PointLight { color: Color::WHITE, intensity: 40_000.0, range: 6.0, ..default() };
            stage.app.world_mut().spawn((shine, to_grid(there(-4.0, -1.0)), ChildOf(root)));
        }
        stage.play("it", FxPlace::World(there(0.0, 0.0)), Some(1));
        stage.wait(100);
        stage.run(70);
        let shot = stage.shoot();
        let half = |from: usize| (0..160).flat_map(|y| (from..from + 80).map(move |x| y * 240 + x)).map(|i| u64::from(shot.0[i][0])).sum::<u64>();
        (half(0), half(160))
    };
    let (with, without) = (light(true), light(false));
    eprintln!("left (the lamp), right: with it {with:?}, without {without:?}");
    assert!(with.0 > 1000 && with.0 > 4 * with.1, "{with:?}");
    assert!(without.0 * 10 < with.0, "{without:?}");
}
