//! Fitted sliders beside a model: on it when they are its own, limited, and never those of another body.

use std::collections::BTreeMap;
use std::path::Path;

use sf_human::fit::{GarmentFile, Paint};
use sf_human::measures::{Axis, Book, Measure, Population, Reading, Slider, Sliders, Unit, fit};
use sf_human::{Handle, HumanModel, HumanShape, Pull, evaluate, sample};

use crate::library::ReadyModel;
use crate::make::{Made, Wish, make};
use crate::{HumanLibrary, MADE_UP};

/// One slider, `quux_tall`, whose page ends at 2.
fn book() -> Book {
    let height = Measure { of: vec![Reading::Extent(Axis::Up)], unit: Unit::Metre, average: (1.5, 1.9) };
    let tall = Slider { page: "body".to_owned(), changes: BTreeMap::from([("height".to_owned(), 1.0)]), holds: Vec::new(), uses: vec!["skel_*".to_owned()], range: (-3.0, 3.0) };
    Book {
        measures: BTreeMap::from([("height".to_owned(), height)]),
        sliders: BTreeMap::from([("quux_tall".to_owned(), tall)]),
        population: Population { numbers: vec!["skel_*".to_owned()], bodies: 60, farthest: 2.0 },
        ..Book::default()
    }
}

/// `quux.sfhuman` in the folder, and a library that reads there.
fn folder(at: &Path, model: &HumanModel, sliders: Option<&str>) -> HumanLibrary {
    std::fs::write(at.join("quux.sfhuman"), model.to_bytes().unwrap()).unwrap();
    if let Some(text) = sliders {
        std::fs::write(at.join("quux.sliders.ron"), text).unwrap();
    }
    let mut library = HumanLibrary::default();
    library.set_folder(at);
    library
}

fn model() -> HumanModel {
    HumanModel { name: "quux".to_owned(), ..sample::made_up() }
}

fn has(model: &HumanModel) -> bool {
    model.mixes.iter().any(|m| m.name == "quux_tall")
}

fn made(library: &HumanLibrary, tall: f32) -> Made {
    let shape = HumanShape(vec![("quux_tall".to_owned(), tall)]);
    make(library, Wish { model: "quux".to_owned(), shape, worn: Vec::new(), member: None, head: None, on: None, version: 0 }).unwrap()
}

#[test]
fn the_sliders_beside_a_model_shape_its_people_up_to_their_limit() {
    let (tmp, model) = (tempfile::tempdir().unwrap(), model());
    let sliders = fit(&model, &book());
    assert_eq!(sliders.sliders.len(), 1, "{:?}", sliders.left_out);
    let library = folder(tmp.path(), &model, Some(&sliders.to_text().unwrap()));
    let ReadyModel { model: ready, told, .. } = library.model("quux");
    assert_eq!((has(&ready), told), (true, None));

    // Hips in the place of a person's height: the first joint stands on the longer legs.
    let hips = |tall: f32| {
        let made = made(&library, tall);
        assert!(made.told.is_empty(), "{:?}", made.told);
        made.joints[0].y
    };
    let (plain, one, two, three) = (hips(0.0), hips(1.0), hips(2.0), hips(3.0));
    assert!(one > plain + 0.01 && two > one + 0.01, "{plain} {one} {two}");
    assert!((three - two).abs() < 1e-3, "no farther than people are: {two} {three}");
    // Without the limit it would have gone on.
    let free = evaluate(&ready, &HumanShape(vec![("quux_tall".to_owned(), 3.0)])).joints[0][1];
    assert!(free > three + 0.01, "{three} {free}");
}

#[test]
fn the_sliders_of_another_body_and_a_broken_file_are_refused_and_told() {
    let (tmp, model) = (tempfile::tempdir().unwrap(), model());
    let text = fit(&model, &book()).to_text().unwrap();
    // The same names, and other shapes under them.
    let mut other = model.clone();
    let turned = other.shapes.iter().position(|s| s.name == "body_000").unwrap();
    other.shapes[turned].vertices = other.shapes[0].vertices.clone();
    let cases = [(&other, text.as_str(), "another body"), (&model, "(sliders: [", "quux.sliders.ron")];
    for (model, text, why) in cases {
        let library = folder(tmp.path(), model, Some(text));
        let ready = library.model("quux");
        assert_eq!((ready.model.name.as_str(), has(&ready.model), ready.sliders), ("quux", false, None));
        assert!(ready.told.is_some_and(|t| t.contains(why)), "{why}");
        let made = made(&library, 1.0);
        assert!(made.told.iter().any(|t| t.contains(why)) && !made.parts.is_empty(), "the person is shown: {:?}", made.told);
    }
}

