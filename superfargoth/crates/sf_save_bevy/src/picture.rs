//! A save's picture (save.md "Pictures"): the optional section `sf/thumbnail`, a small 16:9 PNG for the save list.
//!
//! The picture comes from outside, a frame or more after the save took its snapshot. [`SavePictures`] is the seam:
//!
//! 1. A source says it is there ([`SavePictures::set_source`]).
//! 2. A save snapshots, asks and holds its write. The source takes the question once ([`SavePictures::take_ask`]) and
//!    answers it whenever it can ([`SavePictures::answer`]), full size: cropping, scaling and encoding are the save job's,
//!    off the main thread.
//! 3. The write starts with the answer, or without a picture: the source declined, went away, or let
//!    `save.thumbnail.wait_s` pass. A late answer is dropped. No picture ever fails a save.
//!
//! The section is no provider's: a load skips it, so an old picture never rides into later saves.

use std::io::Cursor;
use std::path::Path;
use std::task::Poll;
use std::time::Duration;

use bevy_ecs::prelude::*;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, RgbaImage, imageops};
use sf_save::{ContainerError, Limits, SaveFs, SectionKey, read_section};
use sf_tunables::{Def, Source, Unit, def};

/// `save.thumbnail.on`: saves ask for a picture, and the save list shows them.
pub const ON: Def<bool> = def!(bool "save.thumbnail.on" = false)
    .help("Saves keep a small picture of the game and the save list shows it (off until its look and cost are checked)")
    .source(Source::Guess);
/// `save.thumbnail.width`: the picture's width; its height follows (16:9).
pub const WIDTH: Def<u32> = def!(count "save.thumbnail.width" = 256)
    .range(64, 1024)
    .unit(Unit::Pixels)
    .help("Width of a save's picture, 16:9; a smaller source is never scaled up")
    .source(Source::Guess);
/// `save.thumbnail.color_bits`: bits kept per colour channel.
pub const COLOR_BITS: Def<u32> = def!(count "save.thumbnail.color_bits" = 6)
    .range(2, 8)
    .help("Bits kept per colour channel of a save's picture: fewer make a smaller file and coarser gradients; 8 = all")
    .source(Source::Guess);
/// `save.thumbnail.wait_s`: the longest a save waits for its picture.
pub const WAIT_S: Def<f32> = def!(float "save.thumbnail.wait_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Real time a save waits for its picture before it is written without one")
    .source(Source::Guess);

/// The section's version this build writes and shows.
const VERSION: u32 = 1; // tunables: const (format)
/// The largest side and section a list decodes (a shared save is untrusted).
const MAX_SIDE: u32 = 1024; // tunables: const (format limit, WIDTH's upper end)
const MAX_BYTES: u64 = 4 << 20; // tunables: const (format limit, a MAX_SIDE picture's raw size and more)
const MAX_ALLOC: u64 = 16 << 20; // tunables: const (format limit, decoding a MAX_SIDE picture; a chunk that inflates past it is refused)

/// `sf/thumbnail`.
pub fn picture_key() -> SectionKey {
    SectionKey::new("sf", "thumbnail").expect("valid key")
}

/// An sRGB picture, 4 bytes a pixel (RGBA), rows from the top. A save ignores alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture(RgbaImage);

impl Picture {
    /// `None` for no pixels, or bytes that are not `width * height * 4`.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let exact = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) == Some(rgba.len());
        (exact && !rgba.is_empty()).then(|| RgbaImage::from_raw(width, height, rgba).map(Self)).flatten()
    }

    pub fn width(&self) -> u32 {
        self.0.width()
    }

    pub fn height(&self) -> u32 {
        self.0.height()
    }

    pub fn rgba(&self) -> &[u8] {
        self.0.as_raw()
    }

    pub fn into_rgba(self) -> Vec<u8> {
        self.0.into_raw()
    }
}

/// A save's question for a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureAsk {
    /// Goes back with the answer.
    pub id: u64,
    /// What the save keeps of it: a source may render or scale to this, or answer larger (cropped 16:9 about the centre).
    pub width: u32,
    pub height: u32,
}

/// How a picture is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stored {
    pub width: u32,
    pub color_bits: u32,
}

/// The question of the save being held.
#[derive(Debug)]
struct Asked {
    ask: PictureAsk,
    taken: bool,
    answer: Poll<Option<Picture>>,
}

/// The seam between saves and whatever makes their pictures (module docs), and the `save.thumbnail.*` settings.
#[derive(Resource, Debug)]
pub struct SavePictures {
    pub on: bool,
    pub width: u32,
    pub color_bits: u32,
    /// Real time.
    pub wait: Duration,
    source: bool,
    asks: u64,
    asked: Option<Asked>,
}

impl Default for SavePictures {
    fn default() -> Self {
        Self {
            on: ON.default_value(),
            width: WIDTH.default_value(),
            color_bits: COLOR_BITS.default_value(),
            wait: Duration::from_secs_f32(WAIT_S.default_value()),
            source: false,
            asks: 0,
            asked: None,
        }
    }
}

impl SavePictures {
    /// Something here answers questions. Without it no save asks, and one that waits goes on at once.
    pub fn set_source(&mut self, there: bool) {
        self.source = there;
    }

