//! Mods' folders without a `mod.toml`, beside a made-up install.

use std::fs;

use sf_mods::{ModList, add_mods};
use sf_records::RecordId;
use tes3::esp::{Header, Plugin, Region, Static};

use super::*;

fn plugin(masters: &[&str], records: Vec<TES3Object>) -> Vec<u8> {
    let header = Header { masters: masters.iter().map(|m| ((*m).to_owned(), 0)).collect(), ..Header::default() };
    Plugin { objects: std::iter::once(header.into()).chain(records).collect() }.save_bytes().unwrap()
}

/// A content file whose `rock` has the mesh `mesh`.
fn rock(masters: &[&str], mesh: &str) -> Vec<u8> {
    plugin(masters, vec![Static { id: "rock".into(), mesh: mesh.into(), ..Static::default() }.into()])
}

fn bsa(path: &Path, files: &[(&str, &str)]) {
    let mut builder = tes3::bsa::Builder::new();
    for (name, data) in files {
        builder.insert(name.as_bytes().to_vec(), data.as_bytes()).unwrap();
    }
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    builder.save_path(path).unwrap();
}

struct Game(tempfile::TempDir);

impl Game {
    fn new() -> Self {
        let game = Self(tempfile::tempdir().unwrap());
        game.put("Data Files/Morrowind.esm", &rock(&[], "game.nif"));
        game.put("Data Files/Coast.esp", &rock(&["Morrowind.esm"], "coast.nif"));
        game.put("Data Files/Textures/wall.dds", b"game");
        game.put("Morrowind.ini", b"[Game Files]\nGameFile0=Morrowind.esm\nGameFile1=Coast.esp\n[Archives]\nArchive 0=Extra.bsa\n");
        bsa(&game.at("Data Files/Morrowind.bsa"), &[("textures\\g.dds", "game")]);
        bsa(&game.at("Data Files/Extra.bsa"), &[("textures\\e.dds", "game")]);
        game
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), bytes).unwrap();
    }

    fn open(&self) -> Mods {
        let install = MorrowindInstall::open(self.0.path()).unwrap();
        Mods::open(MwAdapter::new(install, Vec::new()), UserDirs::new(self.at("user")), DEFAULT_PROFILE).unwrap()
    }

    /// With every mod of the player's list on.
    fn load(&self) -> (Mods, LoadedProfile) {
        let mut mods = self.open();
        let mut list = ModList::new(&mods.repo, &mods.profile, []);
        let ids: Vec<_> = list.rows().map(|r| r.id.clone()).collect();
        for id in &ids {
            list.set(id, true, &mods.repo);
        }
        list.apply(&mut mods.profile);
        let loaded = mods.load(&Version::new(0, 1, 0));
        (mods, loaded)
    }
}

fn ids(loaded: &LoadedProfile) -> Vec<&str> {
    loaded.mods.iter().map(|m| m.id().as_str()).collect()
}

fn mesh(loaded: &LoadedProfile) -> String {
    loaded.records.get::<Static>(&RecordId::new("rock")).unwrap().mesh.clone()
}

fn read(loaded: &LoadedProfile, path: &str) -> String {
    String::from_utf8(loaded.vfs.read(&VfsPath::new(path).unwrap()).unwrap()).unwrap()
}

fn errors(loaded: &LoadedProfile) -> Vec<String> {
    loaded.report.issues.iter().filter(|i| i.severity() == sf_mods::Severity::Error).map(|i| format!("{:?} {}", i.mod_id, i.kind)).collect()
}

