//! A person's own tunables folder (`personal`): what it holds, what a second write keeps, and how the
//! mod loads.

use std::path::Path;
use std::sync::Arc;

use semver::Version;
use sf_records::{RecordDb, RecordId};
use sf_tunables::place::parse;
use sf_tunables::presets::{RecordValue, TUNABLE_KIND, TunableRecord};
use sf_tunables::{Lifetime, Spec, Tunables};
use sf_vfs::VfsSource;

use super::*;

const API: Version = Version::new(0, 1, 0);

fn id(s: &str) -> ModId {
    ModId::new(s).unwrap()
}

/// Registers the tunable record kind; brings no mod.
struct Kinds;

impl ContentAdapter for Kinds {
    fn name(&self) -> &'static str {
        "kinds"
    }
    fn discover(&self, _: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        Vec::new()
    }
    fn mount(&self, _: &ModManifest) -> Result<Vec<Arc<dyn VfsSource>>, String> {
        Ok(Vec::new())
    }
    fn register_kinds(&self, db: &mut RecordDb) {
        db.register_serde::<TunableRecord>(TUNABLE_KIND).unwrap();
    }
}

fn store() -> Tunables {
    let mut t = Tunables::default();
    for spec in [
        Spec::float("kite.pull_n", 3.0),
        Spec::bool("kite.tail", true),
        Spec::int("spool.turns", 12),
        Spec::int("host.kite.count", 2),
        Spec::int("host.spool.count", 4),
    ] {
        t.register(spec).unwrap();
    }
    t
}

fn folder(mods: &Path) -> TunablesFolder {
    TunablesFolder { root: mods.join("mine"), id: id("mine"), namespaces: &["host"] }
}

/// The files and their content, by name.
fn texts(folder: &TunablesFolder) -> Vec<(String, String)> {
    let mut out: Vec<_> = std::fs::read_dir(folder.files())
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().into_string().unwrap(), std::fs::read_to_string(e.path()).unwrap()))
        .collect();
    out.sort();
    out
}

/// Puts `new` in the place of the one line `old`.
fn edit(path: &Path, old: &str, new: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.matches(old).count(), 1, "{old:?} in {text}");
    std::fs::write(path, text.replace(old, new)).unwrap();
}

/// A mod folder with one tunables file.
fn write_mod(mods: &Path, mod_id: &str, lines: &str) {
    let dir = mods.join(mod_id).join("data/tunables");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest =
        format!("id = \"{mod_id}\"\nname = \"{mod_id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"data\"]\n");
    std::fs::write(mods.join(mod_id).join(MANIFEST_FILE), manifest).unwrap();
    std::fs::write(dir.join(format!("{mod_id}.toml")), lines).unwrap();
}

fn load(mods: &Path, enabled: &[&str], personal: Option<&str>) -> LoadedProfile {
    let adapters: [&dyn ContentAdapter; 2] = [&Kinds, &NativeRecords];
    let repo = ModRepository::scan(&[mods.to_path_buf()], &adapters);
    let mut profile = Profile::new("test", enabled.iter().map(|m| id(m)));
    profile.personal = personal.map(|p| PersonalMod { id: id(p), baked: ["kite.sail_m".to_owned()].into() });
    load_profile(&repo, &profile, &adapters, &API)
}

fn value(loaded: &LoadedProfile, name: &str) -> Option<RecordValue> {
    loaded.records.get::<TunableRecord>(&RecordId::new(name)).map(|r| r.value.clone())
}

#[test]
fn every_tunable_is_in_exactly_one_file() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = folder(tmp.path());
    folder.create().unwrap();
    let done = folder.refresh(&store());
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    assert_eq!(done.written.len(), 4);
    let texts = texts(&folder);
    let names: Vec<&str> = texts.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["host.kite.toml", "host.spool.toml", "kite.toml", "spool.toml"]);
    for (_, t) in store().iter() {
        let holding = texts.iter().filter(|(_, text)| text.contains(&format!("#{} = ", t.name()))).count();
        assert_eq!(holding, 1, "{}", t.name());
    }
}

