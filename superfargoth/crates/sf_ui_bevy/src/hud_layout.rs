//! The HUD as the player arranges it (ui.md "HUD layout"): [`HudPart`] on a part's node, [`HudLayout`] with the records and
//! the arrangement in use, and the systems that move, scale and fade the parts.
//!
//! - **Nothing said, nothing written.** A part no layout and no record moves, scales or fades keeps its `Node`, its
//!   `UiTransform` and its colours as its code and the theme wrote them.
//! - **Place** ([`HudPlaceSystems`], `PostUpdate`, before the layout and after the theme): the node's insets, over what
//!   others write there. [`HudShaped`] keeps their values, follows them, and puts them back on a reset.
//! - **Opacity**: Bevy's UI has none, so the colours of a part are multiplied in `Last` ([`fade_parts`]) and put back in
//!   `First` ([`unfade_parts`]). Everyone who writes a colour in between sees their own, and nothing adds up.
//!   Bevy draws a node again only when a component of it changed, and then reads the faded colours; so the two passes
//!   report no change, but for the frame the opacity itself changes.
//! - A part that never shows has the opacity 0: `Display` and `Visibility` stay with the part's own code.
//! - **The player's file** ([`sf_ui::hud_file`]) lies beside the profile of [`UiProfile`]: read when the profile is loaded,
//!   written only by [`HudLayout::keep`]. The arrangement under it is the setting `ui.hud.layout`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy_camera::visibility::Visibility;
use bevy_app::{App, First, Last, Plugin, PostUpdate, PreUpdate, Update};
use bevy_color::{Alpha, Color};
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use bevy_math::{Rect, Vec2};
use bevy_text::{EmSize, RemSize, StrikethroughColor, TextBackgroundColor, TextColor, UnderlineColor};
use bevy_ui::prelude::*;
use bevy_ui::widget::{InlineImage, TextShadow};
use bevy_ui::{BorderGradient, OuterColor, UiSystems, Val2};
use sf_records::RecordDb;
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_ui::hud_layout::{Anchor9, HUD_LAYOUT_ACTIVE, HUD_SAFE_PCT, HudScreenSize, Side, hud_layouts, hud_parts, place_of};
use sf_ui::{HudFileError, HudLayoutDef, HudPartDef, HudPlace, hud_layout_path, read_hud_layout, write_hud_layout};

use crate::UiProfile;

/// On the node of a HUD part: the id of its `ui.hud_part` record. Several nodes may be one part. Without a record the node
/// is never touched.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HudPart {
    pub id: Cow<'static, str>,
    /// A second node of the part, this far under its first one, in 1/1080 of the screen's height; over it when the part
    /// stands at the bottom.
    pub below: Option<f32>,
}

impl HudPart {
    #[must_use]
    pub fn new(id: impl Into<Cow<'static, str>>) -> Self {
        Self { id: id.into(), below: None }
    }

    /// The part's second node ([`Self::below`]).
    #[must_use]
    pub fn below(id: impl Into<Cow<'static, str>>, below: f32) -> Self {
        Self { id: id.into(), below: Some(below) }
    }
}

/// The HUD's parts and arrangements, and the one in use.
#[derive(Resource, Clone, Debug)]
pub struct HudLayout {
    parts: BTreeMap<String, HudPartDef>,
    layouts: BTreeMap<String, HudLayoutDef>,
    /// The setting's value, then what the game itself set: the first that has a record is in use.
    choice: [String; 2],
    player: HudLayoutDef,
    /// The player's file did not read and nobody has told them yet.
    unread: bool,
    safe_pct: f32,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self {
            parts: BTreeMap::new(),
            layouts: BTreeMap::new(),
            choice: <[String; 2]>::default(),
            player: HudLayoutDef::default(),
            unread: false,
            safe_pct: HUD_SAFE_PCT.default_value(),
        }
    }
}

impl HudLayout {
    /// The parts and arrangements of the loaded records; what is chosen and the player's own stay.
    pub fn set_records(&mut self, db: &RecordDb) {
        self.parts = hud_parts(db);
        self.layouts = hud_layouts(db);
    }

