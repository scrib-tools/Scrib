//! What lies behind a menu (menus.md "### 2. Backdrop and title"): plain logic, no engine. The candidates are `ui.backdrop`
//! records ([`BackdropDef`]), so a mod adds one by a file. [`pick_backdrop`] chooses one by the player's [`BackdropMode`] and
//! what the host found out about each file ([`BackdropFile`]); no choice means the background the theme draws.
//! [`fit_backdrop`] sizes the chosen media: never out of the shape it is meant for.

use std::collections::BTreeMap;
use std::io::{BufReader, Read, Seek};

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// Record kind of [`BackdropDef`].
pub const BACKDROP_KIND: &str = "ui.backdrop";

/// Registers [`BACKDROP_KIND`].
pub fn register_backdrop_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<BackdropDef>(BACKDROP_KIND)
}

/// `ui.backdrop.mode`: the player's option, one of [`BackdropMode`]'s ids.
pub const MODE: Def<&'static str> = def!(choice "ui.backdrop.mode" = "automatic")
    .choices(BackdropMode::IDS)
    .help("What lies behind the main menu: automatic (the first sharp picture or video, else drawn), drawn, or original (the game's own, however small)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The width a candidate without its own [`BackdropDef::sharp_px`] needs.
pub const SHARP_PX: Def<i64> = def!(int "ui.backdrop.sharp_px" = 1920)
    .range(0, 16384)
    .unit(Unit::Pixels)
    .help("How wide a menu picture must be to count as sharp, in pixels, when its record does not say")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// From this width-to-height ratio on, media fills the screen and is cropped; narrower media is shown whole.
pub const COVER_FROM: Def<f32> = def!(float "ui.backdrop.cover_from" = 1.6)
    .range(0.0, 10.0)
    .unit(Unit::Ratio)
    .help("From which width-to-height ratio a menu picture fills the screen; a narrower one is shown whole (1.6 is 16:10)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How far media may be off a ratio of [`BackdropDef::shown_at`] and still count as it.
pub const SHAPE_TOLERANCE: Def<f32> = def!(float "ui.backdrop.shape_tolerance" = 0.02)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("How far a menu picture's width-to-height ratio may be off the one its record names, as a share of it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the menu's background.
pub const BACKDROP_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&MODE, &SHARP_PX, &COVER_FROM, &SHAPE_TOLERANCE];

/// What a backdrop candidate holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackdropKind {
    /// A video, played looped and silent.
    Video,
    /// A still picture.
    Picture,
}

/// Media of the ratio `own` is meant to be seen at `shown` (both width, height): art drawn for one screen and stored in
/// another shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownAt {
    pub own: (f32, f32),
    pub shown: (f32, f32),
}

/// `ui.backdrop`: one candidate for the menu's background.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackdropDef {
    pub kind: BackdropKind,
    /// VFS path.
    pub path: String,
    /// The game may name another file under this word ([`backdrops`]' `named`); it then stands for `path`.
    #[serde(default)]
    pub named: Option<String>,
    /// Lowest first; ties in record order.
    #[serde(default)]
    pub order: i32,
    /// The smallest width in pixels that counts as sharp (default [`SHARP_PX`]).
    #[serde(default)]
    pub sharp_px: Option<u32>,
    /// Only for [`BackdropMode::Original`], and there of any size.
    #[serde(default)]
    pub only_when_chosen: bool,
    /// Also a candidate of [`BackdropMode::FirstFound`], and there of any size.
    #[serde(default)]
    pub first_found: bool,
    /// Shapes it is stored in and those it is shown at; any other is shown as it is.
    #[serde(default)]
    pub shown_at: Vec<ShownAt>,
}

/// The candidates of `db`, first to last; `named`: the game's own paths by [`BackdropDef::named`] word.
#[must_use]
pub fn backdrops(db: &RecordDb, named: &BTreeMap<String, String>) -> Vec<BackdropDef> {
    let mut rows: Vec<BackdropDef> = db.iter::<BackdropDef>().map(|(_, row)| row.clone()).collect();
    rows.sort_by_key(|row| row.order);
    for row in &mut rows {
        if let Some(path) = row.named.as_ref().and_then(|word| named.get(word)) {
            row.path.clone_from(path);
        }
    }
    rows
}

/// How the menu's background is chosen: the player's option, or [`Self::FirstFound`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackdropMode {
    /// The first candidate that is there and sharp, else the drawn background.
    #[default]
    Automatic,
    /// Always the background the theme draws.
    Drawn,
    /// The game's own ([`BackdropDef::only_when_chosen`]) of any size, then as [`Self::Automatic`].
    Original,
    /// The first of [`BackdropDef::first_found`] that is there, of any size. Not an option of the player: a host whose menu
    /// has no such option (the classic look) asks for it.
    FirstFound,
}