#[test]
fn a_folder_with_one_content_file_is_a_mod_over_the_loose_data() {
    let game = Game::new();
    let sail = Region { id: "Sail Region".into(), ..Region::default() };
    let records = vec![Static { id: "rock".into(), mesh: "sail.nif".into(), ..Static::default() }.into(), sail.into()];
    game.put("user/mods/Sail 1.2/data files/Sail.ESP", &plugin(&["Morrowind.esm"], records));
    game.put("user/mods/Sail 1.2/data files/textures/Wall.dds", b"sail");
    // The same file name as one of the install's.
    bsa(&game.at("user/mods/Sail 1.2/data files/Extra.bsa"), &[("textures\\e.dds", "sail"), ("textures\\wall.dds", "packed")]);
    let (mods, loaded) = game.load();
    assert_eq!(ids(&loaded), ["mw", "morrowind.esm", "coast.esp", "morrowind-data", "morrowind-weather", "sail.esp"]);
    assert_eq!(errors(&loaded), [""; 0]);
    assert_eq!((mesh(&loaded).as_str(), read(&loaded, "textures/wall.dds").as_str(), read(&loaded, "textures/e.dds").as_str()), ("sail.nif", "sail", "sail"));
    assert!(loaded.vfs.stats().iter().any(|s| s.label == "sail.esp:Extra.bsa"));
    assert!(loaded.records.get::<mw_weather::sf_weather::Climate>(&mw_weather::climate_id("Sail Region")).is_some(), "the weather came before it");

    let print = mods.fingerprint(&loaded);
    let again = || game.load();
    assert_eq!(again().0.fingerprint(&again().1), print);
    drop((mods, loaded)); // Windows writes no file that is still open
    bsa(&game.at("user/mods/Sail 1.2/data files/Extra.bsa"), &[("textures\\e.dds", "another")]);
    let (mods, loaded) = again();
    let changed = mods.fingerprint(&loaded);
    assert_ne!(changed, print);
    drop((mods, loaded));
    game.put("user/mods/Sail 1.2/data files/Sail.ESP", &rock(&[], "x.nif"));
    let (mods, loaded) = again();
    assert_ne!(mods.fingerprint(&loaded), changed);
}

#[test]
fn several_content_files_are_choices_and_one_the_install_has_does_not_win() {
    let game = Game::new();
    game.put("user/mods/Tide/Tide A.esp", &rock(&["Tide.esm"], "a.nif"));
    game.put("user/mods/Tide/Tide.esm", &rock(&["Morrowind.esm"], "tide.nif"));
    game.put("user/mods/Tide/Coast.esp", &rock(&[], "wrong.nif"));
    game.put("user/mods/Tide/Broken.esp", b"TES3\xff\xff\xff\xffrubbish");
    game.put("user/mods/Tide/Icons/i.dds", b"tide");
    game.put("user/mods/Lost.d/Lost.esp", &rock(&["Nowhere.esm"], "lost.nif"));
    game.put("user/mods/Only Art/Meshes/m.nif", b"art");
    let mods = game.open();
    let list = ModList::new(&mods.repo, &mods.profile, []);
    let new: Vec<_> = list.rows().filter(|r| r.new).map(|r| (r.id.as_str(), r.on)).collect();
    assert_eq!(new, [("lost.esp", true), ("only_art", true), ("tide", true), ("tide.esm", false), ("broken.esp", false), ("tide_a.esp", false)]);
    let wants = list.rows().find(|r| r.id.as_str() == "lost.esp").unwrap();
    assert_eq!(wants.needs.iter().map(ModId::as_str).collect::<Vec<_>>(), ["nowhere.esm"]);
    assert_eq!(wants.absent, ["Nowhere.esm"], "by the file's own name");

    let (_, loaded) = game.load();
    assert_eq!(ids(&loaded)[5..], ["only_art", "tide", "tide.esm", "tide_a.esp"]);
    assert_eq!((mesh(&loaded).as_str(), read(&loaded, "meshes/m.nif").as_str()), ("a.nif", "art"));
    let errors = errors(&loaded);
    for word in ["installed twice", "unreadable header", "requires nowhere.esm"] {
        assert!(errors.iter().any(|e| e.contains(word)), "{word}: {errors:?}");
    }
    fs::remove_file(game.at("user/mods/Tide/Tide A.esp")).unwrap();
    fs::remove_file(game.at("user/mods/Tide/Tide.esm")).unwrap();
    assert_eq!(mesh(&game.load().1), "coast.nif", "the install's own file, not the folder's");
}