    /// The parts by id.
    #[must_use]
    pub fn parts(&self) -> &BTreeMap<String, HudPartDef> {
        &self.parts
    }

    /// The arrangements the records offer, by id.
    #[must_use]
    pub fn layouts(&self) -> &BTreeMap<String, HudLayoutDef> {
        &self.layouts
    }

    /// The arrangement under the player's own, by the setting `ui.hud.layout`; the game's own when the player's pick has no
    /// record (its mod is gone). `None`: the parts' defaults.
    #[must_use]
    pub fn chosen(&self) -> Option<&str> {
        self.choice.iter().map(String::as_str).find(|id| self.layouts.contains_key(*id))
    }

    /// The player's own arrangement, over the chosen one, for this run only ([`Self::keep`] also writes it).
    pub fn set_player(&mut self, layout: HudLayoutDef) {
        self.player = layout;
    }

    /// The player's own arrangement from now on: in use at once and written to the file beside `profile` (memory only without
    /// one, or without its folder). A failed write is logged and returned; the arrangement is in use all the same.
    pub fn keep(&mut self, layout: HudLayoutDef, profile: Option<&UiProfile>) -> Result<(), HudFileError> {
        self.player = layout;
        let Some(file) = profile.and_then(player_file) else { return Ok(()) };
        match write_hud_layout(&file, &self.player) {
            Ok(None) => Ok(()),
            Ok(Some(aside)) => {
                log::warn!("HUD layout: the file that did not read is now {}", aside.display());
                Ok(())
            }
            Err(e) => {
                log::warn!("HUD layout not saved: {e}");
                Err(e)
            }
        }
    }

    /// Whether the player's file did not read, once: whoever asks tells them.
    pub fn take_unread(&mut self) -> bool {
        std::mem::take(&mut self.unread)
    }

    /// The player's file did not read, and [`Self::take_unread`] was not asked yet.
    #[must_use]
    pub fn is_unread(&self) -> bool {
        self.unread
    }

    #[must_use]
    pub fn player(&self) -> &HudLayoutDef {
        &self.player
    }

    /// Where the part `id` stands now, settled; nothing for one without a record.
    #[must_use]
    pub fn place(&self, id: &str) -> HudPlace {
        let chosen = self.chosen().and_then(|id| self.layouts.get(id));
        self.parts.get(id).map(|part| place_of(id, part, chosen.into_iter().chain([&self.player]))).unwrap_or_default()
    }

    /// Where it stands without the player's own arrangement.
    #[must_use]
    pub fn place_without_player(&self, id: &str) -> HudPlace {
        let chosen = self.chosen().and_then(|id| self.layouts.get(id));
        self.parts.get(id).map(|part| place_of(id, part, chosen)).unwrap_or_default()
    }

    /// The screen a node is laid out on, in physical pixels.
    #[must_use]
    pub fn screen(&self, target: &ComputedUiRenderTargetInfo) -> HudScreenSize {
        let size = target.physical_size().as_vec2();
        HudScreenSize::new(size.x, size.y, self.safe_pct)
    }
}

/// The system that places the parts (`PostUpdate`): after everyone who writes a part's `Node`, before the layout.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HudPlaceSystems;

/// [`HudLayout`] on the nodes with a [`HudPart`].
pub struct HudLayoutPlugin;

/// The pass that draws the parts less clear (`Last`): after everyone who writes a colour.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HudFadeSystems;

impl Plugin for HudLayoutPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudLayout>().init_resource::<Unfaded>();
        let _ = app.add_tunable(&HUD_SAFE_PCT).bind_resource(|layout: &mut HudLayout, v| layout.safe_pct = v);
        app.register_tunables(&[&HUD_LAYOUT_ACTIVE]);
        app.add_systems(PreUpdate, load_player.run_if(resource_exists_and_changed::<UiProfile>)).add_systems(Update, follow_choice.run_if(resource_changed::<Tunables>));
        app.configure_sets(PostUpdate, HudPlaceSystems.after(UiSystems::Propagate).before(UiSystems::Content))
            .add_systems(PostUpdate, place_parts.run_if(parts_moved).in_set(HudPlaceSystems))
            .add_systems(First, unfade_parts.run_if(is_faded))
            .add_systems(Last, fade_parts.run_if(fades).in_set(HudFadeSystems));
    }
}

