//! Broken files of the human (`sf_damage`): the cooked model and every text a mod can put in its place, read and then used as the game
//! uses them.

use std::sync::Arc;

use sf_damage::Broken;
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::faces::{Marks, register_face_kinds};
use crate::fit::{GarmentFile, Paint, Wardrobe, Worn, bind, wear};
use crate::measures::{Book, HUMAN_RECORDS, Ruler, Shaping, Sliders, Start, fit, register_kinds};
use crate::races::{RACE_RECORDS, Race, register_race_kinds};
use crate::rig_tests::game;
use crate::{EvaluatedHuman, HumanLook, HumanModel, HumanShape, JointMap, Mix, Parts, Twist, TwistRig, evaluate, figure_wearing, rig, sample};

/// Everything a model file can hold.
fn model() -> HumanModel {
    let mut m = sample::made_up();
    m.mirror = (0..u32::try_from(m.positions.len()).unwrap()).collect();
    m.mixes.push(Mix { name: "both".to_owned(), parts: m.shapes.iter().take(2).map(|s| (s.name.clone(), 0.5)).collect() });
    let twist = |name: &str, driver| Twist { name: name.to_owned(), follows: 1, driver, share: 0.5 };
    let skin = m.skin.iter().map(|s| sf_model::SkinVertex { joints: [0; 4], ..*s }).collect();
    m.twists = Some(TwistRig { joints: vec![twist("a", None), twist("b", Some(2))], skin });
    m
}

/// A framework file without its comments: damage there would say nothing.
fn framework(path: &str) -> String {
    let text = sf_base::FRAMEWORK.read(path).unwrap();
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

fn text(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|e| e.to_string())
}

fn whole(person: &EvaluatedHuman) {
    let places = person.positions.iter().chain(&person.normals).chain(&person.joints);
    assert!(places.flatten().all(|c| c.is_finite()), "a person with places that are no numbers");
}

/// Every shape and mix at once, drawn and on a game's skeleton.
fn use_model(m: &HumanModel) {
    let all = HumanShape(m.shapes.iter().map(|s| &s.name).chain(m.mixes.iter().map(|x| &x.name)).map(|n| (n.clone(), 1.0)).collect());
    for shape in [HumanShape::default(), all] {
        let person = evaluate(m, &shape);
        whole(&person);
        let _ = person.local_joints(m);
        let _ = figure_wearing(m, &person, &HumanLook::framework().unwrap(), &Worn::default());
        let (skeleton, map) = game();
        let _ = rig(m, &person, &JointMap::framework().unwrap(), &skeleton, &map);
    }
}

fn a_model(bytes: &[u8]) -> Result<(), String> {
    let mut m = HumanModel::from_bytes(bytes).map_err(|e| e.to_string())?;
    m.add_parts(&Parts::framework().unwrap());
    m.check().unwrap();
    use_model(&m);
    Ok(())
}

fn a_look(bytes: &[u8]) -> Result<(), String> {
    HumanLook::parse(text(bytes)?).map(drop).map_err(|e| e.to_string())
}

fn some_parts(bytes: &[u8]) -> Result<(), String> {
    let parts = Parts::parse(text(bytes)?).map_err(|e| e.to_string())?;
    let mut m = sample::made_up();
    m.groups.truncate(1);
    m.add_parts(&parts);
    m.check().map_err(|e| e.to_string())
}

fn some_joints(bytes: &[u8]) -> Result<(), String> {
    let joints = JointMap::parse(text(bytes)?).map_err(|e| e.to_string())?;
    let (near, far) = joints.hands_together;
    assert!(near.is_finite() && far.is_finite());
    let (m, (skeleton, map)) = (sample::made_up(), game());
    rig(&m, &evaluate(&m, &HumanShape::default()), &joints, &skeleton, &map).map(drop).map_err(|e| e.to_string())
}

