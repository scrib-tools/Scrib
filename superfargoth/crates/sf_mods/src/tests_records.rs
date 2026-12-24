//! Native record files through the pipeline: field patches from several mods,
//! conflicts vs merges in the report, positioned errors (mods.md, A2).

#![allow(clippy::float_cmp)] // Values round-trip exactly.

use std::path::Path;
use std::sync::Arc;

use semver::Version;
use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};
use sf_vfs::{MemSource, VfsPath, VfsSource};

use super::*;

const API: Version = Version::new(0, 1, 0);

fn id(s: &str) -> ModId {
    ModId::new(s).unwrap()
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Light {
    name: String,
    radius: f32,
    #[serde(default)]
    color: (f32, f32, f32),
}

/// A content pack that registers `item.light` and ships a base mod whose
/// records are a native RON file in its archive.
struct Pack;

const BASE: &str = r#"[
  define(kind: "item.light", id: "lantern_01", value: (name: "Lantern", radius: 4.0)),
  define(kind: "item.light", id: "lantern_02", value: (name: "Lamp", radius: 2.0)),
]"#;

impl ContentAdapter for Pack {
    fn name(&self) -> &'static str {
        "pack"
    }
    fn discover(&self, _issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let mut base = ModManifest::synthesized(id("base"), "Base", Version::new(1, 0, 0));
        base.content.records = vec!["records/base.ron".into()];
        vec![base]
    }
    fn mount(&self, _manifest: &ModManifest) -> Result<Vec<Arc<dyn VfsSource>>, String> {
        Ok(vec![Arc::new(MemSource::new("base.archive").with("records/base.ron", BASE))])
    }
    fn register_kinds(&self, db: &mut RecordDb) {
        db.register_serde::<Light>("item.light").unwrap();
    }
}

fn write_mod(dir: &Path, mod_id: &str, file: &str, text: &str) {
    let root = dir.join(mod_id);
    std::fs::create_dir_all(root.join("data/records")).unwrap();
    let manifest = format!(
        "id = \"{mod_id}\"\nname = \"{mod_id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n\
         [dependencies]\nbase = \"*\"\n[content]\nassets = [\"data\"]\nrecords = [\"records/{file}\"]\n"
    );
    std::fs::write(root.join(MANIFEST_FILE), manifest).unwrap();
    // An empty name: `records/` itself, the whole folder.
    if !file.is_empty() {
        std::fs::write(root.join("data/records").join(file), text).unwrap();
    }
}

fn set(record: &str, field: &str, value: &str) -> String {
    format!("[patch(kind: \"item.light\", id: \"{record}\", set: {{ \"{field}\": {value} }})]")
}

