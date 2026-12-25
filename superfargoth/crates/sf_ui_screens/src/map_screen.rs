//! A full-screen map: baked tiles, a cover over the land nobody explored, the player's arrow, one target mark, the player's pins,
//! names. The app fills [`MapScreen`]; where the camera is and which tiles it needs is `sf_map::MapView`'s work, so another surface (a
//! paper in the hands) can show the same map without this screen. Drag, the directions and the left stick move the map; the
//! wheel zooms at the pointer, the tab actions at the middle, the first context action goes back to the player. A right press puts a pin at the pointer, confirm in the ring at
//! the middle (drawn only for a player without a mouse); where one is, it is taken away ([`MapIntent`]: the app does it). The line of keys
//! (`legend.rs`) names all of it, the right button too, and the map ends above it. Back closes it like any stack screen. Nothing runs while it is
//! closed.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::visibility::Visibility;
use bevy_camera::{NormalizedRenderTarget, RenderTarget};
use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageSampler};
use bevy_input::mouse::{MouseScrollUnit, MouseWheel};
use bevy_math::{CompassOctant, Rot2, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{PointerDrag, PointerPress};
use bevy_picking::pointer::{Location, PointerButton, PointerId, PointerLocation};
use bevy_text::TextLayout;
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, ComputedUiTargetCamera, UiScale};
use sf_map::{MapLayer, MapLayerId, MapParams, MapView, PinId, RevealGrid, TileId, TileSource, VisibleTile, declutter};
use sf_records::RecordId;
use sf_ui_bevy::{Device, InputMode, UiAction, UiActionEvent, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{EDGE, GAP, KEYS_ROOM};
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::widgets::{ScreenColors, label, part, set_label, text_px};

/// Pixels of a trackpad's scroll that count as one wheel notch.
// tunables: const (a unit conversion, as the inventory's wheel)
const NOTCH_PX: f32 = 40.0;
/// Edge of the arrow's picture, in texels.
// tunables: const (a picture's resolution)
const ARROW_PX: u32 = 64;
/// How much of the land a name's strip hides, until a theme says.
// tunables: const (fallback look; a theme sheet sets the colour)
const NAME_PLATE: f32 = 0.8;

type HasTile = dyn Fn(TileId) -> bool + Send + Sync;
type LoadTile = dyn Fn(&AssetServer, TileId) -> Handle<Image> + Send + Sync;

/// Where the map's pictures come from.
#[derive(Clone)]
pub struct MapTiles {
    has: Arc<HasTile>,
    load: Arc<LoadTile>,
}

impl MapTiles {
    /// `has`: whether a tile was ever baked, asked many times a frame. `load` starts loading one that was: called once for
    /// a tile the view wants, again only after it was forgotten.
    #[must_use]
    pub fn new(has: impl Fn(TileId) -> bool + Send + Sync + 'static, load: impl Fn(&AssetServer, TileId) -> Handle<Image> + Send + Sync + 'static) -> Self {
        Self { has: Arc::new(has), load: Arc::new(load) }
    }
}

/// A name on the map. The screen drops the ones that would overlap (it knows how large each text came out).
#[derive(Clone, Debug, PartialEq)]
pub struct MapLabel {
    /// What it names; settles a tie of priority.
    pub id: RecordId,
    /// Higher wins where two would overlap.
    pub priority: u8,
    pub text: String,
    /// Layer metres.
    pub at: Vec2,
}

/// What the player asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapIntent {
    /// A new pin here, in layer metres.
    Pin(Vec2),
    Unpin(PinId),
}

/// The player asked something of an open map.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct MapScreenEvent {
    pub screen: Entity,
    pub intent: MapIntent,
}

