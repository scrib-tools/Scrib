//! Which picture is at which step ([`Pictures`]), and the system that moves them on.

use std::path::PathBuf;

use bevy_asset::{AssetServer, Assets, Handle, LoadState, RecursiveDependencyLoadState};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_platform::collections::HashMap;
use bevy_tasks::{IoTaskPool, Task, block_on};
use bevy_time::{Real, Time};
use bevy_world_serialization::WorldAsset;
use log::warn;
use sf_texture_bevy::TextureStreamer;
use sf_tunables_bevy::Tunables;

use crate::disk::{self, Found};
use crate::pixels::{self, Pixels};
use crate::studio::{self, Inbox, Studio};
use crate::view::{Model, Picture, Rules, Shot};

/// What a caller has of a picture.
#[derive(Clone, Debug, PartialEq)]
pub enum PictureState {
    Waiting,
    Ready(Handle<Image>),
    /// There will be none (the log says why): the caller shows its own icon.
    Failed,
}

enum Step {
    Asked,
    Finding(Task<Result<Found, String>>),
    Loading { scene: Handle<WorldAsset>, file: Option<PathBuf>, since: f64 },
    /// Loaded, waits for the studio. `since`: its first time there, when that gave no pixels.
    Loaded { scene: Handle<WorldAsset>, file: Option<PathBuf>, since: Option<f64> },
    /// In the studio; `calm` = frames in a row it could be drawn.
    Posing { scene: Handle<WorldAsset>, file: Option<PathBuf>, since: f64, calm: u32 },
    Reading { scene: Handle<WorldAsset>, file: Option<PathBuf>, since: f64, reader: Entity },
    Packing { scene: Handle<WorldAsset>, file: Option<PathBuf>, since: f64, task: Task<Option<Pixels>> },
    Ready(Handle<Image>),
    Failed,
}

struct Entry {
    step: Step,
    priority: i32,
    /// When it was first asked for: the earlier one goes first among equals.
    turn: u64,
    /// When it was last asked for.
    used: u64,
}

/// The pictures asked for. Ask as often as you like, each frame if you want: the same [`Picture`] is drawn once.
#[derive(Resource)]
pub struct Pictures {
    entries: HashMap<Picture, Entry>,
    rules: Rules,
    folder: Option<PathBuf>,
    clock: u64,
    studio: Option<Studio>,
    /// Whose model stands in the studio.
    posing: Option<Picture>,
    /// `clock` when the finished pictures were last counted: what was asked for since is in use.
    counted: u64,
    /// Work on the folder under way (its size limit, or emptying it); nothing is looked up meanwhile when `true`.
    tidying: Option<(Task<()>, bool)>,
    /// Files may have been written since the folder was last held to its size.
    grown: bool,
}

impl Pictures {
    pub(crate) fn new(folder: Option<PathBuf>) -> Self {
        let rules = Rules::from_tunables(&sf_tunables::Tunables::default());
        Self { entries: HashMap::default(), rules, folder, clock: 0, studio: None, posing: None, counted: 0, tidying: None, grown: true }
    }

    /// The picture, or its place in the queue: higher `priority` first, then the one asked for earlier. Keep the
    /// image's handle while you show it; a picture nobody has asked for lately is let go, and asking again reads its
    /// file.
    pub fn ask(&mut self, picture: &Picture, priority: i32) -> PictureState {
        self.clock += 1;
        let clock = self.clock;
        let entry = self.entries.entry(picture.named()).or_insert(Entry { step: Step::Asked, priority, turn: clock, used: clock });
        entry.priority = priority;
        entry.used = clock;
        match &entry.step {
            Step::Ready(image) => PictureState::Ready(image.clone()),
            Step::Failed => PictureState::Failed,
            _ => PictureState::Waiting,
        }
    }

    /// Forgets the waiting pictures `keep` refuses (scrolled away, the screen closed). The one in the studio is
    /// finished.
    pub fn keep_waiting(&mut self, mut keep: impl FnMut(&Picture) -> bool) {
        self.entries.retain(|picture, entry| {
            let waits = matches!(entry.step, Step::Asked | Step::Finding(_) | Step::Loading { .. } | Step::Loaded { since: None, .. });
            !waits || keep(picture)
        });
    }

    /// Draws every picture again when it is asked for: forgets them all and empties the folder.
    pub fn redraw(&mut self) {
        self.entries.clear();
        if let Some(folder) = self.folder.clone() {
            self.tidying = Some((IoTaskPool::get().spawn(async move { disk::hold_to(&folder, 0) }), true));
        }
    }

    /// Takes `image` as the finished `picture` (one drawn elsewhere; a test without a GPU).
    pub fn put(&mut self, picture: &Picture, image: Handle<Image>) {
        self.clock += 1;
        let clock = self.clock;
        self.entries.insert(picture.named(), Entry { step: Step::Ready(image), priority: 0, turn: clock, used: clock });
    }

