//! A save's picture (`picture`): fed through the seam by a synthetic source; the save matters more than its picture.

use std::path::Path;

use sf_save::{SaveMode, SlotDir};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::picture::{encode, picture_key};
use crate::tests::{Globals, app, drain, load, new_game, save, wire, with_extra};

/// A gradient in every channel, `seed` telling pictures apart.
fn scene(width: u32, height: u32, seed: u8) -> Picture {
    let byte = |n: u32| u8::try_from(n % 256).unwrap();
    let rgba = (0..height).flat_map(|y| (0..width).flat_map(move |x| [byte(x), byte(y), byte(x + y).wrapping_add(seed), 255])).collect();
    Picture::new(width, height, rgba).unwrap()
}

/// `a` with a source and the feature on, every colour bit kept, a wait no test outlasts.
fn on(a: &mut App) {
    // The tunables' bindings write their defaults in the first frame.
    a.update();
    let mut p = a.world_mut().resource_mut::<SavePictures>();
    p.set_source(true);
    (p.on, p.color_bits, p.wait) = (true, 8, Duration::from_secs(3600));
}

fn pictures(a: &mut App) -> Mut<'_, SavePictures> {
    a.world_mut().resource_mut::<SavePictures>()
}

fn request(a: &mut App, req: SaveRequest) -> PictureAsk {
    a.world_mut().write_message(req);
    a.update();
    assert!(drain::<SaveDone>(a).is_empty(), "held for its picture");
    pictures(a).take_ask().expect("asked")
}

fn done(a: &mut App) -> SaveReport {
    a.update();
    let mut done = drain::<SaveDone>(a);
    assert_eq!(done.len(), 1, "{done:?}");
    done.pop().unwrap().0.unwrap()
}

fn stored(path: &Path) -> Option<Picture> {
    read_picture(&StdFs, path, &Limits::default())
}

fn sections(path: &Path) -> Vec<String> {
    SaveFile::open(std::fs::read(path).unwrap()).unwrap().entries().iter().map(|e| e.key.to_string()).collect()
}

#[test]
fn a_picture_fed_through_the_seam_is_in_the_save_of_the_moment_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    a.world_mut().resource_mut::<Globals>().0.insert("moment".into(), 1.0);
    a.world_mut().resource_mut::<SaveDisplay>().location_label = "Then".into();
    let ask = request(&mut a, SaveRequest::quick());
    assert_eq!((ask.width, ask.height), (256, 144));
    assert_eq!(pictures(&mut a).take_ask(), None, "a question is asked once");
    // The game goes on while the picture is on its way.
    a.world_mut().resource_mut::<Globals>().0.insert("moment".into(), 2.0);
    a.world_mut().resource_mut::<SaveDisplay>().location_label = "Later".into();
    a.update();
    assert!(drain::<SaveDone>(&mut a).is_empty());
    let fed = scene(256, 144, 0);
    pictures(&mut a).answer(ask.id, Some(fed.clone()));
    let report = done(&mut a);
    assert_eq!(stored(&report.path), Some(fed), "decodes back to it");
    let file = SaveFile::open(std::fs::read(&report.path).unwrap()).unwrap();
    assert!(file.entry(&picture_key()).unwrap().flags.contains(SectionFlags::OPTIONAL));
    let loaded = load(&mut a, LoadRequest::path(&report.path)).unwrap();
    assert_eq!((loaded.meta.location_label.as_str(), loaded.dormant.len()), ("Then", 0));
    assert_eq!(a.world().resource::<Globals>().0["moment"].to_bits(), 1.0f64.to_bits(), "the snapshot is of when it was asked for");
}

