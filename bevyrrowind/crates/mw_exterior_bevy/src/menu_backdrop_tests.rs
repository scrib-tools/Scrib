//! The menu's background over made-up records, pictures (headers alone) and videos, on the main menu's test app.

use std::io::Read;

use sf_app_bevy::AppPhasePlugin;
use sf_records::RecordFormat;
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_vfs::MemSource;
use sf_video_bevy::VideoPlugin;
use sf_video_bevy::sf_video::{self, Frame, Plane, Pts, VideoError, VideoFormat, VideoInfo, VideoReader, VideoSource};

use super::{BackdropMedia, MenuBackdrop, MenuBackdrops, ReadingVideo, live_rows};
use crate::main_menu::MenuMovies;
use crate::main_menu::tests::choose;
use crate::main_menu::{MAIN_MENU, NEW_GAME};
use crate::pause_menu::tests::{app_with, frames, open};
use bevy::prelude::*;
use sf_records::RecordDb;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::MainMenuParts;
use sf_vfs::Vfs;
use sf_video_bevy::sf_video::VideoDecoders;
use sf_video_bevy::{VideoDecoderRegistry, VideoPlayer};
use std::sync::Arc;

/// A picture of `width` x `height` as far as its header goes.
fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut file = vec![0; 128];
    file[..4].copy_from_slice(b"DDS ");
    file[12..16].copy_from_slice(&height.to_le_bytes());
    file[16..20].copy_from_slice(&width.to_le_bytes());
    file
}

/// A video of 4 white frames, or one that opens and fails at its first.
fn video(width: u8, height: u8, plays: bool) -> Vec<u8> {
    vec![b'M', b'A', b'D', b'E', width, height, plays.into()]
}

struct MadeUpFormat;

struct MadeUpVideo {
    size: (u32, u32),
    plays: bool,
    next: u32,
}

impl VideoFormat for MadeUpFormat {
    fn name(&self) -> &'static str {
        "made up"
    }

    fn probe(&self, header: &[u8]) -> bool {
        header.starts_with(b"MADE")
    }

    fn open(&self, mut reader: Box<dyn VideoReader>) -> sf_video::Result<Box<dyn VideoSource>> {
        let mut file = [0; 7];
        reader.read_exact(&mut file)?;
        Ok(Box::new(MadeUpVideo { size: (file[4].into(), file[5].into()), plays: file[6] != 0, next: 0 }))
    }
}

impl VideoSource for MadeUpVideo {
    fn info(&self) -> VideoInfo {
        VideoInfo { width: self.size.0, height: self.size.1, fps_num: 30, fps_den: 1, frames: 4, audio: None, alpha: false, full_range: true }
    }

    fn next_frame(&mut self, out: &mut Frame) -> sf_video::Result<Option<Pts>> {
        if !self.plays {
            return Err(VideoError::Decode("made to fail".into()));
        }
        if self.next == 4 {
            return Ok(None);
        }
        let plane = |w: u32, h: u32| Plane { width: w, height: h, stride: w as usize, data: vec![200; (w * h) as usize] };
        let (w, h) = self.size;
        *out = Frame { y: plane(w, h), u: plane(w.div_ceil(2), h.div_ceil(2)), v: plane(w.div_ceil(2), h.div_ceil(2)), alpha: None, full_range: true };
        let index = self.next;
        self.next += 1;
        Ok(Some(Pts { index, time_us: self.info().frame_time_us(index) }))
    }

    fn next_audio(&mut self, _out: &mut Vec<i16>) -> sf_video::Result<usize> {
        Ok(0)
    }

    fn seek_start(&mut self) -> sf_video::Result<()> {
        self.next = 0;
        Ok(())
    }
}

/// Takes pictures whose name ends in `.odd` and loads none.
#[derive(TypePath)]
struct LoadsNothing;

impl bevy::asset::AssetLoader for LoadsNothing {
    type Asset = Image;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, _: &mut dyn bevy::asset::io::Reader, (): &(), _: &mut bevy::asset::LoadContext<'_>) -> Result<Image, Self::Error> {
        Err(std::io::Error::other("made to fail"))
    }

    fn extensions(&self) -> &[&str] {
        &["odd"]
    }
}

/// The modern menu over `files`, its candidates from the record files `rows`, one mod each.
fn menu(files: &[(&str, Vec<u8>)], rows: &[&str]) -> App {
    menu_as("modern", files, rows)
}