/// On a screen root: the map.
#[derive(Component)]
#[require(Node, UiOwnsFocus)]
pub struct MapScreen {
    /// Bounds, and metres per pixel **of the baked tiles**.
    pub layer: MapLayer,
    pub params: MapParams,
    pub tiles: Option<MapTiles>,
    /// The player: layer metres, and degrees clockwise from north.
    pub here: Option<(Vec2, f32)>,
    pub target: Option<Vec2>,
    /// The player's pins on this layer, in layer metres.
    pub pins: Vec<(PinId, Vec2)>,
    /// Every name the map may show now, on screen or not.
    pub labels: Vec<MapLabel>,
    /// One line over the map ("no map was made yet").
    pub notice: String,
    /// What the cover leaves open ([`Self::set_explored`]).
    explored: RevealGrid,
    /// Counts the changes of `explored`: the cover's picture is made again only then.
    explored_changes: u32,
    view: MapView,
    viewport: Vec2,
    /// Last moved or pinned by keys or a pad, not by the mouse.
    by_keys: bool,
    /// The mouse, in UI pixels; `None` where it is not on what the map is drawn on.
    mouse: Option<Vec2>,
}

impl MapScreen {
    #[must_use]
    pub fn new(layer: MapLayer, params: MapParams) -> Self {
        let view = MapView { layer: layer.id.clone(), centre: layer.bounds_m.centre(), zoom: 0.0 };
        let explored = unexplored(&layer, &params);
        Self { layer, params, tiles: None, here: None, target: None, pins: Vec::new(), labels: Vec::new(), notice: String::new(), explored, explored_changes: 0, view, viewport: Vec2::ZERO, by_keys: false, mouse: None }
    }

    /// What the player explored of this layer; the rest is covered. `None`: nothing yet, all of it is.
    pub fn set_explored(&mut self, grid: Option<&RevealGrid>) {
        self.explored = match grid {
            Some(grid) if self.explored != *grid => grid.clone(),
            None if self.explored.count() > 0 => unexplored(&self.layer, &self.params),
            _ => return,
        };
        self.explored_changes = self.explored_changes.wrapping_add(1);
    }

    #[must_use]
    pub fn explored(&self) -> &RevealGrid {
        &self.explored
    }

    /// The camera.
    #[must_use]
    pub fn view(&self) -> &MapView {
        &self.view
    }

    /// The map's size on screen in UI pixels; zero until the first layout.
    #[must_use]
    pub fn viewport(&self) -> Vec2 {
        self.viewport
    }

    /// The first size opens on the player (else the target, else the middle), later ones keep the view.
    fn resize(&mut self, viewport: Vec2) {
        let first = self.viewport == Vec2::ZERO;
        self.viewport = viewport;
        if first {
            self.view.centre = self.here.map(|h| h.0).or(self.target).unwrap_or(self.view.centre);
            self.view.zoom = viewport.x / self.params.open_span_m;
        }
        self.view.clamp(&self.layer, viewport, &self.params);
    }

    /// How far from a spot a pin still counts as there, in UI pixels: the ring's inside.
    fn pin_reach(&self) -> f32 {
        self.params.mark_px * 0.75
    }

    /// What pressing at a point on screen asks: the nearest pin there goes, on free land a new one comes. `None`: off the map.
    #[must_use]
    pub fn pin_at(&self, screen: Vec2) -> Option<MapIntent> {
        if self.viewport == Vec2::ZERO {
            return None;
        }
        let far = |at: Vec2| self.view.world_to_screen(at, self.viewport).distance(screen);
        let near = self.pins.iter().map(|(id, at)| (far(*at), *id)).filter(|(d, _)| *d <= self.pin_reach()).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id)) = near {
            return Some(MapIntent::Unpin(id));
        }
        let at = self.view.screen_to_world(screen, self.viewport);
        let land = self.layer.bounds_m;
        (at.cmpge(land.min).all() && at.cmple(land.max).all()).then_some(MapIntent::Pin(at))
    }

    /// Whether pins go to the middle: for a pad, and for keys once they moved the map.
    pub(crate) fn pins_middle(&self, on_pad: bool) -> bool {
        on_pad || self.by_keys
    }

    /// What pinning does at the middle, or where the mouse is.
    pub(crate) fn pin_word<'a>(&self, middle: bool, labels: &'a ScreenLabels) -> &'a str {
        let at = if middle { Some(self.viewport * 0.5) } else { self.mouse };
        let there = matches!(at.and_then(|at| self.pin_at(at)), Some(MapIntent::Unpin(_)));
        if there { &labels.map_unpin } else { &labels.map_pin }
    }

    /// What its keys do now. The pin's word stands last: it changes over a pin, and nothing beside it may move.
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels, on_pad: bool) -> Words {
        words([
            (true, UiAction::TabPrev, &own.zoom_out),
            (true, UiAction::TabNext, &own.zoom_in),
            (self.here.is_some(), UiAction::Context1, &own.find_me),
            (true, UiAction::Back, &labels.back),
            (self.pins_middle(on_pad), UiAction::Confirm, self.pin_word(true, labels)),
        ])
    }

    /// Back to the player, at the zoom it has.
    pub fn find_me(&mut self) {
        if let (Some((at, _)), true) = (self.here, self.viewport != Vec2::ZERO) {
            self.view.centre = at;
            self.view.clamp(&self.layer, self.viewport, &self.params);
        }
    }

    /// Moves the map by UI pixels, as a drag does.
    pub fn pan(&mut self, delta: Vec2) {
        if self.viewport != Vec2::ZERO {
            self.view.pan_px(delta, &self.layer, self.viewport, &self.params);
        }
    }

    /// Zooms in by `steps` (out: negative), about a point on screen or the middle.
    pub fn zoom(&mut self, steps: f32, about: Option<Vec2>) {
        if self.viewport != Vec2::ZERO {
            let about = about.unwrap_or(self.viewport * 0.5);
            self.view.zoom_about(about, self.params.zoom_step.powf(steps), &self.layer, self.viewport, &self.params);
        }
    }
}

