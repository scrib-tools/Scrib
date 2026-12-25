//! The page of small changes (`superfargoth/docs/change-guide.md`), followed to the letter: each change does what its **See** says.

use std::path::Path;

use sf_sample::Creature;
use tempfile::TempDir;

use super::guide::{blocks_in, load, page, write};
use super::*;

const FOLDER: &str = "my-changes/";
const LEVEL: &str = "assets/levels/start.ron";
const START: Vec3 = Vec3::new(0.0, 0.2, 8.0);

/// The part of the page under the heading that begins with `heading`.
fn part(heading: &str) -> String {
    let page = page("change-guide.md");
    page.split("\n## ").find(|p| p.starts_with(heading)).unwrap_or_else(|| panic!("no part {heading}")).to_owned()
}

/// Puts the files of `heading` into `folder`, and its lines without a path into the folder's copy of the level.
fn make(folder: &Path, heading: &str) {
    let mut lines = Vec::new();
    for block in blocks_in(&part(heading), FOLDER) {
        match block.path {
            Some(path) => write(folder, &[(path, block.text)]),
            None if block.text.starts_with(' ') => lines.push(block.text),
            None => {}
        }
    }
    for line in lines {
        let copy = folder.join(LEVEL);
        let text = std::fs::read_to_string(&copy).unwrap_or_else(|_| BASE.text(LEVEL));
        let list = if line.contains("shape:") { "objects: [\n" } else { "placed: [\n" };
        assert!(text.contains(list), "the level has no {list}");
        write(folder, &[(LEVEL.to_owned(), text.replacen(list, &format!("{list}{line}"), 1))]);
    }
}

fn changed(changes: &[u32]) -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    make(folder.path(), "The folder");
    for n in changes {
        make(folder.path(), &format!("Change {n}:"));
    }
    folder
}

/// The sample with one change, and the player at `at` looking `yaw` degrees to the left of north.
fn play(change: u32, at: Vec3, yaw: f32) -> Run {
    let folder = changed(&[change]);
    let mut content = Content::load_mod(folder.path(), "start").unwrap_or_else(|e| panic!("change {change}: {e}"));
    assert!(content.warnings.iter().all(|w| w.contains("has no files")), "change {change}: {:?}", content.warnings);
    let start = content.level.spawns.iter_mut().find(|s| s.name == "start").expect("a start");
    (start.at, start.yaw) = (at, yaw);
    let mut run = Run::new(content);
    run.frames(60);
    run
}

#[test]
fn a_jump_gets_onto_the_tall_box() {
    let mut run = play(1, START, 0.0);
    run.key(KeyCode::Space, true);
    let mut top = 0.0_f32;
    for _ in 0..120 {
        run.frames(1);
        top = top.max(run.feet().y);
    }
    println!("{top} m");
    assert!(top > 3.0, "only {top} m");
}

#[test]
fn the_brute_is_taller_and_takes_more() {
    let mut run = play(2, START, 0.0);
    let brute = run.creature(Vec3::new(0.0, 0.0, -22.0));
    assert!((run.health(brute) - 200.0).abs() < 0.1, "{}", run.health(brute));
    let height = |c: &Content| c.records.iter::<Creature>().find(|(id, _)| id.as_str() == "sample/brute").map(|(_, c)| c.height);
    let folder = changed(&[2]);
    assert_eq!(height(&Content::load_mod(folder.path(), "start").expect("it loads")), Some(2.6));
}

#[test]
fn the_thief_has_a_blade_too() {
    // Before him, looking west.
    let mut run = play(3, Vec3::new(-24.0, 0.2, 8.0), 90.0);
    let thief = run.creature(Vec3::new(-25.0, 0.0, 8.0));
    run.kill(thief);
    run.walk_to(KeyCode::KeyW, "Search Fallen thief");
    run.tap(KeyCode::KeyE);
    let mut has = run.bag();
    has.sort();
    assert_eq!(has, ["sample/blade", "sample/pearl", "sample/yard_key"]);
}