/// The file of the player's own arrangement.
fn player_file(profile: &UiProfile) -> Option<PathBuf> {
    profile.dir.as_deref().map(|dir| hud_layout_path(dir, &profile.profile.name))
}

/// The player's own arrangement from the file, once per profile. One that does not read stays as it is, and unused.
fn load_player(profile: Res<UiProfile>, mut layout: ResMut<HudLayout>, mut loaded: Local<Option<PathBuf>>) {
    let file = player_file(&profile);
    if *loaded == file {
        return;
    }
    let read = file.as_deref().map(read_hud_layout).transpose();
    if let Err(e) = &read {
        log::warn!("HUD layout not read, the default shows until a new one is kept: {e}");
    }
    layout.unread = read.is_err();
    layout.set_player(read.ok().flatten().flatten().unwrap_or_default());
    *loaded = file;
}

/// `ui.hud.layout` to the arrangement in use.
fn follow_choice(tunables: Res<Tunables>, mut layout: ResMut<HudLayout>) {
    let Some(id) = tunables.id(HUD_LAYOUT_ACTIVE.name()) else { return };
    // What the framework, the game and its mods set: every layer below the player's.
    let own = tunables.var(id).layers().take_while(|(by, _)| *by < SetBy::User).last();
    let choice = [tunables.text(id).to_owned(), own.map_or_else(String::new, |(_, value)| value.to_string())];
    if layout.choice != choice {
        layout.choice = choice;
    }
}

/// The fields of a `Node` a place writes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    position_type: PositionType,
    left: Val,
    right: Val,
    top: Val,
    bottom: Val,
    width: Val,
    max_width: Val,
    margin: UiRect,
    align_items: AlignItems,
}

impl Spot {
    fn of(node: &Node) -> Self {
        Self {
            position_type: node.position_type,
            left: node.left,
            right: node.right,
            top: node.top,
            bottom: node.bottom,
            width: node.width,
            max_width: node.max_width,
            margin: node.margin,
            align_items: node.align_items,
        }
    }

    fn put(self, node: &mut Node) {
        node.position_type = self.position_type;
        node.left = self.left;
        node.right = self.right;
        node.top = self.top;
        node.bottom = self.bottom;
        node.width = self.width;
        node.max_width = self.max_width;
        node.margin = self.margin;
        node.align_items = self.align_items;
    }

    /// Takes over each field of `now` that is not as `drawn`: somebody else wrote it.
    fn follow(&mut self, now: &Self, drawn: &Self) {
        macro_rules! follow {
            ($($field:ident),*) => { $(if now.$field != drawn.$field { self.$field = now.$field; })* };
        }
        follow!(position_type, left, right, top, bottom, width, max_width, margin, align_items);
    }

    /// The point of the screen the node hangs on by itself: a stretched or centred one on the middle.
    fn anchor(&self) -> Anchor9 {
        let side = |start: Val, end: Val, extent: Val| match (start, end) {
            _ if extent == Val::Percent(100.0) || start == Val::Percent(50.0) => Side::Middle,
            (_, Val::Auto) => Side::Start,
            (Val::Auto, _) => Side::End,
            _ => Side::Middle,
        };
        Anchor9::new(side(self.left, self.right, self.width), side(self.top, self.bottom, Val::Auto))
    }