#[test]
fn native_patches_merge_conflict_and_report_per_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    let a = format!("{}\n{}", set("lantern_01", "radius", "6.0"), set("lantern_02", "radius", "3.0"));
    write_mod(&mods, "a", "a.ron", &a.replace("]\n[", ",\n"));
    write_mod(&mods, "b", "b.toml", "[[patch]]\nkind = \"item.light\"\nid = \"lantern_02\"\nset = { color = [0, 0, 1] }\n");
    write_mod(&mods, "c", "c.ron", &set("lantern_01", "radius", "8.0"));
    write_mod(
        &mods,
        "bad",
        "bad.ron",
        "[\n  patch(kind: \"item.light\", id: \"lantern_01\", set: { \"colour\": (1.0, 0.0, 0.0) }),\n  delete(kind: \"nope\", id: \"x\"),\n]",
    );
    write_mod(&mods, "broken", "broken.ron", "[\n  define(kind: \"item.light\" id: \"x\"),\n]");

    let pack = Pack;
    let adapters: [&dyn ContentAdapter; 2] = [&pack, &NativeRecords];
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &adapters);
    let profile = Profile::new("p", ["base", "a", "b", "c", "bad", "broken"].map(id));
    let loaded = load_profile(&repo, &profile, &adapters, &API);

    let light = |r: &str| loaded.records.get::<Light>(&RecordId::new(r)).unwrap();
    assert_eq!(light("lantern_01").radius, 8.0, "c loads last and wins the contested field");
    assert_eq!((light("lantern_02").radius, light("lantern_02").color), (3.0, (0.0, 0.0, 1.0)), "disjoint fields merge");

    let issues = |m: &str| -> Vec<IssueKind> { loaded.report.issues_for(Some(&id(m))).map(|i| i.kind.clone()).collect() };
    let touches = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter().map(|(s, w)| ((*s).to_owned(), (*w).to_owned())).collect()
    };
    assert_eq!(
        issues("c"),
        [IssueKind::RecordConflict {
            kind: "item.light".into(),
            id: "lantern_01".into(),
            fields: vec!["radius".into()],
            touches: touches(&[("base", "define"), ("a", "patch radius"), ("c", "patch radius")]),
        }]
    );
    assert_eq!(
        issues("b"),
        [IssueKind::RecordMerge {
            kind: "item.light".into(),
            id: "lantern_02".into(),
            touches: touches(&[("base", "define"), ("a", "patch radius"), ("b", "patch color")]),
        }]
    );
    assert!(issues("a").is_empty(), "{:?}", issues("a"));

    // Each failing operation is an error at its position; the file's other ops apply.
    let bad = issues("bad");
    let at: Vec<(Option<u32>, Option<u32>)> = bad
        .iter()
        .map(|k| match k {
            IssueKind::RecordFile { line, column, .. } => (*line, *column),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(at, [(Some(2), Some(64)), (Some(3), Some(3))], "{bad:?}");
    // A syntax error rejects the file at its position.
    assert!(matches!(&issues("broken")[..], [IssueKind::RecordFile { line: Some(2), .. }]), "{:?}", issues("broken"));

    let text = loaded.render_report(None, 5);
    assert!(text.contains("warning [c] record conflict item.light \"lantern_01\" on radius: base (define) -> a (patch radius) -> c (patch radius)"), "{text}");
    assert!(text.contains("info [b] record merge item.light \"lantern_02\""), "{text}");
    assert!(text.contains("record file records/bad.ron:2:64: item.light record \"lantern_01\": field path \"colour\""), "{text}");
}

/// Hot reload (A4): an edited RON patch re-applies after a VFS rebuild, a
/// broken edit replaces the record issues, scripts and assets route elsewhere.
#[test]
fn record_patch_hot_reload_reapplies() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    write_mod(&mods, "a", "a.ron", &set("lantern_01", "radius", "6.0"));
    let data = mods.join("a/data");
    std::fs::create_dir_all(data.join("scripts/a")).unwrap();
    std::fs::write(data.join("scripts/a/main.luau"), "-- v1").unwrap();
    std::fs::create_dir_all(data.join("textures")).unwrap();
    std::fs::write(data.join("textures/x.png"), "v1").unwrap();

    let pack = Pack;
    let adapters: [&dyn ContentAdapter; 2] = [&pack, &NativeRecords];
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &adapters);
    let mut loaded = load_profile(&repo, &Profile::new("p", ["base", "a"].map(id)), &adapters, &API);
    let radius = |l: &LoadedProfile| l.records.get::<Light>(&RecordId::new("lantern_01")).unwrap().radius;
    assert_eq!(radius(&loaded), 6.0);

    // Another length than before: a rebuild sees a change by size and time, and both writes can be in one tick.
    std::fs::write(data.join("records/a.ron"), set("lantern_01", "radius", "9.25")).unwrap();
    std::fs::write(data.join("scripts/a/main.luau"), "-- v2, longer").unwrap();
    std::fs::write(data.join("textures/x.png"), "v2, longer").unwrap();
    let (next, changes) = loaded.vfs.rebuild(&|_| true).unwrap();
    let plan = loaded.route(&changes);
    assert_eq!(plan.records, [(id("a"), VfsPath::new("records/a.ron").unwrap())]);
    assert_eq!(plan.scripts, [VfsPath::new("scripts/a/main.luau").unwrap()]);
    assert_eq!(plan.assets.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["textures/x.png"]);
    assert!(plan.styles.is_empty());

    loaded.reload_records(Arc::new(next), &adapters);
    assert_eq!(radius(&loaded), 9.25, "the edited patch re-applied");
    assert_eq!(loaded.records.get::<Light>(&RecordId::new("lantern_02")).unwrap().radius, 2.0, "base untouched");

    // A broken edit: the error replaces the record issues; the base still loads.
    std::fs::write(data.join("records/a.ron"), "[\n  patch(kind: \"item.light\" id: \"x\"),\n]").unwrap();
    let (next, _) = loaded.vfs.rebuild(&|_| true).unwrap();
    loaded.reload_records(Arc::new(next), &adapters);
    let issues: Vec<IssueKind> = loaded.report.issues_for(Some(&id("a"))).map(|i| i.kind.clone()).collect();
    assert!(matches!(&issues[..], [IssueKind::RecordFile { line: Some(2), .. }]), "{issues:?}");
    assert_eq!(radius(&loaded), 4.0, "the define from base, unpatched");
}