#[test]
fn a_second_write_keeps_edits_and_touches_only_what_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = folder(tmp.path());
    folder.create().unwrap();
    let mut store = store();
    folder.refresh(&store);
    let kite = folder.files().join("kite.toml");
    edit(&kite, "#kite.pull_n = 3.0", "kite.pull_n   =  4.50 # tighter\n# my note");
    let manifest = folder.root.join(MANIFEST_FILE);
    edit(&manifest, "My tunables", "Renamed");
    // As an editor that marks UTF-8 saves it.
    let spool = folder.files().join("spool.toml");
    std::fs::write(&spool, format!("\u{feff}{}", std::fs::read_to_string(&spool).unwrap())).unwrap();
    let before = std::fs::read_to_string(&kite).unwrap();

    folder.create().unwrap();
    assert_eq!(folder.refresh(&store).written, std::slice::from_ref(&spool), "the mark goes, once");
    assert!(std::fs::read_to_string(&spool).unwrap().starts_with("## spool"));
    let stamp = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
    let stamps = (stamp(&kite), stamp(&manifest));
    folder.create().unwrap();
    assert!(folder.refresh(&store).written.is_empty());
    assert_eq!((stamp(&kite), stamp(&manifest)), stamps);
    assert_eq!(std::fs::read_to_string(&kite).unwrap(), before);
    assert!(std::fs::read_to_string(&manifest).unwrap().contains("Renamed"));

    store.register(Spec::int("kite.knots", 7)).unwrap();
    assert_eq!(folder.refresh(&store).written, std::slice::from_ref(&kite));
    let after = std::fs::read_to_string(&kite).unwrap();
    assert!(after.starts_with(&before) && after.contains("#kite.knots = 7"), "{after}");
    assert_eq!(texts(&folder).len(), 4, "no temporary file stays");
}

#[test]
fn a_file_that_cannot_be_read_stays_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = folder(tmp.path());
    folder.create().unwrap();
    let kite = folder.files().join("kite.toml");
    let latin = b"kite.pull_n = 9 # tr\xe8s fort\n";
    std::fs::write(&kite, latin).unwrap();
    let done = folder.refresh(&store());
    assert_eq!(done.failed.iter().map(|(p, _)| p).collect::<Vec<_>>(), [&kite]);
    assert_eq!(done.written.len(), 3, "the others are written");
    assert_eq!(std::fs::read(&kite).unwrap(), latin);

    // A file where the folder should be.
    let blocked = TunablesFolder { root: kite, ..folder };
    assert!(blocked.create().is_err());
}

/// The person's line over an earlier mod's, without a word about a conflict; and nothing a bake or a save
/// records about the profile knows the folder.
#[test]
fn the_personal_mod_loads_last_and_leaves_no_trace() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path();
    write_mod(mods, "a", "kite.pull_n = 5\nspool.turns = 1\n");
    write_mod(mods, "z", "spool.turns = 2\n");
    let enabled = ["a", "z"];
    let without = load(mods, &enabled, None);
    let folder = folder(mods);
    folder.create().unwrap();
    folder.refresh(&store());
    edit(&folder.files().join("kite.toml"), "#kite.pull_n = 3.0", "kite.pull_n = 8");
    edit(&folder.files().join("spool.toml"), "#spool.turns = 12", "spool.turns = 3");

    // Picked by the host only; also when the player's list has it, first even.
    for enabled in [&enabled[..], &["mine", "a", "z"]] {
        let with = load(mods, enabled, Some("mine"));
        assert_eq!(with.mods.iter().map(|m| m.id().as_str()).collect::<Vec<_>>(), ["a", "z", "mine"]);
        assert_eq!(value(&with, "kite.pull_n"), Some(RecordValue::Int(8)));
        assert_eq!(value(&with, "spool.turns"), Some(RecordValue::Int(3)));
        assert_eq!(value(&with, "kite.tail"), None, "a commented line sets nothing");
        // `a` and `z` disagree on one value; the folder adds nothing to that.
        assert_eq!((with.report.issues.len(), without.report.issues.len()), (1, 1), "{:?}", with.report.issues);

        let adapters: [&dyn ContentAdapter; 2] = [&Kinds, &NativeRecords];
        assert_eq!(with.fingerprint(&adapters), without.fingerprint(&adapters));
        let shared: Vec<&str> = with.shared_mods().map(|m| m.id().as_str()).collect();
        assert_eq!(shared, without.shared_mods().map(|m| m.id().as_str()).collect::<Vec<_>>());
        assert!(!with.profile.to_toml().unwrap().contains("personal"));
    }

    // A reload knows it too.
    let mut with = load(mods, &enabled, Some("mine"));
    let adapters: [&dyn ContentAdapter; 2] = [&Kinds, &NativeRecords];
    edit(&folder.files().join("kite.toml"), "kite.pull_n = 8", "kite.pull_n = 10.5");
    let (next, _) = with.vfs.rebuild(&|_| true).unwrap();
    with.reload_records(Arc::new(next), &adapters);
    assert_eq!(value(&with, "kite.pull_n"), Some(RecordValue::Float(10.5)));
    assert_eq!(with.report.issues.len(), 1, "{:?}", with.report.issues);

    // Not picked: as if it weren't there.
    let not_picked = load(mods, &enabled, None);
    assert_eq!(value(&not_picked, "kite.pull_n"), Some(RecordValue::Int(5)));
    // Picked but not there: said, and the rest loads.
    let missing = load(mods, &enabled, Some("nobody"));
    assert_eq!(missing.mods.len(), 2);
    assert!(missing.report.issues_for(Some(&id("nobody"))).any(|i| matches!(i.kind, IssueKind::UnknownMod)));
}

