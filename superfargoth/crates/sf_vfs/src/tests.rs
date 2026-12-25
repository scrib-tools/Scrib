use super::*;

fn p(s: &str) -> VfsPath {
    VfsPath::new(s).unwrap()
}

#[test]
fn paths_normalize() {
    assert_eq!(p("Meshes\\X\\Foo.NIF").as_str(), "meshes/x/foo.nif");
    assert_eq!(p("/textures//./a.dds/").as_str(), "textures/a.dds");
    assert_eq!(VfsPath::new("a/../b"), Err(PathError::ParentSegment("a/../b".into())));
    assert_eq!(VfsPath::new("//"), Err(PathError::Empty));
}

#[test]
fn path_parts() {
    let path = p("meshes/x/foo.bar.nif");
    assert_eq!(path.extension(), Some("nif"));
    assert_eq!(path.file_name(), "foo.bar.nif");
    assert_eq!(path.parent(), Some("meshes/x"));
    assert_eq!(path.with_extension("GLB").as_str(), "meshes/x/foo.bar.glb");
    assert_eq!(p(".hidden").extension(), None);
    assert_eq!(p("noext").with_extension("a").as_str(), "noext.a");
    assert_eq!(p("top.txt").parent(), None);
}

fn layered() -> Vfs {
    Vfs::builder()
        .mount(MemSource::new("base").with("meshes/a.nif", "base-a").with("meshes/b.nif", "base-b").with("readme.txt", "r"))
        .mount(MemSource::new("mod").with("Meshes\\A.NIF", "mod-a").with("textures/t.dds", "t"))
        .build()
}

