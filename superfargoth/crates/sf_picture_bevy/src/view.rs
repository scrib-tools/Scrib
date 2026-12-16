//! What a caller asks for ([`Picture`]) and what the studio makes of it ([`Shot`]).

use std::hash::{Hash, Hasher};

use bevy_asset::{AssetPath, Handle};
use bevy_math::UVec2;
use bevy_world_serialization::WorldAsset;
use sf_tunables::{Def, Tunables, Type};

use crate::tunables as t;

/// The model in a picture: a scene the asset system loads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    Path(AssetPath<'static>),
    /// A scene already at hand. One that came from a file is the same as its path; one made in memory has no
    /// fingerprint, so its picture is never kept on disk.
    Scene(Handle<WorldAsset>),
}

impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(path) => write!(f, "{path}"),
            Self::Scene(scene) => write!(f, "{:?}", scene.id()),
        }
    }
}

/// A light of the studio, far away, at a fixed place relative to the camera (it does not turn with the model).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// 0 = at the camera, 90 = right of the model, 180 = behind it.
    pub yaw_deg: f32,
    /// Above (+) or below (-) the model.
    pub pitch_deg: f32,
    pub lux: f32,
}

/// The studio's lights and the exposure they are seen at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightSet {
    pub key: Lamp,
    pub fill: Lamp,
    /// Behind the model: its bright edge separates a dark model from a dark background.
    pub rim: Lamp,
    /// Flat light from all sides, cd/m².
    pub ambient_nits: f32,
    pub ev100: f32,
}

/// How a model is looked at. What is `None` is the studio's own (`picture.view.*`, `picture.light.*`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureView {
    /// The model's turn about its up axis, counter-clockwise seen from above.
    pub yaw_deg: Option<f32>,
    /// How far it is seen from above.
    pub pitch_deg: Option<f32>,
    /// Its turn in the picture's plane, counter-clockwise: lays a long model along the diagonal.
    pub roll_deg: Option<f32>,
    /// Share of the picture left free at each edge.
    pub margin: Option<f32>,
    pub lights: Option<LightSet>,
}

/// One picture: the same model, stamp, view and size is the same picture, however often it is asked for.
#[derive(Clone, Debug)]
pub struct Picture {
    pub model: Model,
    /// Anything else that changes the model's look and that its own file does not show, such as a fingerprint of
    /// replaced textures. 0 when there is nothing.
    pub stamp: u64,
    pub view: PictureView,
    /// Width and height in pixels.
    pub size: UVec2,
}

impl Picture {
    /// Of the model at `path`, `size` pixels square, as the studio sees it.
    pub fn of(path: impl Into<AssetPath<'static>>, size: u32) -> Self {
        Self { model: Model::Path(path.into()), stamp: 0, view: PictureView::default(), size: UVec2::splat(size) }
    }

    /// The same picture, its model named by path when it has one.
    pub(crate) fn named(&self) -> Self {
        let mut picture = self.clone();
        if let Model::Scene(scene) = &picture.model
            && let Some(path) = scene.path()
        {
            picture.model = Model::Path(path.clone());
        }
        picture
    }

    fn bits(&self) -> [Option<u32>; 15] {
        let v = &self.view;
        let mut bits = [None; 15];
        let lights = v.lights.map(|l| l.numbers());
        let all = [v.yaw_deg, v.pitch_deg, v.roll_deg, v.margin].into_iter().chain((0..11).map(|i| lights.map(|l| l[i])));
        for (bit, value) in bits.iter_mut().zip(all) {
            *bit = value.map(f32::to_bits);
        }
        bits
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model && self.stamp == other.stamp && self.size == other.size && self.bits() == other.bits()
    }
}

impl Eq for Picture {}

impl Hash for Picture {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (&self.model, self.stamp, self.size, self.bits()).hash(state);
    }
}

impl LightSet {
    /// Every value, in a fixed order (the cache key).
    pub(crate) fn numbers(&self) -> [f32; 11] {
        let Self { key, fill, rim, ambient_nits, ev100 } = *self;
        [
            key.yaw_deg,
            key.pitch_deg,
            key.lux,
            fill.yaw_deg,
            fill.pitch_deg,
            fill.lux,
            rim.yaw_deg,
            rim.pitch_deg,
            rim.lux,
            ambient_nits,
            ev100,
        ]
    }

    /// The studio's own lights.
    #[must_use]
    pub fn from_tunables(store: &Tunables) -> Self {
        let lamp = |yaw, pitch, lux| Lamp { yaw_deg: read(store, yaw), pitch_deg: read(store, pitch), lux: read(store, lux) };
        Self {
            key: lamp(&t::KEY_YAW, &t::KEY_PITCH, &t::KEY_LUX),
            fill: lamp(&t::FILL_YAW, &t::FILL_PITCH, &t::FILL_LUX),
            rim: lamp(&t::RIM_YAW, &t::RIM_PITCH, &t::RIM_LUX),
            ambient_nits: read(store, &t::AMBIENT),
            ev100: read(store, &t::EV100),
        }
    }
}

/// The studio's own values that decide how a picture looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    yaw_deg: f32,
    pitch_deg: f32,
    roll_deg: f32,
    margin: f32,
    fov_deg: f32,
    supersample: u32,
    lights: LightSet,
}

