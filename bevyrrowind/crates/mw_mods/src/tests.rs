use std::fs;

use sf_mods::{IssueKind, Severity};
use sf_records::RecordId;
use sf_tunables::presets::{PresetRecord, TunableRecord};
use sf_vfs::MemSource;
use tes3::esp::{Header, Light, LightData, Plugin, Static, TES3Object};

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
fn a_default_profile_with_nothing_in_it_is_no_list_of_mods() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let path = Profile::path_in(&user.profiles(), DEFAULT_PROFILE);
    std::fs::create_dir_all(user.profiles()).unwrap();
    for cut_short in [&b""[..], b"\n", &[0; 64]] {
        std::fs::write(&path, cut_short).unwrap();
        let (profile, from_file) = load_profile_named(&user, DEFAULT_PROFILE, &install).unwrap();
        assert!(!from_file && profile.enabled.iter().any(|m| m.as_str() == "morrowind.esm"), "{:?}", profile.enabled);
    }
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

    // Layers: the base folders < the host's builtin layers < Morrowind.bsa < Tribunal.bsa < Extra.bsa < Data Files.
    let labels: Vec<String> = loaded.vfs.stats().into_iter().map(|s| s.label).collect();
    assert_eq!(labels, ["base:framework", "base:game", "builtin", "Morrowind.bsa", "Tribunal.bsa", "Extra.bsa", "Data Files", "weather"]);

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
    // Its clouds are its own since CL-7 (07450107: weather/clouds.ron, Windy owner-tuned in 48bf30d1).
    assert_eq!((&windy.sky, &windy.fog), (&cloudy.sky, &cloudy.fog));

    // Records: Tribunal's rock wins; content files are reported in load order.
    let rock = loaded.records.get::<Static>(&RecordId::new("rock")).unwrap();
    assert_eq!(rock.mesh, "r2.nif");
    let (files, _) = mods.adapter.take_content();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["morrowind.esm", "tribunal.esm"]);
    assert_eq!(files[1].masters, ["Morrowind.esm"]);
}

