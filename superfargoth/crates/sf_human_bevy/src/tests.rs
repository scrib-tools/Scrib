//! A person in an app without a window: what stands there, what a change keeps, what is gone after. How it looks is the owner's.

use std::collections::BTreeSet;
use std::time::Duration;

use bevy::camera::visibility::RenderLayers;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use sf_character_bevy::{OnStage, SfCharacterPlugin, StageCopy, ViewCopy};
use sf_human::fit::Paint;
use sf_human::races::{Race, RaceMember, Races, SkinTones};
use sf_human::{Deltas, HumanLook, HumanShape, Shape, ShapeKind, evaluate, sample};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_view_bevy::stage_layers;

use crate::{Human, HumanBody, HumanLibrary, HumanMaterials, HumanPlugin, HumanStats, MADE_UP};

pub(crate) fn app(enabled: bool) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .add_plugins(HumanPlugin);
    switch(&mut app, enabled);
    app
}

fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("character.human.enabled", if on { "true" } else { "false" }, SetBy::Console));
    app.update();
    app.update();
}

fn weights(of: &[(&str, f32)]) -> HumanShape {
    HumanShape(of.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect())
}

pub(crate) fn body(app: &App, who: Entity) -> &HumanBody {
    app.world().get::<HumanBody>(who).expect("a body")
}

