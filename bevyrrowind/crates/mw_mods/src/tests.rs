use std::fs;

use sf_mods::{IssueKind, Severity};
use sf_records::RecordId;
use sf_tunables::presets::{PresetRecord, TunableRecord};
use sf_vfs::MemSource;
use tes3::esp::{Header, Light, LightData, Static, TES3Object};

use super::*;

fn p(s: &str) -> VfsPath {
    VfsPath::new(s).unwrap()
}

fn plugin(file_type: FileType, masters: &[&str], records: Vec<TES3Object>) -> Vec<u8> {
    let header = Header { file_type, masters: masters.iter().map(|m| ((*m).to_owned(), 0)).collect(), ..Header::default() };
    Plugin { objects: std::iter::once(header.into()).chain(records).collect() }.save_bytes().unwrap()
}

fn write_bsa(path: &Path, files: &[(&str, &str)]) {
    let mut builder = tes3::bsa::Builder::new();
    for (name, data) in files {
        builder.insert(name.as_bytes().to_vec(), data.as_bytes()).unwrap();
    }
    builder.save_path(path).unwrap();
}

fn write_mod(user: &UserDirs, id: &str, files: &[(&str, &str)]) {
    let root = user.mods().join(id);
    for (path, text) in files {
        let path = root.join("assets").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let manifest = format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\n");
    fs::write(root.join("mod.toml"), manifest).unwrap();
}

/// Morrowind.esm (+ .bsa), Tribunal.esm (+ .bsa, master Morrowind), an
/// unclaimed Extra.bsa, a loose texture, and an ini listing them.
fn install(dir: &Path) -> MorrowindInstall {
    let data = dir.join("Data Files");
    fs::create_dir_all(data.join("Textures")).unwrap();
    let lantern = Light { id: "lantern_01".into(), data: LightData { radius: 100, ..LightData::default() }, ..Light::default() };
    let rock = Static { id: "rock".into(), mesh: "r.nif".into(), ..Static::default() };
    fs::write(data.join("Morrowind.esm"), plugin(FileType::Esm, &[], vec![lantern.into(), rock.into()])).unwrap();
    let rock2 = Static { id: "rock".into(), mesh: "r2.nif".into(), ..Static::default() };
    fs::write(data.join("Tribunal.esm"), plugin(FileType::Esm, &["Morrowind.esm"], vec![rock2.into()])).unwrap();
    write_bsa(&data.join("Morrowind.bsa"), &[("textures\\a.dds", "base"), ("textures\\b.dds", "base")]);
    write_bsa(&data.join("Tribunal.bsa"), &[("textures\\b.dds", "tribunal")]);
    write_bsa(&data.join("Extra.bsa"), &[("textures\\e.dds", "extra")]);
    fs::write(data.join("Textures").join("loose.dds"), "loose").unwrap();
    let ini = "[Game Files]\nGameFile0=Tribunal.esm\nGameFile1=Morrowind.esm\n[Archives]\nArchive 0=Tribunal.bsa\nArchive 1=Extra.bsa\n";
    fs::write(dir.join("Morrowind.ini"), ini).unwrap();
    MorrowindInstall::open(dir).unwrap()
}

fn builtin() -> Vec<Arc<dyn VfsSource>> {
    vec![Arc::new(MemSource::new("builtin").with("textures/a.dds", "builtin").with(RUNTIME_PATH, "return {}"))]
}

fn api() -> Version {
    Version::new(0, 1, 0)
}

fn ids(loaded: &LoadedProfile) -> Vec<&str> {
    loaded.mods.iter().map(|m| m.id().as_str()).collect()
}

#[test]
fn default_profile_loads_like_the_install() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    assert!(!mods.profile_from_file);
    let loaded = mods.load(&api());
    assert_eq!(ids(&loaded), ["mw", "morrowind.esm", "tribunal.esm", "morrowind-data", "morrowind-weather"]);
    let errors: Vec<_> = loaded.report.issues.iter().filter(|i| i.severity() == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");

    // Layers: builtin (+ its data files and base records) < Morrowind.bsa < Tribunal.bsa < Extra.bsa < Data Files.
    let labels: Vec<String> = loaded.vfs.stats().into_iter().map(|s| s.label).collect();
    assert_eq!(labels, ["builtin", "builtin:mw data", "builtin:mw records", "Morrowind.bsa", "Tribunal.bsa", "Extra.bsa", "Data Files", "weather"]);

    // The builtin mod's native records (tunables T5b): the graphics presets and the game's tunable values.
    let shadows = loaded.records.get::<PresetRecord>(&RecordId::new("sg.shadows")).expect("sg.shadows preset");
    assert_eq!(shadows.levels.len(), 5, "extremely_low..ultra");
    assert!(loaded.records.get::<TunableRecord>(&RecordId::new("shadow.lamp.fade_m")).is_some());
    assert_eq!(base_record_db().len::<PresetRecord>(), loaded.records.len::<PresetRecord>());
    assert_eq!(loaded.vfs.read(&p("textures/a.dds")).unwrap(), b"base");
    assert_eq!(loaded.vfs.read(&p("textures/b.dds")).unwrap(), b"tribunal");
    assert_eq!(loaded.vfs.read(&p(RUNTIME_PATH)).unwrap(), b"return {}");

    // The weather mod's extra presets: Windy is Cloudy (sky, fog) with the gale patched on.
    let preset = |id: &str| loaded.records.get::<mw_weather::sf_weather::WeatherPreset>(&RecordId::new(id)).expect(id);
    let (windy, cloudy) = (preset("mw_weather/windy"), preset("mw_weather/cloudy"));
    assert!(windy.wind.speed[0] > 15.0 && windy.wind.speed[1] > windy.wind.speed[0], "gale: {:?}", windy.wind.speed);
    assert!(windy.wind.gustiness > cloudy.wind.gustiness && windy.clouds.speed > cloudy.clouds.speed);
    assert!(windy.precipitation.is_empty());
    assert_eq!((&windy.sky, &windy.fog, windy.clouds.coverage), (&cloudy.sky, &cloudy.fog, cloudy.clouds.coverage));

    // Records: Tribunal's rock wins; content files are reported in load order.
    let rock = loaded.records.get::<Static>(&RecordId::new("rock")).unwrap();
    assert_eq!(rock.mesh, "r2.nif");
    let (files, _) = mods.adapter.take_content();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["morrowind.esm", "tribunal.esm"]);
    assert_eq!(files[1].masters, ["Morrowind.esm"]);
}