/// Through the real loader: rain names effects that are there and playable, streams all of them (they are stopped, not waited for); the
/// mist is the storm's alone; snow, ash and blight name none.
#[test]
fn rain_names_playable_effects_where_it_lands() {
    use mw_weather::sf_weather::{PrecipKind, WeatherPreset};
    let dir = tempfile::tempdir().unwrap();
    let user = UserDirs::new(dir.path().join("user"));
    let loaded = Mods::open(MwAdapter::new(install(dir.path()), builtin()), user, DEFAULT_PROFILE).unwrap().load(&api());
    let effects = |kind: &str| loaded.records.get::<PrecipKind>(&RecordId::new(kind)).expect(kind).effects.clone();
    let intensity = |preset: &str| loaded.records.get::<WeatherPreset>(&RecordId::new(preset)).expect(preset).precipitation[0].intensity;

    let rain = effects("mw_precip/rain");
    assert_eq!(rain.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["rain_splash", "rain_water", "rain_drip", "rain_drip_splash", "rain_mist"]);
    let (mut instances, mut particles) = (0, 0_i64);
    for (id, from, full) in &rain {
        let effect = loaded.records.get::<sf_fx::EffectDef>(id).unwrap_or_else(|| panic!("no {}", id.as_str()));
        assert_eq!(effect.check(), Ok(()), "{}", id.as_str());
        assert!(from < full && *full <= intensity("mw_weather/thunderstorm"), "{} never plays in full", id.as_str());
        for e in &effect.emitters {
            assert!(e.shape.lands() && matches!(e.spawn, sf_fx::Spawn::Rate(_)), "{}", id.as_str());
            // A stream cut by its capacity would not follow the rain.
            let sf_fx::Spawn::Rate(per_s) = e.spawn else { unreachable!() };
            assert!(f64::from(per_s * e.life_s.1) <= f64::from(e.capacity), "{}: {per_s}/s do not fit {}", id.as_str(), e.capacity);
            (instances, particles) = (instances + 1, particles + i64::from(e.capacity));
        }
    }
    assert!(instances < sf_fx::FX_MAX_INSTANCES.default_value() / 4 && particles < sf_fx::FX_MAX_PARTICLES.default_value() / 4, "{instances}, {particles}: the budget is everybody's");
    let mist = rain.iter().find(|e| e.0.as_str() == "rain_mist").unwrap();
    assert!(mist.1 > intensity("mw_weather/rain") && mist.1 < intensity("mw_weather/thunderstorm"));
    for dry in ["mw_precip/snow", "mw_precip/ash", "mw_precip/blight"] {
        assert!(effects(dry).is_empty(), "{dry}");
    }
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
/// folder without a `mod.toml` that holds nothing Morrowind reads doesn't load (reported).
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
    // The towns' own; a test level's schedules (`village.*`) are used by that level only.
    let towns = || db.iter::<ScheduleDef>().filter(|(id, _)| id.as_str().starts_with("mw."));
    assert_eq!((towns().count(), db.len::<ScheduleRule>()), (5, 5));
    let rules: Vec<_> =
        ordered_rules(&db).into_iter().map(|(id, r)| (id.to_string(), r.who.clone(), r.schedule.to_string())).collect();
    let rule = |id: &str, who: Who| (id.to_owned(), who, id.to_owned());
    // Those that need a bed come before those for who owns none.
    let want = [
        rule("mw.tavern", Who::Class("Publican".into())),
        rule("mw.shop", Who::Serves),
        rule("mw.commoner", Who::Wanderer),
        rule("mw.shop_no_bed", Who::Serves),
        rule("mw.commoner_no_bed", Who::Wanderer),
    ];
    assert_eq!(rules, want);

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
    for (id, def) in towns() {
        let r = sf_ai::schedule::resolve(id.clone(), def, &cal, anchors).unwrap().unwrap_or_else(|| panic!("{id} resolves"));
        // The waking windows (place and occasion), each an activity of its place, then the night.
        let want: &[(&str, &str)] = match id.as_str() {
            "mw.shop" => &[("t.post", "work"), ("t.bed", "evening")],
            "mw.tavern" => &[("t.post", "work")],
            "mw.commoner" | "mw.commoner_no_bed" | "mw.shop_no_bed" => &[("t.post", "work"), ("t.post", "evening")],
            other => panic!("{other}"),
        };
        let (night, awake) = r.windows.split_last().unwrap();
        let got: Vec<_> = awake.iter().map(|w| (w.place.worldspace.0.to_string(), w.occasion.clone().unwrap_or_default())).collect();
        assert_eq!(got, want.iter().map(|(p, o)| ((*p).to_owned(), (*o).to_owned())).collect::<Vec<_>>(), "{id}");
        assert!(awake.iter().all(|w| matches!(w.act, WindowAct::Do { .. })), "{id}");
        assert!(r.windows.windows(2).all(|w| w[0].to == w[1].from), "{id}: each window ends where the next starts");
        let post = &r.windows[0];
        let (place, act) = match id.as_str() {
            "mw.shop_no_bed" => ("t.post", WindowAct::Stay { radius_m: 16.0 }),
            "mw.commoner_no_bed" => ("t.post", WindowAct::Stay { radius_m: 32.0 }),
            _ => ("t.bed", WindowAct::Use { radius_m: 3.0, tags: vec!["bed.lie".into()] }),
        };
        assert_eq!(night.place.worldspace.0.to_string(), place, "{id}");
        assert_eq!(night.act, act, "{id}");
        assert_eq!(night.to, post.from, "{id}: the night window ends where the post window starts");
        let mut at = cal.start_instant();
        for m in 0..1440 {
            at.0 = day_start + m * minute;
            let span = r.active_window(&cal, at).unwrap_or_else(|| panic!("{id}: no window at minute {m}"));
            assert!(span.start <= at && at < span.end, "{id}: minute {m}");
        }
    }
}

/// The base folder's files are served through the VFS, and a user mod's file at the same path replaces one (BG-127).
#[test]
fn base_files_mount_and_a_mod_replaces_one() {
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
    let files: Vec<String> = ["dialogue", "ai"].iter().flat_map(|folder| mw_base::GAME.files(folder, "ron")).collect();
    assert!(files.len() > 3, "{files:?}");
    for path in files.iter().filter(|path| *path != "dialogue/checks.ron") {
        assert_eq!(read(path), mw_base::GAME.text(path), "{path} from the base folder");
    }
    assert_eq!(read("dialogue/checks.ron"), "(checks: [])", "the mod's file wins");
}

