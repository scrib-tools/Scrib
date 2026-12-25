//! Fire: a lamp with a flame burns while it is on; one more is a record.

use sf_fx_bevy::sf_fx::EffectDef;
use sf_fx_bevy::{FxSource, StandingFx};
use sf_records::{RecordFormat, apply_record_file};
use sf_sample::LampPlugin;

use super::*;

fn lit(content: Content) -> Run {
    let mut run = Run::built(content, None, false, |app| {
        app.init_asset::<Mesh>().init_asset::<StandardMaterial>().add_plugins(LampPlugin);
    });
    run.frames(60);
    run
}

/// Where flames start and which effect they are, from west to east.
fn burning(run: &mut Run) -> Vec<(String, Vec3)> {
    let world = run.app.world_mut();
    let mut all: Vec<_> = world
        .query::<(&StandingFx, &GlobalTransform)>()
        .iter(world)
        .map(|(fx, at)| {
            let FxSource::Record(id) = &fx.effect else { panic!("not from a record") };
            (id.to_string(), at.transform_point(fx.offset))
        })
        .collect();
    all.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    all
}

#[test]
fn a_fire_burns_until_it_is_put_out() {
    let mut run = lit(Content::load("fire").expect("the level loads"));
    let all = burning(&mut run);
    let ids: Vec<_> = all.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["sample/torch_flame", "sample/campfire", "sample/torch_flame"]);
    for ((_, at), place) in all.iter().zip([Vec3::new(-2.0, 1.5, -1.5), Vec3::new(0.0, 0.15, 1.5), Vec3::new(2.0, 1.5, -1.5)]) {
        assert!(at.distance(place) < 0.02, "it burns at {at}, not at {place}");
    }
    assert!(run.until(&[KeyCode::KeyW], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(burning(&mut run).len(), 2, "the fire is out, the torches are not");
    run.tap(KeyCode::KeyE);
    assert_eq!(burning(&mut run).len(), 3);
}

fn with_records(text: &str) -> Content {
    let mut content = with_line("(name: \"more\", shape: Box(size: (0.4, 1.2, 0.4)), at: (0.0, 0.0, 5.0), interact: Some(\"sample/lantern\")),");
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, text, RecordFormat::Ron).expect("the record parses");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    content
}

#[test]
fn one_more_flame_is_a_record_and_a_wrong_one_is_named() {
    let mut run = lit(with_records(r#"[define(kind: "sample.flame", id: "sample/lantern", value: (effect: "sample/campfire", size: 0.3))]"#));
    assert_eq!(burning(&mut run).len(), 1);
    let refused = SamplePlugin::new(with_records(r#"[define(kind: "sample.flame", id: "sample/lantern", value: (effect: "no/such"))]"#)).err().expect("refused");
    assert!(refused.contains("sample/lantern") && refused.contains("no/such"), "{refused}");
}

/// The pictures the effects name are files of the engine.
#[test]
fn the_effects_pictures_are_there() {
    let content = Content::load("fire").expect("the level loads");
    let engine = sf_base::FRAMEWORK.dir().expect("the engine's files");
    let named: Vec<_> = content.records.iter::<EffectDef>().flat_map(|(_, e)| &e.emitters).filter_map(|e| e.texture.as_deref()).collect();
    assert!(!named.is_empty());
    for name in named {
        let path = name.strip_prefix("engine://").unwrap_or_else(|| panic!("{name}: not the engine's"));
        assert!(engine.join(path).is_file(), "{name}");
    }
}