#[test]
fn mods_patch_records_override_files_and_change_the_fingerprint() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    // A record mod patches the content and the weather mod's generated records alike.
    let patch = r#"[
        patch(kind: "LIGH", id: "lantern_01", set: { "data.radius": 5 }),
        patch(kind: "weather.preset", id: "mw_weather/clear", set: { "climate_ambience": 0.5 }),
    ]"#;
    let root = user.mods().join("dim_lanterns");
    fs::create_dir_all(root.join("assets/records")).unwrap();
    fs::write(root.join("assets/records/lights.ron"), patch).unwrap();
    let manifest = "id = \"dim_lanterns\"\nname = \"Dim\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/lights.ron\"]\n";
    fs::write(root.join("mod.toml"), manifest).unwrap();
    write_mod(&user, "textures", &[("textures/a.dds", "mod"), ("textures/m.ktx2", "modern")]);
    write_mod(&user, "legacy", &[("textures/m.dds", "legacy")]);

    let mut profile = default_profile(&install);
    for id in ["dim_lanterns", "textures", "legacy"] {
        profile.enabled.push(ModId::new(id).unwrap());
    }
    profile.save(&user.profiles()).unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user.clone(), DEFAULT_PROFILE).unwrap();
    assert!(mods.profile_from_file);
    let loaded = mods.load(&api());
    assert_eq!(ids(&loaded)[5..], ["dim_lanterns", "textures", "legacy"]);

    let lantern = loaded.records.get::<Light>(&RecordId::new("lantern_01")).unwrap();
    assert_eq!(lantern.data.radius, 5);
    let report = loaded.render_report(None, 5);
    assert!(report.contains("patch data.radius"), "{report}");
    assert!(report.contains("patch climate_ambience"), "{report}");
    let errors: Vec<_> = loaded.report.issues.iter().filter(|i| i.severity() == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(loaded.vfs.read(&p("textures/a.dds")).unwrap(), b"mod");
    let shadowed = loaded.report.issues.iter().any(|i| {
        matches!(&i.kind, IssueKind::ShadowedModern { path, by, .. } if path == "textures/m.ktx2" && by.as_str() == "legacy")
            && i.mod_id.as_ref().is_some_and(|m| m.as_str() == "textures")
    });
    assert!(shadowed, "{report}");

    // Same files: same fingerprint; a changed file (size) changes it.
    let first = mods.fingerprint(&loaded);
    assert_eq!(mods.fingerprint(&mods.load(&api())), first);
    fs::write(user.mods().join("textures/assets/textures/a.dds"), "changed").unwrap();
    let rescanned = Mods::open(MwAdapter::new(mods.adapter.install().clone(), builtin()), user, DEFAULT_PROFILE).unwrap();
    assert_ne!(rescanned.fingerprint(&rescanned.load(&api())), first);
}

