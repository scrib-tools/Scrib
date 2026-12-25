//! The starter guide (`superfargoth/docs/starter-guide.md`), followed to the letter: its files, step by step, as the command loads them.

use std::path::Path;

use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_ui_bevy::UiLocalizer;
use tempfile::TempDir;

use super::save::files;
use super::*;

const FOLDER: &str = "tea-room/";

/// A fenced block: the path in the line before it, if that is all there is on it, and its text.
pub(super) struct Block {
    pub(super) path: Option<String>,
    pub(super) text: String,
}

/// A page of `superfargoth/docs/`.
pub(super) fn page(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name);
    std::fs::read_to_string(path).expect("the guide is there").replace("\r\n", "\n")
}

fn guide() -> String {
    page("starter-guide.md")
}

fn blocks(part: &str) -> Vec<Block> {
    blocks_in(part, FOLDER)
}

/// The blocks of `part`, their paths without `folder`.
pub(super) fn blocks_in(part: &str, folder: &str) -> Vec<Block> {
    let (mut found, mut before, mut lines) = (Vec::new(), "", part.lines());
    while let Some(line) = lines.next() {
        if line.starts_with("```") {
            let text = lines.by_ref().take_while(|l| *l != "```").fold(String::new(), |all, l| all + l + "\n");
            let path = before.strip_prefix('`').and_then(|l| l.strip_suffix('`')).and_then(|l| l.strip_prefix(folder));
            found.push(Block { path: path.map(str::to_owned), text });
        } else if !line.is_empty() {
            before = line;
        }
    }
    found
}

/// The files each step adds or replaces.
fn steps() -> Vec<Vec<(String, String)>> {
    let guide = guide();
    let steps = guide.split("\n## ").filter(|part| part.starts_with("Step "));
    steps.map(|s| blocks(s).into_iter().filter_map(|b| Some((b.path?, b.text))).collect()).collect()
}

pub(super) fn write(folder: &Path, files: &[(String, String)]) {
    for (path, text) in files {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("in the folder")).expect("a folder");
        std::fs::write(path, text).expect("it is written");
    }
}

fn followed() -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    for step in steps() {
        write(folder.path(), &step);
    }
    folder
}

/// What the command does with the folder, up to the window; else what it says.
pub(super) fn load(folder: &Path, level: &str) -> Result<(), String> {
    let content = Content::load_mod(folder, level).map_err(|e| e.to_string())?;
    SamplePlugin::new(content).map(|_| ())
}

fn play(folder: &Path) -> Run {
    let mut run = Run::new(Content::load_mod(folder, "start").expect("it loads"));
    run.frames(60);
    run
}

#[test]
fn every_step_of_the_guide_plays() {
    let steps = steps();
    assert_eq!(steps.len(), 5);
    let folder = tempfile::tempdir().expect("a folder");
    let mut there = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let n = i + 1;
        assert!(!step.is_empty(), "step {n} adds nothing");
        write(folder.path(), step);
        let content = Content::load_mod(folder.path(), "start").unwrap_or_else(|e| panic!("step {n}: {e}"));
        // The guide says so in step 1.
        let empty = content.warnings.iter().filter(|w| w.contains("records/ has no files")).count();
        assert_eq!((content.warnings.len(), empty), if n < 3 { (1, 1) } else { (0, 0) }, "step {n}: {:?}", content.warnings);
        let mut run = play(folder.path());
        assert!(run.grounded() && run.feet().y.abs() < 0.05, "step {n}: no floor at {}", run.feet());
        run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 600, |r| r.prompt().is_some() || r.feet().z < -3.0);
        there.push((run.prompt().map(|(_, verb)| verb.to_owned()), run.feet().z < 4.0));
    }
    let teapot = Some("Pick up Teapot".to_owned());
    assert_eq!(there, [(None, true), (None, true), (teapot.clone(), true), (teapot.clone(), true), (teapot, true)], "through the gap");
}

/// Before she has a line: the talk opens, says nothing and closes.
#[test]
fn a_person_without_a_line_is_no_trouble() {
    let folder = tempfile::tempdir().expect("a folder");
    for step in &steps()[..4] {
        write(folder.path(), step);
    }
    let mut run = play(folder.path());
    run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 260, |r| r.feet().z < 1.6);
    run.walk_to(KeyCode::KeyD, "Talk to Mira");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.window(), Some((String::new(), vec![], vec![])));
    run.tap(KeyCode::Escape);
    assert_eq!((run.window(), run.prompt()), (None, Some(("E", "Talk to Mira"))));
}

/// All of it with the keys the guide names.
#[test]
fn the_last_step_is_a_room_with_a_teapot_and_someone_who_wants_it() {
    let folder = followed();
    let mut run = play(folder.path());
    run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 260, |r| r.feet().z < 1.6);
    run.walk_to(KeyCode::KeyD, "Talk to Mira");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "Hello. Have you seen my teapot? It must be on the table.");
    run.tap(KeyCode::Escape);
    assert_eq!(run.window(), None);

    run.until(&[KeyCode::KeyA, KeyCode::CapsLock], 260, |r| r.feet().x < 0.1);
    run.walk_to(KeyCode::KeyW, "Pick up Teapot");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.bag(), ["tea/teapot"]);
    run.walk_to(KeyCode::KeyD, "Talk to Mira");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "You found it! Now we can have tea.");
}

