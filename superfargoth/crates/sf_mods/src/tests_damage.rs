//! Broken manifests and profiles (`sf_damage`).

use sf_damage::Broken;

use crate::{ModManifest, Profile};

const MANIFEST: &str = "id = \"x.lamps\"\nname = \"Lamps\"\nversion = \"1.2.0\"\napi = \"^0.1\"\nload_after = [\"x.base\"]\n\n[dependencies]\n\"x.base\" = \">=1, <3\"\n\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n\n[texture]\nnormal_y = \"up\"\nsuffixes = { _normal = \"_n\" }\n";
const PROFILE: &str = "enabled = [\"x.base\", \"x.lamps\"]\n\n[settings.\"x.lamps\"]\nbright = 1.5\n\n[bindings.ui]\nconfirm = { kbm = [\"key:Space\"] }\n\n[limits]\nmemory_mib = 64\n";

/// A file as it lies in a folder, so the error has its name.
fn read(bytes: &[u8], name: &str, load: impl Fn(&std::path::Path) -> Result<(), String>) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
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