/// The layer with nothing explored, in the cells its grid will have.
fn unexplored(layer: &MapLayer, params: &MapParams) -> RevealGrid {
    RevealGrid::new(&layer.bounds_m, layer.reveal_cell_m.unwrap_or(params.reveal_cell_m))
}

/// The screen's parts.
#[derive(Component)]
pub struct MapScreenParts {
    /// The map's surface (the drag's target).
    pub surface: Entity,
    tiles: Entity,
    /// The cover over unexplored land, one texel a cell.
    pub cover: Entity,
    /// [`MapScreen::explored_changes`] the cover's picture was made at.
    covered: u32,
    names: Entity,
    /// The player's arrow.
    pub arrow: Entity,
    /// The target's mark.
    pub target: Entity,
    notice: Entity,
    /// Under the marks, so a new pin never covers the arrow.
    pins: Entity,
    pinned: HashMap<PinId, Entity>,
    /// Around the spot confirm pins; not there for a mouse.
    pub ring: Entity,
    drawn: HashMap<TileId, Entity>,
    /// Loaded or loading tiles, and the frame each was last needed.
    resident: HashMap<TileId, (Handle<Image>, u32)>,
    frame: u32,
    labels: Vec<Entity>,
    seen: Vec<MapLabel>,
}

impl MapScreenParts {
    /// The name nodes, in [`MapScreen::labels`]' order; the ones without room are hidden.
    pub fn names(&self) -> impl Iterator<Item = (&MapLabel, Entity)> {
        self.seen.iter().zip(self.labels.iter().copied())
    }

    /// The pins' nodes.
    pub fn pins(&self) -> impl Iterator<Item = (PinId, Entity)> + '_ {
        self.pinned.iter().map(|(id, e)| (*id, *e))
    }

    /// The tiles drawn now.
    pub fn drawn(&self) -> impl Iterator<Item = (TileId, Entity)> + '_ {
        self.drawn.iter().map(|(t, e)| (*t, *e))
    }

    /// Tiles held in memory.
    #[must_use]
    pub fn resident(&self) -> usize {
        self.resident.len()
    }
}

/// A white arrow head pointing up; the theme colours it.
#[allow(clippy::cast_precision_loss, reason = "small texel indices")]
fn arrow_picture() -> Image {
    let n = ARROW_PX;
    let texel = |x: u32, y: u32| {
        let (u, v) = ((x as f32 + 0.5) / n as f32 - 0.5, (y as f32 + 0.5) / n as f32);
        // The sides open downwards; a notch from below makes the tail.
        let inside = u.abs() <= v * 0.36 && v <= 0.98 - (0.36 - u.abs()).max(0.0) * 0.7;
        [255, 255, 255, if inside { 255 } else { 0 }]
    };
    picture(n, n, (0..n).flat_map(|y| (0..n).flat_map(move |x| texel(x, y))).collect())
}

