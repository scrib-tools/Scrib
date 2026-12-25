//! Broken manifests, profiles, archives and mod folders (`sf_damage`).

use std::fs;
use std::path::Path;

use semver::Version;
use sf_damage::Broken;
use sf_records::RecordId;

use crate::archive::unpack_up_to;
use crate::tests_archive::{LAMP, lamp_7z, lamp_rars, zip};
use crate::{ContentAdapter, IssueKind, MANIFEST_FILE, ModId, ModManifest, ModRepository, NativeRecords, Profile, load_profile, unpack};

const MANIFEST: &str = "id = \"x.lamps\"\nname = \"Lamps\"\nversion = \"1.2.0\"\napi = \"^0.1\"\nload_after = [\"x.base\"]\n\n[dependencies]\n\"x.base\" = \">=1, <3\"\n\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n\n[texture]\nnormal_y = \"up\"\nsuffixes = { _normal = \"_n\" }\n";
const PROFILE: &str = "enabled = [\"x.base\", \"x.lamps\"]\n\n[settings.\"x.lamps\"]\nbright = 1.5\n\n[bindings.ui]\nconfirm = { kbm = [\"key:Space\"] }\n\n[limits]\nmemory_mib = 64\n";

/// A file as it lies in a folder, so the error has its name.
fn read(bytes: &[u8], name: &str, load: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    fs::write(&path, bytes).unwrap();
    load(&path).inspect_err(|e| assert!(e.contains(name), "{e}"))
}

fn run(cases: u64, seed: u64) {
    let broken = |name| Broken::new(name).seed(seed).cases(cases);
    broken("sf_mods: manifest").text(MANIFEST, |b| read(b, "mod.toml", |p| ModManifest::load_dir(p.parent().unwrap()).map(drop).map_err(|e| e.to_string())));
    broken("sf_mods: profile").text(PROFILE, |b| read(b, "x.toml", |p| Profile::load(p).map(drop).map_err(|e| e.to_string())));
}

#[test]
fn a_broken_file_is_an_error_with_its_name() {
    run(1200, 1);
}

#[test]
#[ignore = "measurement: the long run over broken manifests and profiles, minutes"]
fn long_run() {
    run(50_000, 2);
}

/// Unpacks a file of these bytes; whatever it says, nothing lands beside the folder it goes into.
fn unpacked(bytes: &[u8], name: &str) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(name);
    fs::write(&file, bytes).unwrap();
    let read = unpack_up_to(&file, &dir.path().join("in/mod"), 1 << 20);
    let beside = fs::read_dir(dir.path()).unwrap().count() + fs::read_dir(dir.path().join("in")).unwrap().count();
    assert_eq!(beside, 3, "something was written outside the folder");
    read.map_err(|e| e.to_string())
}

fn a_zip() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lamp.zip");
    zip(&file, &[(MANIFEST_FILE, LAMP), ("assets/lamp.txt", &"light ".repeat(200)), ("assets/a/none.txt", "")]);
    fs::read(file).unwrap()
}

fn zips(cases: u64, seed: u64) {
    Broken::new("sf_mods: zip").seed(seed).cases(cases).bytes(&a_zip(), |b| unpacked(b, "lamp.zip"));
}

fn sevens(cases: u64, seed: u64) {
    Broken::new("sf_mods: 7z").seed(seed).cases(cases).bytes(&lamp_7z(), |b| unpacked(b, "lamp.7z"));
}

fn rars(cases: u64, seed: u64) {
    for packed in lamp_rars() {
        Broken::new("sf_mods: rar").seed(seed).cases(cases).bytes(&packed, |b| unpacked(b, "lamp.rar"));
    }
}

#[test]
fn a_broken_rar_is_an_error() {
    rars(600, 1);
}

#[test]
#[ignore = "measurement: the long run over broken rar files"]
fn long_run_rar() {
    rars(50_000, 2);
}

#[test]
fn a_broken_zip_is_an_error() {
    zips(1200, 1);
}

#[test]
fn a_broken_7z_is_an_error() {
    sevens(1200, 1);
}

