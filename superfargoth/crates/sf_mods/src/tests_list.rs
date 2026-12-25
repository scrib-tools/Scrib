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

    let one = add_mods(&from.join("a"), &mods, &[]).unwrap();
    assert_eq!(one, AddedMods { added: vec!["a".into()], there: vec![] });
    assert!(mods.join("a/assets/x.png").is_file() && !mods.join("a/rest").exists());
    std::fs::write(mods.join("a/kept"), "").unwrap();

    let all = add_mods(&from, &mods, &[]).unwrap();
    assert_eq!(all, AddedMods { added: vec!["b".into()], there: vec!["a".into()] });
    assert!(mods.join("a/kept").is_file());
    assert!(!dir.path().join("mods.part").exists());
    assert_eq!(add_mods(&from.join("not-a-mod"), &mods, &[]).unwrap(), AddedMods::default());
}

/// A game whose mods were `.box` files and an `art` folder: a folder with one box is a mod, with more a mod each beside the art.
struct Boxes;

impl ContentAdapter for Boxes {
    fn name(&self) -> &'static str {
        "boxes"
    }

    fn discover(&self, _: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        vec![ModManifest::synthesized(id("old.box"), "old", semver::Version::new(1, 0, 0))]
    }

    fn folder_mods(&self, folder: &Path, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let Ok(files) = std::fs::read_dir(folder) else { return Vec::new() };
        let mut boxes: Vec<String> = files.map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "box")).filter_map(|p| p.file_name()?.to_str().map(str::to_owned)).collect();
        boxes.sort();
        if boxes.is_empty() && !folder.join("art").is_dir() {
            return Vec::new();
        }
        let made = |name: &str, assets: bool| {
            let mut m = ModManifest::synthesized(id(name), name, semver::Version::new(1, 0, 0));
            m.root = Some(folder.to_path_buf());
            m.content.assets = if assets { vec!["".into()] } else { Vec::new() };
            m
        };
        for name in &boxes {
            if std::fs::read(folder.join(name)).unwrap() == b"broken" {
                issues.push(ModIssue::new(Some(&id(name)), IssueKind::Adapter { adapter: "boxes".into(), message: "broken".into() }));
            }
        }
        if let [one] = &boxes[..] {
            return vec![made(one, true)];
        }
        let art = folder.file_name().unwrap().to_str().unwrap();
        let each = boxes.iter().map(|name| {
            let mut m = made(name, false);
            m.dependencies.insert(id(art), semver::VersionReq::STAR);
            m
        });
        std::iter::once(made(art, true)).chain(each).collect()
    }

    fn mount(&self, m: &ModManifest) -> Result<Vec<std::sync::Arc<dyn sf_vfs::VfsSource>>, String> {
        let packed = m.root.iter().filter(|_| !m.content.assets.is_empty());
        Ok(packed.map(|_| std::sync::Arc::new(sf_vfs::MemSource::new("pack").with("art/a", "packed").with("art/p", "packed")) as _).collect())
    }

    fn stamp(&self, m: &ModManifest) -> Vec<u8> {
        m.root.as_ref().map(|r| std::fs::read(r.parent().unwrap().join("stamp")).unwrap_or_default()).unwrap_or_default()
    }
}