#[test]
fn builtin_is_pinned_first() {
    let mut profile = Profile::new("p", [data_id(), builtin_id()]);
    assert!(pin_builtin(&mut profile));
    assert_eq!(profile.enabled, [builtin_id(), data_id()]);
    assert!(!pin_builtin(&mut profile));
    let mut empty = Profile::new("p", []);
    assert!(pin_builtin(&mut empty));
    assert_eq!(empty.enabled, [builtin_id()]);
}

#[test]
fn disabled_plugin_drops_its_archive_and_dependents() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let mut profile = default_profile(&install);
    profile.enabled.retain(|m| m.as_str() != "morrowind.esm");
    profile.save(&user.profiles()).unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let loaded = mods.load(&api());
    assert_eq!(ids(&loaded), ["mw", "morrowind-data", "morrowind-weather"]);
    assert!(loaded.report.issues.iter().any(|i| matches!(i.kind, IssueKind::MissingDependency { .. })));
    // Morrowind.bsa went with its plugin; the unclaimed Extra.bsa stays.
    assert_eq!(loaded.vfs.read(&p("textures/a.dds")).unwrap(), b"builtin");
    assert_eq!(loaded.vfs.read(&p("textures/e.dds")).unwrap(), b"extra");
}

#[test]
fn ensure_weather_adds_it_after_the_loose_data() {
    let mut profile = Profile::new("p", [builtin_id(), data_id(), ModId::new("later").unwrap()]);
    assert!(ensure_weather(&mut profile));
    assert_eq!(profile.enabled[2], weather_id());
    assert!(!ensure_weather(&mut profile));
    let mut bare = Profile::new("p", [builtin_id()]);
    assert!(ensure_weather(&mut bare));
    assert_eq!(bare.enabled, [builtin_id(), weather_id()]);
}