/// A folder entry: every record file in it applies by path, an explicitly listed one first, other files
/// are ignored, and a file added or removed while the profile is loaded is routed and applied.
#[test]
fn record_folders_find_new_files() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    write_mod(&mods, "a", "", "");
    let manifest = std::fs::read_to_string(mods.join("a").join(MANIFEST_FILE)).unwrap();
    let listed = manifest.replace("[\"records/\"]", "[\"records/z.ron\", \"records/\"]");
    assert_ne!(listed, manifest);
    std::fs::write(mods.join("a").join(MANIFEST_FILE), listed).unwrap();
    let records = mods.join("a/data/records");
    std::fs::create_dir_all(records.join("deep")).unwrap();
    std::fs::write(records.join("z.ron"), set("lantern_01", "radius", "1.0")).unwrap();
    std::fs::write(records.join("b.ron"), set("lantern_01", "radius", "6.0")).unwrap();
    std::fs::write(records.join("deep/c.ron"), set("lantern_02", "radius", "7.0")).unwrap();
    std::fs::write(records.join("readme.txt"), "not a record").unwrap();

    let pack = Pack;
    let adapters: [&dyn ContentAdapter; 2] = [&pack, &NativeRecords];
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &adapters);
    let mut loaded = load_profile(&repo, &Profile::new("p", ["base", "a"].map(id)), &adapters, &API);
    let radius = |l: &LoadedProfile, r: &str| l.records.get::<Light>(&RecordId::new(r)).unwrap().radius;
    assert_eq!(radius(&loaded, "lantern_01"), 6.0, "the listed file first, then the folder; it is not applied twice");
    assert_eq!(radius(&loaded, "lantern_02"), 7.0, "folders inside count");
    assert!(loaded.report.issues_for(Some(&id("a"))).all(|i| i.severity() != Severity::Error), "the readme is ignored");

    // A file nobody listed, added while the profile is loaded.
    std::fs::write(records.join("new.ron"), set("lantern_02", "radius", "9.0")).unwrap();
    let (next, changes) = loaded.vfs.rebuild(&|_| true).unwrap();
    assert_eq!(loaded.route(&changes).records, [(id("a"), VfsPath::new("records/new.ron").unwrap())]);
    loaded.reload_records(Arc::new(next), &adapters);
    assert_eq!(radius(&loaded, "lantern_02"), 9.0, "the new file applied");

    std::fs::remove_file(records.join("new.ron")).unwrap();
    let (next, changes) = loaded.vfs.rebuild(&|_| true).unwrap();
    assert_eq!(loaded.route(&changes).records.len(), 1, "a removed file re-runs the records too");
    loaded.reload_records(Arc::new(next), &adapters);
    assert_eq!(radius(&loaded, "lantern_02"), 7.0);
}

#[test]
fn an_empty_record_folder_is_a_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    write_mod(&mods, "a", "", "");
    std::fs::write(mods.join("a/data/other.txt"), "x").unwrap();
    let pack = Pack;
    let adapters: [&dyn ContentAdapter; 2] = [&pack, &NativeRecords];
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &adapters);
    let found: Vec<_> = repo.issues.iter().filter(|i| i.mod_id == Some(id("a"))).map(|i| i.kind.clone()).collect();
    assert_eq!(found, [IssueKind::EmptyRecordFolder { path: "records/".into() }]);
    assert!(repo.is_valid(&id("a")), "the mod still loads");
}

