//! Downloads: archives and what is refused of them.

use std::fs;
use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;

use crate::{ModRepository, add_archives, add_mods, is_numbered};

pub(crate) const LAMP: &str = "id = \"lamp\"\nname = \"Lamp\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\n";

pub(crate) fn zip(path: &Path, files: &[(&str, &str)]) {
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
    // Cut off in its last file: the first one is not kept either.
    let whole = bytes(LAMP_RAR5);
    fs::write(dir.path().join("cut.rar"), &whole[..whole.len() - 30]).unwrap();
    assert!(refused("cut.rar").contains("unpack it yourself"));
    fs::write(dir.path().join("Lamp.part1.rar"), bytes(ONE_OF_MANY_RAR)).unwrap();
    assert!(refused("Lamp.part1.rar").contains("one of several"));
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

/// The mod [`LAMP`] with `assets/lamp.txt`, packed by `sevenz-rust2` 0.27 (LZMA2).
const LAMP_7Z: &str = "377abcaf271c0004e68a502057000000000000006b0000000000000023fe65740100496964203d20226c616d70220a6e616d65203d20224c616d70220a76657273696f6e203d2022312e302e30220a5b636f6e74656e745d0a617373657473203d205b22617373657473225d0a000100046c69676874000104060002094e090a01090cdee833174f4500070b0200012121011601212101160c4a0500080a01cf7950b7f75c1a6b000005021133006d006f0064002e0074006f006d006c0000006100730073006500740073002f006c0061006d0070002e0074007800740000000000";

/// The mod [`LAMP`] with a longer `assets/lamp.txt`, solid, packed by `rars` 0.13.6 as RAR 2.9 and as RAR 5; and the first of several files.
const LAMP_RAR4: &str = "526172211a07003bd07308000d00000000000000c0757a00c024001c0000001c00000000c0ed3c8d000000001d3004000000000052415253726172732f302e31332e360a6d61726b65722d736368656d613d310afa8d74208028003b0000004a00000000cf7950b7000000001d330800200000006d6f642e746f6d6ca71868f93abd5e9f196ead8ff21baecf5f08ac6af793329d56bd973cbb5c3b9b31e9c0f46062d442e8212a61837f9ffefb50b02439cd6507466c00b7407430802f000f000000f000000000dabcb483000000001d330f00200000006173736574732f6c616d702e74787487ad21e62d1403cf885b53365ace00c43d7b00400700";
const LAMP_RAR5: &str = "526172211a070100dcde5e3503010004bf01da6c1103061c041c00c0ed3c8d00000452415253726172732f302e31332e360a6d61726b65722d736368656d613d310ae56011e71602024b044a20cf7950b7800300086d6f642e746f6d6cc4d6482455333f933bd6148fe00c7300781cc0d8e8448a8611a7089137ca654c9917bdd9e70763b7e4e863a4c7609930baddfefabe3df2da0da5394c1578cb42b45891dd61ce8751fd0b104bc2f18d1e02021604f00120dabcb483c003000f6173736574732f6c616d702e747874c78e133332fc324a8bb0243c1fe97c85bc5766ae742319b23a3503050000";
const ONE_OF_MANY_RAR: &str = "526172211a070100532a344503010001bf01da6c1103061c041c00c0ed3c8d00000452415253726172732f302e31332e360a6d61726b65722d736368656d613d310adf597b8b170212c60104840720d43fc1bf0000086d6f642e746f6d6c0707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707070707078f823d4203050001";

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

pub(crate) fn lamp_7z() -> Vec<u8> {
    bytes(LAMP_7Z)
}

pub(crate) fn lamp_rars() -> [Vec<u8>; 2] {
    [LAMP_RAR4, LAMP_RAR5].map(bytes)
}

#[test]
fn a_rar_is_read_too() {
    let dir = tempfile::tempdir().unwrap();
    for (n, packed) in lamp_rars().into_iter().enumerate() {
        let (file, mods) = (dir.path().join(format!("Lamp {n}.rar")), dir.path().join("mods"));
        fs::write(&file, packed).unwrap();
        assert_eq!(add_mods(&file, &mods, &[]).unwrap().added, [format!("Lamp {n}")]);
        assert_eq!(fs::read_to_string(mods.join(format!("Lamp {n}/mod.toml"))).unwrap(), LAMP);
        assert_eq!(fs::read_to_string(mods.join(format!("Lamp {n}/assets/lamp.txt"))).unwrap(), "light ".repeat(40));
    }
}

#[test]
fn a_7z_is_read_too() {
    let dir = tempfile::tempdir().unwrap();
    let (file, mods) = (dir.path().join("Lamp.7Z"), dir.path().join("mods"));
    fs::write(&file, lamp_7z()).unwrap();
    assert_eq!(add_mods(&file, &mods, &[]).unwrap().added, ["Lamp"]);
    assert_eq!(fs::read_to_string(mods.join("Lamp/mod.toml")).unwrap(), LAMP);
    assert_eq!(fs::read_to_string(mods.join("Lamp/assets/lamp.txt")).unwrap(), "light");
}