/// Texture sources (textures-adapter.md §8): `textures.toml` gives the synthesized mods their
/// `[texture]` (they have no `mod.toml`), a pack folder carries its own, the rest stay empty; a
/// pack folder without a `mod.toml` doesn't load (reported).
#[test]
fn texture_sections_come_from_the_manifest_or_textures_toml() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    fs::create_dir_all(&user.root).unwrap();
    fs::write(user.textures(), "[morrowind-data]\nprofile = \"wareya-pbr\"\nnormal_y = \"up\"\n[some-folder-mod]\nprofile = \"x\"\n").unwrap();
    let root = user.mods().join("pbr");
    fs::create_dir_all(root.join("assets/textures")).unwrap();
    fs::write(root.join("assets/textures/a_n.dds"), "n").unwrap();
    let manifest = "id = \"pbr\"\nname = \"PBR\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\n[texture]\nprofile = \"wareya-pbr\"\nsuffixes = { \"_normal\" = \"_n\" }\n";
    fs::write(root.join("mod.toml"), manifest).unwrap();
    fs::create_dir_all(user.mods().join("loose-pack/textures")).unwrap();

    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let mut profile = mods.profile.clone();
    profile.enabled.push(ModId::new("pbr").unwrap());
    let loaded = load_profile(&mods.repo, &profile, &mods.adapters(), &api());
    let texture = |id: &str| loaded.get(&ModId::new(id).unwrap()).map(|m| m.manifest.texture.clone()).unwrap();
    let data = texture(DATA);
    assert_eq!((data.profile.as_deref(), data.normal_y), (Some("wareya-pbr"), Some(sf_mods::NormalY::Up)));
    let pbr = texture("pbr");
    assert_eq!(pbr.profile.as_deref(), Some("wareya-pbr"));
    assert_eq!(pbr.suffixes.get("_normal").map(String::as_str), Some("_n"));
    assert!(texture("morrowind.esm").is_empty() && texture(BUILTIN).is_empty());
    assert!(mods.repo.issues.iter().any(|i| matches!(&i.kind, IssueKind::NoManifest { path } if path.ends_with("loose-pack"))));
    assert!(mods.adapter.take_mount_warnings().is_empty());
}

#[test]
fn an_unreadable_textures_toml_is_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    fs::create_dir_all(&user.root).unwrap();
    fs::write(user.textures(), "[morrowind-data]\nprofil = \"typo\"\n").unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let loaded = mods.load(&api());
    assert!(loaded.get(&data_id()).unwrap().manifest.texture.is_empty());
    let warnings = mods.adapter.take_mount_warnings();
    assert!(warnings.len() == 1 && warnings[0].contains("textures.toml"), "{warnings:?}");
}

#[test]
fn the_builtin_calendar_is_tamrielic() {
    let cal = sf_calendar::main_calendar(&base_record_db());
    assert_ne!(cal, sf_calendar::Calendar::default(), "the builtin mod defines `main`");
    let view = sf_calendar::CalendarView::new(&cal).unwrap();
    assert_eq!(cal.months.len(), 12);
    assert_eq!(view.days_in_year(427), 365);
    assert_eq!(view.month_name(7), Some("Last Seed"));
    assert_eq!(view.weekday_name(0), Some("Sundas"));
    // A new game starts on 16 Last Seed 3E 427 at 9:00 (the vanilla start globals).
    let start = view.date(view.start_instant());
    assert_eq!((start.year, start.era, start.year_of_era, start.month, start.day, start.hour), (427, Some(0), 427, 7, 16, 9));
}