/// Two garments of the file over each other on a changed person.
fn a_wardrobe(bytes: &[u8]) -> Result<(), String> {
    let wardrobe = Wardrobe::parse(text(bytes)?).map_err(|e| e.to_string())?;
    let mut m = sample::made_up();
    m.add_parts(&Parts::framework().unwrap());
    let person = evaluate(&m, &HumanShape(m.shapes.iter().take(1).map(|s| (s.name.clone(), 1.0)).collect()));
    let mut on = Vec::new();
    for row in wardrobe.garments.iter().take(2) {
        assert!(row.look.color.iter().chain([&row.look.roughness]).all(|c| (0.0..=1.0).contains(c)));
        let garment = wardrobe.garment(&m, &row.name).ok_or("made for another model")?.map_err(|e| e.to_string())?;
        on.push(Arc::new(bind(&m, &Arc::new(garment), &wardrobe.fit).map_err(|e| e.to_string())?));
    }
    let worn = wear(&m, &person, &on, &wardrobe.fit).map_err(|e| e.to_string())?;
    assert!(worn.garments.iter().flat_map(|g| g.positions.iter().chain(&g.normals)).flatten().all(|c| c.is_finite()), "clothes with places that are no numbers");
    figure_wearing(&m, &person, &HumanLook::framework().unwrap(), &worn).map(drop).map_err(|e| e.to_string())
}

/// A garment with a picture, a plate and all else a file can hold.
fn garment() -> GarmentFile {
    let mut m = sample::made_up();
    m.add_parts(&Parts::framework().unwrap());
    let mut g = Wardrobe::framework().unwrap().garment(&m, "cuirass").unwrap().unwrap();
    g.paints.push(Paint { picture: "cloth/quux.dds".to_owned(), ..Paint::default() });
    g.painted = (0..g.triangles.len()).map(|i| (i % 2 == 0).then_some(0)).collect();
    GarmentFile::new(&m, g)
}

fn a_garment(bytes: &[u8]) -> Result<(), String> {
    let file = GarmentFile::from_bytes(bytes).map_err(|e| e.to_string())?;
    let mut m = sample::made_up();
    m.add_parts(&Parts::framework().unwrap());
    let fit = Wardrobe::framework().unwrap().fit;
    let person = evaluate(&m, &HumanShape::default());
    let bound = Arc::new(bind(&m, &Arc::new(file.garment), &fit).map_err(|e| e.to_string())?);
    let worn = wear(&m, &person, &[bound], &fit).map_err(|e| e.to_string())?;
    assert!(worn.garments.iter().flat_map(|g| g.positions.iter().chain(&g.normals)).flatten().all(|c| c.is_finite()), "clothes with places that are no numbers");
    figure_wearing(&m, &person, &HumanLook::framework().unwrap(), &worn).map(drop).map_err(|e| e.to_string())
}

fn db() -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    register_face_kinds(&mut db).unwrap();
    register_race_kinds(&mut db).unwrap();
    db
}

/// The first line that is refused; the rest of the file is used all the same.
fn records(bytes: &[u8]) -> Result<(), String> {
    let mut db = db();
    let source = db.add_source("test", &[]);
    let done = apply_record_file(&mut db, source, text(bytes)?, RecordFormat::Ron).map_err(|e| e.to_string())?;
    let (m, book) = (crate::measures::tests::model(), Book::from_records(&db));
    let person = evaluate(&m, &HumanShape::default());
    let _ = Ruler::new(&m, &book).read(&person.positions, &person.joints);
    for id in book.presets.keys() {
        let mut shaping = Shaping::new(Start::Preset(id.clone()), book.sliders.values().map(|s| s.page.clone()).collect(), 0.5);
        shaping.liken(book.presets.keys().next_back().cloned());
        for slider in book.sliders.keys() {
            shaping.slide(&book, slider, 9.0);
        }
        whole(&evaluate(&m, &shaping.shape(&book)));
    }
    for (_, race) in db.iter::<Race>() {
        whole(&evaluate(&m, &race.person(7, &Sliders::default())));
        assert!(race.skin.iter().all(|s| s.person(7).iter().all(|c| c.is_finite())));
    }
    match done.errors.first() {
        Some(e) => Err(e.to_string()),
        None => Ok(()),
    }
}

/// As `sf_human_bevy` takes them: added to the model, then a person limited by them.
fn some_sliders(bytes: &[u8]) -> Result<(), String> {
    let sliders = Sliders::from_text(text(bytes)?).map_err(|e| e.to_string())?;
    let mut m = crate::measures::tests::model();
    sliders.add_to(&mut m).map_err(|e| e.to_string())?;
    let all = HumanShape(sliders.sliders.iter().map(|s| (s.name.clone(), 1.0)).collect());
    whole(&evaluate(&m, &sliders.limit(&all)));
    Ok(())
}