/// The default picture is one white RGBA texel; this one is `w` x `h` of them.
fn picture(w: u32, h: u32, texels: Vec<u8>) -> Image {
    let mut image = Image::default();
    (image.texture_descriptor.size.width, image.texture_descriptor.size.height) = (w, h);
    image.data = Some(texels);
    image
}

/// A white texel for every unexplored cell, a clear one for every explored one; the theme colours it. The grid's first row
/// is the map's north, so the picture's top. Linear whatever the game's default: a cell is up to hundreds of pixels wide,
/// and its middle keeps its own value (an unexplored one is opaque there) while the edge between two fades over one cell.
fn cover_picture(grid: &RevealGrid) -> Image {
    let texel = |i, j| [255, 255, 255, if grid.is_set(i, j) { 0 } else { 255 }];
    let (w, h) = (grid.width(), grid.height());
    let mut image = picture(w, h, (0..h).flat_map(|j| (0..w).flat_map(move |i| texel(i, j))).collect());
    image.sampler = ImageSampler::linear();
    image
}

fn cover() -> Node {
    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), overflow: Overflow::clip(), ..Node::default() }
}

fn cover_display(params: &MapParams) -> Display {
    if params.cover_enabled { Display::Flex } else { Display::None }
}

pub(crate) fn spawn_map_screen(mut commands: Commands, colors: Res<ScreenColors>, mut images: ResMut<Assets<Image>>, roots: Query<(Entity, &MapScreen, Has<UiTargetCamera>), Added<MapScreen>>) {
    for (root, screen, on_page) in &roots {
        commands.entity(root).insert((part("sf-map"), cover(), BackgroundColor(colors.panel.with_alpha(1.0))));
        // The line of keys is the window's: a page in the world is the map's alone.
        let keys = if on_page { Val::Px(0.0) } else { text_px(KEYS_ROOM) };
        let room = Node { height: Val::Auto, top: Val::Px(0.0), bottom: keys, ..cover() };
        let surface = commands.spawn((part("sf-map-surface"), room, ChildOf(root))).id();
        let tiles = commands.spawn((part("sf-map-tiles"), cover(), Pickable::IGNORE, ChildOf(surface))).id();
        // Above the tiles, below what the player knows: a name or a mark on unexplored land is still read.
        let cover_image = ImageNode { image: images.add(cover_picture(screen.explored())), color: colors.map_cover, ..ImageNode::default() };
        let covering = commands
            .spawn((
                part("sf-map-cover"),
                Node { position_type: PositionType::Absolute, display: cover_display(&screen.params), ..Node::default() },
                cover_image,
                Pickable::IGNORE,
                ChildOf(surface),
            ))
            .id();
        let names = commands.spawn((part("sf-map-names"), cover(), Pickable::IGNORE, ChildOf(surface))).id();
        let pins = commands.spawn((part("sf-map-pins"), cover(), Pickable::IGNORE, ChildOf(surface))).id();
        // The spot confirm pins, for a player without a pointer.
        let reach = screen.pin_reach();
        let around = Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            margin: UiRect { left: Val::Px(-reach), top: Val::Px(-reach), ..UiRect::ZERO },
            width: Val::Px(reach * 2.0),
            height: Val::Px(reach * 2.0),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::MAX,
            display: Display::None,
            ..Node::default()
        };
        let ring = commands.spawn((part("sf-map-middle"), around, BorderColor::all(colors.ink), Pickable::IGNORE, ChildOf(surface))).id();
        let size = screen.params.mark_px;
        let mark = Node { position_type: PositionType::Absolute, width: Val::Px(size), height: Val::Px(size), display: Display::None, ..Node::default() };
        let target = commands
            .spawn((
                part("sf-map-target"),
                Node { border: UiRect::all(Val::Px(2.0)), ..mark.clone() },
                // Filled, with a dark edge, as the pins: on the pale paper its colour alone is lost.
                BackgroundColor(colors.new),
                BorderColor::all(colors.ink),
                UiTransform { rotation: Rot2::degrees(45.0), scale: Vec2::splat(std::f32::consts::FRAC_1_SQRT_2), ..UiTransform::IDENTITY },
                Pickable::IGNORE,
                ChildOf(surface),
            ))
            .id();
        let arrow = commands
            .spawn((
                part("sf-map-player"),
                mark,
                ImageNode { image: images.add(arrow_picture()), color: colors.accent, ..ImageNode::default() },
                UiTransform::IDENTITY,
                Pickable::IGNORE,
                ChildOf(surface),
            ))
            .id();
        let notice = commands.spawn((label("sf-map-notice", "", &colors), Pickable::IGNORE, ChildOf(surface))).id();
        // On a plate: the cover behind it is as light as its text.
        let plate = Node { position_type: PositionType::Absolute, left: Val::Vw(EDGE[0]), bottom: text_px(GAP[2]), padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])), ..Node::default() };
        commands.entity(notice).insert((plate, BackgroundColor(colors.panel)));
        commands.entity(root).insert(MapScreenParts {
            surface,
            tiles,
            cover: covering,
            covered: screen.explored_changes,
            names,
            arrow,
            target,
            notice,
            pins,
            pinned: HashMap::new(),
            ring,
            drawn: HashMap::new(),
            resident: HashMap::new(),
            frame: 0,
            labels: Vec::new(),
            seen: Vec::new(),
        });
    }
}

