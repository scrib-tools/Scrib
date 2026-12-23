//! Where the parts of the HUD stand, how large and how clear (ui.md "HUD layout"): plain logic, no engine. A part is a
//! `ui.hud_part` record ([`HudPartDef`]), a whole arrangement a `ui.hud_layout` record ([`HudLayoutDef`]), so a mod patches
//! one or adds another by a file. [`place_of`] settles one part from the layouts over it; what none of them says stays as
//! the part's own code and the theme draw it.
//!
//! A place is an [`Anchor9`] of the screen, which is also the part's own point, and an offset from it in 1/1080 of the
//! screen's height on both axes: a wider screen moves nothing, a taller one keeps the proportions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::hud_edit::{HUD_GRID, HUD_OPACITY_MIN, HUD_OPACITY_STEP, HUD_SCALE_MAX, HUD_SCALE_MIN, HUD_SCALE_STEP, HUD_SNAP, HUD_STEP, HUD_STEP_FAST};

/// Record kind of [`HudPartDef`].
pub const HUD_PART_KIND: &str = "ui.hud_part";
/// Record kind of [`HudLayoutDef`].
pub const HUD_LAYOUT_KIND: &str = "ui.hud_layout";

/// Offsets count this many units over the height of the screen.
// tunables: const (unit: what a stored offset means)
pub const HUD_UNITS: f32 = 1080.0;

/// Registers [`HUD_PART_KIND`] and [`HUD_LAYOUT_KIND`].
pub fn register_hud_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<HudPartDef>(HUD_PART_KIND)?;
    db.register_serde::<HudLayoutDef>(HUD_LAYOUT_KIND)
}