#[test]
fn an_install_file_that_needs_a_folders_loads_after_it() {
    let game = Game::new();
    game.put("Data Files/Coast.esp", &rock(&["Harbour.esm"], "coast.nif"));
    game.put("user/mods/h/Harbour.esm", &rock(&["Quay.esm"], "harbour.nif"));
    game.put("user/mods/q/Quay.esm", &rock(&["Morrowind.esm"], "quay.nif"));
    let (_, loaded) = game.load();
    assert_eq!((errors(&loaded), mesh(&loaded)), (vec![], "coast.nif".into()));
    assert_eq!(loaded.mods.len(), 7);
}

#[test]
fn what_is_copied_in_is_what_is_listed_and_a_game_is_no_mod() {
    let game = Game::new();
    game.put("down/pack.zip", b"");
    game.put("down/Lamp/Textures/l.dds", b"");
    game.put("down/Lamp/readme.txt", b"");
    let mods = game.open();
    let add = |folder: &str| add_mods(&game.at(folder), &game.at("user/mods"), &mods.adapters()).unwrap().added;
    assert_eq!(add("Data Files/Textures"), [""; 0]);
    assert_eq!(add("Data Files"), [""; 0], "the game itself");
    assert_eq!(add("down"), ["Lamp"], "not the archives beside it");
    assert!(game.open().repo.get(&ModId::new("lamp").unwrap()).is_some());
}

#[test]
fn numbered_parts_are_choices_and_one_that_leans_on_scripts_asks_first() {
    let game = Game::new();
    let land = "user/mods/Far Land 26.11/Far Land";
    game.put(&format!("{land}/00 Core/Data Files/Land.esm"), &rock(&["Morrowind.esm"], "land.nif"));
    game.put(&format!("{land}/00 Core/Data Files/MWSE/mods/a.lua"), b"");
    game.put(&format!("{land}/00 Core/Data Files/MWSE/mods/b.lua"), b"");
    game.put(&format!("{land}/01 Factions/Factions.esp"), &rock(&["Land.esm"], "factions.nif"));
    game.put(&format!("{land}/02 Maps/Textures/wall.dds"), b"maps");
    game.put(&format!("{land}/03 Distance/mge3/x.fx"), b"");
    game.put(&format!("{land}/docs/readme.txt"), b"");
    let mods = game.open();
    let list = ModList::new(&mods.repo, &mods.profile, []);
    let new: Vec<_> = list.rows().filter(|r| r.new).map(|r| (r.name.as_str(), r.on)).collect();
    assert_eq!(new, [("Land.esm (00 Core)", false), ("Factions.esp (01 Factions)", false), ("Far Land 26.11: 02 Maps", false)]);
    let core = list.rows().find(|r| r.id.as_str() == "land.esm").unwrap();
    assert_eq!(core.unused, ["Not used: scripts for MWSE. What they add is missing (2 files)", "Not used: files for MGE XE (1 file)"]);
    assert_eq!((core.asks, core.errors.len()), (true, 0));
    // One download, one row; switched on as a whole it is its first part.
    let blocks = list.downloads();
    let land = blocks.iter().find(|b| b.len() == 3).unwrap();
    assert!(land.iter().all(|r| r.download.as_deref() == Some(game.at("user/mods/Far Land 26.11").as_path())));
    let id = land[0].id.clone();
    let mut list = list;
    assert!(list.set_download(&id, true, &mods.repo));
    assert_eq!(list.rows().filter(|r| r.on && r.download.is_some()).map(|r| r.id.as_str()).collect::<Vec<_>>(), ["land.esm"]);
    let all: Vec<ModId> = list.downloads().into_iter().find(|b| b.len() == 3).unwrap().iter().map(|r| r.id.clone()).collect();
    for id in &all {
        list.set(id, true, &mods.repo);
    }
    // Off and on again: as it was.
    assert!(list.set_download(&id, false, &mods.repo) && list.set_download(&id, true, &mods.repo));
    assert!(all.iter().all(|id| list.rows().any(|r| r.id == *id && r.on)));
    let (_, loaded) = game.load();
    assert_eq!((errors(&loaded), mesh(&loaded), read(&loaded, "textures/wall.dds")), (vec![], "factions.nif".into(), "maps".into()));
}

