//! [`ModList`]: switches, order, what wins, new and missing mods, copying mods in.

use std::path::Path;

use super::*;

fn id(s: &str) -> ModId {
    ModId::new(s).unwrap()
}

/// A folder mod whose files are empty.
fn put(mods: &Path, name: &str, extra: &str, files: &[&str]) {
    let root = mods.join(name);
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let text = format!("id = \"{name}\"\nname = \"The {name}\"\nversion = \"1.0.0\"\ndescription = \"x\"\n{extra}\n[content]\nassets = [\"assets\"]\n");
    std::fs::write(root.join(MANIFEST_FILE), text).unwrap();
    for file in files {
        std::fs::write(root.join("assets").join(file), "").unwrap();
    }
}

fn scan(mods: &Path) -> ModRepository {
    ModRepository::scan(&[mods.to_path_buf()], &[&Base])
}

/// Two mods of a game's own: its engine part and an old add-on.
struct Base;

impl ContentAdapter for Base {
    fn name(&self) -> &'static str {
        "base"
    }

    fn discover(&self, _: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        ["core", "old-coast", "old-isle"].map(|n| ModManifest::synthesized(id(n), n, semver::Version::new(1, 0, 0))).to_vec()
    }

    fn mount(&self, _: &ModManifest) -> Result<Vec<std::sync::Arc<dyn sf_vfs::VfsSource>>, String> {
        Ok(Vec::new())
    }

    fn record_extensions(&self) -> &[&str] {
        &[]
    }

    fn register_kinds(&self, _: &mut sf_records::RecordDb) {}

    fn apply_records(&self, _: &mut RecordCx<'_>, _: &sf_vfs::VfsPath) -> Result<(), RecordFileError> {
        Ok(())
    }
}

fn shown(list: &ModList) -> Vec<(&str, bool)> {
    list.rows().map(|r| (r.id.as_str(), r.on)).collect()
}

fn ids(names: &[&str]) -> Vec<ModId> {
    names.iter().map(|n| id(n)).collect()
}

fn list(repo: &ModRepository, profile: &Profile) -> ModList {
    ModList::new(repo, profile, [id("core")])
}

#[test]
fn a_folder_nobody_decided_about_is_new_and_on_and_the_games_own_files_are_not() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "lamps", "", &["lamp.png"]);
    let repo = scan(dir.path());
    let mut profile = Profile::new("p", ids(&["core", "old-coast"]));
    let mut list = list(&repo, &profile);
    assert_eq!(shown(&list), [("old-coast", true), ("old-isle", false), ("lamps", true)], "no `core`: it is the host's");
    assert!(list.rows().find(|r| r.id == id("lamps")).unwrap().new);
    assert!(list.changed(), "the profile does not have it yet");

    list.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["core", "old-coast", "lamps"]));
    assert!(!list.changed());
    assert!(!self::list(&repo, &profile).rows().any(|r| r.new));
}

#[test]
fn what_is_off_keeps_its_place_and_is_not_new_again() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["a", "b", "c"] {
        put(dir.path(), n, "", &["x.png"]);
    }
    let repo = scan(dir.path());
    let mut profile = Profile::new("p", ids(&["core", "a", "b", "c"]));
    let mut page = list(&repo, &profile);
    assert!(page.set(&id("b"), false, &repo));
    assert!(!page.set(&id("b"), false, &repo), "it was off");
    assert!(!page.set(&id("core"), false, &repo), "the host's own");
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["core", "a", "c"]));

    let read = Profile::from_toml("p", &profile.to_toml().unwrap()).unwrap();
    let again = list(&repo, &read);
    assert_eq!(shown(&again), [("old-coast", false), ("old-isle", false), ("a", true), ("b", false), ("c", true)]);
    assert!(!again.changed());
}

#[test]
fn the_lower_mod_wins_a_file_both_have() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a", "", &["wall.png", "a.png"]);
    put(dir.path(), "b", "", &["wall.png"]);
    put(dir.path(), "c", "", &["c.png"]);
    let repo = scan(dir.path());
    let profile = Profile::new("p", ids(&["core", "a", "b", "c"]));
    let mut page = list(&repo, &profile);
    let loses = |page: &ModList, n: &str| page.rows().find(|r| r.id == id(n)).unwrap().loses_to.clone();
    assert_eq!(loses(&page, "a"), ids(&["b"]));
    assert!(loses(&page, "b").is_empty());

    assert!(page.shift(&id("a"), true, &repo));
    assert_eq!(loses(&page, "b"), ids(&["a"]));
    assert!(loses(&page, "a").is_empty());
    page.set(&id("a"), false, &repo);
    assert!(loses(&page, "b").is_empty(), "who is off wins nothing");
    assert!(!page.shift(&id("c"), true, &repo), "it is the last");
}