    /// How far inwards from [`Self::anchor`]'s point of the screen the node's own point stands by itself, in physical pixels.
    /// `size`: its own, unscaled.
    fn stands(&self, screen: &HudScreenSize, pixels: f32, size: Vec2) -> Vec2 {
        let anchor = self.anchor();
        // No part hangs by its font's size.
        let (em, rem) = (EmSize::default(), RemSize::default());
        let axis = |side: Side, length: f32, start: Val, end: Val, before: Val, after: Val, extent: f32| {
            let px = |val: Val| val.resolve(pixels, length, Vec2::new(screen.width, screen.height), em, rem).unwrap_or(0.0);
            match (side, start, end) {
                (Side::Start, ..) => px(start) + px(before),
                (Side::End, ..) => px(end) + px(after),
                // Its edge is on the middle, and most often a margin of half its size pulls it back.
                (_, Val::Percent(50.0), _) => px(before) + extent / 2.0,
                (_, _, Val::Auto) => px(start) + px(before),
                (_, Val::Auto, _) => -px(end) - px(after),
                _ => (px(start) + px(before) - px(end) - px(after)) / 2.0,
            }
        };
        let m = &self.margin;
        // A margin in percent is of the width on both axes; nobody writes one here.
        Vec2::new(
            axis(anchor.x(), screen.width, self.left, self.right, m.left, m.right, size.x),
            axis(anchor.y(), screen.height, self.top, self.bottom, m.top, m.bottom, size.y),
        )
    }
}

/// On a part that is moved or scaled: what its own code and the theme say, and what was written over it.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HudShaped {
    own: (Spot, UiTransform),
    drawn: (Spot, UiTransform),
    moved: bool,
}

impl HudShaped {
    /// It stands elsewhere than its own code puts it, not only larger or smaller.
    #[must_use]
    pub fn moved(&self) -> bool {
        self.moved
    }
}

/// How wide a moved part without a width of its own may get, in percent of the screen; its text wraps there.
// tunables: const (layout: a line of text never spans the whole screen)
const MAX_WIDTH_PERCENT: f32 = 90.0;

/// What a node of a part becomes under `place`.
struct Shape<'a> {
    own: &'a Spot,
    column: bool,
    below: Option<f32>,
    scale: f32,
    screen: HudScreenSize,
    /// Physical pixels to a logical one, `UiScale` included.
    pixels: f32,
}

impl Shape<'_> {
    /// Percent of its own size that keeps the point `pivot` still while it is scaled about its middle.
    fn hold(&self, pivot: Side) -> f32 {
        (0.5 - pivot.share()) * (self.scale - 1.0) * 100.0
    }

    /// Only larger or smaller, about the point it hangs on.
    fn scaled(&self) -> (Spot, Val2) {
        let anchor = self.own.anchor();
        let mut spot = *self.own;
        if let Some(below) = self.below {
            let more = |margin: Val| {
                let own = if let Val::Px(px) = margin { px } else { 0.0 };
                Val::Px(own + below * self.screen.unit() * (self.scale - 1.0) / self.pixels)
            };
            if anchor.y() == Side::End {
                spot.margin.bottom = more(spot.margin.bottom);
            } else {
                spot.margin.top = more(spot.margin.top);
            }
        }
        (spot, Val2::percent(self.hold(anchor.x()), self.hold(anchor.y())))
    }

    /// At `anchor` and `offset`, kept on the screen by its `size` in physical pixels. Without an anchor the offset counts from
    /// where the node stands by itself.
    fn moved(&self, anchor: Option<Anchor9>, offset: (f32, f32), size: Vec2) -> (Spot, Val2) {
        let own = anchor.is_none().then(|| self.own.stands(&self.screen, self.pixels, size));
        let anchor = anchor.unwrap_or_else(|| self.own.anchor());
        let size = size * self.scale;
        let mut spot = Spot {
            position_type: PositionType::Absolute,
            left: Val::Auto,
            right: Val::Auto,
            top: Val::Auto,
            bottom: Val::Auto,
            margin: UiRect::ZERO,
            ..*self.own
        };
        // A row across the screen shrinks to what it holds; a width of its own stays.
        if matches!(spot.width, Val::Percent(_)) {
            spot.width = Val::Auto;
        }
        if spot.max_width == Val::Auto {
            spot.max_width = Val::Percent(MAX_WIDTH_PERCENT / self.scale);
        }
        // A column that lines up on one side lines up on the side it stands on.
        if self.column && matches!(spot.align_items, AlignItems::Start | AlignItems::End | AlignItems::FlexStart | AlignItems::FlexEnd) {
            spot.align_items = match anchor.x() {
                Side::Start => AlignItems::FlexStart,
                Side::Middle => AlignItems::Center,
                Side::End => AlignItems::FlexEnd,
            };
        }
        // The second node grows away from the first, from the middle too.
        let pivot_y = if self.below.is_some() && anchor.y() == Side::Middle { Side::Start } else { anchor.y() };
        // Where it stands by itself it is under the first already.
        let below = self.below.unwrap_or(0.0) * if own.is_some() { self.scale - 1.0 } else { self.scale };
        let down = offset.1 + below;
        let axis = |length: f32, side: Side, pivot: Side, (from, offset): (Option<f32>, f32), extent: f32, start: &mut Val, end: &mut Val, margin: &mut Val| {
            let inwards = match from {
                Some(from) => HudScreenSize::kept(length, side, pivot, from + offset * self.screen.unit(), extent),
                None => self.screen.inwards(length, side, pivot, offset, extent),
            };
            let inwards = Val::Px(inwards / self.pixels);
            match side {
                Side::Start => *start = inwards,
                Side::End => *end = inwards,
                Side::Middle => (*start, *margin) = (Val::Percent(50.0), inwards),
            }
            if pivot == Side::Middle { -50.0 } else { self.hold(pivot) }
        };
        let x = axis(self.screen.width, anchor.x(), anchor.x(), (own.map(|o| o.x), offset.0), size.x, &mut spot.left, &mut spot.right, &mut spot.margin.left);
        let y = axis(self.screen.height, anchor.y(), pivot_y, (own.map(|o| o.y), down), size.y, &mut spot.top, &mut spot.bottom, &mut spot.margin.top);
        (spot, Val2::percent(x, y))
    }
}