/// A record file nobody names in Rust, dropped into the game's base folder while a profile is loaded, is watched,
/// routed as a record, applied over the framework's, and changes the fingerprint.
#[test]
fn a_new_file_in_the_base_folder_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let [framework, game] = [dir.path().join("framework"), dir.path().join("game")];
    let record = |value: &str| format!("[define(kind: \"sf.tunable\", id: \"t.made_up\", value: (value: {value}, source: \"test\"))]");
    fs::create_dir_all(framework.join("framework/records")).unwrap();
    fs::write(framework.join("framework/records/zz.ron"), record("1.0")).unwrap();
    fs::create_dir_all(game.join("records")).unwrap();
    fs::write(game.join("records/other.ron"), "[]").unwrap();

    let mut adapter = MwAdapter::new(install(dir.path()), builtin());
    adapter.base = Ok([framework, game.clone()]);
    let mods = Mods::open(adapter, UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    let mut loaded = mods.load(&api());
    let touched = |l: &LoadedProfile| l.records.value_of("sf.tunable", &RecordId::new("t.made_up")).unwrap().map(|v| format!("{v:?}"));
    let before = (touched(&loaded).expect("the framework's record"), mods.fingerprint(&loaded));

    fs::write(game.join("records/aa_new.ron"), record("2.0")).unwrap();
    assert!(loaded.vfs.watch_roots().contains(&game));
    let (next, changes) = loaded.vfs.rebuild(&|root| root == game).unwrap();
    assert_eq!(loaded.route(&changes).records, [(builtin_id(), p("records/aa_new.ron"))]);
    loaded.reload_records(Arc::new(next), &mods.adapters());
    let after = (touched(&loaded).unwrap(), mods.fingerprint(&loaded));
    assert!(after.0 != before.0 && after.0.contains('2'), "{after:?}");
    assert_ne!(after.1, before.1);
}

/// What a quest asks for is a row a mod brings and a later one patches, over the shipped `records/quest_steps.ron`.
#[test]
fn a_mods_quest_steps_are_read_and_patched() {
    use sf_rpg::tracked::QuestSteps;

    assert_eq!(base_record_db().len::<QuestSteps>(), 0, "the shipped file only shows the format so far");
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let mut profile = default_profile(&install);
    for (id, ops) in [
        ("kettles", r#"define(kind: "sf.quest.steps", id: "lost_kettle", value: (steps: [(from: 10, text: "Ask the miller.")]))"#),
        ("more_kettles", r#"patch(kind: "sf.quest.steps", id: "lost_kettle", append: {"steps": [(from: 40, text: "Go to Oda.")]})"#),
    ] {
        let root = user.mods().join(id);
        fs::create_dir_all(root.join("assets/records")).unwrap();
        fs::write(root.join("assets/records/steps.ron"), format!("[{ops}]")).unwrap();
        let manifest = format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/steps.ron\"]\n");
        fs::write(root.join("mod.toml"), manifest).unwrap();
        profile.enabled.push(ModId::new(id).unwrap());
    }
    profile.save(&user.profiles()).unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let loaded = mods.load(&api());
    let steps = loaded.records.get::<QuestSteps>(&RecordId::new("lost_kettle")).expect("the mod's quest");
    assert_eq!([9, 10, 40].map(|stage| steps.at(stage).map(|s| s.text.as_str())), [None, Some("Ask the miller."), Some("Go to Oda.")]);
}

/// A package without its base folder: the builtin mod reports where it looked.
#[test]
fn a_missing_base_folder_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = MwAdapter::new(install(dir.path()), builtin());
    adapter.base = Err("looked in there".into());
    let mods = Mods::open(adapter, UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    let report = mods.load(&api()).render_report(None, 0);
    assert!(report.contains("looked in there"), "{report}");
}

/// A mod adds one more background for the main menu with a record file; it goes where its `order` says.
#[test]
fn a_mods_file_adds_a_menu_background() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let user = UserDirs::new(dir.path().join("user"));
    let root = user.mods().join("night_menu");
    fs::create_dir_all(root.join("assets/records")).unwrap();
    let row = r#"[define(kind: "ui.backdrop", id: "night", value: (kind: Picture, path: "textures/night.png"))]"#;
    fs::write(root.join("assets/records/menu.ron"), row).unwrap();
    let manifest = "id = \"night_menu\"\nname = \"Night\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/menu.ron\"]\n";
    fs::write(root.join("mod.toml"), manifest).unwrap();
    let mut profile = default_profile(&install);
    profile.enabled.push(ModId::new("night_menu").unwrap());
    profile.save(&user.profiles()).unwrap();
    let mods = Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap();
    let rows = sf_ui::backdrops(&mods.load(&api()).records, &BTreeMap::new());
    assert_eq!(rows[0].path, "textures/night.png");
    assert_eq!(rows.len(), sf_ui::backdrops(&base_record_db(), &BTreeMap::new()).len() + 1);
}

