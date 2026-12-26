//! Flames with depth ([`sf_fx::Volume`]): what of them can be seen, counted on the real renderer; how they look is the owner's.

use bevy::camera::visibility::RenderLayers;
use bevy_hanabi::EffectMaterial;
use sf_fx::Volume;

use super::standing_tests::{effect, torch};
use super::*;

/// 2.5 m wide in its box, 5 m high; dim enough that nothing of it is cut at white.
fn flame() -> EmitterDef {
    EmitterDef {
        size_m: vec![(0.0, 2.5)],
        tall: 2.0,
        color: vec![(0.0, [1.0, 0.2, 0.0, 0.0]), (0.5, [1.0, 0.2, 0.0, 1.0]), (1.0, [1.0, 0.2, 0.0, 0.0])],
        core: Some([1.0, 0.8, 0.3]),
        volume: Some(Volume { steps: 32.0, rise_per_s: 0.5, calm: 0.3, fat: 1.0, thick: 0.55, nits: 0.0, on_screen: 0.4 }),
        ..torch()
    }
}

/// With the switch on, one at each of these places from the eye, seen and born.
fn burning(at: &[DVec3]) -> Stage {
    let mut stage = Stage::new(Vec::new());
    stage.tune("fx.flame.volume", "true");
    for at in at {
        stage.stand(&effect(flame()), *at);
    }
    stage.settle();
    stage
}

impl Stage {
    fn look(&mut self, way: Quat) {
        let world = self.app.world_mut();
        world.query_filtered::<&mut Transform, (With<Camera3d>, With<RenderLayers>)>().single_mut(world).expect("one eye").rotation = way;
    }

    /// The pictures of the only instance.
    fn pictures(&mut self) -> Vec<Handle<Image>> {
        let world = self.app.world_mut();
        world.query::<&EffectMaterial>().single(world).expect("one instance").images.clone()
    }
}

impl Shot {
    /// All the light of it.
    fn sum(&self) -> u64 {
        self.0.iter().map(|p| p[..3].iter().map(|v| u64::from(*v)).sum::<u64>()).sum()
    }
}

/// The switch, live: the sheet of a file becomes one flame that stays, and the sheet again. A file without the word does not change.
#[test]
fn the_switch_changes_what_is_drawn() {
    let mut stage = Stage::new(vec![]);
    let sheet = EmitterDef { texture: Some("half.png".to_owned()), ..flame() };
    let one = stage.stand(&effect(sheet), DVec3::new(0.0, -2.5, -10.0));
    let noise = stage.app.world().resource::<crate::pool::Pool>().noise.clone();
    stage.settle();
    let was = stage.pictures();
    assert!(was.len() == 2 && !was.contains(&noise), "the sheet: {was:?}");
    stage.tune("fx.flame.volume", "true");
    stage.settle();
    let is = stage.pictures();
    assert!(is.len() == 3 && is[1] == noise, "with depth: {is:?}");
    assert!(stage.app.world().resource::<sf_render_order_bevy::SceneDepth>().seen_by.is_some(), "it ends at what is solid");
    stage.tune("fx.flame.volume", "false");
    stage.settle();
    assert_eq!(stage.pictures(), was);
    stage.app.world_mut().despawn(one);
    stage.stand(&effect(torch()), DVec3::new(0.0, 0.0, -10.0));
    stage.settle();
    let plain = stage.pictures();
    stage.tune("fx.flame.volume", "true");
    stage.settle();
    assert_eq!(stage.pictures(), plain);
}