/// Run condition: the pointer is elsewhere (the line of keys tells what the right button does there).
pub(crate) fn pointer_moved(pointers: Query<(), Changed<PointerLocation>>, scale: Option<Res<UiScale>>) -> bool {
    !pointers.is_empty() || scale.is_some_and(|s| s.is_changed())
}

/// Run condition: a map learned which camera draws it. Until then a page's map cannot tell the window's pointer from its own.
pub(crate) fn camera_found(maps: Query<(), (With<MapScreen>, Changed<ComputedUiTargetCamera>)>) -> bool {
    !maps.is_empty()
}

/// Whether the pointer is on the picture this screen's camera draws: a map on a page in the world has the mouse only there, one
/// on the window only while it is on no page.
fn is_on(target: Option<&RenderTarget>, pointer: &Location) -> bool {
    match (target, &pointer.target) {
        (Some(RenderTarget::Image(page)), NormalizedRenderTarget::Image(at)) => page == at,
        (Some(RenderTarget::Image(_)), _) | (_, NormalizedRenderTarget::Image(_)) => false,
        _ => true,
    }
}

#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn map_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut wheel: MessageReader<MouseWheel>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    scale: Option<Res<UiScale>>,
    targets: Query<&RenderTarget>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut MapScreen, Option<&ComputedUiTargetCamera>)>,
    mut out: MessageWriter<MapScreenEvent>,
) {
    if screens.is_empty() {
        navs.clear();
        actions.clear();
        wheel.clear();
        return;
    }
    let notches: f32 = wheel
        .read()
        .map(|w| match w.unit {
            MouseScrollUnit::Line => w.y,
            MouseScrollUnit::Pixel => w.y / NOTCH_PX,
        })
        .sum();
    let scale = scale.map_or(1.0, |s| s.0);
    let pointer = pointers.iter().find(|(id, _)| **id == PointerId::Mouse).and_then(|(_, l)| l.location());
    for (entity, root, mut screen, camera) in &mut screens {
        let target = camera.and_then(ComputedUiTargetCamera::get).and_then(|c| targets.get(c).ok());
        // A page's camera counts in `UiScale`d pixels as a window's does (`sf_ui_bevy::page`).
        let mouse = pointer.filter(|l| is_on(target, l)).map(|l| l.position / scale);
        // A held-still pointer leaves the screen at rest.
        if screen.mouse != mouse {
            screen.mouse = mouse;
        }
        if notches != 0.0 {
            screen.zoom(notches, mouse);
            screen.by_keys = false;
        }
        for nav in navs.read().filter(|n| n.screen == root.0) {
            let to = match nav.direction {
                CompassOctant::North => Vec2::Y,
                CompassOctant::NorthEast => Vec2::new(-1.0, 1.0),
                CompassOctant::East => -Vec2::X,
                CompassOctant::SouthEast => -Vec2::ONE,
                CompassOctant::South => -Vec2::Y,
                CompassOctant::SouthWest => Vec2::new(1.0, -1.0),
                CompassOctant::West => Vec2::X,
                CompassOctant::NorthWest => Vec2::ONE,
            };
            let step = to * screen.params.pan_step * screen.viewport.y;
            screen.pan(step);
            screen.by_keys = true;
        }
        for action in actions.read().filter(|a| a.screen == root.0) {
            match action.action {
                // Also by a click on the line of keys: no sign of a player without a mouse.
                UiAction::TabPrev => screen.zoom(-1.0, None),
                UiAction::TabNext => screen.zoom(1.0, None),
                UiAction::Context1 => screen.find_me(),
                UiAction::Confirm => {
                    screen.by_keys = true;
                    out.write_batch(screen.pin_at(screen.viewport * 0.5).map(|intent| MapScreenEvent { screen: entity, intent }));
                }
                _ => {}
            }
        }
    }
}