    /// The waiting save's question, once.
    pub fn take_ask(&mut self) -> Option<PictureAsk> {
        let asked = self.asked.as_mut().filter(|a| !a.taken)?;
        asked.taken = true;
        Some(asked.ask)
    }

    /// The answer to question `id`; `None`: there will be no picture. One nobody waits for any more is dropped.
    pub fn answer(&mut self, id: u64, picture: Option<Picture>) {
        match self.asked.as_mut().filter(|a| a.ask.id == id) {
            Some(asked) => asked.answer = Poll::Ready(picture),
            None => log::debug!("sf_save_bevy: a picture came too late for its save"),
        }
    }

    /// A save still waits for the answer to question `id`: the source may stop working on it when none does.
    pub fn waits_for(&self, id: u64) -> bool {
        self.asked.as_ref().is_some_and(|a| a.ask.id == id && a.answer.is_pending())
    }

    /// Asks for a new save's picture; `None`: it goes without one and need not wait.
    pub(crate) fn ask(&mut self) -> Option<u64> {
        if !self.on || !self.source || self.wait.is_zero() {
            return None;
        }
        self.asks += 1;
        let width = self.width.max(1);
        self.asked = Some(Asked { ask: PictureAsk { id: self.asks, width, height: height_of(width) }, taken: false, answer: Poll::Pending });
        Some(self.asks)
    }

    /// What became of question `id`: pending while it is worth waiting for.
    pub(crate) fn collect(&mut self, id: u64, give_up: bool) -> Poll<Option<Picture>> {
        let wait = self.on && self.source && !give_up;
        let answer = match self.asked.take_if(|a| a.ask.id == id && !(wait && a.answer.is_pending())) {
            Some(Asked { answer: Poll::Ready(picture), .. }) => picture,
            None if self.asked.as_ref().is_some_and(|a| a.ask.id == id) => return Poll::Pending,
            _ => None,
        };
        if answer.is_none() {
            log::debug!("sf_save_bevy: no picture came, saving without one");
        }
        Poll::Ready(answer)
    }

    pub(crate) fn stored(&self) -> Stored {
        Stored { width: self.width, color_bits: self.color_bits }
    }
}

fn height_of(width: u32) -> u32 {
    (width * 9 / 16).max(1)
}

/// The largest 16:9 part about the centre: x, y, width, height.
fn crop(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (wide, high) = (u64::from(w), u64::from(h));
    let part = |n: u64| u32::try_from(n).unwrap_or(u32::MAX).max(1);
    let (cw, ch) = if wide * 9 > high * 16 { (part(high * 16 / 9), h) } else { (w, part(wide * 9 / 16)) };
    ((w - cw) / 2, (h - ch) / 2, cw, ch)
}

/// `c` with its `bits` highest bits' precision, over the full range again.
fn coarser(c: u8, bits: u32) -> u8 {
    let steps = (1u32 << bits.clamp(1, 8)) - 1;
    let kept = (u32::from(c) * steps + 127) / 255;
    u8::try_from((kept * 255 + steps / 2) / steps).unwrap_or(u8::MAX)
}

/// The section's bytes: cropped, scaled down, RGB, PNG.
pub(crate) fn encode(picture: &Picture, stored: Stored) -> Result<Vec<u8>, String> {
    let (x, y, w, h) = crop(picture.width(), picture.height());
    let part = imageops::crop_imm(&picture.0, x, y, w, h);
    let width = stored.width.clamp(1, w);
    let small = if width == w { part.to_image() } else { imageops::thumbnail(&*part, width, height_of(width)) };
    let rgb: Vec<u8> = small.pixels().flat_map(|p| [p[0], p[1], p[2]]).map(|c| coarser(c, stored.color_bits)).collect();
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Default, FilterType::Adaptive)
        .write_image(&rgb, small.width(), small.height(), ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

/// Adds it to a save being encoded. Never an error: the save matters more.
pub(crate) fn add(writer: &mut sf_save::SaveWriter, picture: &Picture, stored: Stored) {
    let added = encode(picture, stored)
        .and_then(|png| writer.add(picture_key(), VERSION, sf_save::SectionFlags::OPTIONAL, &png).map_err(|e| e.to_string()));
    if let Err(e) = added {
        log::warn!("sf_save_bevy: saving without its picture: {e}");
    }
}

fn decode(png: Vec<u8>) -> Result<Picture, String> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?;
    Ok(Picture(image.into_rgba8()))
}

/// The picture of the save at `path`, reading only the file's head and that section; `None` without one, or with one this
/// build cannot show. Reads and decodes: not for the main thread.
pub fn read_picture(fs: &dyn SaveFs, path: &Path, limits: &Limits) -> Option<Picture> {
    let section = fs.open(path).map_err(ContainerError::from).and_then(|mut r| read_section(&mut r, limits, &picture_key(), MAX_BYTES));
    let decoded = match section {
        Err(ContainerError::Missing(_)) => return None,
        Err(e) => Err(e.to_string()),
        Ok((VERSION, png)) => decode(png),
        Ok((version, _)) => Err(format!("version {version}")),
    };
    decoded.inspect_err(|e| log::info!("sf_save_bevy: no picture for {}: {e}", path.display())).ok()
}