#[test]
fn last_mounted_source_wins() {
    let vfs = layered();
    assert_eq!(vfs.len(), 4);
    assert_eq!(vfs.read(&p("meshes/a.nif")).unwrap(), b"mod-a");
    assert_eq!(vfs.read(&p("meshes/b.nif")).unwrap(), b"base-b");
    assert_eq!(vfs.providers(&p("meshes/a.nif")), [SourceIndex(0), SourceIndex(1)]);
    assert_eq!(vfs.source(vfs.resolve(&p("meshes/b.nif")).unwrap()).label(), "base");
    assert_eq!(vfs.read(&p("missing")).unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn stats_count_files_and_wins() {
    let stats = layered().stats();
    assert_eq!((stats[0].files, stats[0].winning), (3, 2));
    assert_eq!((stats[1].files, stats[1].winning), (2, 2));
}

#[test]
fn read_dir_lists_immediate_children() {
    let vfs = Vfs::builder()
        .mount(
            MemSource::new("s")
                .with("meshes/a.nif", "")
                .with("meshes/x/b.nif", "")
                .with("meshes/x/c.nif", "")
                .with("meshes-extra/d.nif", "")
                .with("top.txt", ""),
        )
        .build();
    assert_eq!(
        vfs.read_dir("Meshes"),
        [DirEntry::File(p("meshes/a.nif")), DirEntry::Dir("x".into())]
    );
    assert_eq!(
        vfs.read_dir(""),
        [DirEntry::Dir("meshes".into()), DirEntry::Dir("meshes-extra".into()), DirEntry::File(p("top.txt"))]
    );
    assert!(vfs.is_dir("meshes/x"));
    assert!(vfs.is_dir(""));
    assert!(!vfs.is_dir("meshes/a.nif"));
    assert!(!vfs.is_dir("nope"));
    assert!(vfs.read_dir("../etc").is_empty());
}

#[test]
fn modern_formats_take_the_slot_when_not_outranked() {
    let vfs = Vfs::builder()
        .mount(MemSource::new("base").with("meshes/a.nif", "").with("meshes/b.nif", "").with("meshes/c.nif", ""))
        .mount(MemSource::new("hd").with("meshes/a.glb", "").with("meshes/b.glb", "").with("meshes/only.glb", ""))
        .mount(MemSource::new("later").with("meshes/b.nif", ""))
        .build();
    let alts = ["glb", "gltf"];
    // Higher-priority glb replaces the base nif.
    assert_eq!(vfs.resolve_preferring(&p("meshes/a.nif"), &alts), Some((p("meshes/a.glb"), SourceIndex(1))));
    // A later nif beats an earlier glb.
    assert_eq!(vfs.resolve_preferring(&p("meshes/b.nif"), &alts), Some((p("meshes/b.nif"), SourceIndex(2))));
    // No alternate: the original.
    assert_eq!(vfs.resolve_preferring(&p("meshes/c.nif"), &alts), Some((p("meshes/c.nif"), SourceIndex(0))));
    // Only an alternate exists.
    assert_eq!(vfs.resolve_preferring(&p("meshes/only.nif"), &alts), Some((p("meshes/only.glb"), SourceIndex(1))));
    assert_eq!(vfs.resolve_preferring(&p("meshes/none.nif"), &alts), None);
}

#[test]
fn top_layer_and_resolution_below_it() {
    let base = Vfs::builder()
        .mount(MemSource::new("base").with("t/a.dds", "a").with("t/b.dds", "b"))
        .mount(MemSource::new("mod").with("t/b.dds", "b2"))
        .build();
    let vfs = base.with_top_layer(Arc::new(MemSource::new("baked").with("t/a.ktx2", "k").with("t/b.ktx2", "k")));
    assert_eq!(vfs.source_count(), 3);
    let alts = ["ktx2", "dds"];
    // The top layer takes both slots.
    assert_eq!(vfs.resolve_preferring(&p("t/a.tga"), &alts), Some((p("t/a.ktx2"), SourceIndex(2))));
    // Below it, the base and the mod are as before.
    assert_eq!(vfs.resolve_preferring_below(&p("t/a.tga"), &alts, SourceIndex(2)), Some((p("t/a.dds"), SourceIndex(0))));
    assert_eq!(vfs.resolve_preferring_below(&p("t/b.tga"), &alts, SourceIndex(2)), Some((p("t/b.dds"), SourceIndex(1))));
    assert_eq!(vfs.read(&p("t/b.dds")).unwrap(), b"b2");
    // The original VFS is unchanged.
    assert_eq!(base.resolve_preferring(&p("t/a.tga"), &alts), Some((p("t/a.dds"), SourceIndex(0))));
}

#[test]
fn alternate_wins_ties_within_one_source() {
    let vfs = Vfs::builder()
        .mount(MemSource::new("s").with("a.nif", "").with("a.gltf", "").with("a.glb", ""))
        .build();
    assert_eq!(vfs.resolve_preferring(&p("a.nif"), &["glb", "gltf"]), Some((p("a.glb"), SourceIndex(0))));
}

#[test]
fn dir_source_indexes_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Meshes/Sub")).unwrap();
    std::fs::write(dir.path().join("Meshes/Sub/Rock.NIF"), "rock").unwrap();
    std::fs::write(dir.path().join("Readme.txt"), "hi").unwrap();

    let source = DirSource::scan("loose", dir.path()).unwrap();
    assert_eq!(source.real_path(&p("meshes/sub/rock.nif")), Some(dir.path().join("Meshes/Sub/Rock.NIF")));
    let vfs = Vfs::builder().mount(source).build();
    assert_eq!(vfs.read(&p("MESHES/sub/rock.nif")).unwrap(), b"rock");
    assert_eq!(vfs.len(), 2);
}

#[test]
fn vfs_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<Vfs>();
}