impl BackdropMode {
    /// The ids [`MODE`] takes.
    pub const IDS: &'static [&'static str] = &["automatic", "drawn", "original"];

    /// The mode of an id of [`Self::IDS`]; anything else is [`Self::Automatic`].
    #[must_use]
    pub fn from_id(id: &str) -> Self {
        match id {
            "drawn" => Self::Drawn,
            "original" => Self::Original,
            _ => Self::Automatic,
        }
    }
}

/// What is known of a candidate's file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackdropFile {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// Missing, unreadable, or it failed to play.
    Unusable,
    /// Its media's width and height in pixels.
    Size(u32, u32),
}

/// The candidate to show under `mode`: its index, or none for the drawn background. `files` goes with `rows` (a missing
/// one is unknown), `sharp_px` is [`SHARP_PX`]. An unknown file that could still win holds the choice at none.
#[must_use]
pub fn pick_backdrop(mode: BackdropMode, rows: &[BackdropDef], files: &[BackdropFile], sharp_px: u32) -> Option<usize> {
    let file = |i: usize| files.get(i).copied().unwrap_or_default();
    let found = (0..rows.len()).filter(|i| mode == BackdropMode::FirstFound && rows[*i].first_found).map(|i| (i, 0));
    let of = |own: bool| (0..rows.len()).filter(move |i| rows[*i].only_when_chosen == own);
    let original = of(true).filter(|_| mode == BackdropMode::Original).map(|i| (i, 0));
    let sharp = of(false)
        .filter(|_| matches!(mode, BackdropMode::Automatic | BackdropMode::Original))
        .map(|i| (i, rows[i].sharp_px.unwrap_or(sharp_px)));
    for (i, from) in found.chain(original).chain(sharp) {
        match file(i) {
            BackdropFile::Size(width, _) if width >= from => return Some(i),
            BackdropFile::Unknown => return None,
            _ => {}
        }
    }
    None
}

/// The width-to-height ratio media of `size` is shown at: its own, unless `row` maps it to another ([`SHAPE_TOLERANCE`]).
#[must_use]
pub fn shown_aspect(row: &BackdropDef, size: (f32, f32), tolerance: f32) -> f32 {
    let own = size.0 / size.1;
    row.shown_at
        .iter()
        .find(|s| (own / (s.own.0 / s.own.1) - 1.0).abs() <= tolerance)
        .map_or(own, |s| s.shown.0 / s.shown.1)
}

/// The size (same units as `container`) of media shown at `aspect`: from `cover_from` on ([`COVER_FROM`]) it fills the
/// container, narrower it is whole inside it. The caller centres it and crops the overflow.
#[must_use]
pub fn fit_backdrop(container: (f32, f32), aspect: f32, cover_from: f32) -> (f32, f32) {
    if aspect >= cover_from {
        cover_size(container, (aspect, 1.0))
    } else {
        contain_size(container, (aspect, 1.0))
    }
}

/// A picture's width and height, from its header alone.
///
/// # Errors
/// It cannot be read, or its format is not known.
pub fn picture_size(reader: impl Read + Seek) -> Result<(u32, u32), String> {
    let size = imagesize::reader_size(BufReader::new(reader)).map_err(|e| e.to_string())?;
    let pixels = |v: usize| u32::try_from(v).map_err(|e| e.to_string());
    Ok((pixels(size.width)?, pixels(size.height)?))
}

/// The `cover` fit: the size (same units as `container`) that fills `container` with media of
/// size `media`, aspect kept, the overflow cropped by the caller (centred). A degenerate size
/// (zero or negative on either axis) gives `container` (stretch), never a NaN.
pub fn cover_size(container: (f32, f32), media: (f32, f32)) -> (f32, f32) {
    let (cw, ch) = container;
    let (mw, mh) = media;
    if !(cw > 0.0 && ch > 0.0 && mw > 0.0 && mh > 0.0) {
        return container;
    }
    let scale = (cw / mw).max(ch / mh);
    (mw * scale, mh * scale)
}

/// The `contain` fit (letterbox): the size (same units as `container`) of media of size `media`
/// shown whole inside `container`, aspect kept, centred by the caller over black. A degenerate
/// size gives `container` (stretch), never a NaN.
pub fn contain_size(container: (f32, f32), media: (f32, f32)) -> (f32, f32) {
    let (cw, ch) = container;
    let (mw, mh) = media;
    if !(cw > 0.0 && ch > 0.0 && mw > 0.0 && mh > 0.0) {
        return container;
    }
    let scale = (cw / mw).min(ch / mh);
    (mw * scale, mh * scale)
}
