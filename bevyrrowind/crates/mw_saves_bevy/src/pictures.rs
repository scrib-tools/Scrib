//! The save list's pictures: each listed save's `sf/thumbnail` (`sf_save_bevy::read_picture`), read and decoded on the IO
//! pool, only that section of the file, once while the screen is open. The rows are there at once and get their picture
//! when it comes; closing the screen frees them. Nothing is read with `save.thumbnail.on` off.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::task::Poll;

use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_tasks::futures_lite::future;
use bevy_tasks::{IoTaskPool, Task, TaskPool};
use sf_save_bevy::{Picture, SaveConfig, SaveStorage, read_picture};
use sf_ui_screens::{SaveLoadModel, SaveLoadRow, SaveLoadScreen};
use wgpu_types::{Extent3d, TextureDimension, TextureFormat};

use crate::menu::Folder;

/// Which picture: a file overwritten is another save.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SavePicture {
    pub path: PathBuf,
    /// The meta's `save_id`.
    pub save: u128,
}

/// One save's picture on its way: read and decoded on the IO pool.
pub struct PictureRead(Task<Option<Picture>>);

impl PictureRead {
    pub fn start(storage: &SaveStorage, config: &SaveConfig, path: PathBuf) -> Self {
        let (fs, limits) = (storage.0.clone(), config.limits);
        Self(IoTaskPool::get_or_init(TaskPool::new).spawn(async move { read_picture(&*fs, &path, &limits) }))
    }

    /// The picture once it is read, `None` for a save without one. Not to be asked again after that.
    pub fn poll(&mut self, images: &mut Assets<Image>) -> Poll<Option<Handle<Image>>> {
        if !self.0.is_finished() {
            return Poll::Pending;
        }
        Poll::Ready(future::block_on(future::poll_once(&mut self.0)).flatten().map(|p| images.add(image(p))))
    }
}

enum Shot {
    Coming(PictureRead),
    /// `None`: that save has none.
    Here(Option<Handle<Image>>),
}

/// The open screen's pictures.
#[derive(Resource, Default)]
pub(crate) struct Shots {
    /// The switch as the list last saw it.
    pub on: bool,
    /// By row id.
    listed: BTreeMap<String, SavePicture>,
    read: HashMap<SavePicture, Shot>,
}

impl Shots {
    /// [`arrive`] has pictures to wait for or to drop.
    pub(crate) fn pending(&self) -> bool {
        !self.read.is_empty()
    }

    /// `model` lists the saves of `listed`: those at hand go in, the others are read, the top row's first.
    pub(crate) fn show(&mut self, listed: BTreeMap<String, SavePicture>, model: &mut SaveLoadModel, folder: &Folder) {
        self.on = folder.with_pictures();
        self.listed = if self.on { listed } else { BTreeMap::new() };
        let listed = &self.listed;
        self.read.retain(|k, _| listed.values().any(|l| l == k));
        for row in model.rows() {
            let SaveLoadRow::Entry(id) = row else { continue };
            let Some(picture) = listed.get(&id) else { continue };
            let shot = self.read.entry(picture.clone()).or_insert_with(|| Shot::Coming(PictureRead::start(&folder.storage, &folder.config, picture.path.clone())));
            if let (Shot::Here(Some(image)), Some(entry)) = (shot, model.entries.iter_mut().find(|e| e.id == id)) {
                entry.thumbnail = Some(image.clone());
            }
        }
    }
}