    /// The pictures not finished yet, the next one first.
    #[must_use]
    pub fn waiting(&self) -> Vec<Picture> {
        let mut waiting: Vec<_> = self.entries.iter().filter(|(_, e)| !matches!(e.step, Step::Ready(_) | Step::Failed)).collect();
        waiting.sort_by_key(|(_, e)| (std::cmp::Reverse(e.priority), e.turn));
        waiting.into_iter().map(|(p, _)| p.clone()).collect()
    }

    /// Finished pictures in memory.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.entries.values().filter(|e| matches!(e.step, Step::Ready(_))).count()
    }

    fn next(&self, at: impl Fn(&Step) -> bool) -> Option<Picture> {
        let waiting = self.entries.iter().filter(|(_, e)| at(&e.step));
        waiting.min_by_key(|(_, e)| (std::cmp::Reverse(e.priority), e.turn)).map(|(picture, _)| picture.clone())
    }

    fn working(&self) -> bool {
        self.entries.values().any(|e| !matches!(e.step, Step::Ready(_) | Step::Failed))
    }
}

pub(crate) fn busy(pictures: Res<Pictures>) -> bool {
    pictures.studio.is_some() || pictures.working() || pictures.tidying.is_some()
}

/// A change of the studio's look makes every picture another one: all are forgotten, and drawn again when asked for.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn apply_tunables(store: Option<Res<Tunables>>, mut pictures: ResMut<Pictures>) {
    let Some(store) = store.filter(DetectChanges::is_changed) else { return };
    let rules = Rules::from_tunables(&store.0);
    if rules != pictures.rules {
        if rules.look != pictures.rules.look {
            pictures.entries.clear();
        }
        pictures.rules = rules;
    }
}

/// Moves every picture on by at most one step; the studio takes at most one picture a frame.
pub(crate) fn drive(world: &mut World) {
    world.resource_scope::<Pictures, _>(|world, mut pictures| {
        let now = world.resource::<Time<Real>>().elapsed_secs_f64();
        let inbox = std::mem::take(&mut world.resource_mut::<Inbox>().0);
        pictures.advance(world, now, &inbox);
        for (reader, _) in inbox {
            if let Ok(reader) = world.get_entity_mut(reader) {
                reader.despawn();
            }
        }
        pictures.pose(world, now);
        pictures.tidy();
        pictures.start(world);
        pictures.let_go();
    });
}

impl Pictures {
    fn advance(&mut self, world: &mut World, now: f64, inbox: &[(Entity, Vec<u8>)]) {
        let rules = self.rules;
        for (picture, entry) in &mut self.entries {
            let step = std::mem::replace(&mut entry.step, Step::Failed);
            entry.step = step.advance(world, picture, &rules, now, inbox).unwrap_or_else(|why| {
                warn!("no picture of {}: {why}", picture.model);
                Step::Failed
            });
        }
    }

    /// The studio: take the picture when it is calm, then the next model.
    fn pose(&mut self, world: &mut World, now: f64) {
        if let Some(picture) = &self.posing {
            let calm = self.studio.as_ref().is_some_and(|s| s.drawable(world));
            let waiting = world.get_resource::<TextureStreamer>().is_some_and(|s| s.offscreen_waiting() > 0);
            if let Some(Step::Posing { since, calm: frames, .. }) = self.entries.get_mut(picture).map(|e| &mut e.step) {
                let sharp = !waiting || now - *since >= self.rules.texture_wait_s;
                *frames = if calm && sharp { *frames + 1 } else { 0 };
                if *frames > self.rules.settle_frames
                    && let Some(studio) = &self.studio
                    && let Some(entry) = self.entries.get_mut(picture)
                    && let Step::Posing { scene, file, since, .. } = std::mem::replace(&mut entry.step, Step::Failed)
                {
                    // The model stays until the next frame: this one is still drawn, and copied after.
                    entry.step = Step::Reading { scene, file, since, reader: studio.take(world) };
                }
                return;
            }
            self.posing = None;
            if let Some(studio) = &mut self.studio {
                studio.clear(world);
            }
        }
        while let Some(picture) = self.next(|s| matches!(s, Step::Loaded { .. })) {
            let studio = self.studio.get_or_insert_with(|| Studio::open(world));
            let Some(entry) = self.entries.get_mut(&picture) else { return };
            let Step::Loaded { scene, file, since } = std::mem::replace(&mut entry.step, Step::Failed) else { return };
            match studio.set(world, &scene, &Shot::new(&picture, &self.rules.look)) {
                Ok(()) => {
                    entry.step = Step::Posing { scene, file, since: since.unwrap_or(now), calm: 0 };
                    self.posing = Some(picture);
                    return;
                }
                Err(why) => warn!("no picture of {}: {why}", picture.model),
            }
        }
        if !self.working()
            && let Some(studio) = self.studio.take()
        {
            studio.close(world);
        }
    }

    /// Holds the folder to its size once the queue is empty, when files may have been written since the last time.
    fn tidy(&mut self) {
        self.tidying.take_if(|(task, _)| task.is_finished());
        if self.working() {
            self.grown = true;
        } else if std::mem::take(&mut self.grown)
            && self.tidying.is_none()
            && let Some(folder) = self.folder.clone()
        {
            let limit = self.rules.folder_bytes;
            self.tidying = Some((IoTaskPool::get().spawn(async move { disk::hold_to(&folder, limit) }), false));
        }
    }