#[test]
fn a_large_picture_is_cropped_to_16_9_scaled_and_coarsened() {
    // The middle of a 4:3 and of a 32:9 frame is white, what the crop drops is black.
    let framed = |w: u32, h: u32, keep: &dyn Fn(u32, u32) -> bool| {
        let rgba = (0..h).flat_map(|y| (0..w).flat_map(move |x| if keep(x, y) { [255; 4] } else { [0, 0, 0, 255] })).collect();
        Picture::new(w, h, rgba).unwrap()
    };
    let small = picture::Stored { width: 256, color_bits: 6 };
    let back = |p: &Picture, s| {
        let dir = tempfile::tempdir().unwrap();
        let mut w = SaveWriter::new(FileKind::World, &SaveMeta::default());
        picture::add(&mut w, p, s);
        let path = dir.path().join("x.sfsave");
        std::fs::write(&path, w.finish()).unwrap();
        stored(&path).unwrap()
    };
    for p in [framed(1600, 1200, &|_, y| (150..1050).contains(&y)), framed(3200, 900, &|x, _| (800..2400).contains(&x))] {
        let out = back(&p, small);
        assert_eq!((out.width(), out.height()), (256, 144));
        assert!(out.rgba().iter().all(|c| *c == 255), "the centre, whole range");
    }
    // Never larger than its source; odd and tiny ones work.
    for (w, h) in [(100, 57), (3, 1), (1, 1), (1, 900)] {
        let out = back(&scene(w, h, 0), small);
        assert!(out.width() <= w && out.height() <= h && out.width() <= 256);
    }
    // Fewer bits: nearly the same colours, a smaller file.
    let (p, fine) = (scene(1280, 720, 7), picture::Stored { width: 256, color_bits: 8 });
    let (exact, coarse) = (back(&p, fine), back(&p, small));
    assert!(exact.rgba().iter().zip(coarse.rgba()).all(|(a, b)| a.abs_diff(*b) <= 3));
    // As large as it was kept, with grain as a drawn ground has: a perfect gradient packs well either way.
    let mut rng = 1u32;
    let mut grain = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        u8::try_from(rng % 24).unwrap()
    };
    let ground = scene(256, 144, 0).into_rgba().into_iter().map(|c| c / 2 + 40 + grain()).collect();
    let ground = Picture::new(256, 144, ground).unwrap();
    let (six, eight) = (encode(&ground, small).unwrap().len(), encode(&ground, fine).unwrap().len());
    println!("6 bits: {six} bytes, 8 bits: {eight} bytes");
    assert!(six < eight);
    assert_eq!(Picture::new(2, 2, vec![0; 15]), None);
    assert_eq!(Picture::new(0, 2, Vec::new()), None);
}

/// Off (the default), without a source, or with no time to wait: nothing is asked for and the save ends in its frame.
#[test]
fn off_or_without_a_source_nothing_is_asked_and_the_save_is_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    let plain = sections(&save(&mut a, SaveRequest::quick()).path);
    assert!(!plain.contains(&"sf/thumbnail".to_owned()));
    pictures(&mut a).set_source(true);
    let asks_nothing = |a: &mut App, why: &str| {
        assert_eq!(sections(&save(a, SaveRequest::quick()).path), plain, "{why}");
        assert_eq!(pictures(a).take_ask(), None, "{why}");
    };
    asks_nothing(&mut a, "off by default");
    let set = |a: &mut App, name: &str, value: &str| {
        a.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        a.update();
        a.update();
    };
    set(&mut a, "save.thumbnail.on", "true");
    pictures(&mut a).set_source(false);
    asks_nothing(&mut a, "no source");
    pictures(&mut a).set_source(true);
    set(&mut a, "save.thumbnail.wait_s", "0");
    asks_nothing(&mut a, "no wait");
    // The live switches reach the next save.
    set(&mut a, "save.thumbnail.wait_s", "5");
    set(&mut a, "save.thumbnail.width", "128");
    set(&mut a, "save.thumbnail.color_bits", "2");
    let ask = request(&mut a, SaveRequest::quick());
    assert_eq!((ask.width, ask.height), (128, 72));
    pictures(&mut a).answer(ask.id, Some(scene(1280, 720, 0)));
    let got = stored(&done(&mut a).path).unwrap();
    assert_eq!((got.width(), got.height()), (128, 72));
    assert!(got.rgba().iter().all(|c| c % 85 == 0), "two bits a channel");
    // Switched off while one waits: it goes on at once.
    let ask = request(&mut a, SaveRequest::quick());
    set(&mut a, "save.thumbnail.on", "false");
    pictures(&mut a).answer(ask.id, Some(scene(16, 9, 0)));
    assert_eq!(sections(&drain::<SaveDone>(&mut a).pop().unwrap().0.unwrap().path), plain);
}