/// The records of the default profile with a mod `id` whose one record file is `rows`.
fn with_a_record_file(dir: &Path, id: &str, rows: &str) -> RecordDb {
    let install = install(dir);
    let user = UserDirs::new(dir.join("user"));
    let root = user.mods().join(id);
    fs::create_dir_all(root.join("assets/records")).unwrap();
    fs::write(root.join("assets/records/hud.ron"), rows).unwrap();
    let manifest = format!("id = \"{id}\"\nname = \"Harbour\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/hud.ron\"]\n");
    fs::write(root.join("mod.toml"), manifest).unwrap();
    let mut profile = default_profile(&install);
    profile.enabled.push(ModId::new(id).unwrap());
    profile.save(&user.profiles()).unwrap();
    Mods::open(MwAdapter::new(install, builtin()), user, DEFAULT_PROFILE).unwrap().load(&api()).records
}

/// A mod's record file adds a part to the HUD that shows what the game has, and places it in a layout of its own.
#[test]
fn a_mods_file_adds_a_hud_part() {
    use sf_ui::hud_layout::{Anchor9, hud_layouts, hud_parts, place_of};
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"[
        define(kind: "ui.hud_part", id: "hud.tide", value: (label: "The tide", shows: Some(Mark("tide")), place: (anchor: TopRight, offset: (0, 60)), sample: (180, 24))),
        define(kind: "ui.hud_layout", id: "quiet_harbour", value: (parts: { "hud.tide": (anchor: Bottom) })),
    ]"#;
    let records = with_a_record_file(dir.path(), "quiet_harbour", rows);
    let (mut parts, base) = (hud_parts(&records), hud_parts(&base_record_db()));
    let tide = parts.remove("hud.tide").unwrap();
    assert_eq!(parts, base, "the others stay");
    assert_eq!((tide.label.as_str(), &tide.shows, tide.sample), ("The tide", &Some(sf_ui::HudShows::Mark("tide".into())), (180.0, 24.0)));
    assert_eq!(place_of("hud.tide", &tide, []).anchor, Some(Anchor9::TopRight));
    assert_eq!(place_of("hud.tide", &tide, [&hud_layouts(&records)["quiet_harbour"]]).anchor, Some(Anchor9::Bottom));
    // The game's own parts are drawn by code, and each has a name for the player.
    assert!(base.values().all(|part| part.shows.is_none() && !part.label.is_empty()));
}