#[test]
#[expect(clippy::default_trait_access, reason = "the dummy position: `WorldPos` is not a dependency of this crate")]
fn the_builtin_schedules_tile_the_day_and_their_rules_are_ordered() {
    use mw_ai::schedules::{ANCHOR_BED, ANCHOR_POST, ScheduleRule, Who, ordered_rules};
    use sf_ai::{PlaceRef, ScheduleDef, WindowAct};

    let db = base_record_db();
    assert_eq!((db.len::<ScheduleDef>(), db.len::<ScheduleRule>()), (3, 3));
    let rules: Vec<_> =
        ordered_rules(&db).into_iter().map(|(id, r)| (id.to_string(), r.who.clone(), r.schedule.to_string())).collect();
    let rule = |id: &str, who: Who| (id.to_owned(), who, id.to_owned());
    assert_eq!(rules, [rule("mw.tavern", Who::Class("Publican".into())), rule("mw.shop", Who::Serves), rule("mw.commoner", Who::Wanderer)]);

    let cal = sf_calendar::CalendarView::new(&sf_calendar::main_calendar(&db)).unwrap();
    let place = |name: &str| sf_world::Location::new(sf_world::WorldspaceId::new(name), Default::default());
    let anchors = |p: &PlaceRef| match p {
        PlaceRef::Anchor(a) if a == ANCHOR_POST => Some(place("t.post")),
        PlaceRef::Anchor(a) if a == ANCHOR_BED => Some(place("t.bed")),
        _ => None,
    };
    let day_ms = cal.day_ms();
    assert_eq!(day_ms, 86_400_000, "a 24 h day");
    let minute = day_ms / 1440;
    // Day 10 of the game, minute by minute.
    let day_start = (cal.start_instant().0 / day_ms + 10) * day_ms;
    for (id, def) in db.iter::<ScheduleDef>() {
        let r = sf_ai::schedule::resolve(id.clone(), def, &cal, anchors).unwrap().unwrap_or_else(|| panic!("{id} resolves"));
        assert_eq!(r.windows.len(), 2, "{id}");
        let (post, bed) = (&r.windows[0], &r.windows[1]);
        assert_eq!((post.place.worldspace.0.to_string(), post.to), ("t.post".to_owned(), bed.from), "{id}");
        assert!(matches!(post.act, WindowAct::Stay { .. }), "{id}");
        assert_eq!(bed.place.worldspace.0.to_string(), "t.bed", "{id}");
        assert_eq!(bed.act, WindowAct::Use { radius_m: 3.0, tags: vec!["bed.lie".into()] }, "{id}");
        assert_eq!(bed.to, post.from, "{id}: the bed window ends where the post window starts");
        let mut at = cal.start_instant();
        for m in 0..1440 {
            at.0 = day_start + m * minute;
            let span = r.active_window(&cal, at).unwrap_or_else(|| panic!("{id}: no window at minute {m}"));
            assert!(span.start <= at && at < span.end, "{id}: minute {m}");
        }
    }
}

/// The builtin mod serves its data files ([`BUILTIN_DATA`], the dialogue packs) through the VFS,
/// and a user mod's file at the same path replaces one (BG-127).
#[test]
fn builtin_data_files_mount_and_a_mod_replaces_one() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    write_mod(&user, "my_checks", &[("dialogue/checks.ron", "(checks: [])")]);
    let mut profile = default_profile(&install);
    profile.enabled.push(ModId::new("my_checks").unwrap());
    profile.save(&user.profiles()).unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let loaded = mods.load(&api());
    let read = |path: &str| String::from_utf8(loaded.vfs.read(&p(path)).unwrap()).unwrap();
    for (path, text) in BUILTIN_DATA.iter().filter(|(path, _)| *path != "dialogue/checks.ron") {
        assert_eq!(read(path), *text, "{path} from the builtin mod");
    }
    assert_eq!(read("dialogue/checks.ron"), "(checks: [])", "the mod's file wins");
}