#[test]
fn ann_has_other_words() {
    let mut run = play(4, START, 0.0);
    run.walk_to(KeyCode::KeyD, "Talk to Captain Ann");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "Stand up straight when you talk to me.");
}

#[test]
fn the_chest_has_three_apples() {
    // Before the chest, looking south.
    let mut run = play(5, Vec3::new(3.0, 0.2, 9.5), 180.0);
    run.walk_to(KeyCode::KeyW, "Search Chest");
    let told = run.told(KeyCode::KeyE);
    assert!(told.contains("Apple (3)"), "{told}");
}

#[test]
fn olga_is_there_and_sees_the_key() {
    let mut run = play(6, START, 0.0);
    run.walk_to(KeyCode::KeyW, "Talk to Olga");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "I am new here. One file, and there I was.");
    run.tap(KeyCode::Escape);

    let folder = changed(&[6]);
    let level = folder.path().join(LEVEL);
    let text = std::fs::read_to_string(&level).expect("a copy");
    std::fs::write(&level, text.replacen("placed: [\n", "placed: [\n(id: \"sample/yard_key\", at: (0.0, 0.0, 7.0)),\n", 1)).expect("it is written");
    let mut run = Run::new(Content::load_mod(folder.path(), "start").expect("it loads"));
    run.frames(60);
    run.walk_to(KeyCode::KeyW, "Pick up Yard key");
    run.tap(KeyCode::KeyE);
    run.walk_to(KeyCode::KeyW, "Talk to Olga");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "Is that the key to the yard? Finn is looking for it.");
}

#[test]
fn the_new_lamp_lights() {
    let mut run = play(7, Vec3::new(2.0, 0.2, 7.0), 0.0);
    assert_eq!(run.lamps(), [false, false]);
    run.walk_to(KeyCode::KeyW, "Turn on");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false, true]);
}

/// All at once, as somebody has it who goes down the page; the words of two changes are in one file then.
#[test]
fn all_changes_go_together() {
    let folder = changed(&[1, 2, 3, 4, 5, 6, 7]);
    let words = |n: &str| blocks_in(&part(n), FOLDER).into_iter().find(|b| b.path.as_deref().is_some_and(|p| p.ends_with(".ftl"))).expect("words");
    let (ann, olga) = (words("Change 4:"), words("Change 6:"));
    write(folder.path(), &[(ann.path.expect("a path"), ann.text + &olga.text)]);
    let content = Content::load_mod(folder.path(), "start").expect("it loads");
    assert!(content.warnings.is_empty(), "{:?}", content.warnings);
    let mut run = Run::new(content);
    run.frames(60);
    run.walk_to(KeyCode::KeyW, "Talk to Olga");
}

/// The page's own mistakes are said in the words it shows.
#[test]
fn a_mistake_is_named_as_the_page_shows_it() {
    let shown: Vec<String> = blocks_in(&part("When something is wrong"), FOLDER).into_iter().map(|b| b.text.trim().to_owned()).collect();
    let mistakes = [
        ("assets/records/brute.ron", "sample/brute", "sample/brut"),
        ("assets/records/brute.ron", "fight.health", "fight.helth"),
        (LEVEL, "my/olga", "my/olgo"),
    ];
    assert_eq!(shown.len(), mistakes.len());
    let mut all = Vec::new();
    for ((file, right, wrong), shown) in mistakes.into_iter().zip(&shown) {
        let folder = changed(&[2, 6]);
        let text = std::fs::read_to_string(folder.path().join(file)).expect("the page has it");
        assert!(text.contains(right), "{file} has no {right}");
        write(folder.path(), &[(file.to_owned(), text.replacen(right, wrong, 1))]);
        let said = load(folder.path(), "start").err().unwrap_or_else(|| {
            let content = Content::load_mod(folder.path(), "start").expect("it loads");
            format!("only a warning: {:?}", content.warnings)
        });
        println!("{said}\n");
        all.push((shown, said.contains(shown.as_str()) && !said.starts_with("only")));
    }
    assert!(all.iter().all(|(_, as_shown)| *as_shown), "{all:#?}");
}