/// Until the figure of `shape` is shown.
fn shown(app: &mut App, who: Entity, shape: &HumanShape) {
    for _ in 0..1000 {
        app.update();
        if body(app, who).shape() == Some(shape) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("no figure of {shape:?}");
}

/// Enough frames for anything still under way.
pub(crate) fn wait(app: &mut App) {
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(crate) fn person(app: &mut App, human: Human) -> Entity {
    let shape = human.shape.clone();
    let who = app.world_mut().spawn(human).id();
    shown(app, who, &shape);
    who
}

fn height(app: &App, joint: Entity) -> f32 {
    app.world().get::<GlobalTransform>(joint).expect("a joint").translation().y
}

fn morphs(app: &mut App) -> Vec<(Entity, Vec<f32>)> {
    let mut query = app.world_mut().query::<(Entity, &MeshMorphWeights)>();
    let of = |(e, w): (Entity, &MeshMorphWeights)| match w {
        MeshMorphWeights::Value { weights } => (e, weights.clone()),
        MeshMorphWeights::Reference(_) => panic!("weights of its own"),
    };
    query.iter(app.world()).map(of).collect()
}

fn skins(app: &mut App) -> usize {
    app.world_mut().query::<&SkinnedMesh>().iter(app.world()).count()
}

#[test]
fn a_person_stands_there_with_joints_and_meshes() {
    let mut app = app(true);
    let who = person(&mut app, Human::default());
    let model = sample::made_up();
    let b = body(&app, who);
    let joints = b.joints().to_vec();
    assert_eq!((joints.len(), b.meshes().count()), (model.joints.len(), 2));
    assert_eq!(b.live().collect::<Vec<_>>(), ["mouth_open"]);
    app.update();
    for (joint, &entity) in model.joints.iter().zip(&joints) {
        let at = app.world().get::<GlobalTransform>(entity).unwrap().translation();
        assert!(at.distance(Vec3::from(joint.position)) < 1e-5, "{} at {at}", joint.name);
    }
    let meshes: Vec<Entity> = body(&app, who).meshes().collect();
    for mesh in meshes {
        let skin = app.world().get::<SkinnedMesh>(mesh).unwrap();
        assert_eq!(skin.joints, joints);
        let bindposes = app.world().resource::<Assets<SkinnedMeshInverseBindposes>>().get(&skin.inverse_bindposes).unwrap();
        assert_eq!(bindposes.len(), joints.len());
        // Unposed the skin leaves every point where it is.
        for (joint, bind) in joints.iter().zip(bindposes.iter()) {
            let matrix = app.world().get::<GlobalTransform>(*joint).unwrap().to_matrix() * *bind;
            assert!(matrix.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }
        let mesh = app.world().get::<Mesh3d>(mesh).unwrap();
        assert!(app.world().resource::<Assets<Mesh>>().contains(&mesh.0));
    }
}

#[test]
fn a_dragged_slider_ends_in_the_last_person_on_the_same_joints() {
    let mut app = app(true);
    let who = person(&mut app, Human::default());
    let joints = body(&app, who).joints().to_vec();
    let old: Vec<Entity> = body(&app, who).meshes().collect();
    let bindposes = app.world().get::<SkinnedMesh>(old[0]).unwrap().inverse_bindposes.id();
    let head = joints[usize::from(sample::made_up().joint("head").unwrap())];
    app.update();
    let before = height(&app, head);
    for step in 1..=20_u8 {
        app.world_mut().get_mut::<Human>(who).unwrap().shape = weights(&[("legs", f32::from(step) / 20.0)]);
        app.update();
        assert!(body(&app, who).meshes().count() == 2, "a person is always shown");
    }
    let last = weights(&[("legs", 1.0)]);
    shown(&mut app, who, &last);
    wait(&mut app);
    assert_eq!(body(&app, who).shape(), Some(&last));
    assert_eq!(body(&app, who).joints(), joints);
    assert!((height(&app, head) - before - 0.4).abs() < 1e-4, "the joints moved with the thighs");
    assert_eq!(skins(&mut app), 2, "the old meshes are gone");
    let new: Vec<Entity> = body(&app, who).meshes().collect();
    let skin = app.world().get::<SkinnedMesh>(new[0]).unwrap();
    assert_ne!(skin.inverse_bindposes.id(), bindposes, "a skin with other binds needs an asset of its own");
    assert_eq!(skin.joints, joints);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 2, "nothing is kept of the people between");
    // Nothing more is built for a person who stays.
    let made = app.world().resource::<HumanStats>().made;
    assert!((2..=21).contains(&made));
    wait(&mut app);
    assert_eq!(app.world().resource::<HumanStats>().made, made);
}

#[test]
fn an_expression_changes_weights_and_builds_nothing() {
    let mut app = app(true);
    let who = person(&mut app, Human { expressions: weights(&[("mouth_open", 0.25)]), ..Human::default() });
    let before = morphs(&mut app);
    assert_eq!(before.iter().map(|(_, w)| w.as_slice()).collect::<Vec<_>>(), [&[0.25]]);
    let made = app.world().resource::<HumanStats>().made;
    app.world_mut().get_mut::<Human>(who).unwrap().expressions = weights(&[("mouth_open", 0.75), ("no such face", 1.0)]);
    app.update();
    let mut expected = before.clone();
    expected[0].1 = vec![0.75];
    assert_eq!(morphs(&mut app), expected, "the same mesh");
    wait(&mut app);
    assert_eq!(app.world().resource::<HumanStats>().made, made);
    // A new person keeps its face.
    let shape = weights(&[("face_000", 1.0)]);
    app.world_mut().get_mut::<Human>(who).unwrap().shape = shape.clone();
    shown(&mut app, who, &shape);
    assert_eq!(morphs(&mut app)[0].1, [0.75]);
}

#[test]
fn switched_off_nothing_is_made_and_what_was_there_goes() {
    let mut app = app(false);
    let who = app.world_mut().spawn(Human::default()).id();
    wait(&mut app);
    assert_eq!(app.world().resource::<HumanStats>().made, 0);
    assert!(body(&app, who).root().is_none() && skins(&mut app) == 0);
    switch(&mut app, true);
    shown(&mut app, who, &HumanShape::default());
    assert_eq!(skins(&mut app), 2);
    switch(&mut app, false);
    wait(&mut app);
    assert!(body(&app, who).root().is_none() && skins(&mut app) == 0);
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    switch(&mut app, true);
    shown(&mut app, who, &HumanShape::default());
    assert_eq!(skins(&mut app), 2);
}

#[test]
fn a_person_that_goes_takes_everything_along() {
    let mut app = app(true);
    let named = |app: &mut App| app.world_mut().query::<&Name>().iter(app.world()).count();
    let before = named(&mut app);
    let (gone, plain) = (person(&mut app, Human::default()), person(&mut app, Human::default()));
    // One leaves while the next figure is on its way.
    for who in [gone, plain] {
        app.world_mut().get_mut::<Human>(who).unwrap().shape = weights(&[("legs", 1.0)]);
    }
    app.update();
    app.world_mut().entity_mut(gone).despawn();
    app.world_mut().entity_mut(plain).remove::<Human>();
    wait(&mut app);
    assert!(app.world().get::<HumanBody>(plain).is_none());
    assert_eq!((named(&mut app), skins(&mut app)), (before, 0));
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    assert!(app.world().resource::<Assets<SkinnedMeshInverseBindposes>>().is_empty());
}

#[test]
fn a_model_that_is_missing_shows_the_made_up_one_and_a_new_library_makes_people_anew() {
    let mut app = app(true);
    let who = person(&mut app, Human { model: "tall".to_owned(), ..Human::default() });
    assert_eq!(body(&app, who).model().unwrap().name, MADE_UP);
    let joints = body(&app, who).joints().to_vec();

    // The cooked file appears in a folder the host names.
    let folder = std::env::temp_dir().join(format!("sf_human_bevy_{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut model = sample::made_up();
    model.name = "tall".to_owned();
    model.positions = evaluate(&model, &weights(&[("legs", 1.0)])).positions;
    let all: Vec<_> = (0..).zip(&model.positions).map(|(i, _)| (i, [0.0, 0.1, 0.0])).collect();
    model.add_shape(Shape { name: "hover".to_owned(), kind: ShapeKind::Expression, vertices: Deltas::sparse(all), joints: Deltas::default() }).unwrap();
    std::fs::write(folder.join("tall.sfhuman"), model.to_bytes().unwrap()).unwrap();
    app.world_mut().resource_mut::<HumanLibrary>().set_folder(&folder);
    let model_is = |app: &mut App, name: &str| {
        for _ in 0..1000 {
            app.update();
            if body(app, who).model().is_some_and(|m| m.name == name) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("{name} is not shown");
    };
    model_is(&mut app, "tall");
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(body(&app, who).joints(), joints, "the same joints by name and parent");
    assert_eq!(body(&app, who).live().collect::<Vec<_>>(), ["mouth_open"]);

    // Another file of looks: another expression is live, on the whole body.
    let look = HumanLook { live: vec!["hover".to_owned()], ..HumanLook::default() };
    app.world_mut().resource_mut::<HumanLibrary>().set_look(look);
    for _ in 0..1000 {
        app.update();
        if body(&app, who).live().eq(["hover"]) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(body(&app, who).live().collect::<Vec<_>>(), ["hover"]);
    assert_eq!(skins(&mut app), 1);

    // A model with other joints gets joints of its own.
    let mut other = sample::made_up();
    other.name = "other".to_owned();
    other.joints[5].name = "skull".to_owned();
    app.world_mut().resource_mut::<HumanLibrary>().insert(other).unwrap();
    app.world_mut().get_mut::<Human>(who).unwrap().model = "other".to_owned();
    model_is(&mut app, "other");
    app.update();
    assert!(joints.iter().all(|j| app.world().get_entity(*j).is_err()));
    assert_eq!(body(&app, who).joints().len(), joints.len());
}

#[test]
fn a_name_never_leaves_the_folder() {
    let mut library = HumanLibrary::new(HumanLook::default());
    library.set_folder(std::env::temp_dir());
    for name in ["", "..", "../x", "/etc/x", "a/b", "a\\b", "nobody there"] {
        let ready = library.model(name);
        assert_eq!(ready.model.name, MADE_UP);
        assert!(ready.told.is_some(), "{name:?}");
    }
    assert!(library.model(MADE_UP).told.is_none());
}

/// Bevy gives children no layers: without this a person in a world with a layer of its own shows in every world, and no lamp lights it.
#[test]
fn every_mesh_is_on_the_layers_of_the_person() {
    let mut app = app(true);
    let who = app.world_mut().spawn((Human::default(), RenderLayers::layer(3))).id();
    shown(&mut app, who, &HumanShape::default());
    let on = |app: &App| -> Vec<Option<RenderLayers>> { body(app, who).meshes().map(|m| app.world().get::<RenderLayers>(m).cloned()).collect() };
    assert_eq!(on(&app), vec![Some(RenderLayers::layer(3)); 2]);
    let shape = weights(&[("legs", 1.0)]);
    app.world_mut().get_mut::<Human>(who).unwrap().shape = shape.clone();
    shown(&mut app, who, &shape);
    assert_eq!(on(&app), vec![Some(RenderLayers::layer(3)); 2], "after a change of shape too");
    app.world_mut().entity_mut(who).insert(RenderLayers::from_layers(&[0, 5]));
    app.update();
    assert_eq!(on(&app), vec![Some(RenderLayers::from_layers(&[0, 5])); 2]);
    app.world_mut().entity_mut(who).remove::<RenderLayers>();
    app.update();
    assert_eq!(on(&app), vec![None; 2]);
}

#[test]
fn a_person_puts_clothes_on_and_takes_them_off() {
    let mut app = app(true);
    let who = person(&mut app, Human { worn: vec!["shirt".to_owned(), "no such hat".to_owned()], ..Human::default() });
    let naked = 2;
    assert_eq!(body(&app, who).meshes().count(), naked + 1, "the shirt; what is not there is left out");
    let shape = weights(&[("body_000", 2.0)]);
    let mut human = app.world_mut().get_mut::<Human>(who).unwrap();
    human.worn = vec!["shirt".to_owned(), "cuirass".to_owned(), "trousers".to_owned()];
    human.shape = shape.clone();
    shown(&mut app, who, &shape);
    assert_eq!(body(&app, who).meshes().count(), naked + 3);
    let shape = weights(&[("legs", 1.0)]);
    let mut human = app.world_mut().get_mut::<Human>(who).unwrap();
    human.worn.clear();
    human.shape = shape.clone();
    shown(&mut app, who, &shape);
    assert_eq!(body(&app, who).meshes().count(), naked);
}

/// The game's own mapping makes the material of a picture; the garment's roughness and the skin's material stay the look's.
#[test]
fn a_garments_picture_goes_through_the_hosts_materials() {
    let mut app = app(true);
    app.insert_resource(HumanMaterials(std::sync::Arc::new(|m, _| {
        assert_eq!(m.base_color_texture.as_deref(), Some("cloth/quux.dds"));
        StandardMaterial { metallic: 0.75, ..default() }
    })));
    let mut library = app.world_mut().resource_mut::<HumanLibrary>();
    let mut shirt = library.wardrobe().garment(&library.model(MADE_UP).model, "shirt").unwrap().unwrap();
    shirt.paints.push(Paint { picture: "cloth/quux.dds".to_owned(), ..Paint::default() });
    shirt.painted = vec![Some(0); shirt.triangles.len()];
    let roughness = shirt.look.roughness;
    library.insert_garment(shirt);
    let who = person(&mut app, Human { worn: vec!["shirt".to_owned()], ..Human::default() });
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    let of = body(&app, who).meshes().map(|m| materials.get(&app.world().get::<MeshMaterial3d<StandardMaterial>>(m).unwrap().0).unwrap());
    let mapped: Vec<_> = of.filter(|m| (m.metallic - 0.75).abs() < 1e-6).map(|m| m.perceptual_roughness).collect();
    assert_eq!(mapped, [roughness]);
}

/// Skin and hair say what they are, also after a change; a hidden surface is not there.
#[test]
fn a_surface_with_a_light_is_a_body_part_and_a_hidden_one_is_gone() {
    let mut app = app(true);
    let mut human = Human { worn: vec!["hair".to_owned(), "shirt".to_owned()], ..Human::default() };
    let who = person(&mut app, human.clone());
    let parts = |app: &App| {
        let mut names: Vec<_> = body(app, who).meshes().map(|m| app.world().get::<sf_skin_bevy::BodyPart>(m).map(|p| p.0.clone())).collect();
        names.sort();
        names.dedup();
        names
    };
    let some = |name: &str| Some(name.to_owned());
    assert_eq!(parts(&app), [None, some("hair"), some("skin")], "the shirt is cloth");
    human.shape = weights(&[("legs", 0.5)]);
    *app.world_mut().get_mut::<Human>(who).unwrap() = human.clone();
    shown(&mut app, who, &human.shape);
    assert_eq!(parts(&app), [None, some("hair"), some("skin")]);

    let mut look = HumanLook::framework().unwrap();
    look.surfaces.iter_mut().find(|(n, _)| n == "skin").unwrap().1.hidden = true;
    app.world_mut().resource_mut::<HumanLibrary>().set_look(look);
    for _ in 0..1000 {
        app.update();
        if parts(&app) == [None, some("hair")] {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("{:?}", parts(&app));
}

/// The stage's copies, each with what it is a copy of.
fn copies(app: &mut App) -> Vec<(Entity, Entity)> {
    app.world_mut().query_filtered::<(Entity, &ViewCopy), With<StageCopy>>().iter(app.world()).map(|(e, c)| (e, c.source)).collect()
}

/// Every mesh has one copy on the stage's layers, also in the very frame a new figure takes the old one's place, and none after it
/// left the stage or was switched off. The person's own meshes stay on the layers they had.
#[test]
fn a_person_on_stage_has_a_copy_of_every_mesh_in_every_frame() {
    let mut app = app(true);
    app.add_plugins(SfCharacterPlugin);
    let who = person(&mut app, Human::default());
    app.world_mut().entity_mut(who).insert(RenderLayers::none());
    wait(&mut app);
    assert_eq!(copies(&mut app), [], "nothing without a stage");

    app.world_mut().entity_mut(who).insert(OnStage(stage_layers()));
    app.update();
    let whole = |app: &mut App| {
        let meshes: BTreeSet<Entity> = body(app, who).meshes().collect();
        let copies = copies(app);
        assert_eq!((copies.len(), copies.iter().map(|c| c.1).collect()), (meshes.len(), meshes.clone()));
        let w = app.world();
        for (copy, of) in copies {
            assert_eq!(w.get::<RenderLayers>(copy), Some(&stage_layers()));
            assert_eq!(w.get::<RenderLayers>(of), Some(&RenderLayers::none()));
            assert_eq!(w.get::<Visibility>(copy), Some(&Visibility::Visible));
            assert_eq!(w.get::<Mesh3d>(copy), w.get::<Mesh3d>(of));
            assert_eq!(w.get::<SkinnedMesh>(copy).map(|s| &s.inverse_bindposes), w.get::<SkinnedMesh>(of).map(|s| &s.inverse_bindposes));
        }
        meshes
    };
    let first = whole(&mut app);
    let tall = weights(&[("legs", 1.0)]);
    app.world_mut().get_mut::<Human>(who).unwrap().shape = tall.clone();
    for _ in 0..1000 {
        app.update();
        whole(&mut app);
        if body(&app, who).shape() == Some(&tall) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(whole(&mut app).is_disjoint(&first), "the new figure's");

    app.world_mut().entity_mut(who).remove::<OnStage>();
    app.update();
    assert_eq!((copies(&mut app), body(&app, who).meshes().count()), (Vec::new(), first.len()));
    app.world_mut().entity_mut(who).insert(OnStage(stage_layers()));
    app.update();
    whole(&mut app);
    switch(&mut app, false);
    assert_eq!((copies(&mut app), skins(&mut app)), (Vec::new(), 0));
}

fn folk(app: &mut App, tone: [f32; 3]) {
    let mut library = app.world_mut().resource_mut::<HumanLibrary>();
    let skin = SkinTones { tone, spread: 0.2, regions: [("face".to_owned(), [1.0; 3]), ("hand".to_owned(), [0.5; 3])].into() };
    let race = Race { shape: [("legs".to_owned(), 0.5)].into(), spread: [("legs".to_owned(), 0.3)].into(), skin: Some(skin) };
    let races = Races { all: [("reed folk.slim".to_owned(), race)].into(), ..Races::clone(library.races()) };
    library.set_races(races);
}

fn member(person: u64) -> RaceMember {
    RaceMember { race: "reed folk.slim".to_owned(), person }
}

/// Waits for that member, then: how high the head is, the skin's colour, and whether its meshes have colours of their own.
fn seen(app: &mut App, who: Entity, wanted: Option<&RaceMember>) -> (f32, Color, bool) {
    wait(app);
    let b = body(app, who);
    assert_eq!(b.member(), wanted);
    let (head, mesh) = (b.joints()[b.model().unwrap().joint("head").unwrap() as usize], b.meshes().next().unwrap());
    let colored = b.meshes().all(|m| app.world().resource::<Assets<Mesh>>().get(&app.world().get::<Mesh3d>(m).unwrap().0).unwrap().contains_attribute(Mesh::ATTRIBUTE_COLOR));
    let material = &app.world().get::<MeshMaterial3d<StandardMaterial>>(mesh).unwrap().0;
    (height(app, head), app.world().resource::<Assets<StandardMaterial>>().get(material).unwrap().base_color, colored)
}

#[test]
fn a_member_of_a_people_has_its_build_and_skin_and_the_same_number_is_the_same_person() {
    let mut app = app(true);
    folk(&mut app, [0.3, 0.2, 0.1]);
    let plain = person(&mut app, Human::default());
    let first = person(&mut app, Human { member: Some(member(1)), ..Human::default() });
    let again = person(&mut app, Human { member: Some(member(1)), ..Human::default() });
    let other = person(&mut app, Human { member: Some(member(2)), ..Human::default() });
    let (low, grey, bare) = seen(&mut app, plain, None);
    let (tall, tone, colored) = seen(&mut app, first, Some(&member(1)));
    assert!(!bare && colored && tone != grey);
    assert!((tall - low).abs() > 1e-3, "its own legs");
    assert_eq!(seen(&mut app, again, Some(&member(1))), (tall, tone, true));
    let (_, second, _) = seen(&mut app, other, Some(&member(2)));
    assert_ne!(second, tone);
    // On top of who they are.
    app.world_mut().get_mut::<Human>(first).unwrap().shape = weights(&[("legs", 1.0)]);
    let higher = seen(&mut app, first, Some(&member(1))).0;
    assert!((higher - tall - 0.4).abs() < 1e-3, "{tall} to {higher}");
    // The people was read anew.
    folk(&mut app, [0.1, 0.2, 0.3]);
    assert_ne!(seen(&mut app, first, Some(&member(1))).1, tone);
    // Back to nobody's: the shared colour, no colours in the mesh.
    app.world_mut().get_mut::<Human>(first).unwrap().member = None;
    let (_, color, colored) = seen(&mut app, first, None);
    assert!(color == grey && !colored);
}

#[test]
fn colours_of_people_who_are_gone_do_not_pile_up_and_a_people_nobody_knows_is_the_model() {
    let mut app = app(true);
    folk(&mut app, [0.3, 0.2, 0.1]);
    let who = person(&mut app, Human { member: Some(member(0)), ..Human::default() });
    for n in 1..12 {
        app.world_mut().get_mut::<Human>(who).unwrap().member = Some(member(n));
        seen(&mut app, who, Some(&member(n)));
    }
    let count = app.world().resource::<Assets<StandardMaterial>>().len();
    assert!(count <= 3, "{count} materials for one person");
    let lost = Some(RaceMember { race: "nobody".to_owned(), person: 1 });
    app.world_mut().get_mut::<Human>(who).unwrap().member.clone_from(&lost);
    assert!(!seen(&mut app, who, lost.as_ref()).2);
}