#[test]
#[ignore = "measurement: the long run over broken zip files"]
fn long_run_zip() {
    zips(50_000, 2);
}

#[test]
#[ignore = "measurement: the long run over broken 7z files"]
fn long_run_7z() {
    sevens(50_000, 2);
}

#[test]
fn an_archive_that_unpacks_to_more_than_there_is_room_for_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("much.zip");
    zip(&file, &[("a.txt", &"0".repeat(600)), ("b.txt", &"0".repeat(600))]);
    let into = dir.path().join("mod");
    assert!(unpack_up_to(&file, &into, 1000).unwrap_err().to_string().contains("more than"));
    let written: u64 = fs::read_dir(&into).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
    assert!(written <= 1001, "{written}");
    unpack(&file, &into).unwrap();
}

/// A mod whose record files are these.
fn write_mod(mods: &Path, id: &str, files: &[(&str, &[u8])]) {
    let manifest = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"data\"]\nrecords = [\"records/\"]\n"
    );
    fs::create_dir_all(mods.join(id).join("data/records")).unwrap();
    fs::write(mods.join(id).join(MANIFEST_FILE), manifest).unwrap();
    for (name, bytes) in files {
        fs::write(mods.join(id).join("data/records").join(name), bytes).unwrap();
    }
}

/// Registers the one kind the test's records have.
struct Lamps;

impl ContentAdapter for Lamps {
    fn name(&self) -> &'static str {
        "lamps"
    }
    fn register_kinds(&self, db: &mut sf_records::RecordDb) {
        db.register_serde::<f32>("lamp").unwrap();
    }
}

#[test]
fn broken_files_of_a_mod_are_named_and_the_rest_loads() {
    let dir = tempfile::tempdir().unwrap();
    let mods = dir.path();
    let good = |id: &str| format!("[define(kind: \"lamp\", id: \"{id}\", value: 2.0)]").into_bytes();
    let broken: [(&str, Vec<u8>); 6] = [
        ("empty.ron", Vec::new()),
        ("cut.ron", good("cut")[..30].to_vec()),
        ("deep.ron", b"[".repeat(100_000)),
        ("cut.toml", b"[[define]]\nkind = \"lam".to_vec()),
        ("deep.toml", [b"a = ".to_vec(), b"[".repeat(100_000)].concat()),
        ("bytes.ron", vec![0xff, 0xfe, 0, 1]),
    ];
    let mut files: Vec<(&str, &[u8])> = broken.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let (first, last) = (good("first"), good("last"));
    files.extend([("a_first.ron", first.as_slice()), ("z_last.ron", last.as_slice())]);
    write_mod(mods, "torn", &files);
    let other = good("other");
    write_mod(mods, "whole", &[("lamp.ron", &other)]);
    // Its manifest is no text at all.
    fs::create_dir_all(mods.join("lost")).unwrap();
    fs::write(mods.join("lost").join(MANIFEST_FILE), [0xff, 0, 0x80]).unwrap();

    let adapters: [&dyn ContentAdapter; 2] = [&Lamps, &NativeRecords];
    let repo = ModRepository::scan(&[mods.to_path_buf()], &adapters);
    let id = |s| ModId::new(s).unwrap();
    let loaded = load_profile(&repo, &Profile::new("p", ["torn", "whole"].map(id)), &adapters, &Version::new(0, 1, 0));

    for lamp in ["first", "last", "other"] {
        assert_eq!(loaded.records.get::<f32>(&RecordId::new(lamp)), Some(&2.0), "{lamp}");
    }
    let torn = id("torn");
    let mut named: Vec<&str> = loaded.report.issues_for(Some(&torn)).filter_map(|i| match &i.kind {
        IssueKind::RecordFile { path, .. } => path.rsplit('/').next(),
        _ => None,
    }).collect();
    named.sort_unstable();
    let mut wanted: Vec<&str> = broken.iter().map(|(n, _)| *n).collect();
    wanted.sort_unstable();
    assert_eq!(named, wanted);
    let told = loaded.report.render(None);
    assert!(told.contains("lost"), "{told}");
}