/// The margin a moved part keeps from the edges of the screen at offset 0.
pub const HUD_SAFE_PCT: Def<f32> = def!(float "ui.hud.safe_pct" = 2.5)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("How far from the screen's edges a HUD part that was moved stands at offset 0, in percent of the screen's height")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.hud.layout`: the id of the `ui.hud_layout` record under the player's own arrangement. A game's mod names another with
/// an `sf.tunable` record, which is also what an id nobody defines falls back to. Without a record of the default's id the
/// parts stand where their own records and code put them.
pub const HUD_LAYOUT_ACTIVE: Def<&'static str> = def!(text "ui.hud.layout" = "default")
    .help("The arrangement of the HUD the player's own changes go over: the id of a ui.hud_layout record")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The list of arrangements a choice names in `options_from` ([`crate::SettingsStore::offer_options`]).
pub const HUD_LAYOUTS: &str = "hud.layouts";

/// Every tunable of the HUD's layout.
pub const HUD_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &HUD_SAFE_PCT,
    &HUD_LAYOUT_ACTIVE,
    &HUD_SNAP,
    &HUD_STEP,
    &HUD_STEP_FAST,
    &HUD_SCALE_MIN,
    &HUD_SCALE_MAX,
    &HUD_SCALE_STEP,
    &HUD_OPACITY_MIN,
    &HUD_OPACITY_STEP,
    &HUD_GRID,
];

/// One end of an axis, or its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// Left or top.
    Start,
    Middle,
    /// Right or bottom.
    End,
}

impl Side {
    /// How far along the axis: 0, 0.5 or 1.
    #[must_use]
    pub fn share(self) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Middle => 0.5,
            Self::End => 1.0,
        }
    }

    /// Which way a positive offset goes: inwards; right and down from the middle.
    #[must_use]
    pub fn inwards(self) -> f32 {
        if self == Self::End { -1.0 } else { 1.0 }
    }
}

/// A point of the screen and of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Anchor9 {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor9 {
    /// The anchor of a side of each axis.
    #[must_use]
    pub fn new(x: Side, y: Side) -> Self {
        match (y, x) {
            (Side::Start, Side::Start) => Self::TopLeft,
            (Side::Start, Side::Middle) => Self::Top,
            (Side::Start, Side::End) => Self::TopRight,
            (Side::Middle, Side::Start) => Self::Left,
            (Side::Middle, Side::Middle) => Self::Center,
            (Side::Middle, Side::End) => Self::Right,
            (Side::End, Side::Start) => Self::BottomLeft,
            (Side::End, Side::Middle) => Self::Bottom,
            (Side::End, Side::End) => Self::BottomRight,
        }
    }

    #[must_use]
    pub fn x(self) -> Side {
        match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => Side::Start,
            Self::Top | Self::Center | Self::Bottom => Side::Middle,
            Self::TopRight | Self::Right | Self::BottomRight => Side::End,
        }
    }

    #[must_use]
    pub fn y(self) -> Side {
        match self {
            Self::TopLeft | Self::Top | Self::TopRight => Side::Start,
            Self::Left | Self::Center | Self::Right => Side::Middle,
            Self::BottomLeft | Self::Bottom | Self::BottomRight => Side::End,
        }
    }
}

/// When a part shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudShown {
    /// By the part's own rule.
    #[default]
    Auto,
    Never,
}

/// What a layout says of one part. A field left out is up to whoever comes next ([`place_of`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HudPlace {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor9>,
    /// From the anchor, inwards (from the middle: right, down), in 1/1080 of the screen's height. At an edge it counts from
    /// the safe margin ([`HUD_SAFE_PCT`]); below 0 it goes into the margin. Without an anchor it counts from where the part
    /// stands by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<(f32, f32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// 0 to 1, times the part's own colours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<HudShown>,
}

impl HudPlace {
    /// `over` on top of this one. An offset belongs to its anchor: a layout that names another anchor starts from offset 0.
    #[must_use]
    pub fn under(self, over: &Self) -> Self {
        Self {
            anchor: over.anchor.or(self.anchor),
            offset: if over.anchor.is_some() { over.offset } else { over.offset.or(self.offset) },
            scale: over.scale.or(self.scale),
            opacity: over.opacity.or(self.opacity),
            shown: over.shown.or(self.shown),
        }
    }

    /// Whether it says where the part stands.
    #[must_use]
    pub fn moves(&self) -> bool {
        self.anchor.is_some() || self.offset.is_some()
    }

    /// The size it is drawn at; what cannot be drawn is 1.
    #[must_use]
    pub fn drawn_scale(&self) -> f32 {
        self.scale.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
    }

    /// How clear it is drawn, 0 to 1; [`HudShown::Never`] is 0.
    #[must_use]
    pub fn drawn_opacity(&self) -> f32 {
        if self.shown == Some(HudShown::Never) {
            return 0.0;
        }
        self.opacity.filter(|o| o.is_finite()).map_or(1.0, |o| o.clamp(0.0, 1.0))
    }
}

/// What a part made by its record alone draws: something the game already has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudShows {
    /// The quiet mark of this id, while it is up. It leaves the marks' common column.
    Mark(String),
    /// The value bar of this id, while there is one. It leaves the bars' common column.
    Bar(String),
    /// A Fluent key, or the text itself.
    Text(String),
    /// A picture, by its VFS path.
    Image(String),
}

/// `ui.hud_part`: a part of the HUD the player may arrange. Its id is the one its nodes carry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HudPartDef {
    /// The part's name for the player: a Fluent key, or the text itself. None: the id made readable.
    pub label: String,
    /// What a new part shows. None: code draws the part, and the record only says how it is arranged.
    pub shows: Option<HudShows>,
    /// Its place without a layout. A field left out: where, how large and how clear its code and the theme draw it; a part
    /// with [`Self::shows`] has no other place, so it stands at [`SHOWN_ANCHOR`].
    pub place: HudPlace,
    /// Its width and height while it shows nothing, for whoever arranges it, in a sheet's `px`.
    pub sample: (f32, f32),
    /// A layout may move it. Not a part that stands on something in the world or marks where a shot goes.
    #[serde(rename = "move")]
    pub can_move: bool,
    /// A layout may scale it.
    #[serde(rename = "resize")]
    pub can_resize: bool,
}

impl Default for HudPartDef {
    fn default() -> Self {
        Self {
            label: String::new(),
            shows: None,
            place: HudPlace::default(),
            sample: (160.0, 24.0), // tunables: const (what a record means that leaves it out)
            can_move: true,   // tunables: const (what a record means that leaves it out)
            can_resize: true, // tunables: const (what a record means that leaves it out)
        }
    }
}

/// Where a part with [`HudPartDef::shows`] stands whose record names no anchor.
// tunables: const (what a record means that leaves it out)
pub const SHOWN_ANCHOR: Anchor9 = Anchor9::TopLeft;

/// `ui.hud_layout`: an arrangement of the HUD. A part it does not name keeps its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HudLayoutDef {
    /// The option's text: a Fluent key, or the text itself. None: the id made readable. The player's own has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// By part id.
    pub parts: BTreeMap<String, HudPlace>,
}

/// The parts of `db` by id.
#[must_use]
pub fn hud_parts(db: &RecordDb) -> BTreeMap<String, HudPartDef> {
    db.iter::<HudPartDef>().map(|(id, part)| (id.as_str().to_owned(), part.clone())).collect()
}

/// The layouts of `db` by id.
#[must_use]
pub fn hud_layouts(db: &RecordDb) -> BTreeMap<String, HudLayoutDef> {
    db.iter::<HudLayoutDef>().map(|(id, layout)| (id.as_str().to_owned(), layout.clone())).collect()
}

/// The place of the part `id`: its default, under each of `layouts`, the last one on top. What the part does not allow is
/// left out, in its default too unless nothing but the record says where it stands ([`HudPartDef::shows`]).
#[must_use]
pub fn place_of<'a>(id: &str, part: &HudPartDef, layouts: impl IntoIterator<Item = &'a HudLayoutDef>) -> HudPlace {
    let allowed = |place: &HudPlace| HudPlace {
        anchor: place.anchor.filter(|_| part.can_move),
        offset: place.offset.filter(|_| part.can_move),
        scale: place.scale.filter(|_| part.can_resize),
        ..*place
    };
    let own = if part.shows.is_some() { part.place } else { allowed(&part.place) };
    let mut place = layouts.into_iter().filter_map(|l| l.parts.get(id)).fold(own, |place, over| place.under(&allowed(over)));
    place.offset = place.offset.filter(|(x, y)| x.is_finite() && y.is_finite());
    if part.shows.is_some() {
        place.anchor.get_or_insert(SHOWN_ANCHOR);
    }
    place
}

/// The screen a part is placed on, in any unit of length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudScreenSize {
    pub width: f32,
    pub height: f32,
    /// The margin at every edge.
    pub safe: f32,
}

impl HudScreenSize {
    /// `safe_pct`: [`HUD_SAFE_PCT`].
    #[must_use]
    pub fn new(width: f32, height: f32, safe_pct: f32) -> Self {
        Self { width, height, safe: height * safe_pct / 100.0 }
    }

    /// The length of one offset unit.
    #[must_use]
    pub fn unit(&self) -> f32 {
        self.height / HUD_UNITS
    }

    /// How far inwards from its reference on the screen (edge or middle) a part `extent` long stands on one axis `length` long,
    /// kept on the screen. `pivot`: the part's point that stands there. A part larger than the screen covers it.
    #[must_use]
    pub fn inwards(&self, length: f32, side: Side, pivot: Side, offset: f32, extent: f32) -> f32 {
        let margin = if side == Side::Middle { 0.0 } else { self.safe };
        Self::kept(length, side, pivot, margin + offset * self.unit(), extent)
    }

    /// `from` its reference inwards ([`Self::inwards`]), kept on the screen.
    #[must_use]
    pub fn kept(length: f32, side: Side, pivot: Side, from: f32, extent: f32) -> f32 {
        let inwards = |start: f32| side.inwards() * (start + pivot.share() * extent - side.share() * length);
        let (a, b) = (inwards(0.0), inwards(length - extent));
        from.clamp(a.min(b), a.max(b))
    }

    /// The top left corner of a part of `size` (as drawn) at `anchor` and `offset`, kept on the screen.
    #[must_use]
    pub fn corner(&self, anchor: Anchor9, offset: (f32, f32), size: (f32, f32)) -> (f32, f32) {
        let axis = |length: f32, side: Side, offset: f32, extent: f32| {
            side.share() * (length - extent) + side.inwards() * self.inwards(length, side, side, offset, extent)
        };
        (axis(self.width, anchor.x(), offset.0, size.0), axis(self.height, anchor.y(), offset.1, size.1))
    }

    /// The anchor for a part of `size` whose top left corner is at `corner`, by the third of the screen its middle is in,
    /// and the offset that puts it there.
    #[must_use]
    pub fn nearest_anchor(&self, corner: (f32, f32), size: (f32, f32)) -> (Anchor9, (f32, f32)) {
        let axis = |length: f32, start: f32, extent: f32| {
            let middle = start + extent / 2.0;
            let third = match middle / length {
                at if at < 1.0 / 3.0 => Side::Start,
                at if at > 2.0 / 3.0 => Side::End,
                _ => Side::Middle,
            };
            let margin = if third == Side::Middle { 0.0 } else { self.safe };
            (third, (third.inwards() * (start - third.share() * (length - extent)) - margin) / self.unit())
        };
        let (x, across) = axis(self.width, corner.0, size.0);
        let (y, down) = axis(self.height, corner.1, size.1);
        (Anchor9::new(x, y), (across, down))
    }
}