#[test]
fn the_same_content_file_in_two_parts_is_one_or_the_other() {
    let game = Game::new();
    game.put("user/mods/Stone/Full/Stone.esp", &rock(&["Morrowind.esm"], "full.nif"));
    game.put("user/mods/Stone/Lite/Stone.esp", &rock(&["Morrowind.esm"], "lite.nif"));
    let mut mods = game.open();
    let mut list = ModList::new(&mods.repo, &mods.profile, []);
    let [full, lite] = ["stone.esp", "stone.esp-lite"].map(|id| ModId::new(id).unwrap());
    let on = |list: &ModList, id: &ModId| list.rows().find(|r| r.id == *id).unwrap().on;
    assert!(on(&list, &full) && !on(&list, &lite));
    list.set(&lite, true, &mods.repo);
    assert_eq!(list.rows().find(|r| r.id == lite).unwrap().refuses, std::slice::from_ref(&full));
    list.set(&full, false, &mods.repo);
    list.apply(&mut mods.profile);
    let loaded = mods.load(&Version::new(0, 1, 0));
    assert_eq!((errors(&loaded), mesh(&loaded).as_str()), (vec![], "lite.nif"));
}

#[test]
fn a_folder_of_downloads_is_several_mods_and_what_cannot_run_is_told() {
    let game = Game::new();
    game.put("down/Lamp/Textures/l.dds", b"");
    game.put("down/Rope/Textures/r.dds", b"");
    game.put("only/Tent/MWSE/mods/tent/main.lua", b"");
    let mods = game.open();
    let add = |folder: &str| add_mods(&game.at(folder), &game.at("user/mods"), &mods.adapters());
    assert_eq!(add("down").unwrap().added, ["Lamp", "Rope"]);
    game.put("user/mods/Tent/MWSE/mods/tent/main.lua", b"");
    let told = game.open().repo.issues.iter().map(|i| i.kind.to_string()).collect::<Vec<_>>();
    assert!(told.iter().any(|t| t.contains("MWSE")), "{told:?}");
}

fn new_rows(game: &Game) -> Vec<(String, bool)> {
    let mods = game.open();
    ModList::new(&mods.repo, &mods.profile, []).rows().filter(|r| r.new).map(|r| (r.name.clone(), r.on)).collect()
}

fn named(rows: &[(&str, bool)]) -> Vec<(String, bool)> {
    rows.iter().map(|(name, on)| ((*name).to_owned(), *on)).collect()
}

#[test]
fn choices_in_folders_inside_folders_are_offered() {
    let game = Game::new();
    let town = "user/mods/Town";
    game.put(&format!("{town}/01 Core/Town.esp"), &rock(&["Morrowind.esm"], "town.nif"));
    game.put(&format!("{town}/01 Core/Extra/01 Lamps/Textures/lamp.dds"), b"lamps");
    game.put(&format!("{town}/02 Options/01 Snow/Textures/wall.dds"), b"snow");
    game.put(&format!("{town}/02 Options/02 Moss/MWSE/a.lua"), b"");
    game.put(&format!("{town}/02 Options/02 Moss/Textures/wall.dds"), b"moss");
    game.put(&format!("{town}/Patches/For Coast/Coast Patch.esp"), &rock(&["Coast.esp", "Town.esp"], "patch.nif"));
    game.put(&format!("{town}/Patches/For Others/Icons/i.dds"), b"");
    game.put(&format!("{town}/Sources/Paint/Textures/raw.dds"), b"one plain folder in another is no choice");
    let rows = [
        ("Town.esp (01 Core)", true),
        ("Town: 01 Core/Extra/01 Lamps", false),
        ("Town: 02 Options/01 Snow", false),
        ("Town: 02 Options/02 Moss", false),
        ("Coast Patch.esp (Patches/For Coast)", false),
        ("Town: Patches/For Others", false),
    ];
    assert_eq!(new_rows(&game), named(&rows));
    let mods = game.open();
    let list = ModList::new(&mods.repo, &mods.profile, []);
    let told: Vec<_> = list.rows().filter(|r| !r.unused.is_empty()).map(|r| r.name.as_str()).collect();
    assert_eq!(told, ["Town: 02 Options/02 Moss"], "beside the part it belongs to, once");
    let (_, loaded) = game.load();
    assert_eq!((errors(&loaded), mesh(&loaded), read(&loaded, "textures/wall.dds")), (vec![], "patch.nif".into(), "moss".into()));
    assert_eq!(read(&loaded, "textures/lamp.dds"), "lamps");
}