fn image(picture: Picture) -> Image {
    let size = Extent3d { width: picture.width(), height: picture.height(), depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, picture.into_rgba(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

/// Pictures that were read go into their rows; with the screen closed they are dropped.
pub(crate) fn arrive(mut shots: ResMut<Shots>, images: Option<ResMut<Assets<Image>>>, mut screens: Query<&mut SaveLoadScreen>) {
    if !shots.pending() {
        return;
    }
    let (Some(mut images), false) = (images, screens.is_empty()) else {
        *shots = Shots { on: shots.on, ..Shots::default() };
        return;
    };
    let Shots { listed, read, .. } = &mut *shots;
    for (id, picture) in listed {
        let Some(shot) = read.get_mut(picture) else { continue };
        let Shot::Coming(coming) = shot else { continue };
        let Poll::Ready(handle) = coming.poll(&mut images) else { continue };
        *shot = Shot::Here(handle.clone());
        if handle.is_none() {
            continue;
        }
        for mut screen in &mut screens {
            if let Some(entry) = screen.model.entries.iter_mut().find(|e| e.id == *id) {
                entry.thumbnail.clone_from(&handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Seek, SeekFrom};
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::thread::{self, ThreadId};
    use std::time::{Duration, Instant};

    use bevy_app::prelude::*;
    use sf_save_bevy::sf_save::{ReadSeek, SaveFile, SaveFs, SaveReason, SectionKey, StdFs};
    use sf_save_bevy::{SaveConfig, SaveDone, SavePictures, SaveRequest, SaveStorage, SfSavePlugin};
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
    use sf_ui_screens::{SaveLoadEvent, SaveLoadMode};

    use super::*;
    use crate::menu::{DeferLoads, OpenSaveLoad, SaveList};

    /// Bytes of a save list's own opens: which file, how many, on which thread.
    #[derive(Clone, Default)]
    struct Reads(Arc<Mutex<Vec<(PathBuf, u64, ThreadId)>>>);

    struct Counted {
        inner: Box<dyn ReadSeek>,
        n: u64,
        path: PathBuf,
        log: Reads,
    }
    impl Read for Counted {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.n += n as u64;
            Ok(n)
        }
    }
    impl Seek for Counted {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }
    impl Drop for Counted {
        fn drop(&mut self) {
            self.log.0.lock().unwrap().push((self.path.clone(), self.n, thread::current().id()));
        }
    }

    struct CountingFs(Reads);
    impl SaveFs for CountingFs {
        fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            StdFs.write_synced(path, bytes)
        }
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            StdFs.read(path)
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
            Ok(Box::new(Counted { inner: StdFs.open(path)?, n: 0, path: path.to_owned(), log: self.0.clone() }))
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            StdFs.rename(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> io::Result<()> {
            StdFs.sync_dir(dir)
        }
        fn remove(&self, path: &Path) -> io::Result<()> {
            StdFs.remove(path)
        }
        fn exists(&self, path: &Path) -> bool {
            StdFs.exists(path)
        }
        fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
            StdFs.create_dir_all(dir)
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
            StdFs.list(dir)
        }
        fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
            StdFs.list_dirs(dir)
        }
    }

    fn shade(c: u8) -> Picture {
        Picture::new(64, 36, [c, c, c, 255].repeat(64 * 36)).unwrap()
    }

    /// A manual save, over `path` if given, with the picture `shade` or without one.
    fn save(app: &mut App, path: Option<&Path>, with: Option<u8>) -> PathBuf {
        app.world_mut().resource_mut::<SavePictures>().set_source(with.is_some());
        app.world_mut().write_message(path.map_or(SaveRequest::slot(SaveReason::Manual), SaveRequest::to_path));
        app.update();
        if let Some(c) = with {
            let mut p = app.world_mut().resource_mut::<SavePictures>();
            let ask = p.take_ask().expect("asked");
            p.answer(ask.id, Some(shade(c)));
            app.update();
        }
        // Read, not drained: the list hears of it too.
        let done = app.world().resource::<Messages<SaveDone>>().iter_current_update_messages().last().expect("saved");
        done.0.as_ref().expect("saved").path.clone()
    }

    fn app(root: &Path) -> (App, Reads) {
        let mut app = App::new();
        let reads = Reads::default();
        let config = SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() };
        app.insert_resource(SaveStorage(Arc::new(CountingFs(reads.clone()))));
        app.add_plugins(SfSavePlugin { config });
        app.init_resource::<UiRegistryRes>().init_resource::<ScreenStackRes>().init_resource::<Assets<Image>>();
        app.add_message::<SaveLoadEvent>();
        crate::menu::add(&mut app);
        // Systems on the test's thread: what runs elsewhere is a task.
        app.edit_schedule(Update, |s| {
            s.set_executor(bevy_ecs::schedule::SingleThreadedExecutor::new());
        });
        app.update();
        let mut p = app.world_mut().resource_mut::<SavePictures>();
        (p.on, p.color_bits, p.wait) = (true, 8, Duration::from_secs(3600));
        (app, reads)
    }

    /// Updates until every picture asked for is there.
    fn settle(app: &mut App) {
        let t = Instant::now();
        app.update();
        while app.world().resource::<Shots>().read.values().any(|s| matches!(s, Shot::Coming(_))) {
            assert!(t.elapsed() < Duration::from_secs(30));
            app.update();
        }
    }

    /// The grey the picture in `path`'s row shows; the save must be listed.
    fn row(app: &mut App, path: &Path) -> Option<u8> {
        let id = app.world().resource::<SaveList>().0.iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone()).expect("listed");
        let screen = app.world_mut().query::<&SaveLoadScreen>().single(app.world()).unwrap();
        let entry = screen.model.entry(&id).expect("a row").clone();
        assert!(!entry.damaged);
        let images = app.world().resource::<Assets<Image>>();
        entry.thumbnail.map(|h| {
            let image = images.get(&h).expect("there");
            assert_eq!((image.width(), image.height()), (64, 36));
            image.data.as_ref().expect("pixels")[0]
        })
    }

    fn open(app: &mut App) {
        app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Save));
    }

    #[test]
    fn the_list_reads_each_picture_once_off_the_main_thread_and_shows_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, reads) = app(dir.path());
        let (with, without, bad) = (save(&mut app, None, Some(10)), save(&mut app, None, None), save(&mut app, None, Some(30)));
        let thumb = SectionKey::new("sf", "thumbnail").unwrap();
        let mut bytes = std::fs::read(&bad).unwrap();
        let file = SaveFile::open(bytes.clone()).unwrap();
        bytes[usize::try_from(file.preamble().area_start() + file.entry(&thumb).unwrap().offset).unwrap()] ^= 1;
        std::fs::write(&bad, bytes).unwrap();
        reads.0.lock().unwrap().clear();

        open(&mut app);
        settle(&mut app);
        assert_eq!([&with, &without, &bad].map(|p| row(&mut app, p)), [Some(10), None, None]);
        let main = thread::current().id();
        let elsewhere = |path: &Path| reads.0.lock().unwrap().iter().filter(|r| r.0 == path && r.2 != main).map(|r| r.1).collect::<Vec<_>>();
        let file = SaveFile::open(std::fs::read(&with).unwrap()).unwrap();
        let only = file.preamble().area_start() + file.entry(&thumb).unwrap().stored_len;
        assert_eq!(elsewhere(&with), [only], "the head and its own section");
        let head = file.preamble().area_start() + file.entries()[0].stored_len;
        assert!(reads.0.lock().unwrap().iter().filter(|r| r.0 == with && r.2 == main).all(|r| r.1 == head), "the main thread reads the meta only");

        // Another save lists the folder again: the pictures at hand stay, only the new one is read.
        let new = save(&mut app, None, Some(50));
        assert_eq!(row(&mut app, &with), Some(10), "never gone in between");
        settle(&mut app);
        assert_eq!((row(&mut app, &new), elsewhere(&with).len(), elsewhere(&new).len()), (Some(50), 1, 1));
        // Overwritten: the same file, another picture.
        save(&mut app, Some(&with), Some(90));
        settle(&mut app);
        assert_eq!(row(&mut app, &with), Some(90));

        // The live switch, with the screen open.
        app.world_mut().resource_mut::<SavePictures>().on = false;
        settle(&mut app);
        assert_eq!(row(&mut app, &with), None);
        app.world_mut().resource_mut::<SavePictures>().on = true;
        settle(&mut app);
        assert_eq!(row(&mut app, &with), Some(90));

        // Closed: nothing stays in memory.
        let close = |app: &mut App| {
            let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).unwrap();
            app.world_mut().despawn(screen);
            app.insert_resource(ScreenStackRes::default());
            app.update();
            assert!(app.world().resource::<Shots>().read.is_empty());
        };
        close(&mut app);
        // The front end's list, over every world.
        app.insert_resource(DeferLoads);
        app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Load));
        settle(&mut app);
        assert_eq!([&with, &without].map(|p| row(&mut app, p)), [Some(90), None]);
        close(&mut app);
    }

    #[test]
    fn switched_off_the_list_reads_no_picture() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, reads) = app(dir.path());
        let with = save(&mut app, None, Some(10));
        app.world_mut().resource_mut::<SavePictures>().on = false;
        reads.0.lock().unwrap().clear();
        open(&mut app);
        settle(&mut app);
        assert_eq!(row(&mut app, &with), None);
        let main = thread::current().id();
        assert!(reads.0.lock().unwrap().iter().all(|r| r.2 == main));
    }
}