fn menu_as(look: &str, files: &[(&str, Vec<u8>)], rows: &[&str]) -> App {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI kinds");
    for (i, text) in rows.iter().enumerate() {
        let source = db.add_source(format!("mod{i}"), &[]);
        let out = sf_records::apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("rows");
        assert!(out.errors.is_empty(), "{:?}", out.errors);
    }
    let source = files.iter().fold(MemSource::new("test"), |s, (path, bytes)| s.with(path, bytes.clone()));
    let mut decoders = VideoDecoders::empty();
    decoders.register(Box::new(MadeUpFormat));
    app_with(|app| {
        app.insert_resource(mw_assets::SharedVfs(Arc::new(Vfs::builder().mount(source).build())))
            .insert_resource(MenuBackdrops::new(Some(&db), &MenuMovies::default()))
            .insert_resource(VideoDecoderRegistry(Arc::new(decoders)))
            .add_plugins((VideoPlugin, AppPhasePlugin::default()));
        app.register_asset_loader(LoadsNothing);
        crate::main_menu::add(app, true);
        set(app, "ui.main_menu.look", Value::Str(look.into()));
    })
}

/// The path of what shows once every file is looked at and nothing changes any more; none: the drawn background.
fn shown(app: &mut App) -> Option<String> {
    let mut still = 0;
    let mut last = None;
    for _ in 0..2000 {
        app.update();
        let mut layers = app.world_mut().query::<&MenuBackdrop>();
        let layer = layers.single(app.world()).expect("one layer");
        let now = layer.shown.map(|(row, _)| app.world().resource::<MenuBackdrops>().rows[row].path.clone());
        let done = !layer.files.is_empty() && layer.asked.is_none() && app.world_mut().query::<&ReadingVideo>().iter(app.world()).next().is_none();
        still = if done && now == last { still + 1 } else { 0 };
        last = now;
        if still == 20 {
            return last;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the background never settles");
}

fn media(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<BackdropMedia>>().single(app.world()).expect("one media node")
}

/// The media's place in percent of the 1600x1000 window (width, height, left, top), once its picture of this size loaded.
fn place(app: &mut App, width: u32, height: u32) -> [f32; 4] {
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_fill(
        bevy::render::render_resource::Extent3d { width, height, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        &[0, 0, 0, 255],
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    ));
    let media = media(app);
    app.world_mut().entity_mut(media).insert(ImageNode::new(image));
    frames(app, 2);
    assert_eq!(app.world().get::<Visibility>(media), Some(&Visibility::Inherited));
    let node = app.world().get::<Node>(media).expect("media node");
    [node.width, node.height, node.left, node.top].map(|v| match v {
        Val::Percent(p) => p,
        other => panic!("not a percentage: {other:?}"),
    })
}

fn assert_near(got: [f32; 4], want: [f32; 4]) {
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.01), "{got:?}, not {want:?}");
}

fn set(app: &mut App, name: &str, value: Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(name).unwrap_or_else(|| panic!("no tunable {name}"));
    tunables.set_noted(id, value, SetBy::User, None).expect("in range");
}

/// One picture for all, and the game's own only when chosen, drawn for 4:3 and stored 2:1.
const PICTURES: &str = r#"[
    define(kind: "ui.backdrop", id: "view", value: (kind: Picture, path: "art/view.dds", order: 1)),
    define(kind: "ui.backdrop", id: "own", value: (kind: Picture, path: "art/own.dds", order: 2, only_when_chosen: true,
        shown_at: [(own: (2, 1), shown: (4, 3))])),
]"#;

#[test]
fn a_sharp_picture_wins_and_fills_the_window() {
    let mut app = menu(&[("art/view.dds", picture(2560, 1440)), ("art/own.dds", picture(1024, 512))], &[PICTURES]);
    assert_eq!(shown(&mut app).as_deref(), Some("art/view.dds"));
    // 16:9 over 16:10: full height, cropped at the sides.
    assert_near(place(&mut app, 2560, 1440), [111.111, 100.0, -5.556, 0.0]);
}

#[test]
fn a_small_picture_loses_to_the_drawn_background_and_shows_whole_when_chosen() {
    let mut app = menu(&[("art/view.dds", picture(800, 450)), ("art/own.dds", picture(1024, 512))], &[PICTURES]);
    assert_eq!(shown(&mut app), None);

    // The option applies while the menu is open.
    set(&mut app, "ui.backdrop.mode", Value::Str("original".into()));
    assert_eq!(shown(&mut app).as_deref(), Some("art/own.dds"));
    assert_near(place(&mut app, 1024, 512), [83.333, 100.0, 8.333, 0.0]);
    set(&mut app, "ui.backdrop.mode", Value::Str("drawn".into()));
    assert_eq!(shown(&mut app), None);
    assert_eq!(app.world_mut().query::<&BackdropMedia>().iter(app.world()).count(), 0);
}

