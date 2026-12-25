use std::collections::BTreeMap;
use std::sync::Arc;

use sf_character::HumanoidBone;
use sf_model::SkinVertex;
use sf_records::{RecordDb, RecordFormat, apply_record_file, glob};

use super::{
    Built, OldBody, OldJoint, OldPart, Race, RaceFitter, RaceRow, RaceRule, RaceWish, SkinTones, apply_race_records, race_rule_of, page, read_tones, register_race_kinds,
    skin_factors, tint, tone_spread,
};
use crate::faces::Picture;
use crate::measures::tests::{book, model};
use crate::measures::{Book, Sliders, fit};
use crate::{HumanModel, HumanShape, JointMap, evaluate};

fn map() -> JointMap {
    ron::from_str(&sf_base::FRAMEWORK.read("framework/human/gnm_joints.ron").unwrap()).unwrap()
}

fn own_rule() -> RaceRule {
    let mut db = RecordDb::new();
    register_race_kinds(&mut db).unwrap();
    let source = db.add_source("framework", &[]);
    let done = apply_race_records(&mut db, source).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    race_rule_of(&db).unwrap()
}

/// The framework's rule with the made-up book's names.
fn rule() -> RaceRule {
    RaceRule {
        off: [("height", 0.01), ("shoulders", 0.01), ("waist", 0.01)].map(|(n, o)| (n.to_owned(), o)).into(),
        sliders: vec!["tall".to_owned(), "heavy".to_owned(), "broad".to_owned()],
        loose: 3.0,
        spread: [("tall".to_owned(), 0.5), ("heavy".to_owned(), 0.5)].into(),
        ..own_rule()
    }
}

struct Made {
    model: HumanModel,
    book: Book,
    sliders: Sliders,
}

fn made() -> Made {
    let (model, book) = (model(), book("[]"));
    let sliders = fit(&model, &book);
    Made { model, book, sliders }
}

/// A person of the made-up human as an older game has it: another mesh (each triangle cut in four, corners apart), a rigid part for each
/// limb on a joint without a name of its own, one joint of the spine missing. Left and right have a picture together.
fn old_of(made: &Made, weights: &[(&str, f32)], painted: impl Fn(&str) -> [u8; 3]) -> OldBody {
    let mut human = made.model.clone();
    made.sliders.add_to(&mut human).unwrap();
    let person = evaluate(&human, &HumanShape(weights.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect()));
    let map = map();
    let mut old = OldBody::default();
    let mut limb = Vec::new();
    for (joint, position) in human.joints.iter().zip(&person.joints) {
        let bone = map.bones.iter().find(|(n, _)| *n == joint.name).map(|(_, b)| *b);
        let parent = joint.parent.map(|p| limb[usize::from(p)]);
        if joint.name == "spine_2" {
            // Whoever hangs on it hangs on its parent.
            limb.push(parent.unwrap());
            continue;
        }
        let at = u16::try_from(old.joints.len()).unwrap();
        old.joints.push(OldJoint { parent, bone, position: *position });
        old.joints.push(OldJoint { parent: Some(at), bone: None, position: [9.0; 3] });
        limb.push(at);
    }
    for (j, joint) in human.joints.iter().enumerate() {
        let skin = SkinVertex { joints: [limb[j] + 1, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] };
        let rgba = painted(&joint.name).into_iter().chain([255]).collect();
        let mut part = OldPart { picture: Some(Arc::new(Picture { width: 1, height: 1, rgba })), ..OldPart::default() };
        for t in &human.surfaces[0].triangles {
            let vertices = t.map(|c| human.corners[c as usize].vertex as usize);
            if usize::from(human.skin[vertices[0]].joints[0]) != j {
                continue;
            }
            let [a, b, c] = vertices.map(|v| glam::Vec3::from_array(person.positions[v]));
            let (ab, bc, ca) = ((a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0);
            for corners in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                let first = u32::try_from(part.positions.len()).unwrap();
                part.positions.extend(corners.map(|p| p.to_array()));
                part.uvs.extend([[0.1, 0.1], [0.9, 0.1], [0.1, 0.9]]);
                part.skin.extend([skin; 3]);
                part.triangles.push([first, first + 1, first + 2]);
            }
        }
        if !part.triangles.is_empty() {
            old.parts.push(part);
        }
    }
    old
}

