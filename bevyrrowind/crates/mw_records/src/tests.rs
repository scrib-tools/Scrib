use super::*;

use sf_vfs::MemSource;
use tes3::esp::{CellFlags, DialogueInfo, Header, Landscape, Npc, ObjectFlags, Reference, Static};

fn header(file_type: FileType, masters: &[&str]) -> TES3Object {
    Header { file_type, masters: masters.iter().map(|m| ((*m).to_owned(), 0)).collect(), ..Header::default() }.into()
}

fn stat(id: &str, mesh: &str) -> TES3Object {
    Static { id: id.into(), mesh: mesh.into(), ..Static::default() }.into()
}

fn npc(id: &str, name: &str) -> TES3Object {
    Npc { id: id.into(), name: name.into(), ..Npc::default() }.into()
}

fn reference(mast_index: u32, refr_index: u32, id: &str) -> Reference {
    Reference { mast_index, refr_index, id: id.into(), ..Reference::default() }
}

fn interior(name: &str, refs: Vec<Reference>) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    cell.data.flags = CellFlags::IS_INTERIOR;
    for r in refs {
        cell.references.insert((r.mast_index, r.refr_index), r);
    }
    cell.into()
}

fn exterior(name: &str, grid: (i32, i32)) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    cell.data.grid = grid;
    cell.into()
}

fn bytes(objects: Vec<TES3Object>) -> Vec<u8> {
    Plugin { objects }.save_bytes().unwrap()
}

fn deleted<T: ObjectInfo + Into<TES3Object>>(mut record: T) -> TES3Object {
    record.set_deleted(true);
    record.into()
}