type PartNode = (
    Entity,
    &'static HudPart,
    &'static mut Node,
    &'static mut UiTransform,
    &'static ComputedNode,
    &'static ComputedUiRenderTargetInfo,
    Option<&'static mut HudShaped>,
);

/// A part that is new, or whose place, size or screen changed.
type MovedPart = Or<(
    Changed<HudPart>,
    Changed<Node>,
    Changed<UiTransform>,
    Changed<ComputedNode>,
    Changed<ComputedUiRenderTargetInfo>,
)>;

/// Run condition of [`place_parts`].
fn parts_moved(layout: Res<HudLayout>, moved: Query<(), (With<HudPart>, MovedPart)>) -> bool {
    layout.is_changed() || !moved.is_empty()
}

/// Run condition of [`unfade_parts`]: a part is drawn less than opaque.
fn is_faded(kept: Res<Unfaded>) -> bool {
    !kept.opacity.is_empty()
}

/// Run condition of [`fade_parts`].
fn fades(layout: Res<HudLayout>, kept: Res<Unfaded>, parts: Query<(), Changed<HudPart>>) -> bool {
    layout.is_changed() || is_faded(kept) || !parts.is_empty()
}

/// Moves and scales the parts (module docs); writes only what differs.
fn place_parts(mut commands: Commands, layout: Res<HudLayout>, mut parts: Query<PartNode>) {
    for (entity, part, mut node, mut transform, computed, target, mut shaped) in &mut parts {
        let place = layout.place(&part.id);
        let scale = place.drawn_scale();
        #[expect(clippy::float_cmp, reason = "exactly the size nobody changed")]
        let arranged = place.moves() || scale != 1.0;
        if !arranged && shaped.is_none() {
            continue;
        }
        let now = (Spot::of(&node), *transform);
        let mut own = shaped.as_ref().map_or(now, |s| s.own);
        if let Some(shaped) = &shaped {
            own.0.follow(&now.0, &shaped.drawn.0);
            if now.1 != shaped.drawn.1 {
                own.1 = now.1;
            }
        }
        let (pixels, screen) = (target.scale_factor(), layout.screen(target));
        let want = if !arranged {
            own
        } else if pixels > 0.0 && screen.width > 0.0 && screen.height > 0.0 {
            let shape = Shape { own: &own.0, column: node.flex_direction == FlexDirection::Column, below: part.below, scale, screen, pixels };
            let (spot, translation) = if place.moves() {
                // Its size is last frame's: known only once it stood free.
                let size = if shaped.as_ref().is_some_and(|s| s.moved) { computed.size() } else { Vec2::ZERO };
                shape.moved(place.anchor, place.offset.unwrap_or_default(), size)
            } else {
                shape.scaled()
            };
            (spot, UiTransform { translation, scale: Vec2::splat(scale), ..own.1 })
        } else {
            continue; // no screen yet
        };
        if now.0 != want.0 {
            want.0.put(&mut node);
        }
        if now.1 != want.1 {
            *transform = want.1;
        }
        let next = HudShaped { own, drawn: want, moved: place.moves() };
        match &mut shaped {
            Some(_) if !arranged => _ = commands.entity(entity).try_remove::<HudShaped>(),
            Some(shaped) => _ = shaped.set_if_neq(next),
            None => _ = commands.entity(entity).try_insert(next),
        }
    }
}