/// Every generated value, uncommented, reads back as a line of the file.
#[test]
fn an_uncommented_file_has_no_bad_line() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = folder(tmp.path());
    folder.create().unwrap();
    folder.refresh(&store());
    let lines: usize = texts(&folder)
        .iter()
        .map(|(name, text)| {
            let place = parse(&text.lines().map(|l| if l.starts_with("##") { l } else { l.trim_start_matches('#') }).collect::<Vec<_>>().join("\n"));
            assert!(place.bad.is_empty(), "{name}: {:?}", place.bad);
            place.lines.len()
        })
        .sum();
    assert_eq!(lines, store().len());
}

/// A line for a value a bake uses: not applied from the personal mod, said with its file and line at the start and at
/// a reload, and kept; the same line in any other mod counts.
#[test]
fn a_baked_value_is_not_set_from_the_personal_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path();
    write_mod(mods, "a", "kite.sail_m = 2\n");
    let folder = folder(mods);
    folder.create().unwrap();
    let mut store = store();
    store.register(Spec::float("kite.sail_m", 1.5).lifetime(Lifetime::Bake)).unwrap();
    folder.refresh(&store);
    let kite = folder.files().join("kite.toml");
    let text = std::fs::read_to_string(&kite).unwrap() + "\nKite.sail_m = 4 # wider\nkite.knots = 3\n";
    std::fs::write(&kite, &text).unwrap();
    let skipped = |loaded: &LoadedProfile| loaded.report.issues.iter().map(|i| i.kind.to_string()).collect::<Vec<_>>();
    let at = |text: &str| 1 + text.lines().position(|l| l == "Kite.sail_m = 4 # wider").unwrap();

    let mut with = load(mods, &["a"], Some("mine"));
    assert_eq!((value(&with, "kite.sail_m"), value(&with, "kite.knots")), (Some(RecordValue::Int(2)), Some(RecordValue::Int(3))));
    let said = skipped(&with);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(&format!("tunables/my/kite.toml:{}: kite.sail_m is baked", at(&text))), "{said:?}");

    folder.refresh(&store);
    let text = std::fs::read_to_string(&kite).unwrap();
    std::fs::write(&kite, text.replace("kite.knots = 3", "kite.knots = 5")).unwrap();
    let adapters: [&dyn ContentAdapter; 2] = [&Kinds, &NativeRecords];
    let (next, _) = with.vfs.rebuild(&|_| true).unwrap();
    with.reload_records(Arc::new(next), &adapters);
    assert_eq!((value(&with, "kite.sail_m"), value(&with, "kite.knots")), (Some(RecordValue::Int(2)), Some(RecordValue::Int(5))));
    let said = skipped(&with);
    assert!(said.len() == 1 && said[0].contains(&format!("kite.toml:{}: ", at(&text))), "{said:?}");
}