#[test]
fn a_missing_declined_or_late_picture_never_fails_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    // Declined.
    let ask = request(&mut a, SaveRequest::quick());
    pictures(&mut a).answer(ask.id, None);
    assert_eq!(stored(&done(&mut a).path), None);
    // The source went away.
    request(&mut a, SaveRequest::quick());
    pictures(&mut a).set_source(false);
    assert_eq!(stored(&done(&mut a).path), None);
    pictures(&mut a).set_source(true);
    // Never answered: real time passes, the game's own may stand still.
    pictures(&mut a).wait = Duration::from_millis(30);
    let late = request(&mut a, SaveRequest::quick());
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(stored(&done(&mut a).path), None);
    // Its answer comes too late, also for the next save.
    pictures(&mut a).answer(late.id, Some(scene(64, 36, 1)));
    pictures(&mut a).wait = Duration::from_secs(3600);
    let ask = request(&mut a, SaveRequest::quick());
    pictures(&mut a).answer(late.id, Some(scene(64, 36, 1)));
    a.update();
    assert!(drain::<SaveDone>(&mut a).is_empty(), "still waiting for its own");
    let own = scene(64, 36, 2);
    pictures(&mut a).answer(ask.id, Some(own.clone()));
    assert_eq!(stored(&done(&mut a).path), Some(own));
}

/// On the task pool: requests queue behind a held save, no frame waits, each save has its own picture.
#[test]
fn queued_saves_get_their_own_pictures_off_the_main_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path(), true);
    wire(&mut a);
    on(&mut a);
    a.world_mut().write_message(SaveRequest::quick());
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    let mut paths = Vec::new();
    for seed in [1, 2] {
        let t = Instant::now();
        let ask = loop {
            a.update();
            paths.extend(drain::<SaveDone>(&mut a).into_iter().map(|d| d.0.unwrap().path));
            if let Some(ask) = pictures(&mut a).take_ask() {
                break ask;
            }
            assert!(t.elapsed() < Duration::from_secs(30));
        };
        assert_eq!(paths.len(), usize::from(seed) - 1, "one at a time");
        pictures(&mut a).answer(ask.id, Some(scene(160, 90, seed)));
    }
    let t = Instant::now();
    while paths.len() < 2 {
        a.update();
        paths.extend(drain::<SaveDone>(&mut a).into_iter().map(|d| d.0.unwrap().path));
        assert!(t.elapsed() < Duration::from_secs(30));
    }
    assert_eq!(paths.iter().map(|p| stored(p)).collect::<Vec<_>>(), [Some(scene(160, 90, 1)), Some(scene(160, 90, 2))]);
}

fn leave_save(a: &mut App) -> Option<LeaveSave> {
    drain::<LeaveEvent>(a).into_iter().find_map(|e| match e {
        LeaveEvent::Go { save, .. } => Some(save),
        _ => None,
    })
}

#[test]
fn the_exit_save_waits_for_its_picture_within_the_exits_own_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    a.world_mut().write_message(LeaveRequest(LeaveTo::FrontEnd));
    a.update();
    a.update();
    assert_eq!(leave_save(&mut a), None, "not without its save");
    let ask = pictures(&mut a).take_ask().unwrap();
    pictures(&mut a).answer(ask.id, Some(scene(64, 36, 0)));
    a.update();
    let Some(LeaveSave::Saved(path)) = leave_save(&mut a) else { panic!("saved") };
    assert_eq!(stored(&path), Some(scene(64, 36, 0)));
    // No picture comes and the save's wait is longer than the exit's: the save is still written.
    a.world_mut().resource_mut::<SaveOnExit>().max_wait = Duration::from_millis(400);
    a.world_mut().write_message(LeaveRequest(LeaveTo::Desktop));
    a.update();
    std::thread::sleep(Duration::from_millis(210));
    a.update();
    let Some(LeaveSave::Saved(path)) = leave_save(&mut a) else { panic!("saved") };
    assert_eq!(stored(&path), None);
}