#[test]
fn a_model_without_the_file_is_whole_and_a_missing_one_is_the_made_up_one() {
    let tmp = tempfile::tempdir().unwrap();
    let library = folder(tmp.path(), &model(), None);
    let ready = library.model("quux");
    assert_eq!((ready.model.name.as_str(), ready.sliders, ready.told), ("quux", None, None));
    let missing = library.model("zorp");
    assert_eq!(missing.model.shapes, library.model(MADE_UP).model.shapes);
    assert!(missing.told.is_some_and(|t| t.contains("zorp")));
}

/// Models that were read before the game's records came get them too; one a model has no place for is told, and the model is whole.
#[test]
fn a_game_pulls_a_feature_out_of_every_model() {
    let tmp = tempfile::tempdir().unwrap();
    let mut library = folder(tmp.path(), &model(), None);
    assert!(library.model("quux").model.shape("zz_horn").is_none());
    let pull = |group: &str| Pull { within: vec![group.to_owned()], handles: vec![Handle { on: Vec::new(), pick: [0.0, 1.0, 0.0], by: [0.0, 0.1, 0.0], reach: 0.05 }], both_sides: true };
    let mut races = sf_human::races::Races::clone(library.races());
    races.pulls.insert("zz_horn".to_owned(), pull("head"));
    races.pulls.insert("zz_fin".to_owned(), pull("back fin"));
    library.set_races(races);
    let ready = library.model("quux");
    assert_eq!(ready.model.name, "quux");
    assert!(ready.told.is_some_and(|t| t.contains("zz_fin") && !t.contains("zz_horn")));
    let high = |n: f32| evaluate(&ready.model, &HumanShape(vec![("zz_horn".to_owned(), n)])).positions.iter().fold(0.0_f32, |h, p| h.max(p[1]));
    assert!((high(1.0) - high(0.0) - 0.1).abs() < 1e-3);
}

/// A file from before it knew its body: taken, there is nothing to tell it by.
#[test]
fn an_older_sliders_file_is_still_read() {
    let (tmp, model) = (tempfile::tempdir().unwrap(), model());
    let text = fit(&model, &book()).to_text().unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("body: \"")).collect();
    assert_eq!(lines.len() + 1, text.lines().count());
    let old = lines.join("\n");
    assert_eq!(Sliders::from_text(&old).unwrap().fits(&model), None);
    assert!(has(&folder(tmp.path(), &model, Some(&old)).model("quux").model));
}

/// A file of the folder is worn before the wardrobe's garment of that name, with its picture; one of another body and a broken one are told.
#[test]
fn a_garment_beside_its_model_is_worn_with_its_picture() {
    let (tmp, model) = (tempfile::tempdir().unwrap(), model());
    let library = folder(tmp.path(), &model, None);
    let ready = library.model("quux").model;
    let mut shirt = library.wardrobe().garment(&ready, "shirt").unwrap().unwrap();
    shirt.paints.push(Paint { picture: "cloth/quux.dds".to_owned(), ..Paint::default() });
    shirt.painted = vec![Some(0); shirt.triangles.len()];
    let put = |bytes: &[u8]| {
        std::fs::create_dir_all(tmp.path().join("quux")).unwrap();
        std::fs::write(tmp.path().join("quux").join("shirt.sfgarment"), bytes).unwrap();
        let mut library = library.clone();
        library.set_folder(tmp.path());
        make(&library, Wish { model: "quux".to_owned(), shape: HumanShape::default(), worn: vec!["shirt".to_owned(), "../shirt".to_owned()], member: None, head: None, on: None, version: 0 }).unwrap()
    };
    let picture = |made: &Made| made.parts.iter().filter(|p| p.surface == "shirt").map(|p| p.painted.as_ref().and_then(|(_, m)| m.base_color_texture.clone())).collect::<Vec<_>>();

    let good = put(&GarmentFile::new(&ready, shirt.clone()).to_bytes().unwrap());
    assert_eq!(picture(&good), [Some("cloth/quux.dds".to_owned())]);
    assert!(good.told.len() == 1 && good.told[0].contains("../shirt"), "a name never leaves the folder: {:?}", good.told);
    let mut other = HumanModel::clone(&ready);
    other.positions[0][0] += 0.01;
    for (bytes, why) in [(GarmentFile::new(&other, shirt).to_bytes().unwrap(), "another body"), (b"nothing".to_vec(), "no garment file")] {
        let made = put(&bytes);
        assert!(made.told.iter().any(|t| t.contains(why)), "{:?}", made.told);
        assert!(picture(&made).is_empty() && !made.parts.is_empty(), "the person is shown without it");
    }
}

