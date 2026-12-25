//! Downloads: archives and what is refused of them.

use std::fs;
use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;

use crate::{ModRepository, add_archives, add_mods, is_numbered};

const LAMP: &str = "id = \"lamp\"\nname = \"Lamp\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\n";

fn zip(path: &Path, files: &[(&str, &str)]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn an_archive_becomes_a_folder_of_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let (file, mods) = (dir.path().join("down/Lamp 1.2.zip"), dir.path().join("mods"));
    // Some packers write the other slash.
    zip(&file, &[("mod.toml", LAMP), ("assets\\a\\lamp.txt", "light")]);
    let done = add_mods(&file, &mods, &[]).unwrap();
    assert_eq!(done.added, ["Lamp 1.2"]);
    assert_eq!(fs::read_to_string(mods.join("Lamp 1.2/assets/a/lamp.txt")).unwrap(), "light");
    assert_eq!(add_mods(&file, &mods, &[]).unwrap().there, ["Lamp 1.2"]);
    assert_eq!(ModRepository::scan(&[mods], &[]).manifests().len(), 1);
}

#[test]
fn nothing_stays_of_an_archive_that_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mods = dir.path().join("mods");
    let refused = |name: &str| {
        let words = add_mods(&dir.path().join(name), &mods, &[]).unwrap_err().to_string();
        assert_eq!((fs::read_dir(&mods).unwrap().count(), mods.with_extension("part").exists()), (0, false), "{name}");
        words
    };
    zip(&dir.path().join("out.zip"), &[("mod.toml", LAMP), ("../evil.txt", "x")]);
    assert!(refused("out.zip").contains("outside its folder"));
    assert!(!dir.path().join("evil.txt").exists());
    zip(&dir.path().join("empty.zip"), &[("readme.txt", "x")]);
    assert_eq!(refused("empty.zip"), "no mod was found in it");
    for name in ["torn.zip", "torn.7z"] {
        fs::write(dir.path().join(name), b"PK rubbish").unwrap();
        assert!(!refused(name).is_empty());
    }
    fs::write(dir.path().join("old.rar"), b"Rar!").unwrap();
    assert!(refused("old.rar").contains("unpack it yourself"));
}

#[test]
fn archives_in_the_mods_folder_are_unpacked_once() {
    let dir = tempfile::tempdir().unwrap();
    zip(&dir.path().join("Lamp.zip"), &[("mod.toml", LAMP), ("assets/a.txt", "")]);
    fs::write(dir.path().join("half.7z"), b"7z").unwrap();
    let told = add_archives(dir.path(), &[]);
    assert!(told.len() == 1 && told[0].starts_with("half.7z: "), "{told:?}");
    assert!(dir.path().join("Lamp/mod.toml").is_file());
    fs::remove_file(dir.path().join("Lamp/assets/a.txt")).unwrap();
    add_archives(dir.path(), &[]);
    assert!(!dir.path().join("Lamp/assets/a.txt").exists(), "what is there is the player's");
}

#[test]
fn a_part_is_numbered() {
    let numbered = ["00 Core", "01_Lite", "10-Maps"].map(is_numbered);
    assert_eq!((numbered, ["Core", "2 Rocks", "2024", "00"].map(is_numbered)), ([true; 3], [false; 4]));
}