/// A mod's record file moves the default place of one of the HUD's parts and adds an arrangement; the others stay.
#[test]
fn a_mods_file_moves_a_hud_part_and_adds_a_layout() {
    use sf_ui::hud_layout::{Anchor9, hud_layouts, hud_parts, place_of};
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"[
        patch(kind: "ui.hud_part", id: "hud.compass", set: { "place": (anchor: TopLeft, offset: (0, 12), opacity: 0.6) }),
        define(kind: "ui.hud_layout", id: "quiet_harbour", value: (parts: { "hud.compass": (scale: 1.2), "hud.bars": (shown: Never) })),
    ]"#;
    let records = with_a_record_file(dir.path(), "quiet_harbour", rows);
    let (parts, base) = (hud_parts(&records), hud_parts(&base_record_db()));
    let compass = place_of("hud.compass", &parts["hud.compass"], []);
    assert_eq!((compass.anchor, compass.offset, compass.opacity), (Some(Anchor9::TopLeft), Some((0.0, 12.0)), Some(0.6)));
    assert_eq!(parts.len(), base.len());
    // The boss bar has a place of its own since 2026-12-25: at the top, clear of the replies.
    let moved: Vec<&str> = base.iter().filter(|(_, part)| part.place != sf_ui::HudPlace::default()).map(|(id, _)| id.as_str()).collect();
    assert_eq!(moved, ["hud.boss"], "no other part is moved");
    assert!(parts.iter().all(|(id, part)| id == "hud.compass" || base[id] == *part));
    let layouts = hud_layouts(&records);
    let compass = place_of("hud.compass", &parts["hud.compass"], [&layouts["quiet_harbour"]]);
    assert_eq!((compass.anchor, compass.scale), (Some(Anchor9::TopLeft), Some(1.2)));
    assert_eq!(layouts["quiet_harbour"].parts["hud.bars"].shown, Some(sf_ui::HudShown::Never));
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

/// Every call-out of the game can be meant, and somebody has words for it: a voice of Morrowind's or a line of the pack with its text.
#[test]
fn every_shipped_call_out_has_a_voice_or_a_line() {
    use sf_rpg::rules::Concept;
    let db = base_record_db();
    let (_, pack) = mw_rpg::checks::PackTexts::builtin().pack().expect("the shipped files compile");
    let mut seen = 0;
    for (id, def) in db.iter::<sf_ai::CalloutDef>() {
        def.check().unwrap_or_else(|e| panic!("{id}: {e}"));
        let voiced = mw_rpg::VOICE_CONCEPTS.iter().any(|(_, c)| *c == def.say.as_str());
        let mut lines = pack.rules.iter().filter(|r| r.concept == Concept::Named(def.say.clone())).filter_map(|r| r.line.as_ref()).peekable();
        assert!(voiced || lines.peek().is_some(), "{id}: nobody has words for {}", def.say);
        assert!(lines.all(|l| pack.text(&l.response).is_some_and(|t| !t.is_empty())), "{id}: a line without its text");
        seen += 1;
    }
    assert!(seen > 0, "the call-outs are read");
}

/// The option pages' order comes from the framework's record file through the profile's mod load; a mod's file moves a page
/// and places one of its own.
#[test]
fn the_shipped_option_pages_load_and_a_mods_patch_moves_one() {
    let dir = tempfile::tempdir().unwrap();
    let user = UserDirs::new(dir.path().join("user"));
    let install = install(dir.path());
    let order = |profile: &Profile| {
        profile.save(&user.profiles()).unwrap();
        let mods = Mods::open(MwAdapter::new(install.clone(), builtin()), user.clone(), DEFAULT_PROFILE).unwrap();
        let loaded = mods.load(&api());
        let (registry, conflicts) = sf_ui::UiRegistry::build(&loaded.records);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        let mut pages: Vec<(i32, String)> = ["gameplay", "display", "graphics", "graphics_advanced", "audio", "controls", "interface", "accessibility", "kettles"]
            .iter()
            .filter_map(|id| registry.option_page(id).map(|p| (p.def.order, (*id).to_owned())))
            .collect();
        pages.sort_by_key(|(order, _)| *order);
        pages.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
    };
    let mut profile = default_profile(&install);
    assert_eq!(order(&profile), ["graphics", "display", "audio", "controls", "gameplay", "interface", "graphics_advanced", "accessibility"]);

    let file = r#"[
        patch(kind: "ui.option_page", id: "audio", set: { "order": 5 }),
        define(kind: "ui.option_page", id: "kettles", value: (order: 25)),
    ]"#;
    write_mod(&user, "kettle_options", &[("records/option_pages.ron", file)]);
    let manifest = user.mods().join("kettle_options/mod.toml");
    let text = fs::read_to_string(&manifest).unwrap() + "records = [\"records/option_pages.ron\"]\n";
    fs::write(manifest, text).unwrap();
    profile.enabled.push(ModId::new("kettle_options").unwrap());
    assert_eq!(
        order(&profile),
        ["audio", "graphics", "display", "kettles", "controls", "gameplay", "interface", "graphics_advanced", "accessibility"]
    );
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