fn plain(_: &str) -> [u8; 3] {
    [200, 150, 120]
}

fn build(made: &Made, rule: &RaceRule, old: &OldBody, wish: &RaceWish) -> Built {
    RaceFitter::new(&made.model, &made.book, &made.sliders, rule).unwrap().fit(old, &map(), wish).unwrap()
}

fn worst(built: &Built) -> f32 {
    built.reached.iter().map(|r| (r.wanted - r.found).abs()).fold(0.0, f32::max)
}

#[test]
fn the_build_of_an_old_body_is_found_again() {
    let (made, rule) = (made(), rule());
    for person in [[("tall", 1.5), ("heavy", -0.8), ("broad", 0.6)], [("tall", -1.0), ("heavy", 1.2), ("broad", 0.0)]] {
        let built = build(&made, &rule, &old_of(&made, &person, plain), &RaceWish::default());
        assert_eq!(built.reached.len(), 3, "{:?}", built.notes);
        assert!(built.notes.is_empty(), "{:?}", built.notes);
        assert!(worst(&built) < 0.004, "{:#?}", built.reached);
        for (name, weight) in person {
            assert!((built.shape[name] - weight).abs() < 0.2, "{name} {weight}: {:?}", built.shape);
        }
    }
}

#[test]
fn a_body_no_human_has_ends_at_the_limit_and_says_how_far_off_it_is() {
    let (made, rule) = (made(), rule());
    let mut giant = old_of(&made, &[], plain);
    let bigger = |p: &mut [f32; 3]| *p = p.map(|c| c * 2.0);
    giant.joints.iter_mut().for_each(|j| bigger(&mut j.position));
    giant.parts.iter_mut().flat_map(|p| &mut p.positions).for_each(bigger);
    let built = build(&made, &rule, &giant, &RaceWish::default());
    let height = built.reached.iter().find(|r| r.measure == "height").unwrap();
    assert!(height.wanted > 3.4 && height.found < 2.4, "{height:?}");
    let person = HumanShape(built.shape.clone().into_iter().collect());
    let limited = made.sliders.limit(&person);
    assert!(limited.0.iter().zip(&person.0).all(|(a, b)| (a.1 - b.1).abs() < 2e-3), "{person:?} is changed by the limit to {limited:?}");
    assert!(built.shape["tall"] > 1.0, "it is as tall as it can be: {:?}", built.shape);
}

#[test]
fn what_an_old_body_has_otherwise_is_left_out_and_a_lean_fills_in() {
    let (made, rule) = (made(), rule());
    let old = old_of(&made, &[("broad", 1.0)], plain);
    let wish = RaceWish { skip: vec!["shoul*".to_owned(), "waist".to_owned()], lean: [("heavy".to_owned(), 1.0), ("tail".to_owned(), 1.0)].into() };
    let built = build(&made, &rule, &old, &wish);
    assert_eq!(built.reached.iter().map(|r| r.measure.as_str()).collect::<Vec<_>>(), ["height"]);
    assert!(built.shape["broad"].abs() < 0.2, "nobody told it: {:?}", built.shape);
    assert!((built.shape["heavy"] - 1.0).abs() < 0.2, "{:?}", built.shape);
    assert!(built.notes.iter().any(|n| n.starts_with("tail:")), "{:?}", built.notes);
}