#[test]
fn choices_beside_a_whole_mod_are_offered_and_a_folder_of_downloads_is_none() {
    let game = Game::new();
    game.put("user/mods/Well/Well.esp", &rock(&["Morrowind.esm"], "well.nif"));
    game.put("user/mods/Well/Optional/01 Rust/Textures/wall.dds", b"rust");
    game.put("user/mods/Well/Optional/Plain/Textures/wall.dds", b"plain");
    assert_eq!(new_rows(&game), named(&[("Well.esp", true), ("Well: Optional/01 Rust", false)]));
    let (_, loaded) = game.load();
    assert_eq!((errors(&loaded), read(&loaded, "textures/wall.dds")), (vec![], "rust".into()));

    game.put("down/Bridge/00 Core/Textures/b.dds", b"");
    game.put("down/Bridge/01 Rope/Textures/b.dds", b"");
    game.put("down/Holiday/photo.jpg", b"");
    let mods = game.open();
    assert_eq!(add_mods(&game.at("down"), &game.at("user/mods"), &mods.adapters()).unwrap().added, ["Bridge"]);
}

#[test]
fn an_add_on_of_openmw_is_a_content_file_and_beside_another_a_choice() {
    let game = Game::new();
    game.put("user/mods/Pier/Pier.omwaddon", &rock(&["Morrowind.esm"], "pier.nif"));
    game.put("user/mods/Raft/Raft.OMWADDON", &rock(&["Morrowind.esm"], "add_on.nif"));
    game.put("user/mods/Raft/Raft.esp", &rock(&["Morrowind.esm"], "raft.nif"));
    game.put("user/mods/Raft/raft.omwscripts", b"");
    assert_eq!(new_rows(&game), named(&[("Pier.omwaddon", true), ("Raft", true), ("Raft.esp", true), ("Raft.OMWADDON", false)]));
    fs::remove_dir_all(game.at("user/mods/Raft")).unwrap();
    let (_, loaded) = game.load();
    assert_eq!((errors(&loaded), mesh(&loaded).as_str()), (vec![], "pier.nif"));
}

#[test]
fn a_download_moves_as_one_and_its_parts_stay_in_it() {
    let game = Game::new();
    game.put("user/mods/Alp/Textures/a.dds", b"");
    game.put("user/mods/Bay/00 Core/Textures/a.dds", b"");
    game.put("user/mods/Bay/01 More/Textures/a.dds", b"");
    game.put("user/mods/Cap/Textures/a.dds", b"");
    let mods = game.open();
    let mut list = ModList::new(&mods.repo, &mods.profile, []);
    let shown = |list: &ModList| list.rows().filter(|r| r.folder.is_some()).map(|r| r.name.clone()).collect::<Vec<_>>();
    let id = |list: &ModList, name: &str| list.rows().find(|r| r.name == name).unwrap().id.clone();
    let [core, more, cap] = ["Bay: 00 Core", "Bay: 01 More", "Cap"].map(|n| id(&list, n));
    assert!(!list.shift(&core, false, &mods.repo) && !list.shift(&more, true, &mods.repo));
    assert!(list.shift(&cap, false, &mods.repo));
    assert_eq!(shown(&list), ["Alp", "Cap", "Bay: 00 Core", "Bay: 01 More"], "past all of it");
    assert!(list.shift(&core, true, &mods.repo) && list.shift_download(&core, false, &mods.repo));
    assert_eq!(shown(&list), ["Alp", "Bay: 01 More", "Bay: 00 Core", "Cap"]);
}