/// `tunables/*.toml`: no manifest entry, one record per line, the later mod wins, a bad line is a warning
/// at its place, and a file edited, added or removed while the profile is loaded is routed and applied.
#[test]
fn tunables_files_become_records() {
    use sf_tunables::presets::{RecordValue, TUNABLE_KIND, TunableRecord};

    struct Kinds;
    impl ContentAdapter for Kinds {
        fn name(&self) -> &'static str {
            "kinds"
        }
        fn register_kinds(&self, db: &mut RecordDb) {
            db.register_serde::<TunableRecord>(TUNABLE_KIND).unwrap();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    for m in ["a", "b"] {
        write_mod(&mods, m, "x.ron", r#"[define(kind: "sf.tunable", id: "kite.tail", value: (value: 1))]"#);
        std::fs::create_dir_all(mods.join(m).join("data/tunables/deep")).unwrap();
    }
    let file = |m: &str, name: &str| mods.join(m).join("data/tunables").join(name);
    std::fs::write(file("a", "kite.toml"), "kite.pull = 4 # a's\nkite.tail = 2\nkite.turns = 9\n").unwrap();
    std::fs::write(file("b", "deep/any name.toml"), "# mine\nkite.pull = 5.5 # b's\nkite.turns 9\n").unwrap();
    std::fs::write(file("b", "readme.txt"), "not read").unwrap();

    let adapters: [&dyn ContentAdapter; 3] = [&Kinds, &Pack, &NativeRecords];
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &adapters);
    let mut loaded = load_profile(&repo, &Profile::new("p", ["base", "a", "b"].map(id)), &adapters, &API);
    let get = |l: &LoadedProfile, name: &str| l.records.get::<TunableRecord>(&RecordId::new(name)).cloned();
    let pull = get(&loaded, "kite.pull").unwrap();
    let expected = TunableRecord { value: RecordValue::Float(5.5), source: "b's".into(), at: "tunables/deep/any name.toml:2".into() };
    assert_eq!(pull, expected, "the later mod's file");
    assert_eq!(get(&loaded, "kite.turns").unwrap().value, RecordValue::Int(9), "its bad line does not hide the earlier mod's value");
    assert_eq!(get(&loaded, "kite.tail").unwrap().value, RecordValue::Int(1), "load order counts over file type");
    let skipped: Vec<_> = loaded.report.issues.iter().filter(|i| matches!(i.kind, IssueKind::SkippedLine { .. })).collect();
    assert_eq!((skipped.len(), skipped[0].severity(), &skipped[0].mod_id), (1, Severity::Warning, &Some(id("b"))));
    assert_eq!(skipped[0].kind.to_string(), "record file tunables/deep/any name.toml:3: expected `name = value`");

    let step = |l: &mut LoadedProfile, path: &str, owner: &str| {
        let (next, changes) = l.vfs.rebuild(&|_| true).unwrap();
        assert_eq!(l.route(&changes).records, [(id(owner), VfsPath::new(path).unwrap())]);
        l.reload_records(Arc::new(next), &adapters);
    };
    std::fs::write(file("a", "kite.toml"), "kite.pull = 4 # a's\nkite.turns = 12\n").unwrap();
    step(&mut loaded, "tunables/kite.toml", "a");
    assert_eq!(get(&loaded, "kite.turns").unwrap().value, RecordValue::Int(12));
    std::fs::write(file("b", "new.toml"), "kite.new = true").unwrap();
    step(&mut loaded, "tunables/new.toml", "b");
    assert_eq!(get(&loaded, "kite.new").unwrap().value, RecordValue::Bool(true));
    std::fs::remove_file(file("b", "new.toml")).unwrap();
    step(&mut loaded, "tunables/new.toml", "b");
    assert_eq!(get(&loaded, "kite.new"), None);
}