/// The framework's challenge kinds load with the builtin mod (crime-locks.md "Kinds and slots are records"): the pick
/// slot asks for the sweet spot, which gives way to the roll until its solver is registered.
#[test]
fn builtin_challenge_kinds_load_and_fall_back_to_the_roll() {
    let db = base_record_db();
    let catalog = sf_crime::challenge::ChallengeCatalog::from_records(&db).unwrap();
    let first = catalog.choose(sf_crime::challenge::SLOT_PICK, None, None);
    assert_eq!(first.as_str(), "sweet_spot");
    assert_eq!(catalog.resolve(&first, |k| k.solver == "roll").as_str(), "roll");
    assert_eq!(catalog.choose(sf_crime::challenge::SLOT_PROBE, None, None).as_str(), "roll");
}

/// A damaged content file: the game starts with what can be read of it, and the report names the file.
#[test]
fn a_damaged_plugin_keeps_its_readable_records() {
    let dir = tempfile::tempdir().unwrap();
    let install = install(dir.path());
    let data = dir.path().join("Data Files");
    let new = |id: &str| -> TES3Object { Static { id: id.into(), mesh: "n.nif".into(), ..Static::default() }.into() };
    let mut cut = plugin(FileType::Esp, &["Morrowind.esm"], vec![new("zz_kept"), new("zz_lost")]);
    cut.truncate(cut.len() - 5);
    fs::write(data.join("Cut.esp"), cut).unwrap();
    // A header that promises 4 GB.
    let mut huge = plugin(FileType::Esp, &[], vec![]);
    huge[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(data.join("Huge.esp"), huge).unwrap();
    fs::write(data.join("Empty.esp"), "").unwrap();
    let ini = "[Game Files]\nGameFile0=Tribunal.esm\nGameFile1=Morrowind.esm\nGameFile2=Cut.esp\nGameFile3=Huge.esp\nGameFile4=Empty.esp\n";
    fs::write(dir.path().join("Morrowind.ini"), ini).unwrap();
    let install = MorrowindInstall::open(&install.root).unwrap();

    let mods = Mods::open(MwAdapter::new(install, builtin()), UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    let loaded = mods.load(&api());
    assert!(loaded.records.get::<Static>(&RecordId::new("zz_kept")).is_some());
    assert!(loaded.records.get::<Static>(&RecordId::new("zz_lost")).is_none());
    assert_eq!(loaded.records.get::<Static>(&RecordId::new("rock")).unwrap().mesh, "r2.nif");
    // Errors: the start prints those, and only counts the warnings.
    let said: Vec<String> = loaded.report.issues.iter().filter(|i| i.severity() == Severity::Error).map(ToString::to_string).collect();
    for name in ["cut.esp", "huge.esp", "empty.esp"] {
        assert!(said.iter().any(|line| line.to_ascii_lowercase().contains(name)), "{name}: {said:#?}");
    }
}

/// What breaks is records: a mod's file makes one more object breakable, through the game's own load.
#[test]
fn a_mods_record_makes_one_more_object_breakable() {
    use mw_interaction::{BreakClasses, breakable::Source};
    let dir = tempfile::tempdir().unwrap();
    let user = UserDirs::new(dir.path().join("user"));
    let install = install(dir.path());
    let class = |profile: &Profile, id: &str| {
        profile.save(&user.profiles()).unwrap();
        let mods = Mods::open(MwAdapter::new(install.clone(), builtin()), user.clone(), DEFAULT_PROFILE).unwrap();
        let (classes, issues) = BreakClasses::from_db(&mods.load(&api()).records);
        assert!(issues.is_empty(), "{issues:?}");
        classes.class_of(Source::Misc, id, "").map(|c| c.id.as_str().to_owned())
    };
    let mut profile = default_profile(&install);
    assert_eq!(class(&profile, "quux_kettle").as_deref(), None);
    assert_eq!(class(&profile, "made_up_bottle").as_deref(), Some("glass"));
    let file = r#"[define(kind: "mw.break.object", id: "quux_kettle", value: (class: "pottery"))]"#;
    write_mod(&user, "kettle_breaks", &[("records/kettles.ron", file)]);
    let manifest = user.mods().join("kettle_breaks/mod.toml");
    let text = fs::read_to_string(&manifest).unwrap() + "records = [\"records/kettles.ron\"]\n";
    fs::write(manifest, text).unwrap();
    profile.enabled.push(ModId::new("kettle_breaks").unwrap());
    assert_eq!(class(&profile, "quux_kettle").as_deref(), Some("pottery"));
}

/// `texture_surfaces.ron` says only surfaces that an arrow, a blow's look or a hit's sound knows (a misspelt one would only be silent), by
/// ids long enough not to be found by chance, from the base records and through the whole mod pipeline.
#[test]
fn the_games_texture_surfaces_are_known_words() {
    use sf_controller::{SurfaceNames, SurfaceSheet, SurfaceTable, SurfaceTexture};
    let check = |db: &RecordDb, label: &str| {
        let arrows = db.iter::<sf_combat::projectile::ProjectileSpec>().flat_map(|(_, p)| p.impact.surfaces.keys().cloned());
        let looks = db.iter::<sf_fx::SurfaceFx>().map(|(id, _)| id.as_str().to_owned());
        let sounds = db.iter::<sf_audio::ImpactSounds>().map(|(id, _)| id.as_str().to_owned());
        let known: BTreeSet<String> = arrows.chain(looks).chain(sounds).collect();
        for (word, texture) in db.iter::<SurfaceTexture>() {
            assert!(known.contains(&texture.surface), "{label}: {word}: nothing knows {:?}", texture.surface);
            assert!(word.as_str().len() >= 6, "{label}: {word} is short");
        }
        let (table, mut names) = (SurfaceTable::default(), SurfaceNames::default());
        assert!(table.load(db, &mut names) > 0, "{label}");
        let want = [("Tx_Rock_WG_01", "stone"), ("tx_wg_cobblestones_01", "stone"), ("tx_carvedwood_beam_01", "wood"), ("tx_dwrv_metal00", "metal"), ("tx_wall", "default")];
        let sheet = SurfaceSheet { origin: String::new(), names: want.map(|(n, _)| n.to_owned()).into(), triangles: vec![1, 2, 3, 4, 5] };
        let surfaces = table.surfaces(&sheet);
        assert_eq!([0, 1, 2, 3, 4].map(|t| names.name(surfaces.at(t))), want.map(|(_, s)| s), "{label}");
    };
    check(&base_record_db(), "base records");
    let dir = tempfile::tempdir().unwrap();
    let mods = Mods::open(MwAdapter::new(install(dir.path()), builtin()), UserDirs::new(dir.path().join("user")), DEFAULT_PROFILE).unwrap();
    check(&mods.load(&api()).records, "default profile");
}

/// Which fires have hot air over them is records: a mod's file adds one and patches a shipped one, through the game's own load.
#[test]
fn a_mods_file_adds_and_patches_the_heat_of_a_light() {
    use mw_world::light_heat::LightHeat;
    let of = |db: &RecordDb| -> BTreeMap<RecordId, LightHeat> { db.iter::<LightHeat>().map(|(id, heat)| (id.clone(), heat.clone())).collect() };
    let base = of(&base_record_db());
    let shipped = base.keys().next().expect("a shipped row").clone();
    let rows = format!(
        r#"[
        define(kind: "mw.light.heat", id: "quux_fire", value: (source: "torch")),
        patch(kind: "mw.light.heat", id: "{}", set: {{ "size": 3.0 }}),
    ]"#,
        shipped.as_str()
    );
    let dir = tempfile::tempdir().unwrap();
    let mut got = of(&with_a_record_file(dir.path(), "quux_fires", &rows));
    assert_eq!(got.remove(&RecordId::new("quux_fire")), Some(LightHeat { source: RecordId::new("torch"), size: 1.0 }));
    assert_eq!(got.remove(&shipped), Some(LightHeat { size: 3.0, ..base[&shipped].clone() }));
    assert_eq!(got.len() + 1, base.len());
}