/// A folder without a `mod.toml`.
fn bare(root: &Path, files: &[(&str, &str)]) {
    for (file, text) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn boxes(mods: &Path) -> ModRepository {
    ModRepository::scan(&[mods.to_path_buf()], &[&Boxes])
}

#[test]
fn what_was_not_saved_goes_over_to_the_list_of_another_place() {
    let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for (dir, names) in [(&dir, ["a", "b", "c", "gone"]), (&other, ["a", "b", "c", "more"])] {
        for name in names {
            put(dir.path(), name, "", &[]);
        }
    }
    let (here, there) = (scan(dir.path()), scan(other.path()));
    // "c" is new, "gone" is on.
    let mut profile = Profile::new("p", ids(&["core", "a", "b", "gone"]));
    profile.known = ids(&["core", "old-coast", "old-isle", "a", "b", "gone"]);
    let made = |repo| ModList::new(repo, &profile, ids(&["core"]));
    let (mut old, plain) = (made(&here), made(&there));
    let mut list = made(&there);
    old.shift(&id("c"), true, &here);
    old.set(&id("c"), false, &here);
    old.set(&id("a"), false, &here);
    old.shift(&id("b"), false, &here);
    list.carry_over(&old, &there);
    let (shown_now, was) = (shown(&list), shown(&plain));
    assert_eq!(was, [("old-coast", false), ("old-isle", false), ("a", true), ("b", true), ("gone", true), ("c", true), ("more", true)]);
    assert_eq!(shown_now, [("old-coast", false), ("old-isle", false), ("b", true), ("a", false), ("gone", true), ("c", false), ("more", true)]);
    assert!(list.rows().any(|r| r.id == id("gone") && r.missing) && list.changed());
    let mut same = made(&there);
    let mut saved = made(&here);
    saved.apply(&mut profile.clone());
    same.carry_over(&saved, &there);
    assert_eq!(shown(&same), was, "nothing unsaved, nothing taken over");
}

#[test]
fn a_folder_without_a_manifest_is_offered_to_the_adapters_and_comes_after_those_with_one() {
    let dir = tempfile::tempdir().unwrap();
    bare(&dir.path().join("a-lamp"), &[("lamp.box", ""), ("art/a", "loose")]);
    bare(&dir.path().join("b-none"), &[("readme", "")]);
    bare(&dir.path().join("c-double"), &[("old.box", ""), ("art/a", "")]);
    bare(&dir.path().join("many"), &[("one.box", ""), ("two.box", "broken"), ("art/m", "")]);
    // It declares the id the bare folder before it would have.
    put(dir.path(), "z", "", &[]);
    bare(&dir.path().join("d"), &[("z.box", "")]);
    std::fs::write(dir.path().join("z/mod.toml"), "id = \"z.box\"\nname = \"Z\"\nversion = \"1.0.0\"\n").unwrap();

    let repo = boxes(dir.path());
    let found: Vec<_> = repo.manifests().iter().map(|m| m.id.as_str()).collect();
    assert_eq!(found, ["old.box", "z.box", "lamp.box", "many", "one.box", "two.box"]);
    let none = |i: &&ModIssue| matches!(&i.kind, IssueKind::NoManifest { path } if path.ends_with("b-none"));
    assert_eq!(repo.issues.iter().filter(none).count(), 1);
    let twice: Vec<_> = repo.issues.iter().filter(|i| matches!(i.kind, IssueKind::DuplicateId { .. })).map(|i| i.kind.to_string()).collect();
    assert!(twice.len() == 2 && twice[0].contains("c-double") && twice[1].contains('d'), "{twice:?}");
    assert!(!repo.is_valid(&id("two.box")) && repo.is_valid(&id("one.box")));

    // The one of its folder is on; of several, what they share is, and each is the player's choice.
    let mut profile = Profile::new("p", ids(&["old.box", "z.box"]));
    let mut page = ModList::new(&repo, &profile, []);
    assert_eq!(shown(&page), [("old.box", true), ("z.box", true), ("lamp.box", true), ("many", true), ("one.box", false), ("two.box", false)]);
    assert_eq!(page.rows().filter(|r| r.new).count(), 4);
    assert!(!page.rows().last().unwrap().errors.is_empty());
    page.set(&id("one.box"), true, &repo);
    page.set(&id("many"), false, &repo);
    assert_eq!(page.rows().find(|r| r.id == id("one.box")).unwrap().needs, ids(&["many"]));
    page.set(&id("many"), true, &repo);
    page.shift(&id("lamp.box"), true, &repo);
    page.apply(&mut profile);
    assert_eq!(profile.enabled, ids(&["old.box", "z.box", "many", "one.box", "lamp.box"]), "past the whole download");
    assert!(!ModList::new(&repo, &profile, []).rows().any(|r| r.new));

    // Its archive lies below its loose files.
    let load = |repo: &ModRepository| load_profile(repo, &profile, &[&Boxes], &semver::Version::new(0, 1, 0));
    let loaded = load(&repo);
    let read = |path: &str| loaded.vfs.read(&sf_vfs::VfsPath::new(path).unwrap()).unwrap();
    assert_eq!((read("art/a"), read("art/p")), (b"loose".to_vec(), b"packed".to_vec()));
    let print = loaded.fingerprint(&[&Boxes]);
    assert_eq!(load(&repo).fingerprint(&[&Boxes]), print);
    std::fs::write(dir.path().join("stamp"), "2").unwrap();
    assert_ne!(load(&repo).fingerprint(&[&Boxes]), print, "the adapter's stamp");
    std::fs::remove_file(dir.path().join("stamp")).unwrap();
    std::fs::write(dir.path().join("a-lamp/lamp.box"), "more").unwrap();
    assert_ne!(load(&boxes(dir.path())).fingerprint(&[&Boxes]), print, "a file of the folder");
}

#[test]
fn folders_without_a_manifest_are_copied_in_when_an_adapter_knows_them() {
    let dir = tempfile::tempdir().unwrap();
    let (from, mods) = (dir.path().join("downloads"), dir.path().join("mods"));
    bare(&from.join("lamp"), &[("lamp.box", ""), ("art/a", "")]);
    bare(&from.join("nothing"), &[("readme", "")]);
    put(&from, "rope", "", &[]);
    assert_eq!(add_mods(&from.join("lamp"), &mods, &[]).unwrap(), AddedMods::default(), "nobody knows it");
    let one = add_mods(&from.join("lamp"), &mods, &[&Boxes]).unwrap();
    assert_eq!((one.added, mods.join("lamp/art/a").is_file()), (vec!["lamp".to_owned()], true));
    let all = add_mods(&from, &mods, &[&Boxes]).unwrap();
    assert_eq!(all, AddedMods { added: vec!["rope".into()], there: vec!["lamp".into()] });
    assert!(boxes(&mods).get(&id("lamp.box")).is_some());
}