/// A face file beside the models gives its numbers, none past its own farthest; a name never leaves the folder.
#[test]
fn a_found_face_is_read_by_the_name_of_its_head() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("faces")).unwrap();
    let text = r#"(source: "x", numbers: [("face_000", 1.5), ("face_001", -9.0)], colours: {}, size: 1.0, sure: 0.5, error: (0.0, 0.0), fits: true, farthest: 2.0, notes: [])"#;
    std::fs::write(tmp.path().join("faces/zz old head.face.ron"), text).unwrap();
    let library = folder(tmp.path(), &model(), None);
    assert_eq!(library.face("zz old head").unwrap().shown().0, [("face_000".to_owned(), 1.5), ("face_001".to_owned(), -2.0)]);
    assert!(library.face("nobody").is_err() && library.face("../quux").is_err() && HumanLibrary::default().face("zz old head").is_err());
}

/// Its colour and marks are on the person, its numbers in the shape; one that is not there is told, and the person is shown.
#[test]
fn a_person_wears_the_skin_and_the_marks_of_its_head() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("faces")).unwrap();
    let model = model();
    let marked = model.surfaces.iter().find(|s| s.name == "skin").map(|s| model.corners[s.triangles[0][0] as usize].vertex).unwrap();
    let text = format!(
        r#"(source: "x", numbers: [("legs", 1.0)], colours: {{"skin": (0.4, 0.3, 0.2)}}, marks: Some((vertices: {}, at: [({marked}, (64, 64, 64))])), size: 1.0, sure: 0.5, error: (0.0, 0.0), fits: true, notes: [])"#,
        model.positions.len()
    );
    std::fs::write(tmp.path().join("faces/zz.face.ron"), text).unwrap();
    let library = folder(tmp.path(), &model, None);
    let with = |head: Option<&str>, own: &[(&str, f32)]| {
        let shape = HumanShape(own.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect());
        make(&library, Wish { model: "quux".to_owned(), shape, worn: Vec::new(), member: None, head: head.map(str::to_owned), on: None, version: 0 }).unwrap()
    };
    let (plain, worn, own, lost) = (with(None, &[]), with(Some("zz"), &[]), with(Some("zz"), &[("legs", 0.0)]), with(Some("nobody"), &[]));
    let skin = |m: &Made| m.parts.iter().find(|p| p.surface == "skin").map(|p| (p.look.color, p.own, p.mesh.contains_attribute(bevy_mesh::Mesh::ATTRIBUTE_COLOR))).unwrap();
    assert!(worn.told.is_empty(), "{:?}", worn.told);
    let (color, is_own, marks) = skin(&worn);
    assert!(is_own && marks && color.iter().zip([0.4, 0.3, 0.2]).all(|(a, b)| (a - b).abs() < 1e-5), "{color:?}");
    assert!(!skin(&plain).1 && !skin(&plain).2);
    assert!((worn.joints[0].y - plain.joints[0].y).abs() > 1e-3, "the numbers of the face");
    assert_eq!(own.joints[0], plain.joints[0], "the person's own weight wins");
    assert!(lost.told.iter().any(|t| t.contains("nobody")) && skin(&lost) == skin(&plain));
}