/// BG-117: a window reads and seeks inside its range only.
#[test]
fn file_window_stays_inside_its_range() {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("obj");
    std::fs::write(&path, b"TabcdefTRAILER").unwrap();
    let mut w = FileWindow::new(std::fs::File::open(&path).unwrap(), 1, 6).unwrap();
    let mut all = Vec::new();
    w.read_to_end(&mut all).unwrap();
    assert_eq!(all, b"abcdef");
    assert_eq!(w.seek(SeekFrom::End(-2)).unwrap(), 4);
    let mut two = [0u8; 2];
    w.read_exact(&mut two).unwrap();
    assert_eq!(&two, b"ef");
    assert!(w.seek(SeekFrom::Current(-10)).is_err(), "no seek before the start");
    // A memory source opens as a copy (the default).
    let vfs = Vfs::builder().mount(MemSource::new("m").with("a.txt", "hello")).build();
    let mut s = String::new();
    vfs.open(&p("a.txt")).unwrap().read_to_string(&mut s).unwrap();
    assert_eq!(s, "hello");
}

#[test]
fn the_fingerprint_follows_the_winners_it_is_asked_about() {
    let source = |label: &str, files: &[&str]| files.iter().fold(MemSource::new(label), |m, f| m.with(f, *b"x"));
    let of = |v: &Vfs| v.fingerprint(|p| p.as_str().starts_with("tex/"));
    let base = || source("base", &["tex/a.dds", "tex/b.dds", "notes.txt"]);
    let plain = of(&Vfs::builder().mount(base()).build());
    assert_eq!(plain, of(&Vfs::builder().mount(base()).build()));
    assert_eq!(plain, of(&Vfs::builder().mount(base()).mount(source("mod", &["notes.txt"])).build()), "not a file it is about");
    assert_ne!(plain, of(&Vfs::builder().mount(base()).mount(source("mod", &["tex/a.dds"])).build()), "a replaced texture");
}

/// One folder that cannot be opened costs its own files, not the layer. (Skips for a user who may read everything.)
#[cfg(unix)]
#[test]
fn an_unreadable_folder_leaves_the_rest_of_the_layer() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    for name in ["shut", "zz"] {
        std::fs::create_dir(dir.path().join(name)).unwrap();
        std::fs::write(dir.path().join(name).join("a.txt"), name).unwrap();
    }
    let shut = dir.path().join("shut");
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    let refused = std::fs::read_dir(&shut).is_err();
    let source = DirSource::scan("loose", dir.path());
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    if !refused {
        return;
    }
    let source = source.unwrap();
    assert_eq!(source.read(&VfsPath::new("zz/a.txt").unwrap()).unwrap(), b"zz");
    assert!(source.stat(&VfsPath::new("shut/a.txt").unwrap()).is_none());
    assert_eq!(source.unreadable().len(), 1);
    assert!(source.unreadable()[0].contains("shut"), "{:?}", source.unreadable());
}

#[test]
fn a_broken_file_falls_back_to_the_layer_below() {
    let layer = |label: &str, text: &str| MemSource::new(label).with("n.txt", text);
    let vfs = Vfs::builder().mount(layer("base", "1")).mount(layer("zz good", "\u{feff}2")).mount(layer("zz bad", "two")).build();
    let number = |t: &str| t.parse::<i32>().map_err(|e| e.to_string());
    let (read, refused) = vfs.read_parsed(&p("n.txt"), number);
    assert_eq!(read, Some(2));
    assert_eq!(refused.len(), 1);
    assert!(refused[0].starts_with("n.txt (zz bad) left out: "), "{refused:?}");
    assert_eq!(vfs.read_parsed(&p("none.txt"), number), (None, vec![]));
}

#[test]
fn a_file_of_a_modern_format_takes_an_old_ones_place_by_load_order() {
    let base = MemSource::new("base").with("m/chair.old", "").with("m/lamp.old", "").with("m/early.new", "").with("m/alone.new", "");
    let modded = MemSource::new("mod").with("m/chair.new", "").with("m/early.old", "").with("m/lamp.newer", "").with("m/lamp.new", "");
    let vfs = Vfs::builder().mount(base).mount(modded).build();
    let pairs = vfs.replacements("old", &["newer", "new"]);
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(old, by)| (old.as_str(), by.as_str())).collect();
    assert_eq!(pairs, [("m/chair.old", "m/chair.new"), ("m/lamp.old", "m/lamp.newer")], "a later old file keeps its place");
}