    /// Starts the first ones in the queue, as many as may be under way at once.
    fn start(&mut self, world: &World) {
        if self.tidying.as_ref().is_some_and(|(_, emptying)| *emptying) {
            return;
        }
        let now = world.resource::<Time<Real>>().elapsed_secs_f64();
        let under_way = |s: &Step| !matches!(s, Step::Asked | Step::Ready(_) | Step::Failed);
        let mut count = self.entries.values().filter(|e| under_way(&e.step)).count();
        while count < self.rules.at_once
            && let Some(picture) = self.next(|s| matches!(s, Step::Asked))
        {
            let shot = Shot::new(&picture, &self.rules.look);
            let step = match (&picture.model, &self.folder) {
                (Model::Path(path), Some(folder)) => {
                    let server = world.resource::<AssetServer>().clone();
                    let find = disk::find(server, folder.clone(), path.clone(), picture.stamp, shot);
                    Step::Finding(IoTaskPool::get().spawn(find))
                }
                (model, _) => load(world, model, None, now),
            };
            if let Some(entry) = self.entries.get_mut(&picture) {
                entry.step = step;
            }
            count += 1;
        }
    }

    /// Keeps the `picture.kept` finished pictures asked for last, and all that were asked for since the last call.
    fn let_go(&mut self) {
        let in_use = std::mem::replace(&mut self.counted, self.clock);
        let mut ready: Vec<u64> = self.entries.values().filter(|e| matches!(e.step, Step::Ready(_))).map(|e| e.used).collect();
        if ready.len() > self.rules.kept {
            ready.sort_unstable();
            let oldest_kept = ready[ready.len() - self.rules.kept].min(in_use + 1);
            self.entries.retain(|_, e| !matches!(e.step, Step::Ready(_)) || e.used >= oldest_kept);
        }
    }
}

fn load(world: &World, model: &Model, file: Option<PathBuf>, since: f64) -> Step {
    let scene = match model {
        Model::Path(path) => world.resource::<AssetServer>().load(path.clone()),
        Model::Scene(scene) => scene.clone(),
    };
    Step::Loading { scene, file, since }
}

fn loaded(world: &World, scene: &Handle<WorldAsset>) -> Result<bool, String> {
    match world.resource::<AssetServer>().get_load_states(scene.id()) {
        Some((LoadState::Failed(e), ..) | (_, _, RecursiveDependencyLoadState::Failed(e))) => Err(e.to_string()),
        Some((.., all)) => Ok(all.is_loaded()),
        None => Ok(world.resource::<Assets<WorldAsset>>().contains(scene.id())),
    }
}

impl Step {
    fn advance(self, world: &mut World, picture: &Picture, rules: &Rules, now: f64, inbox: &[(Entity, Vec<u8>)]) -> Result<Self, String> {
        let late = |since: f64| now - since > rules.time_limit_s;
        let limit = rules.time_limit_s;
        Ok(match self {
            Self::Finding(task) if task.is_finished() => {
                let found = block_on(task)?;
                match found.pixels {
                    Some(pixels) => Self::ready(world, pixels),
                    None => load(world, &picture.model, found.file, now),
                }
            }
            Self::Loading { scene, file, since } => {
                if loaded(world, &scene)? {
                    Self::Loaded { scene, file, since: None }
                } else if late(since) {
                    return Err(format!("not loaded after {limit} s"));
                } else {
                    Self::Loading { scene, file, since }
                }
            }
            Self::Posing { since, .. } | Self::Reading { since, .. } if late(since) => {
                return Err(format!("the studio had nothing to show after {limit} s"));
            }
            Self::Reading { scene, file, since, reader } => match inbox.iter().find(|(from, _)| *from == reader) {
                Some((_, raw)) => {
                    let (raw, shot, to) = (raw.clone(), Shot::new(picture, &rules.look), file.clone());
                    let task = IoTaskPool::get().spawn(async move { pack(&raw, &shot, to) });
                    Self::Packing { scene, file, since, task }
                }
                None => Self::Reading { scene, file, since, reader },
            },
            Self::Packing { scene, file, since, task } if task.is_finished() => match block_on(task) {
                Some(pixels) => Self::ready(world, pixels),
                None if late(since) => return Err(format!("the studio had nothing to show after {limit} s")),
                // Something the whole view needs (tonemapping) was not compiled yet: once more.
                None => Self::Loaded { scene, file, since: Some(since) },
            },
            other => other,
        })
    }

    fn ready(world: &mut World, pixels: Pixels) -> Self {
        Self::Ready(world.resource_mut::<Assets<Image>>().add(studio::image(pixels)))
    }
}

fn pack(raw: &[u8], shot: &Shot, file: Option<PathBuf>) -> Option<Pixels> {
    let pixels = pixels::pack(raw, shot.size, shot.supersample)?;
    if let Some(file) = file
        && let Err(e) = pixels::write(&file, &pixels)
    {
        warn!("picture not kept in {}: {e}", file.display());
    }
    Some(pixels)
}