#[test]
fn a_declared_place_beats_the_players_order() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "patch", "load_after = [\"big\"]", &["wall.png"]);
    put(dir.path(), "big", "", &["wall.png"]);
    let repo = scan(dir.path());
    let page = list(&repo, &Profile::new("p", ids(&["patch", "big"])));
    let row = |n: &str| page.rows().find(|r| r.id == id(n)).unwrap();
    assert_eq!(row("big").loses_to, ids(&["patch"]));
    assert!(row("patch").loses_to.is_empty());
}

#[test]
fn a_move_passes_the_hosts_own_mods() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a", "", &[]);
    let repo = scan(dir.path());
    let mut profile = Profile::new("p", ids(&["old-coast", "core", "a"]));
    let mut page = list(&repo, &profile);
    assert!(page.shift(&id("a"), false, &repo));
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["old-coast", "a", "core"]), "it changed places with `old-isle`, which is off");
    assert!(page.shift(&id("a"), true, &repo));
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["old-coast", "core", "a"]), "and back");
}

#[test]
fn needs_and_refusals_follow_the_switches() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "roof", "dependencies = { walls = \"1\" }\nconflicts = { tents = \"*\" }", &[]);
    put(dir.path(), "walls", "", &[]);
    put(dir.path(), "tents", "", &[]);
    let repo = scan(dir.path());
    let mut page = list(&repo, &Profile::new("p", ids(&["roof", "walls", "tents"])));
    let roof = |page: &ModList| page.rows().find(|r| r.id == id("roof")).cloned().unwrap();
    assert_eq!((roof(&page).needs, roof(&page).refuses), (vec![], ids(&["tents"])));
    page.set(&id("walls"), false, &repo);
    page.set(&id("tents"), false, &repo);
    assert_eq!((roof(&page).needs, roof(&page).refuses), (ids(&["walls"]), vec![]));
}

#[test]
fn reading_the_folder_again_keeps_what_was_changed() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["a", "b"] {
        put(dir.path(), n, "", &[]);
    }
    let repo = scan(dir.path());
    let profile = Profile::new("p", ids(&["core", "a", "b"]));
    let mut page = list(&repo, &profile);
    page.shift(&id("b"), false, &repo);
    page.set(&id("a"), false, &repo);

    put(dir.path(), "c", "", &[]);
    std::fs::remove_dir_all(dir.path().join("b")).unwrap();
    let changes = page.refresh(&scan(dir.path()));
    assert_eq!(changes, ModChanges { added: ids(&["c"]), gone: ids(&["b"]) });
    assert_eq!(shown(&page), [("old-coast", false), ("old-isle", false), ("a", false), ("c", true)]);
}

#[test]
fn a_mod_that_is_not_there_is_shown_until_it_is_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let repo = scan(dir.path());
    let mut profile = Profile::new("p", ids(&["core", "lost"]));
    let mut page = list(&repo, &profile);
    assert!(page.rows().any(|r| r.id == id("lost") && r.missing && r.on));
    page.refresh(&repo);
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["core", "lost"]), "a drive may be unplugged");
    page.set(&id("lost"), false, &repo);
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["core"]));
    assert!(!page.rows().any(|r| r.id == id("lost")));
}

#[test]
fn mods_are_copied_in_whole_and_none_is_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let (from, mods) = (dir.path().join("downloads"), dir.path().join("mods"));
    put(&from, "a", "", &["x.png"]);
    put(&from, "b", "", &[]);
    std::fs::create_dir_all(from.join("not-a-mod")).unwrap();
    // What a copy that broke off left.
    std::fs::create_dir_all(dir.path().join("mods.part/rest")).unwrap();

    let one = add_mods(&from.join("a"), &mods).unwrap();
    assert_eq!(one, AddedMods { added: vec!["a".into()], there: vec![] });
    assert!(mods.join("a/assets/x.png").is_file() && !mods.join("a/rest").exists());
    std::fs::write(mods.join("a/kept"), "").unwrap();

    let all = add_mods(&from, &mods).unwrap();
    assert_eq!(all, AddedMods { added: vec!["b".into()], there: vec!["a".into()] });
    assert!(mods.join("a/kept").is_file());
    assert!(!dir.path().join("mods.part").exists());
    assert_eq!(add_mods(&from.join("not-a-mod"), &mods).unwrap(), AddedMods::default());
}