#[test]
fn the_limits_are_tunables() {
    let mut app = menu(&[("art/view.dds", picture(800, 450))], &[PICTURES]);
    assert_eq!(shown(&mut app), None);
    set(&mut app, "ui.backdrop.sharp_px", Value::Int(800));
    assert_eq!(shown(&mut app).as_deref(), Some("art/view.dds"));
    assert_near(place(&mut app, 800, 450), [111.111, 100.0, -5.556, 0.0]);
    set(&mut app, "ui.backdrop.cover_from", Value::Float(2.0));
    frames(&mut app, 2);
    assert_near(place(&mut app, 800, 450), [100.0, 90.0, 0.0, 5.0]);
}

/// The first cannot be read, the second opens and fails at its first frame, the third plays.
#[test]
fn a_video_that_fails_falls_through_to_the_next() {
    let rows = r#"[
        define(kind: "ui.backdrop", id: "a", value: (kind: Video, path: "v/broken.vid", order: 1, sharp_px: Some(16))),
        define(kind: "ui.backdrop", id: "b", value: (kind: Video, path: "v/fails.vid", order: 2, sharp_px: Some(16))),
        define(kind: "ui.backdrop", id: "c", value: (kind: Video, path: "v/plays.vid", order: 3, sharp_px: Some(16))),
    ]"#;
    let files = [("v/broken.vid", b"no video".to_vec()), ("v/fails.vid", video(32, 18, false)), ("v/plays.vid", video(32, 18, true))];
    let mut app = menu(&files, &[rows]);
    assert_eq!(shown(&mut app).as_deref(), Some("v/plays.vid"));
    let player = media(&mut app);
    assert!(app.world().get::<VideoPlayer>(player).is_some_and(VideoPlayer::looped));
    assert!(open(&app, MAIN_MENU));

    choose(&mut app, NEW_GAME);
    frames(&mut app, 3);
    assert_eq!(app.world_mut().query::<&BackdropMedia>().iter(app.world()).count(), 0, "the player goes with the menu");
}

/// A picture whose header reads and that does not load gives way too.
#[test]
fn a_picture_that_does_not_load_falls_through() {
    let rows = r#"[
        define(kind: "ui.backdrop", id: "a", value: (kind: Picture, path: "art/view.odd", order: 1)),
        define(kind: "ui.backdrop", id: "b", value: (kind: Picture, path: "art/view.dds", order: 2)),
    ]"#;
    let mut app = menu(&[("art/view.odd", picture(2560, 1440)), ("art/view.dds", picture(2560, 1440))], &[rows]);
    assert_eq!(shown(&mut app).as_deref(), Some("art/view.dds"));
}

#[test]
fn a_mod_adds_a_candidate_by_a_file() {
    let files = [("art/view.dds", picture(2560, 1440)), ("other/night.dds", picture(3840, 2160))];
    let mut app = menu(&files, &[PICTURES]);
    assert_eq!(shown(&mut app).as_deref(), Some("art/view.dds"));
    let more = r#"[define(kind: "ui.backdrop", id: "night", value: (kind: Picture, path: "other/night.dds"))]"#;
    let mut app = menu(&files, &[PICTURES, more]);
    assert_eq!(shown(&mut app).as_deref(), Some("other/night.dds"));
}

#[test]
fn without_a_candidate_the_drawn_background_shows() {
    let mut app = menu(&[], &[PICTURES]);
    assert_eq!(shown(&mut app), None);
    assert!(open(&app, MAIN_MENU));
}

/// A plain install brings no sharp picture: the menu says the game's name, from the content's own strings, over its entries.
/// The classic look has the name in its picture and shows none.
#[test]
fn without_a_candidate_the_name_and_the_entries_stand() {
    const SMALL: (u32, u32) = (1024, 512);
    let name = |app: &mut App| {
        let title = app.world_mut().query::<&MainMenuParts>().single(app.world()).expect("one menu").title();
        let display = app.world().get::<Node>(title).expect("a node").display;
        let words = app.world().get::<Text>(title).expect("text").0.clone();
        (display != Display::None).then_some(words)
    };
    for files in [vec![], vec![("textures/menu_morrowind.dds", picture(SMALL.0, SMALL.1))]] {
        let mut app = menu(&files, &[include_str!("../../../base/records/backdrops.ron")]);
        assert_eq!(shown(&mut app), None, "nothing small is enlarged");
        let l = &app.world().resource::<UiLocalizer>().0;
        assert!(l.has("main-menu-title"));
        let words = l.format("main-menu-title", None).into_owned();
        assert_eq!(name(&mut app).as_deref(), Some(words.as_str()));
        let model = crate::main_menu::tests::menu(&mut app).model;
        assert_eq!(model.ids().first().map(String::as_str), Some(NEW_GAME));

        set(&mut app, "ui.main_menu.look", Value::Str("classic".into()));
        frames(&mut app, 3);
        assert_eq!(name(&mut app), None);
        set(&mut app, "ui.main_menu.look", Value::Str("modern".into()));
        frames(&mut app, 3);
        assert_eq!(name(&mut app), Some(words));
    }
}