/// Dev builds (AIX-2): the builtin mod's record and data files come from their folders on disk
/// when [`MwAdapter::with_builtin_from_disk`] names them, over the embedded copies; a file missing
/// there and a missing folder fall back to the embedded copy; without the call (release) the
/// embedded copies serve, and the folder layer rescans to the edited text (hot reload).
#[test]
fn dev_builds_read_the_builtin_files_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let folders = BuiltinFolders { records: dir.path().join("src-records"), data: dir.path().join("src-data") };
    let tunables = BASE_RECORDS.iter().find(|(path, _)| *path == "records/tunables.ron").unwrap().1;
    let edited = tunables.replace("source: \"guess: covers Balmora", "source: \"edited on disk: covers Balmora");
    assert_ne!(edited, tunables, "the fixture edit applies");
    fs::create_dir_all(folders.records.join("records")).unwrap();
    fs::write(folders.records.join("records/tunables.ron"), &edited).unwrap();
    fs::create_dir_all(folders.data.join("dialogue")).unwrap();
    fs::write(folders.data.join("dialogue/chat.ron"), "(edited: true)").unwrap();
    fs::write(folders.data.join("unlisted.ron"), "not served").unwrap();

    let load = |adapter: MwAdapter| {
        let mods = Mods::open(adapter, user.clone(), DEFAULT_PROFILE).unwrap();
        let loaded = mods.load(&api());
        let fingerprint = mods.fingerprint(&loaded);
        (loaded, fingerprint)
    };
    let read = |loaded: &LoadedProfile, path: &str| String::from_utf8(loaded.vfs.read(&p(path)).unwrap()).unwrap();
    let source = |loaded: &LoadedProfile| loaded.records.get::<TunableRecord>(&RecordId::new("shadow.lamp.fade_m")).unwrap().source.clone();

    let (dev, dev_print) = load(MwAdapter::new(install.clone(), builtin()).with_builtin_from_disk(folders.clone()));
    assert_eq!(read(&dev, "records/tunables.ron"), edited, "the disk copy wins");
    assert!(source(&dev).starts_with("edited on disk"), "the record step reads the disk copy");
    assert_eq!(read(&dev, "dialogue/chat.ron"), "(edited: true)");
    let replies = BUILTIN_DATA.iter().find(|(path, _)| *path == "dialogue/replies.ron").unwrap().1;
    assert_eq!(read(&dev, "dialogue/replies.ron"), replies, "a file missing on disk: the embedded copy");
    assert!(dev.vfs.read(&p("unlisted.ron")).is_err(), "only the table's files are served");

    let (release, release_print) = load(MwAdapter::new(install.clone(), builtin()));
    assert_eq!(read(&release, "records/tunables.ron"), tunables, "release serves the embedded copy");
    assert!(source(&release).starts_with("guess"));
    assert_eq!(read(&release, "dialogue/chat.ron"), BUILTIN_DATA.iter().find(|(path, _)| *path == "dialogue/chat.ron").unwrap().1);
    assert_ne!(dev_print, release_print, "edited base records change the fingerprint");

    let gone = BuiltinFolders { records: dir.path().join("no-records"), data: dir.path().join("no-data") };
    let adapter = MwAdapter::new(install, builtin()).with_builtin_from_disk(gone);
    let mods = Mods::open(adapter, user.clone(), DEFAULT_PROFILE).unwrap();
    let missing = mods.load(&api());
    assert_eq!(read(&missing, "records/tunables.ron"), tunables, "a missing folder: the embedded copy");
    assert!(mods.adapter.take_mount_warnings().iter().any(|w| w.contains("no-records")), "and a mount warning");

    // Hot reload: the watcher rescans the folder layer and sees the new text.
    let layer = ListedDir::scan("t", &folders.data, &BUILTIN_DATA).unwrap();
    fs::write(folders.data.join("dialogue/chat.ron"), "(edited: twice)").unwrap();
    assert_eq!(layer.watch_root(), Some(folders.data.as_path()));
    let rescanned = layer.rescan().unwrap().expect("a folder layer rescans");
    assert_eq!(rescanned.read(&p("dialogue/chat.ron")).unwrap(), b"(edited: twice)");
}

/// The builtin mod ships the framework's concern rows (`AI19c`): they load with the record kinds and the
/// AI's table reads every one of them (the same kinds and feeds as `sf_ai`'s defaults; `MWR1c` changes only what
/// crowding and tailing say, below).
#[test]
fn the_builtin_records_carry_the_concern_rows() {
    let db = base_record_db();
    let (feeds, errors) = sf_ai::ConcernFeeds::from_db(&db);
    assert!(errors.is_empty(), "{errors:?}");
    let framework = sf_ai::ConcernFeeds::defaults();
    assert_eq!(feeds.kind_count(), framework.kind_count());
    assert!(feeds.feeds().eq(framework.feeds()));
    assert!(feeds.feed("change.snuffed").is_some());
}