/// A drag on the surface: the map follows the pointer. Not with the right button, which pins.
pub(crate) fn on_map_drag(drag: On<PointerDrag>, parts: Query<&MapScreenParts>, parents: Query<&ChildOf>, scale: Option<Res<UiScale>>, mut screens: Query<&mut MapScreen>) {
    let Ok(root) = parents.get(drag.entity).map(ChildOf::parent) else { return };
    if drag.button != PointerButton::Secondary
        && parts.get(root).is_ok_and(|p| p.surface == drag.entity)
        && let Ok(mut screen) = screens.get_mut(root)
    {
        screen.pan(drag.delta / scale.map_or(1.0, |s| s.0));
        screen.by_keys = false;
    }
}

/// A right press on the surface: a pin there, or the one there goes.
pub(crate) fn on_map_right_press(
    press: On<PointerPress>,
    parts: Query<&MapScreenParts>,
    parents: Query<&ChildOf>,
    scale: Option<Res<UiScale>>,
    screens: Query<&MapScreen>,
    mut out: MessageWriter<MapScreenEvent>,
) {
    let Ok(root) = parents.get(press.entity).map(ChildOf::parent) else { return };
    if press.button == PointerButton::Secondary
        && parts.get(root).is_ok_and(|p| p.surface == press.entity)
        && let Ok(screen) = screens.get(root)
    {
        let at = press.pointer.position / scale.map_or(1.0, |s| s.0);
        out.write_batch(screen.pin_at(at).map(|intent| MapScreenEvent { screen: root, intent }));
    }
}

/// Which tiles exist, or which of them can be drawn.
struct Tiles<F: Fn(TileId) -> bool>(F);

impl<F: Fn(TileId) -> bool> TileSource for Tiles<F> {
    fn has_tile(&self, _: &MapLayerId, tile: TileId) -> bool {
        (self.0)(tile)
    }
}

/// Asks for the tiles the view wants, forgets the oldest over the limit, and says what can be drawn now (a loaded coarser
/// tile stands in for one still loading).
fn stream(screen: &MapScreen, parts: &mut MapScreenParts, server: &AssetServer, images: &Assets<Image>) -> Vec<VisibleTile> {
    let Some(source) = &screen.tiles else { return Vec::new() };
    parts.frame += 1;
    let mut wanted: HashSet<TileId> = screen.view.visible_tiles(&screen.layer, screen.viewport, &Tiles(|t| (source.has)(t))).iter().map(|v| v.tile).collect();
    // The whole layer in one tile: there is always something to show.
    wanted.insert(TileId { level: MapView::top_level(&screen.layer), x: 0, y: 0 });
    for tile in wanted {
        if let Some((_, last)) = parts.resident.get_mut(&tile) {
            *last = parts.frame;
        } else if (source.has)(tile) {
            parts.resident.insert(tile, ((source.load)(server, tile), parts.frame));
        }
    }
    let ready = |t: TileId| parts.resident.get(&t).is_some_and(|(h, _)| images.contains(h) || server.is_loaded(h));
    let shown = screen.view.visible_tiles(&screen.layer, screen.viewport, &Tiles(ready));
    for v in &shown {
        if let Some((_, last)) = parts.resident.get_mut(&v.tile) {
            *last = parts.frame;
        }
    }
    let over = parts.resident.len().saturating_sub(screen.params.resident_tiles as usize);
    if over > 0 {
        let mut old: Vec<(u32, TileId)> = parts.resident.iter().filter(|(_, (_, last))| *last != parts.frame).map(|(t, (_, last))| (*last, *t)).collect();
        old.sort_unstable();
        for (_, tile) in old.into_iter().take(over) {
            parts.resident.remove(&tile);
        }
    }
    shown
}