/// An autosave held for its picture is written when nobody waits for it any more: the app leaves, or drops the world.
#[test]
fn a_held_save_outlives_the_world_it_is_of() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    a.world_mut().resource_mut::<SaveOnExit>().on = false;
    request(&mut a, SaveRequest::slot(SaveReason::Auto));
    let world = a.world().resource::<SaveSession>().world_id;
    a.world_mut().write_message(LeaveRequest(LeaveTo::Desktop));
    a.update();
    a.update();
    assert!(matches!(leave_save(&mut a), Some(LeaveSave::Skipped(_))));
    let autos = || SlotDir::world(dir.path(), SaveMode::Single, world).list(&StdFs).len();
    assert_eq!(autos(), 1);
    a.update();
    drain::<SaveDone>(&mut a);
    request(&mut a, SaveRequest::slot(SaveReason::Auto));
    abandon_session(a.world_mut());
    assert_eq!(autos(), 2);
}

#[test]
fn a_loaded_saves_picture_is_not_in_later_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    let ask = request(&mut a, SaveRequest::quick());
    pictures(&mut a).answer(ask.id, Some(scene(64, 36, 0)));
    let old = done(&mut a).path;
    load(&mut a, LoadRequest::path(&old)).unwrap();
    assert!(a.world().resource::<DormantSections>().is_empty());
    pictures(&mut a).on = false;
    let later = save(&mut a, SaveRequest::slot(SaveReason::Manual)).path;
    assert!(stored(&old).is_some());
    assert!(!sections(&later).contains(&"sf/thumbnail".to_owned()));
}

/// A bad, foreign or oversized picture is no picture, and its save as good as any.
#[test]
fn a_bad_picture_is_none_and_its_save_loads() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let plain = save(&mut a, SaveRequest::quick()).path;
    assert_eq!(stored(&plain), None);
    assert_eq!(stored(&dir.path().join("none.sfsave")), None);
    let good = encode(&scene(64, 36, 0), picture::Stored { width: 64, color_bits: 8 }).unwrap();
    let huge = encode(&scene(2000, 1125, 0), picture::Stored { width: 2000, color_bits: 2 }).unwrap();
    let cut = good[..good.len() / 2].to_vec();
    for (version, bytes, shown) in [(1, good.clone(), true), (2, good.clone(), false), (1, huge, false), (1, cut, false), (1, b"no png".to_vec(), false)] {
        let path = with_extra(&plain, &[(picture_key(), version, SectionFlags::OPTIONAL, bytes)]);
        assert_eq!(stored(&path).is_some(), shown);
        let report = load(&mut a, LoadRequest::path(&path)).unwrap();
        assert!(report.skipped.is_empty() && report.dormant.is_empty());
    }
    // Rotten on disk.
    let path = with_extra(&plain, &[(picture_key(), 1, SectionFlags::OPTIONAL, good)]);
    let mut bytes = std::fs::read(&path).unwrap();
    let f = SaveFile::open(bytes.clone()).unwrap();
    bytes[usize::try_from(f.preamble().area_start() + f.entry(&picture_key()).unwrap().offset).unwrap()] ^= 1;
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(stored(&path), None);
    a.world_mut().write_message(VerifyRequest(LoadSource::Path(path.clone())));
    a.update();
    let checked = drain::<VerifyDone>(&mut a).pop().unwrap().result.unwrap();
    assert_eq!((checked.path, checked.passed_over.len()), (path, 0));
}

/// A retried autosave can be held for longer than the retry: no second one is queued behind it.
#[test]
fn a_held_autosave_is_not_retried() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    on(&mut a);
    request(&mut a, SaveRequest::slot(SaveReason::Auto));
    a.world_mut().resource_mut::<Runner>().auto_retry = Some(Duration::ZERO);
    a.world_mut().resource_mut::<SaveSession>().play_time = AUTOSAVE_RETRY * 2;
    a.update();
    let runner = a.world().resource::<Runner>();
    assert!(runner.saving.is_some() && runner.saves.is_empty());
}