/// `MWR1c`: Morrowind's NPCs answer crowding and tailing with their Hello line (`bark.greet`), in the base records
/// and through the default profile's mod load; the pressed stages and a drawn weapon keep the framework's concepts,
/// trespass and loitering keep `bark.intruder`.
#[test]
fn the_builtin_records_give_crowding_and_tailing_morrowinds_hello() {
    let check = |db: &RecordDb, label: &str| {
        let (feeds, errors) = sf_ai::ConcernFeeds::from_db(db);
        assert!(errors.is_empty(), "{label}: {errors:?}");
        let say = |kind: &str| feeds.say(feeds.kind(kind).unwrap()).map(|r| r.as_str().to_owned());
        assert_eq!(say("crowding").as_deref(), Some("bark.greet"), "{label}");
        assert_eq!(say("tailing").as_deref(), Some("bark.greet"), "{label}");
        assert_eq!(say("trespass").as_deref(), Some("bark.intruder"), "{label}");
        assert_eq!(say("loitering").as_deref(), Some("bark.intruder"), "{label}");
        for kind in ["crowding_pressed", "tailing_pressed", "weapon_drawn"] {
            assert_eq!(say(kind), None, "{label}: {kind}");
        }
    };
    check(&base_record_db(), "base records");
    let dir = tempfile::tempdir().unwrap();
    let mods = Mods::open(MwAdapter::new(install(dir.path()), builtin()), UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    check(&mods.load(&api()).records, "default profile");
}

/// The builtin mod ships the framework's drives (`AI21b`): the notice arbiter's `directive` and `notice` drives
/// build from the base records without an error.
#[test]
fn the_builtin_records_carry_the_notice_drives() {
    let db = base_record_db();
    let mut inputs = sf_ai::Inputs::new();
    let _ = sf_ai::NoticeInputs::register(&mut inputs);
    let _ = sf_ai::CombatInputs::register(&mut inputs);
    let drives = sf_ai::Drives::build(&db, &inputs).unwrap();
    assert!(drives.drive_id(sf_ai::NOTICE_DRIVE).is_some());
    assert!(drives.directive().is_some());
    // AI15b: the combat and flee drives ride along.
    assert!(drives.drive_id(sf_ai::COMBAT_DRIVE).is_some() && drives.drive_id(sf_ai::FLEE_DRIVE).is_some());
}

/// `MWR1a`: Morrowind's reaction rows land over the framework's, in the base records and through the whole mod
/// pipeline (the builtin mod applies `records/reactions.ron` after `sf_ai`'s concerns): a faction's members answer as
/// the framework's kin do, every row the file does not name is the framework's.
#[test]
fn the_builtin_records_carry_morrowinds_reaction_rows() {
    use sf_ai::ConcernRelation::{Faction, Guard, Kin, Owner, Stranger};
    use sf_ai::Rung::{Bark, Confront, Glance, Ignore, Investigate, Report, Tidy};
    let want = [
        ("trespass", Faction, true, Confront),
        ("trespass", Faction, false, Investigate),
        ("darkened", Faction, true, Tidy),
        ("darkened", Faction, false, Tidy),
        ("harm", Faction, true, Report),
        ("harm", Faction, false, Investigate),
        ("nuisance", Faction, true, Glance),
        ("nuisance", Faction, false, Glance),
        ("loitering", Faction, true, Glance),
        ("loitering", Faction, false, Ignore),
        // The framework's rows, untouched.
        ("trespass", Owner, true, Confront),
        ("trespass", Guard, false, Investigate),
        ("trespass", Stranger, true, Glance),
        ("harm", Kin, true, Confront),
        ("nuisance", Owner, true, Bark),
        ("weapon_drawn", Faction, true, Glance),
    ];
    let check = |db: &RecordDb, label: &str| {
        let (feeds, errors) = sf_ai::ConcernFeeds::from_db(db);
        assert!(errors.is_empty(), "{label}: {errors:?}");
        let (rules, errors) = sf_ai::ConcernRules::from_db(db, &feeds);
        assert!(errors.is_empty(), "{label}: {errors:?}");
        assert_eq!(rules.len(), sf_ai::ConcernRules::defaults().len() + 3, "{label}: three new rows, three overrides");
        for (kind, relation, known, rung) in want {
            assert_eq!(rules.rung(feeds.kind(kind).unwrap(), relation, known), rung, "{label}: {kind} {relation:?} known {known}");
        }
        assert_ne!(rules, sf_ai::ConcernRules::defaults());
    };
    check(&base_record_db(), "base records");
    let dir = tempfile::tempdir().unwrap();
    let mods = Mods::open(MwAdapter::new(install(dir.path()), builtin()), UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    check(&mods.load(&api()).records, "default profile");
}