#[test]
fn tones_come_by_region_and_cloth_is_not_skin() {
    let (made, rule) = (made(), rule());
    let painted = |joint: &str| match joint {
        "head" => [200, 150, 120],
        "left_hand" | "right_hand" => [100, 75, 60],
        "hips" => [0, 0, 255],
        _ => [180, 135, 108],
    };
    let mut old = old_of(&made, &[], painted);
    let hips = old.joints.iter().position(|j| j.bone == Some(HumanoidBone::Hips)).unwrap();
    let on_hips: Vec<usize> = (0..old.parts.len()).filter(|&i| usize::from(old.parts[i].skin[0].joints[0]) == hips + 1).collect();
    assert_eq!(on_hips.len(), 1);
    old.parts[on_hips[0]].cloth = true;
    let read = read_tones(&old, &made.model, &map(), &rule);
    let skin = read.skin.unwrap();
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    // sRGB 200, 150, 120 in linear light.
    assert!(near(skin.tone[0], 0.578) && near(skin.tone[1], 0.305) && near(skin.tone[2], 0.188), "{:?}", skin.tone);
    assert!(near(skin.regions["face"][0], 1.0) && near(skin.regions["hand"][0], 0.127 / 0.578), "{:?}", skin.regions);
    assert!(skin.regions["trunk"][2] < 1.0, "the blue cloth is not read: {:?}", skin.regions);
    assert!(read.painted.values().all(|v| *v < 0.01), "one colour each: {:?}", read.painted);
    // A picture with light painted in: the middle share counts, and what is lost is said.
    let head = old.parts.iter_mut().find(|p| p.picture.as_ref().unwrap().rgba[0] == 200).unwrap();
    head.picture = Some(Arc::new(Picture { width: 2, height: 1, rgba: vec![20, 15, 12, 255, 200, 150, 120, 255] }));
    let read = read_tones(&old, &made.model, &map(), &rule);
    assert!(read.painted["face"] > 10.0, "{:?}", read.painted);
}

#[test]
fn no_edge_of_colour_at_neck_wrist_or_ankle() {
    let (mut human, rule) = (made().model, rule());
    let skin = SkinTones { tone: [0.5; 3], spread: 0.0, regions: [("face".to_owned(), [1.0; 3]), ("neck".to_owned(), [0.8; 3]), ("trunk".to_owned(), [0.6; 3])].into() };
    let neck = human.joint("neck").unwrap();
    let head = human.joint("head").unwrap();
    // A soft skin: a vertex half on the neck, half on the head.
    human.skin[0] = SkinVertex { joints: [neck, head, 0, 0], weights: [0.5, 0.5, 0.0, 0.0] };
    let factors = skin_factors(&human, &skin, &rule);
    assert_eq!(factors.len(), human.positions.len(), "one colour for each vertex, so its corners on both sides of a seam agree");
    assert!((factors[0][0] - 0.9).abs() < 1e-6, "{:?}", factors[0]);
    // The hand has no tone of its own here: it is the plain one, never black.
    let hand = human.joint("left_hand").unwrap();
    let on_hand = human.skin.iter().position(|s| s.joints[0] == hand).unwrap();
    assert!(factors[on_hand].iter().all(|f| (f - 1.0).abs() < 1e-6), "{:?}", factors[on_hand]);
}