/// The colour components of a node, each with what in it is a colour.
macro_rules! paints {
    ($($field:ident: $ty:ident, |$part:ident, $paint:ident| $colors:expr;)*) => {
        /// The colours as their writers left them, between the two passes, and how clear each part is drawn.
        #[derive(Resource, Default)]
        struct Unfaded {
            opacity: EntityHashMap<f32>,
            $($field: Vec<(Entity, $ty)>,)*
        }

        #[derive(QueryData)]
        #[query_data(mutable)]
        struct Paints {
            $($field: Option<&'static mut $ty>,)*
        }

        /// `Last`: the colours of the parts that are not wholly opaque, times their opacity (module docs).
        fn fade_parts(
            layout: Res<HudLayout>,
            parts: Query<(Entity, &HudPart)>,
            children: Query<&Children>,
            mut nodes: Query<Paints>,
            mut kept: ResMut<Unfaded>,
        ) {
            let kept = &mut *kept;
            kept.opacity.retain(|part, _| parts.contains(*part));
            for (entity, part) in &parts {
                let opacity = layout.place(&part.id).drawn_opacity();
                let whole = opacity >= 1.0;
                let before = if whole { kept.opacity.remove(&entity) } else { kept.opacity.insert(entity, opacity) };
                let changed = before != (!whole).then_some(opacity);
                if whole && !changed {
                    continue;
                }
                for node in std::iter::once(entity).chain(children.iter_descendants(entity)) {
                    let Ok(mut paints) = nodes.get_mut(node) else { continue };
                    $(if let Some(paint) = &mut paints.$field {
                        if !whole {
                            let $paint = |color: &mut Color| color.set_alpha(color.alpha() * opacity);
                            let $part = paint.bypass_change_detection();
                            kept.$field.push((node, $part.clone()));
                            $colors;
                        }
                        if changed {
                            paint.set_changed();
                        }
                    })*
                }
            }
        }

        /// `First`: the colours back as their writers left them, last faded first.
        fn unfade_parts(mut nodes: Query<Paints>, mut kept: ResMut<Unfaded>) {
            let kept = &mut *kept;
            $(for (node, own) in kept.$field.drain(..).rev() {
                if let Ok(Some(mut paint)) = nodes.get_mut(node).map(|paints| paints.$field) {
                    *paint.bypass_change_detection() = own;
                }
            })*
        }
    };
}

paints! {
    background: BackgroundColor, |c, paint| paint(&mut c.0);
    outer: OuterColor, |c, paint| paint(&mut c.0);
    border: BorderColor, |c, paint| [&mut c.top, &mut c.right, &mut c.bottom, &mut c.left].into_iter().for_each(paint);
    outline: Outline, |c, paint| paint(&mut c.color);
    shadow: BoxShadow, |c, paint| c.0.iter_mut().for_each(|s| paint(&mut s.color));
    image: ImageNode, |c, paint| paint(&mut c.color);
    gradient: BackgroundGradient, |c, paint| c.0.iter_mut().for_each(|g| fade_gradient(g, paint));
    edge_gradient: BorderGradient, |c, paint| c.0.iter_mut().for_each(|g| fade_gradient(g, paint));
    text: TextColor, |c, paint| paint(&mut c.0);
    text_shadow: TextShadow, |c, paint| paint(&mut c.color);
    text_background: TextBackgroundColor, |c, paint| paint(&mut c.0);
    underline: UnderlineColor, |c, paint| paint(&mut c.0);
    strikethrough: StrikethroughColor, |c, paint| paint(&mut c.0);
    inline_image: InlineImage, |c, paint| paint(&mut c.color);
}

fn fade_gradient(gradient: &mut Gradient, paint: impl Fn(&mut Color)) {
    match gradient {
        Gradient::Linear(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
        Gradient::Radial(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
        Gradient::Conic(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
    }
}

type BoxedPart = (Entity, &'static HudPart, &'static Node, Option<&'static HudShaped>, Option<&'static Visibility>);

/// Where the parts were drawn.
#[derive(SystemParam)]
pub struct HudBoxes<'w, 's> {
    parts: Query<'w, 's, BoxedPart>,
    children: Query<'w, 's, &'static Children>,
    nodes: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
}

impl HudBoxes<'_, '_> {
    /// The box round what the part `id` drew last frame, in physical pixels, scale included: round what its nodes hold, as
    /// a node may span the whole screen. `None` while it shows nothing.
    #[must_use]
    pub fn drawn(&self, id: &str) -> Option<Rect> {
        let rect = |node: Entity| {
            let (computed, at) = self.nodes.get(node).ok()?;
            let size = computed.size() * at.to_scale_angle_translation().0;
            (size.min_element() > 0.0).then(|| Rect::from_center_size(at.translation, size))
        };
        let nodes = self.parts.iter().filter(|(_, part, _, _, seen)| part.id == id && part.below.is_none() && *seen != Some(&Visibility::Hidden));
        let held = nodes.filter_map(|(node, ..)| match self.children.get(node) {
            Ok(children) => children.iter().filter_map(rect).reduce(|a, b| a.union(b)),
            Err(_) => rect(node),
        });
        held.reduce(|a, b| a.union(b))
    }

    /// The box of the part `id` on the screen of `target` as `layout` has it now, for whoever arranges it: as large as it was
    /// drawn last frame, or as its record's `sample` while it shows nothing (then the second value is false). `None`: a part
    /// that shows nothing and says nowhere where it stands.
    #[must_use]
    pub fn arranged(&self, id: &str, layout: &HudLayout, target: &ComputedUiRenderTargetInfo) -> Option<(Rect, bool)> {
        let (place, screen, pixels) = (layout.place(id), layout.screen(target), target.scale_factor());
        let drawn = self.drawn(id);
        let size = drawn.map_or_else(|| Vec2::from(layout.parts.get(id).map_or((0.0, 0.0), |p| p.sample)) * pixels * place.drawn_scale(), |r| r.size());
        let corner = if let Some(anchor) = place.anchor {
            Vec2::from(screen.corner(anchor, place.offset.unwrap_or_default(), size.into()))
        } else if let Some(drawn) = drawn {
            drawn.min
        } else {
            let (_, _, node, shaped, _) = self.parts.iter().find(|(_, part, ..)| part.id == id && part.below.is_none())?;
            let own = shaped.map_or_else(|| Spot::of(node), |s| s.own.0);
            if [own.left, own.right, own.top, own.bottom] == [Val::Auto; 4] {
                return None;
            }
            let from = own.stands(&screen, pixels, size) + Vec2::from(place.offset.unwrap_or_default()) * screen.unit();
            let axis = |length: f32, side: Side, from: f32, extent: f32| {
                side.share() * (length - extent) + side.inwards() * HudScreenSize::kept(length, side, side, from, extent)
            };
            let anchor = own.anchor();
            Vec2::new(axis(screen.width, anchor.x(), from.x, size.x), axis(screen.height, anchor.y(), from.y, size.y))
        };
        Some((Rect::from_corners(corner, corner + size), drawn.is_some()))
    }
}