/// The classic look over the shipped list: a mod's video, the install's, the picture; the first that is there, however small,
/// filling the window in its own shape, whatever the option of the modern look says. Then the look is switched.
#[test]
fn the_classic_look_shows_the_first_found_filling_the_window() {
    const ROWS: &str = include_str!("../../../base/records/backdrops.ron");
    const DDS: &str = "textures/menu_morrowind.dds";
    let small = || (DDS, picture(1024, 512));
    let first = |files: &[(&str, Vec<u8>)]| shown(&mut menu_as("classic", files, &[ROWS]));
    let all = [("video/menu_background.bik", video(8, 6, true)), ("video/mw_menu.bik", video(8, 6, true)), small()];
    assert_eq!(first(&all).as_deref(), Some("video/menu_background.bik"));
    assert_eq!(first(&all[1..]).as_deref(), Some("video/mw_menu.bik"));
    let broken = [("video/menu_background.bik", b"not a video".to_vec()), ("video/mw_menu.bik", video(8, 6, false)), small()];
    assert_eq!(first(&broken).as_deref(), Some(DDS), "videos that fail fall through");
    assert_eq!(first(&[("textures/menu_morrowind.tga", picture(4096, 2048))]), None, "never looked for");

    let mut app = menu_as("classic", &all[2..], &[ROWS]);
    set(&mut app, "ui.backdrop.mode", Value::Str("drawn".into()));
    assert_eq!(shown(&mut app).as_deref(), Some(DDS));
    assert_near(place(&mut app, 640, 480), [100.0, 120.0, 0.0, -10.0]);
    assert_near(place(&mut app, 1024, 512), [125.0, 100.0, -12.5, 0.0]);
    set(&mut app, "ui.main_menu.look", Value::Str("modern".into()));
    assert_eq!(shown(&mut app), None);
    set(&mut app, "ui.main_menu.look", Value::Str("classic".into()));
    assert_eq!(shown(&mut app).as_deref(), Some(DDS));
}

/// The shipped list: what a mod brings first, then the game's own; the video `Morrowind.ini` names stands in both places.
#[test]
fn the_shipped_list_takes_the_menu_video_of_the_ini() {
    let db = mw_mods::base_record_db();
    let paths = |file: Option<&str>| {
        let movies = MenuMovies { options_menu: file.map(str::to_owned), ..MenuMovies::default() };
        let rows = MenuBackdrops::new(Some(&db), &movies).rows;
        rows.into_iter().map(|r| (r.path, r.only_when_chosen)).collect::<Vec<_>>()
    };
    let list = |video: &str| {
        let own = [video, "textures/menu_morrowind.dds", "textures/menu_morrowind.tga"].map(str::to_owned);
        let mut out = vec![("video/menu_background.bik".to_owned(), false)];
        out.extend(own.iter().map(|p| (p.clone(), false)));
        out.extend(own.iter().map(|p| (p.clone(), true)));
        out
    };
    assert_eq!(paths(None), list("video/mw_menu.bik"));
    assert_eq!(paths(Some("my_menu.bik")), list("video/my_menu.bik"));
}

/// Records saved while no menu is there still count when it is back: the systems sleep in play, they miss nothing.
#[test]
fn a_candidate_saved_during_play_is_there_when_the_menu_is_back() {
    let mut app = App::new();
    app.insert_resource(MenuBackdrops::default()).add_systems(Update, live_rows.run_if(any_with_component::<MenuBackdrop>));
    let rows = |app: &App| app.world().resource::<MenuBackdrops>().rows.len();
    let menu = app.world_mut().spawn(MenuBackdrop::default()).id();
    app.update();
    app.world_mut().despawn(menu);
    app.update();
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI kinds");
    let source = db.add_source("mod", &[]);
    let text = r#"[define(kind: "ui.backdrop", id: "night", value: (kind: Picture, path: "other/night.dds"))]"#;
    assert!(sf_records::apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("rows").errors.is_empty());
    app.insert_resource(mw_boot_bevy::hot_reload::LiveRecords(Arc::new(db)));
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(rows(&app), 0, "nothing runs in play");
    app.world_mut().spawn(MenuBackdrop::default());
    app.update();
    assert_eq!(rows(&app), 1);
}