fn put(node: &mut Mut<Node>, min: Vec2, size: Option<Vec2>) {
    let mut want = Node { left: Val::Px(min.x), top: Val::Px(min.y), ..(**node).clone() };
    if let Some(size) = size {
        (want.width, want.height) = (Val::Px(size.x), Val::Px(size.y));
    }
    node.set_if_neq(want);
}

/// Run condition: a picture came: it may be a tile the map waits for.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tile_came(images: Res<Assets<Image>>) -> bool {
    images.is_changed()
}

/// The view and the marks → nodes.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn sync_map_screen(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    computed: Query<&ComputedNode>,
    pictures: Query<&ImageNode>,
    mut nodes: Query<(&mut Node, &mut UiTransform)>,
    mut seen: Query<&mut Visibility>,
    mut screens: Query<(&mut MapScreen, &mut MapScreenParts)>,
) {
    for (mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        set_label(&mut commands, parts.notice, screen.notice.clone(), colors.text);
        if let Ok((mut node, ..)) = nodes.get_mut(parts.notice) {
            let display = if screen.notice.is_empty() { Display::None } else { Display::Flex };
            if node.display != display {
                node.display = display;
            }
        }
        let size = computed.get(parts.surface).map_or(Vec2::ZERO, |c| c.size() * c.inverse_scale_factor());
        if size.min_element() <= 0.0 {
            continue;
        }
        if size != screen.viewport {
            screen.resize(size);
        }
        let shown = stream(&screen, parts, &server, &images);
        let keep: HashSet<TileId> = shown.iter().map(|v| v.tile).collect();
        parts.drawn.retain(|tile, entity| keep.contains(tile) || {
            commands.entity(*entity).despawn();
            false
        });
        for v in shown {
            let (min, size) = (v.rect.min, v.rect.max - v.rect.min);
            if let Some(entity) = parts.drawn.get(&v.tile) {
                if let Ok((mut node, ..)) = nodes.get_mut(*entity) {
                    put(&mut node, min, Some(size));
                }
            } else if let Some((handle, _)) = parts.resident.get(&v.tile) {
                let node = Node { position_type: PositionType::Absolute, left: Val::Px(min.x), top: Val::Px(min.y), width: Val::Px(size.x), height: Val::Px(size.y), ..Node::default() };
                // Finer tiles over the coarse one that stood in for them.
                let bundle = (part("sf-map-tile"), node, ImageNode::new(handle.clone()), ZIndex(-i32::from(v.tile.level)), Pickable::IGNORE, ChildOf(parts.tiles));
                parts.drawn.insert(v.tile, commands.spawn(bundle).id());
            }
        }
        // Switched off, its picture and place wait until it is back.
        let covers = screen.params.cover_enabled;
        if covers
            && parts.covered != screen.explored_changes
            && let Ok(node) = pictures.get(parts.cover)
            && images.insert(node.image.id(), cover_picture(&screen.explored)).is_ok()
        {
            parts.covered = screen.explored_changes;
        }
        if let Ok((mut node, ..)) = nodes.get_mut(parts.cover) {
            if covers {
                let rect = screen.view.fog_rect(&screen.explored, screen.viewport);
                put(&mut node, rect.min, Some(rect.max - rect.min));
            }
            let display = cover_display(&screen.params);
            if node.display != display {
                node.display = display;
            }
        }
        let at = |world: Vec2| screen.view.world_to_screen(world, screen.viewport);
        let half = Vec2::splat(screen.params.mark_px * 0.5);
        for (entity, spot, turn) in [(parts.arrow, screen.here.map(|h| h.0), screen.here.map(|h| h.1)), (parts.target, screen.target, None)] {
            let Ok((mut node, mut transform)) = nodes.get_mut(entity) else { continue };
            if let Some(spot) = spot {
                put(&mut node, at(spot) - half, None);
            }
            let display = if spot.is_some() { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
            if let Some(turn) = turn {
                transform.set_if_neq(UiTransform::from_rotation(Rot2::degrees(turn)));
            }
        }
        if parts.seen != screen.labels {
            for entity in parts.labels.drain(..) {
                commands.entity(entity).despawn();
            }
            parts.labels = screen.labels.iter().map(|l| {
                let min = at(l.at);
                let node = Node { position_type: PositionType::Absolute, left: Val::Px(min.x), top: Val::Px(min.y), padding: UiRect::horizontal(text_px(GAP[0])), ..Node::default() };
                // Centred on its place, whatever its width; hidden until it has one.
                let centred = UiTransform { translation: Val2::percent(-50.0, -50.0), ..UiTransform::IDENTITY };
                let entity = commands.spawn((label("sf-map-name", "", &colors), TextLayout::no_wrap(), Pickable::IGNORE, ChildOf(parts.names))).id();
                // On a strip of the paper: the land behind it may be as dark as the ink.
                commands.entity(entity).insert((node, centred, BackgroundColor(colors.map_cover.with_alpha(NAME_PLATE)), Visibility::Hidden));
                set_label(&mut commands, entity, l.text.clone(), colors.ink);
                entity
            }).collect();
            parts.seen.clone_from(&screen.labels);
            continue;
        }
        let boxes = parts.labels.iter().zip(&screen.labels).filter_map(|(entity, l)| {
            let size = computed.get(*entity).map(|c| c.size() * c.inverse_scale_factor()).ok().filter(|s| s.min_element() > 0.0)?;
            screen.view.label(l.id.clone(), l.priority, l.at, size, screen.viewport)
        });
        let placed: HashSet<RecordId> = declutter(boxes.collect(), screen.params.label_gap_px).into_iter().map(|l| l.id).collect();
        for (entity, name) in parts.labels.iter().zip(&screen.labels) {
            if let Ok((mut node, ..)) = nodes.get_mut(*entity) {
                put(&mut node, at(name.at), None);
            }
            if let Ok(mut visibility) = seen.get_mut(*entity) {
                visibility.set_if_neq(if placed.contains(&name.id) { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
}

/// The pins and the ring at the middle; after [`sync_map_screen`], which lays the view out.
pub(crate) fn sync_map_pins(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    mode: Option<Res<InputMode>>,
    mut nodes: Query<&mut Node>,
    mut screens: Query<(&MapScreen, &mut MapScreenParts)>,
) {
    let on_pad = mode.is_some_and(|m| m.0 == Device::Gamepad);
    for (screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if screen.viewport == Vec2::ZERO {
            continue;
        }
        parts.pinned.retain(|id, entity| screen.pins.iter().any(|p| p.0 == *id) || {
            commands.entity(*entity).despawn();
            false
        });
        let size = screen.params.mark_px * 0.5;
        for (id, spot) in &screen.pins {
            let min = screen.view.world_to_screen(*spot, screen.viewport) - size * 0.5;
            if let Some(entity) = parts.pinned.get(id) {
                if let Ok(mut node) = nodes.get_mut(*entity) {
                    put(&mut node, min, None);
                }
                continue;
            }
            let node = Node {
                position_type: PositionType::Absolute,
                left: Val::Px(min.x),
                top: Val::Px(min.y),
                width: Val::Px(size),
                height: Val::Px(size),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::MAX,
                ..Node::default()
            };
            let look = (BackgroundColor(colors.map_pin), BorderColor::all(colors.ink));
            parts.pinned.insert(*id, commands.spawn((part("sf-map-pin"), node, look, Pickable::IGNORE, ChildOf(parts.pins))).id());
        }
        if let Ok(mut node) = nodes.get_mut(parts.ring) {
            let display = if screen.pins_middle(on_pad) { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
    }
}