#[test]
fn a_people_is_a_record_and_its_persons_differ_but_can_exist() {
    let made = made();
    let race = Race {
        shape: [("tall".to_owned(), 1.0), ("heavy".to_owned(), 2.0)].into(),
        spread: rule().spread,
        skin: Some(SkinTones { tone: [0.5, 0.3, 0.2], spread: 0.2, regions: BTreeMap::new() }),
    };
    let text = format!("[\n{}]", race.to_record("reed folk.slim", &["waist: 0.55 m wanted,\n0.60 found".to_owned()]).unwrap());
    let mut db = RecordDb::new();
    register_race_kinds(&mut db).unwrap();
    let source = db.add_source("game", &[]);
    let done = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    assert_eq!(db.iter::<Race>().map(|(id, r)| (id.as_str().to_owned(), r.clone())).collect::<Vec<_>>(), [("reed folk.slim".to_owned(), race.clone())]);

    let people: Vec<HumanShape> = (0..200).map(|seed| race.person(seed, &made.sliders)).collect();
    assert_eq!(people[7], race.person(7, &made.sliders));
    let tall: Vec<f32> = people.iter().map(|p| p.get("tall").unwrap()).collect();
    let mean = tall.iter().sum::<f32>() / 200.0;
    assert!((mean - 1.0).abs() < 0.15 && tall.iter().any(|t| *t > 1.4) && tall.iter().any(|t| *t < 0.6), "{mean}");
    for p in &people {
        let again = made.sliders.limit(p);
        assert!(again.0.iter().zip(&p.0).all(|(a, b)| (a.1 - b.1).abs() < 1e-3));
    }
    let skin = race.skin.unwrap();
    let tones: Vec<[f32; 3]> = (0..200).map(|seed| skin.person(seed)).collect();
    assert!(tones.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
    assert!((tone_spread(&tones) - 0.2).abs() < 0.05, "{}", tone_spread(&tones));
    assert!(tones.iter().all(|t| (t[0] / t[1] - 0.5 / 0.3).abs() < 1e-3), "the hue stays");
}

#[test]
fn a_broken_old_body_is_refused_and_one_without_bones_too() {
    let made = made();
    let mut old = old_of(&made, &[], plain);
    old.parts[0].triangles.push([0, 1, 9999]);
    assert!(old.dressed(&made.model, &map()).is_err());
    let mut old = old_of(&made, &[], plain);
    old.joints.iter_mut().for_each(|j| j.bone = None);
    assert!(old.dressed(&made.model, &map()).is_err());
}

#[test]
fn the_frameworks_rule_names_measures_sliders_and_joints_that_are_there() {
    let rule = own_rule();
    let mut db = RecordDb::new();
    crate::measures::register_kinds(&mut db).unwrap();
    let source = db.add_source("framework", &[]);
    crate::measures::apply_default_records(&mut db, source).unwrap();
    let book = Book::from_records(&db);
    assert!(rule.off.keys().all(|m| book.measures.contains_key(m)));
    assert!(rule.sliders.iter().all(|p| book.sliders.keys().any(|s| glob(p, s))), "{:?}", rule.sliders);
    assert!(rule.spread.keys().all(|s| book.sliders.contains_key(s)));
    let bones = map().bones;
    assert!(rule.regions.iter().flat_map(|r| &r.joints).all(|j| bones.iter().any(|(n, _)| n == j)));
    assert!(rule.regions.iter().any(|r| r.name == rule.tone));
}

#[test]
fn the_page_shows_old_and_new_and_what_was_not_reached() {
    let (made, rule) = (made(), rule());
    let old = old_of(&made, &[("tall", 1.0)], plain);
    let built = build(&made, &rule, &old, &RaceWish::default());
    let tones = read_tones(&old, &made.model, &map(), &rule);
    let fitter = RaceFitter::new(&made.model, &made.book, &made.sliders, &rule).unwrap();
    let shots = std::cell::RefCell::new(Vec::new());
    let png = |s: &crate::faces::Shot| {
        shots.borrow_mut().push(s.clone());
        Vec::new()
    };
    let page = page(&fitter, &[RaceRow { name: "reed <folk>", old: &old, built: &built, tones: &tones }], 64, png);
    assert!(page.contains("reed &lt;folk>") && page.contains("height"), "{page}");
    let shots = shots.into_inner();
    assert_eq!(shots.len(), 4, "from the front and from the side, old and new");
    // Something was drawn, and both stand equally high in the picture.
    let paper = shots[0].rgb[..3].to_vec();
    let top = |s: &crate::faces::Shot| s.rgb.chunks(3).position(|p| p != paper).unwrap() / 64;
    assert!(top(&shots[0]).abs_diff(top(&shots[1])) <= 1, "{} {}", top(&shots[0]), top(&shots[1]));
}

/// What a renderer multiplies is the tone of each region, also where one is lighter than the person's tone or past white.
#[test]
fn a_tint_gives_every_region_its_tone_in_colours_up_to_one() {
    let (human, rule) = (made().model, rule());
    let skin = SkinTones { tone: [0.6, 0.4, 0.0], spread: 0.0, regions: [("face".to_owned(), [1.0; 3]), ("hand".to_owned(), [1.5, 0.5, 1.0]), ("foot".to_owned(), [2.0, 1.0, 1.0])].into() };
    let (factors, tint) = (skin_factors(&human, &skin, &rule), tint(&human, &skin, &rule));
    assert_eq!(tint.shares.len(), human.positions.len());
    assert!(tint.shares.iter().flatten().chain(&tint.color).all(|c| (0.0..=1.0).contains(c)));
    for (share, factor) in tint.shares.iter().zip(factors) {
        for c in 0..3 {
            assert!((share[c] * tint.color[c] - (factor[c] * skin.tone[c]).min(1.0)).abs() < 1e-6);
        }
    }
    let skin_tone = skin.tone;
    let plain = super::tint(&human, &SkinTones { regions: BTreeMap::new(), ..skin }, &rule);
    assert!(plain.shares.is_empty() && plain.color.iter().zip(skin_tone).all(|(a, b)| (a - b).abs() < 1e-6));
}