#[test]
fn a_wardrobe_asks_for_so_many_rounds_at_most() {
    let read = |lifts: &str| Wardrobe::parse(&framework(Wardrobe::PATH).replace("lifts: 20", lifts)).map(drop).map_err(|e| e.to_string());
    read("lifts: 256").unwrap();
    assert!(read("lifts: 4294967295").unwrap_err().contains("256 at most"));
}

#[test]
fn a_model_with_a_share_or_a_corner_that_is_no_number_is_refused() {
    let mut m = model();
    m.corners[0].uv[1] = f32::NAN;
    assert!(m.check().unwrap_err().to_string().contains("corner"));
    let mut m = model();
    m.twists.as_mut().unwrap().joints[1].share = f32::INFINITY;
    assert!(m.check().unwrap_err().to_string().contains("share"));
}

fn some_marks(bytes: &[u8]) -> Result<(), String> {
    Marks::from_text(text(bytes)?).map(drop).map_err(|e| e.to_string())
}

const RACE: &str = r#"[define(kind: "sf.human.race", id: "hill.tall", value: (shape: {"z_1": 0.5}, spread: {"z_2": 0.3},
  skin: Some((tone: (0.4, 0.3, 0.2), spread: 0.2, regions: {"face": (1.0, 0.9, 0.9)}))))]"#;
const MARKS: &str = r#"[(point: "nose", place: At((0.0, 1.6, 0.1))), (point: "chin", place: View(view: "front", at: (12.0, 40.5)), sigma: Some(0.002))]"#;

fn sliders() -> String {
    let mut db = db();
    let source = db.add_source("test", &[]);
    apply_record_file(&mut db, source, &framework(HUMAN_RECORDS), RecordFormat::Ron).unwrap();
    fit(&crate::measures::tests::model(), &Book::from_records(&db)).to_text().unwrap()
}

fn broken(what: &'static str, cases: u64, seed: u64) -> Broken {
    Broken::new(what).seed(seed).cases(cases)
}

fn run_model(cases: u64, seed: u64) {
    broken("sf_human model", cases, seed).bytes(&model().to_bytes().unwrap(), a_model);
}

fn run_texts(times: u64, seed: u64) {
    broken("sf_human look", 600 * times, seed).text(&framework(HumanLook::PATH), a_look);
    broken("sf_human parts", 600 * times, seed).text(&framework(Parts::PATH), some_parts);
    broken("sf_human joints", 600 * times, seed).text(&framework(JointMap::PATH), some_joints);
    broken("sf_human marks", 300 * times, seed).text(MARKS, some_marks);
}

fn run_wardrobe(cases: u64, seed: u64) {
    broken("sf_human wardrobe", cases, seed).text(&framework(Wardrobe::PATH), a_wardrobe);
}

fn run_records(times: u64, seed: u64) {
    broken("sf_human records", 200 * times, seed).text(&framework(HUMAN_RECORDS), records);
    broken("sf_human races", 300 * times, seed).text(RACE, records);
    broken("sf_human race rule", 200 * times, seed).text(&framework(RACE_RECORDS), records);
    broken("sf_human sliders", 200 * times, seed).text(&sliders(), some_sliders);
}

#[test]
fn a_broken_model_is_an_error() {
    run_model(600, 1);
}

#[test]
fn a_broken_garment_is_an_error() {
    broken("sf_human garment", 150, 1).bytes(&garment().to_bytes().unwrap(), a_garment);
}

#[test]
fn a_broken_text_is_an_error() {
    run_texts(1, 1);
}

#[test]
fn a_broken_wardrobe_is_an_error() {
    run_wardrobe(150, 1);
}

#[test]
fn a_broken_record_is_an_error() {
    run_records(1, 1);
}

#[test]
#[ignore = "measurement: the long run over broken models, minutes"]
fn long_run_model() {
    run_model(20_000, 2);
}

#[test]
#[ignore = "measurement: the long run over broken texts, minutes"]
fn long_run_texts() {
    run_texts(20, 2);
}

#[test]
#[ignore = "measurement: the long run over broken wardrobes, minutes"]
fn long_run_wardrobe() {
    run_wardrobe(5000, 2);
}

#[test]
#[ignore = "measurement: the long run over broken records, minutes"]
fn long_run_records() {
    run_records(20, 2);
}