/// Without a level named it opens on its own menu; neither game sees the other's saves.
#[test]
fn it_is_a_game_of_its_own() {
    let (folder, saves) = (followed(), tempfile::tempdir().expect("a folder"));
    let mine = || Content::load_mod(folder.path(), "start").expect("it loads");
    let run = Run::opened(mine(), Some(saves.path()), true);
    assert_eq!(*run.app.world().resource::<State<AppPhase>>().get(), AppPhase::Frontend);
    assert_eq!(run.app.world().resource::<UiLocalizer>().0.text("menu-title").as_deref(), Some("The tea room"));

    let mut sample = Run::at_home(saves.path(), Content::load("start").expect("it loads"));
    assert_eq!(sample.told(KeyCode::F5), "Saved");
    let mut run = Run::at_home(saves.path(), mine());
    assert_eq!(run.told(KeyCode::F9), "There is no save to load");
    assert_eq!(run.told(KeyCode::F5), "Saved");
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    assert_eq!((files(&saves.path().join("saves")).len(), files(&saves.path().join("mods/tea-room")).len()), (1, 1));
}

/// The guide's own list of mistakes: what is said names the file or the record, in the words the guide shows.
#[test]
fn a_mistake_is_named_as_the_guide_shows_it() {
    let guide = guide();
    let part = guide.split("\n## ").find(|p| p.starts_with("When it does not start")).expect("the part on mistakes");
    let shown: Vec<String> = blocks(part).into_iter().map(|b| b.text.trim().to_owned()).collect();
    // The file, what is right in it and what is typed instead.
    let mistakes = [
        ("levels/start.ron", "\"tea/teapot\"", "\"tea/teepot\""),
        ("levels/start.ron", "0.8, 0.2)),", "0.8, 0.2))"),
        ("records/items.ron", "material:", "colour:"),
        ("records/talk.ron", "is tea/mira\"]", "is tea/mirra\"]"),
        ("l10n/en/tea-room.ftl", "", ""),
    ];
    assert_eq!(shown.len(), mistakes.len());
    let mut all = Vec::new();
    for ((file, right, wrong), shown) in mistakes.into_iter().zip(&shown) {
        let folder = followed();
        let path = folder.path().join("assets").join(file);
        let text = std::fs::read_to_string(&path).expect("the guide has it");
        if right.is_empty() {
            std::fs::rename(&path, path.with_file_name("words.ftl")).expect("another name");
        } else {
            assert!(text.contains(right), "{file} has no {right}");
            std::fs::write(&path, text.replacen(right, wrong, 1)).expect("it is written");
        }
        let said = load(folder.path(), "start").expect_err(shown);
        println!("{said}\n");
        all.push((shown, said.contains(shown.as_str())));
    }
    assert!(all.iter().all(|(_, as_shown)| *as_shown), "{all:#?}");
}

/// More mistakes a beginner makes: each is said in one or two lines that name the place.
#[test]
fn other_mistakes_are_named_too() {
    let said = |change: &dyn Fn(&Path)| {
        let folder = followed();
        change(folder.path());
        let said = load(folder.path(), "start").expect_err("it is refused");
        println!("{said}\n");
        assert!(said.lines().count() < 8 && !said.contains("\\n"), "{said}");
        said
    };
    let typed = |file: &'static str, right: &'static str, wrong: &'static str| {
        said(&move |folder: &Path| {
            let text = std::fs::read_to_string(folder.join(file)).expect("the guide has it");
            assert!(text.contains(right), "{file} has no {right}");
            std::fs::write(folder.join(file), text.replacen(right, wrong, 1)).expect("it is written");
        })
    };
    assert!(said(&|f| std::fs::remove_file(f.join("mod.toml")).expect("gone")).contains("mod.toml"));
    assert!(typed("mod.toml", "\"tea-room\"", "\"Tea Room\"").contains("Tea Room"));
    assert!(typed("mod.toml", "[\"assets\"]", "[\"asset\"]").contains("asset root asset"));
    assert!(typed("mod.toml", "sample =", "simple =").contains("simple"));
    assert!(typed("assets/levels/start.ron", "Ground(", "Graund(").contains("levels/start.ron: 11:"));
    assert!(typed("assets/levels/start.ron", "name: \"start\", at", "name: \"begin\", at").contains("no spawn named `start`"));
    assert!(typed("assets/records/items.ron", "sample.item", "sample.itm").contains("records/items.ron:2"));
    assert!(typed("assets/records/items.ron", "sample/item", "sample/itm").contains("tea/teapot: `interact` names no kind of usable object: `sample/itm`"));
    assert!(typed("assets/records/people.ron", "sample/person", "sample/persn").contains("tea/mira"));
    assert!(typed("assets/records/talk.ron", "item.tea/teapot", "item.tea/teepot").contains("mira/found: nothing answers `player.item.tea/teepot`"));
    assert!(typed("assets/records/talk.ron", "Greeting", "Greting").contains("records/talk.ron:3"));

    let folder = followed();
    assert_eq!(load(folder.path(), "strat").expect_err("no such level"), "levels/strat.ron: no such file");
    assert!(load(&folder.path().join("none"), "start").expect_err("no such folder").contains("none: no such folder"));
}