/// Everything the studio reads from the tunables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rules {
    pub look: Look,
    pub settle_frames: u32,
    pub texture_wait_s: f64,
    pub time_limit_s: f64,
    pub at_once: usize,
    pub kept: usize,
    pub folder_bytes: u64,
}

impl Rules {
    pub(crate) fn from_tunables(store: &Tunables) -> Self {
        Self {
            look: Look {
                yaw_deg: read(store, &t::YAW),
                pitch_deg: read(store, &t::PITCH),
                roll_deg: read(store, &t::ROLL),
                margin: read(store, &t::MARGIN),
                fov_deg: read(store, &t::FOV),
                supersample: read(store, &t::SUPERSAMPLE),
                lights: LightSet::from_tunables(store),
            },
            settle_frames: read(store, &t::SETTLE_FRAMES),
            texture_wait_s: f64::from(read(store, &t::TEXTURE_WAIT)),
            time_limit_s: f64::from(read(store, &t::TIME_LIMIT)),
            at_once: read(store, &t::AT_ONCE) as usize,
            kept: read(store, &t::KEPT) as usize,
            folder_bytes: u64::from(read(store, &t::FOLDER)) << 20,
        }
    }
}

/// A def's value in `store`, or its default when nobody registered it.
fn read<T: Type + Sync + Copy>(store: &Tunables, def: &Def<T>) -> T
where
    for<'a> T::Read<'a>: Into<T>,
{
    store.id_of(def).map_or_else(|_| def.default_value(), |id| store.read(id).into())
}

/// The largest side of a drawn (supersampled) picture: the texture size every WebGPU device has.
const MAX_SIDE: u32 = 8192; // tunables: const (capacity: the WebGPU texture limit)

/// Smallest and largest margin that leaves something of the picture.
const MARGINS: (f32, f32) = (0.0, 0.45); // tunables: const (geometry: at 0.5 nothing is left)

/// One picture to take, every value known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shot {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub margin: f32,
    pub fov_deg: f32,
    /// How many times larger per side it is drawn.
    pub supersample: u32,
    pub lights: LightSet,
    pub size: UVec2,
}

impl Shot {
    pub(crate) fn new(picture: &Picture, look: &Look) -> Self {
        let v = &picture.view;
        let size = picture.size.clamp(UVec2::ONE, UVec2::splat(MAX_SIDE));
        Self {
            yaw_deg: v.yaw_deg.unwrap_or(look.yaw_deg),
            pitch_deg: v.pitch_deg.unwrap_or(look.pitch_deg),
            roll_deg: v.roll_deg.unwrap_or(look.roll_deg),
            margin: v.margin.unwrap_or(look.margin).clamp(MARGINS.0, MARGINS.1),
            fov_deg: look.fov_deg,
            supersample: look.supersample.min(MAX_SIDE / size.max_element()),
            lights: v.lights.unwrap_or(look.lights),
            size,
        }
    }

    /// The size it is drawn at.
    pub(crate) fn drawn(&self) -> UVec2 {
        self.size * self.supersample
    }

    /// Every value, in a fixed order (the cache key).
    pub(crate) fn numbers(&self) -> Vec<u32> {
        let Self { yaw_deg, pitch_deg, roll_deg, margin, fov_deg, supersample, lights, size } = self;
        let floats = [*yaw_deg, *pitch_deg, *roll_deg, *margin, *fov_deg].into_iter().chain(lights.numbers());
        floats.map(f32::to_bits).chain([*supersample, size.x, size.y]).collect()
    }
}

#[cfg(test)]
impl Shot {
    /// The studio's defaults, 64 pixels square.
    pub(crate) fn test() -> Self {
        Self::new(&Picture::of("model", 64), &Rules::from_tunables(&Tunables::default()).look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_overrides_only_what_it_names() {
        let look = Rules::from_tunables(&Tunables::default()).look;
        let mut picture = Picture::of("model", 64);
        picture.view.roll_deg = Some(45.0);
        let shot = Shot::new(&picture, &look);
        assert_eq!(shot, Shot { roll_deg: 45.0, ..Shot::test() });
        picture.view.margin = Some(3.0);
        assert!(Shot::new(&picture, &look).margin < 0.5);
    }

    #[test]
    fn a_huge_picture_is_drawn_at_what_a_device_can_hold() {
        let look = Rules::from_tunables(&Tunables::default()).look;
        assert_eq!(Shot::new(&Picture::of("model", 8000), &look).drawn(), UVec2::splat(8000));
        assert_eq!(Shot::new(&Picture::of("model", 100_000), &look).drawn(), UVec2::splat(8192));
        assert_eq!(Shot::new(&Picture::of("model", 0), &look).size, UVec2::ONE);
    }

    #[test]
    fn pictures_differ_by_model_stamp_view_and_size() {
        let a = Picture::of("model", 64);
        assert_eq!(a, a.clone());
        assert_ne!(a, Picture::of("other", 64));
        assert_ne!(a, Picture::of("model", 65));
        assert_ne!(a, Picture { stamp: 1, ..a.clone() });
        assert_ne!(a, Picture { view: PictureView { roll_deg: Some(0.0), ..PictureView::default() }, ..a.clone() });
        let lights = LightSet::from_tunables(&Tunables::default());
        assert_ne!(a, Picture { view: PictureView { lights: Some(lights), ..PictureView::default() }, ..a.clone() });
    }
}