/// Morrowind.esm, Tribunal.esm (master: Morrowind), and two independent
/// plugins that both touch Fargoth.
fn fixture() -> Vfs {
    let mut topic = Dialogue { id: "Background".into(), ..Dialogue::default() };
    let morrowind = bytes(vec![
        header(FileType::Esm, &[]),
        stat("rock_01", "r\\rock.nif"),
        stat("doomed", "d.nif"),
        npc("fargoth", "Fargoth"),
        interior("Seyda Neen, Census Office", vec![reference(0, 1, "rock_01"), reference(0, 2, "fargoth")]),
        exterior("Seyda Neen", (-2, -9)),
        Landscape { grid: (-2, -9), ..Landscape::default() }.into(),
        topic.clone().into(),
        DialogueInfo { id: "1001".into(), text: "Hello".into(), ..DialogueInfo::default() }.into(),
    ]);
    topic.flags = ObjectFlags::default();
    let tribunal = bytes(vec![
        header(FileType::Esm, &["Morrowind.esm"]),
        npc("FARGOTH", "Fargoth the Tribunal"),
        deleted(Static { id: "doomed".into(), ..Static::default() }),
        // Moves rock 1 from Morrowind (master index 1), adds its own ref.
        interior("seyda neen, census office", vec![
            Reference { translation: [5.0, 0.0, 0.0], ..reference(1, 1, "rock_01") },
            reference(0, 1, "rock_01"),
        ]),
        // Same grid, different display name: still the same cell.
        exterior("Bitter Coast Region", (-2, -9)),
    ]);
    let mod_a = bytes(vec![header(FileType::Esp, &["Morrowind.esm"]), npc("fargoth", "Fargoth A")]);
    let mod_b = bytes(vec![
        header(FileType::Esp, &["Morrowind.esm"]),
        npc("fargoth", "Fargoth B"),
        // Deletes Morrowind's Fargoth ref from the census office.
        interior("Seyda Neen, Census Office", vec![Reference { deleted: Some(true), ..reference(1, 2, "fargoth") }]),
    ]);
    Vfs::builder()
        .mount(
            MemSource::new("Data Files")
                .with("Morrowind.esm", morrowind)
                .with("Tribunal.esm", tribunal)
                .with("Mod A.esp", mod_a)
                .with("Mod B.esp", mod_b),
        )
        .build()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn esms_load_before_esps_and_masters_first() {
    let vfs = fixture();
    // Configured badly: plugin first, Tribunal before Morrowind.
    let loaded = load(&vfs, &names(&["Mod A.esp", "Tribunal.esm", "Morrowind.esm"])).unwrap();
    let order: Vec<&str> = loaded.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(order, ["Morrowind.esm", "Tribunal.esm", "Mod A.esp"]);
    assert_eq!(loaded.files[1].masters, ["Morrowind.esm"]);
}

#[test]
fn bloodmoon_loads_after_tribunal_even_when_listed_first() {
    let mw = bytes(vec![header(FileType::Esm, &[])]);
    let tr = bytes(vec![header(FileType::Esm, &["Morrowind.esm"]), npc("x", "tribunal")]);
    let bm = bytes(vec![header(FileType::Esm, &["Morrowind.esm"]), npc("x", "bloodmoon")]);
    let vfs = Vfs::builder()
        .mount(MemSource::new("d").with("Morrowind.esm", mw).with("Tribunal.esm", tr).with("Bloodmoon.esm", bm))
        .build();
    // Steam's Morrowind.ini lists the files alphabetically.
    let loaded = load(&vfs, &names(&["Bloodmoon.esm", "Morrowind.esm", "Tribunal.esm"])).unwrap();
    let order: Vec<&str> = loaded.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(order, ["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm"]);
    assert_eq!(loaded.db.get::<Npc>(&"x".into()).unwrap().name, "bloodmoon");
}

#[test]
fn later_files_replace_and_delete_records() {
    let loaded = load(&fixture(), &names(&["Morrowind.esm", "Tribunal.esm"])).unwrap();
    let db = &loaded.db;
    assert_eq!(db.get::<Npc>(&"fargoth".into()).unwrap().name, "Fargoth the Tribunal");
    assert!(db.get::<Static>(&"doomed".into()).is_none());
    assert_eq!(db.len::<Static>(), 1);
    assert_eq!(db.len::<Landscape>(), 1);
    assert!(db.get::<Landscape>(&keys::exterior((-2, -9))).is_some());
}

#[test]
fn cells_merge_references_with_global_keys() {
    let loaded = load(&fixture(), &names(&["Morrowind.esm", "Tribunal.esm", "Mod B.esp"])).unwrap();
    let mw = loaded.files[0].source.0;
    let tr = loaded.files[1].source.0;
    let cell = loaded.db.get::<Cell>(&"seyda neen, census office".into()).unwrap();

    let mut keys: Vec<(u32, u32)> = cell.references.keys().copied().collect();
    keys.sort_unstable();
    // Morrowind's rock (moved by Tribunal) and Tribunal's own rock 1 are
    // distinct; Morrowind's Fargoth ref was deleted by Mod B.
    assert_eq!(keys, [(mw, 1), (tr, 1)]);
    assert_eq!(cell.references[&(mw, 1)].translation[0].to_bits(), 5.0f32.to_bits());
    assert_eq!(cell.references[&(tr, 1)].mast_index, tr);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

#[test]
fn exterior_cells_are_keyed_by_grid() {
    let loaded = load(&fixture(), &names(&["Morrowind.esm", "Tribunal.esm"])).unwrap();
    let cell = loaded.db.get::<Cell>(&keys::exterior((-2, -9))).unwrap();
    assert_eq!(cell.name, "Bitter Coast Region");
    assert_eq!(loaded.db.len::<Cell>(), 2);
}

#[test]
fn infos_are_keyed_under_their_topic() {
    let loaded = load(&fixture(), &names(&["Morrowind.esm"])).unwrap();
    let (id, info) = loaded.db.iter::<DialogueInfo>().next().unwrap();
    assert_eq!(keys::split_info(id), Some(("background", "1001")));
    assert_eq!(info.text, "Hello");
}

#[test]
fn independent_plugins_conflict_but_dlc_does_not() {
    let loaded = load(&fixture(), &names(&["Morrowind.esm", "Tribunal.esm", "Mod A.esp", "Mod B.esp"])).unwrap();
    let report = loaded.db.conflict_report();
    let npcs = report.kinds.iter().find(|k| k.kind == "NPC_").unwrap();
    // Tribunal -> Mod A -> Mod B all touched Fargoth; neither mod knows the
    // other (nor Tribunal), so it's a conflict. Mod B wins.
    assert_eq!(npcs.conflicts.len(), 1);
    assert_eq!(loaded.db.get::<Npc>(&"fargoth".into()).unwrap().name, "Fargoth B");
    // Tribunal's census-office edits were intended (it depends on Morrowind);
    // Mod B's deletion touches a cell Tribunal also edited, without knowing it.
    let cells = report.kinds.iter().find(|k| k.kind == "CELL").unwrap();
    assert_eq!(cells.conflicts.len(), 1);
}

#[test]
fn missing_files_and_masters_are_errors() {
    let vfs = fixture();
    assert!(matches!(load(&vfs, &names(&["Nope.esp"])), Err(LoadError::NotFound(_))));
    assert!(matches!(
        load(&vfs, &names(&["Tribunal.esm"])),
        Err(LoadError::Order(LoadOrderError::MissingDependency { .. }))
    ));
}

#[test]
fn mod_ids_are_sanitized() {
    assert_eq!(mod_id_for("Mod A (v2).esp").unwrap().as_str(), "mod_a__v2_.esp");
    assert_eq!(mod_id_for("Morrowind.esm").unwrap().as_str(), "morrowind.esm");
}

#[test]
fn land_texture_indices_are_per_file() {
    use tes3::esp::LandscapeTexture;
    let ltex = |id: &str, index: u32| -> TES3Object {
        LandscapeTexture { id: id.into(), index, file_name: format!("{id}.tga"), ..LandscapeTexture::default() }.into()
    };
    let master = bytes(vec![header(FileType::Esm, &[]), ltex("grass", 0), ltex("rock", 1)]);
    let plugin = bytes(vec![header(FileType::Esp, &["Master.esm"]), ltex("sand", 0), ltex("rock", 5)]);
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Master.esm", master).with("Plugin.esp", plugin)).build();
    let loaded = load(&vfs, &names(&["Master.esm", "Plugin.esp"])).unwrap();
    let slot = |file: &str, index| loaded.db.get::<LandTextureSlot>(&keys::ltex_slot(file, index)).map(|s| s.texture.clone());
    assert_eq!(slot("Master.esm", 0), Some("grass".into()));
    assert_eq!(slot("master.esm", 1), Some("rock".into()));
    assert_eq!(slot("Plugin.esp", 0), Some("sand".into()));
    assert_eq!(slot("Plugin.esp", 5), Some("rock".into()));
    assert_eq!(slot("Plugin.esp", 1), None);
    // The record itself merges by id: the plugin's redefinition wins.
    assert_eq!(loaded.db.get::<LandscapeTexture>(&"rock".into()).unwrap().index, 5);
}

/// Load time of the configured game files of a real install (dev or release
/// profile): read, parse and apply per file, best of five loads, plus the
/// median total. Prints; skips without an install.
#[test]
#[ignore = "measurement: real-install load time per content file"]
fn real_install_load_time() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let mut runs: Vec<(Duration, Vec<ContentFile>)> = (0..5)
        .map(|_| {
            let start = Instant::now();
            let loaded = load(&vfs, &install.game_files()).unwrap();
            (start.elapsed(), loaded.files)
        })
        .collect();
    runs.sort_by_key(|(total, _)| *total);
    let (best, files) = &runs[0];
    for f in files {
        eprintln!(
            "{:<20} {:>7} objects  read {:>6.1} ms  parse {:>7.1} ms  apply {:>7.1} ms",
            f.name,
            f.objects,
            ms(f.read_time),
            ms(f.parse_time),
            ms(f.apply_time),
        );
    }
    let apply: Duration = files.iter().map(|f| f.apply_time).sum();
    eprintln!("best total {:.1} ms (apply {:.1} ms), median total {:.1} ms", ms(*best), ms(apply), ms(runs[2].0));
}

fn ids(plugin: &Plugin) -> Vec<String> {
    plugin.objects.iter().map(|o| o.editor_id().into_owned()).collect()
}

#[test]
fn a_cut_off_file_keeps_the_records_before_the_cut() {
    let whole = bytes(vec![header(FileType::Esp, &[]), stat("zz_a", "a.nif"), stat("zz_b", "b.nif")]);
    assert!(read_plugin(&whole).1.is_empty());
    let start_of_b = whole.len() - bytes(vec![stat("zz_b", "b.nif")]).len();
    for cut in start_of_b + 1..whole.len() {
        let (plugin, damage) = read_plugin(&whole[..cut]);
        assert_eq!(plugin.objects.len(), 2, "cut at {cut}");
        assert_eq!(ids(&plugin)[1], "zz_a");
        assert_eq!(damage, [format!("cut off or broken at byte {start_of_b} of {cut}: the 2 records before it are kept")]);
    }
}

#[test]
fn a_record_that_does_not_parse_is_left_out_alone() {
    let mut broken = bytes(vec![stat("zz_bad", "bad.nif")]);
    broken[..4].copy_from_slice(b"ZZZZ");
    let mut file = bytes(vec![header(FileType::Esp, &[]), stat("zz_a", "a.nif")]);
    let at = file.len();
    file.extend(broken);
    file.extend(bytes(vec![stat("zz_b", "b.nif")]));
    let (plugin, damage) = read_plugin(&file);
    assert_eq!(ids(&plugin)[1..], ["zz_a", "zz_b"]);
    assert_eq!(damage.len(), 1);
    assert!(damage[0].starts_with(&format!("ZZZZ record at byte {at} left out: ")), "{damage:?}");
}

#[test]
fn a_file_full_of_broken_records_is_named_in_a_few_lines() {
    let mut file = bytes(vec![header(FileType::Esp, &[]), stat("zz_a", "a.nif")]);
    file.extend(vec![0; 16 * 1000]); // a thousand empty records without a tag
    let (plugin, damage) = read_plugin(&file);
    assert_eq!(ids(&plugin)[1..], ["zz_a"]);
    assert_eq!(damage.len(), DAMAGE_LINES + 1, "{damage:?}");
    assert_eq!(damage[DAMAGE_LINES], format!("and {} more records left out", 1000 - DAMAGE_LINES));
}

/// The lines of a topic that is lost must not join the topic before it.
#[test]
fn a_lost_topic_takes_its_lines_with_it() {
    let topic = |id: &str| -> TES3Object { Dialogue { id: id.into(), ..Dialogue::default() }.into() };
    let line = |id: &str| -> TES3Object { DialogueInfo { id: id.into(), ..DialogueInfo::default() }.into() };
    let mut file = bytes(vec![header(FileType::Esp, &[]), topic("zz one"), line("1")]);
    let mut lost = bytes(vec![topic("zz two")]);
    lost[16..20].copy_from_slice(b"ZZZZ"); // its first field
    file.extend(lost);
    file.extend(bytes(vec![line("2"), topic("zz three"), line("3")]));
    let (plugin, damage) = read_plugin(&file);
    assert_eq!(plugin.objects.len(), 5, "{damage:?}");
    assert_eq!(damage.len(), 1);
    assert!(damage[0].starts_with("DIAL record"));
}