/// It shines within its box, on its place, and nothing of it is outside; it has a height, so it is seen from right above too. Another place,
/// another flame.
#[test]
#[ignore = "needs a GPU adapter"]
fn it_stands_in_its_box_and_no_two_are_alike() {
    let mut stage = burning(&[DVec3::new(-3.0, -2.5, -10.0), DVec3::new(3.0, -2.5, -10.0)]);
    let shot = stage.shoot();
    let foot = [-3.0, 3.0].map(|right| shot.at(right, -1.5, 4)[0]);
    eprintln!("near the foot {foot:?}, lit {} px, light {}", shot.lit(), shot.sum());
    assert!(foot.iter().all(|v| *v > 100), "{foot:?}");
    for (right, up, half, what) in [(0.0, 0.0, 30, "between them"), (-3.0, 3.6, 7, "over it"), (3.0, 3.6, 7, "over it"), (-3.0, -3.3, 7, "under it"), (3.0, -3.3, 7, "under it")] {
        assert_eq!(shot.at(right, up, half), [0; 3], "{what}, {right} {up}");
    }
    // Pixel by pixel of the one against the other: 6 m are 120 pixels.
    let differs = (0..160).flat_map(|y| (30..90).map(move |x| y * 240 + x)).filter(|i| shot.0[*i][0].abs_diff(shot.0[*i + 120][0]) > 24).count();
    assert!(differs > 100, "alike but for {differs} pixels");

    let mut stage = burning(&[DVec3::new(0.0, -12.0, 0.0)]);
    stage.look(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
    stage.settle();
    let above = stage.shoot();
    eprintln!("from above: lit {} px", above.lit());
    assert!(above.at(0.0, 0.0, 6)[0] > 60 && above.lit() > 200, "nothing from above");
}

/// What stands in the middle of it hides its far half, what is before it all of it.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_wall_ends_the_look_through_it() {
    let lit = |behind: f64| {
        let mut stage = burning(&[DVec3::new(0.0, -2.5, -10.0)]);
        wall(&mut stage, behind);
        // Its shaders have to be there too.
        stage.settle();
        std::thread::sleep(Duration::from_millis(500));
        stage.run(20);
        stage.shoot().sum()
    };
    let (whole, half, none) = (lit(3.0), lit(0.0), lit(-1.24));
    eprintln!("light with the wall behind {whole}, in the middle {half}, before it {none}");
    assert!(half * 10 < whole * 9 && half * 4 > whole, "{half} of {whole}");
    assert!(none * 50 < whole, "{none} of {whole}");
}

/// Born once, so it must not be lost: not when it comes while the eye looks elsewhere, not when the eye turns to it slowly or away and back,
/// not with fewer particles asked for. There is always one.
#[test]
#[ignore = "needs a GPU adapter"]
fn it_is_there_however_the_eye_turns() {
    let mut stage = Stage::new(Vec::new());
    stage.tune("fx.flame.volume", "true");
    stage.tune("fx.amount", "0.4");
    stage.look(Quat::from_rotation_y(std::f32::consts::PI));
    stage.stand(&effect(flame()), DVec3::new(0.0, -2.5, -10.0));
    stage.settle();
    assert_eq!(stage.shoot().lit(), 0);
    // Past the edge of the view as slowly as it gets: the instance is in the slack round the view long before it is in it.
    for i in 0..400_u16 {
        stage.look(Quat::from_rotation_y(1.0 - f32::from(i) * 0.0025));
        stage.run(1);
    }
    let first = stage.shoot().lit();
    for i in 0..60_u16 {
        stage.look(Quat::from_rotation_y(f32::from(i) * 0.05));
        stage.run(1);
    }
    let away = stage.shoot().lit();
    stage.look(Quat::IDENTITY);
    stage.run(3);
    let back = stage.shoot().lit();
    eprintln!("lit: turned to it {first} px, away {away}, back {back}");
    assert!(first > 300 && away == 0 && back > 300);
}

/// Carried over the edge of a cube it is never out, and in the end there is one.
#[test]
#[ignore = "needs a GPU adapter"]
fn carried_it_is_never_out() {
    let mut stage = Stage::new(Vec::new());
    stage.tune("fx.flame.volume", "true");
    stage.tune("fx.share_m", "2");
    let hand = stage.stand(&effect(flame()), DVec3::new(-4.0, -2.5, -10.0));
    stage.settle();
    let mut least = usize::MAX;
    for i in 0..80_u8 {
        let to = to_grid(there(f64::from(i) * 0.05 - 4.0, -2.5));
        stage.app.world_mut().entity_mut(hand).insert(to);
        stage.run(1);
        least = least.min(stage.shoot().lit());
    }
    stage.run(20);
    eprintln!("at least {least} px lit; {:?}", stage.standing());
    assert!(least > 300, "out: {least}");
    assert_eq!((stage.standing().groups, stage.standing().burning), (1, 1));
}
