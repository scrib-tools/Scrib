//! The widget kit the stock screens are built from (ui.md U3): plain `bevy_ui` nodes with the
//! headless `bevy_ui_widgets` behaviour, each part named and classed for theme sheets.
//!
//! Every part carries the same three things: a `Name` (`#sf-dialogue-topic` in CSS), a
//! [`UiPart`] (the same string, for queries) and a [`UiClass`] holding that name plus state
//! classes (`new`, `selected`, `focused`, `disabled`, `low`, ...). A theme styles
//! `.sf-dialogue-topic.new`; nothing here names a game. The fallback look ([`ScreenColors`])
//! keeps the screens readable without a theme; theme sheets override it.

use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_input_focus::{InputFocus, InputFocusVisible};
use bevy_text::{EditableText, FontSize, LineBreak, TextColor, TextFont, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, InteractionDisabled, LayoutConfig};
use bevy_ui_widgets::{Button, ScrollIntoView, Slider, SliderOrientation, SliderRange, SliderStep, SliderThumb, SliderValue, TextInput, TrackClick};
use sf_ui_bevy::{UiFocusable, UiPart};
use sf_ui_css::UiClass;

/// Name, part and class of a widget part (`name` is also its first class).
pub fn part(name: &'static str) -> (Name, UiPart, UiClass) {
    (Name::new(name), UiPart(name), UiClass::new(name))
}

/// Name and part of `name`, with a class list that starts with it ([`classes`]).
pub fn part_with(name: &'static str, class: UiClass) -> (Name, UiPart, UiClass) {
    (Name::new(name), UiPart(name), class)
}

/// Role classes (ui.md "Role classes"): what a part is, for themes that draw by role rather
/// than naming every part (`.sf-window { .. }` frames every window). A part's name stays its
/// first class; the role follows it.
pub mod role {
    /// A screen's main framed panel (a window, a modal, a popup panel).
    pub const WINDOW: &str = "sf-window";
    /// The box of a [`Question`](super::Question), a window too: the room around its words and its width are one rule.
    pub const QUESTION: &str = "sf-question";
    /// A framed area inside a window: a list, a pane, a text area.
    pub const BOX: &str = "sf-box";
    /// A button drawn with a frame (OK, Back, Goodbye), as opposed to the bare text buttons of
    /// topic lists, rows and tabs.
    pub const FRAMED: &str = "sf-framed";
    /// The root of a screen that fills the window ([`crate::kit::full_screen`]).
    pub const SCREEN: &str = "sf-screen";
    /// A text of the largest size: the name of the screen, the name of the thing it is about.
    pub const TITLE: &str = "sf-title";
    /// A text of the smallest size: a group's heading, a note, a count, a hint.
    pub const SMALL: &str = "sf-small";
    /// A line of a list: words at the left, at most one value at the right.
    pub const ROW: &str = "sf-row";
    /// One of the pages of a screen.
    pub const TAB: &str = "sf-tab";
    /// The square of one item.
    pub const CELL: &str = "sf-cell";
    /// The box beside a thing that says more about it.
    pub const TIP: &str = "sf-tip";
}

/// Name and part of `name`, classed `name role` (a [`role`] class).
pub fn part_as(name: &'static str, role: &str) -> (Name, UiPart, UiClass) {
    part_with(name, UiClass(format!("{name} {role}")))
}

/// The class list of a part: its name, then each state class that is on.
pub fn classes(name: &str, states: &[(&str, bool)]) -> UiClass {
    let mut out = name.to_owned();
    for (class, on) in states {
        if *on {
            out.push(' ');
            out.push_str(class);
        }
    }
    UiClass(out)
}

/// Fallback colours and sizes, used where no theme sheet says otherwise.
#[derive(Resource, Clone, Debug)]
pub struct ScreenColors {
    pub text: Color,
    /// Text of something not live (a locked topic, a disabled tab).
    pub muted: Color,
    /// Unexplored topics and links, "new" markers.
    pub new: Color,
    /// Explored links.
    pub link: Color,
    /// Links the speaker has nothing on.
    pub unavailable: Color,
    /// Behind the focused link and search hits.
    pub highlight: Color,
    pub panel: Color,
    pub cell: Color,
    pub bar_track: Color,
    pub bar_fill: Color,
    /// The quiet style (inventory.md "Style"): over the world behind a full-screen view, behind a cell, the one accent
    /// (focus and only focus), text on a light plate, and a change for the better or the worse.
    pub scrim: Color,
    pub plate: Color,
    pub accent: Color,
    pub ink: Color,
    pub better: Color,
    pub worse: Color,
    /// Said of what taking would steal: the prompt's words, a container's heading and its Take all.
    pub owned: Color,
    /// Over the land of a map nobody explored yet; opaque.
    pub map_cover: Color,
    /// A pin the player put on the map.
    pub map_pin: Color,
    /// Outline of the focused part while focus is visible; `None`: never.
    pub focus_ring: Option<Color>,
    /// The theme in force shows focus itself (`:focus-visible`), so there is no outline ([`crate::ThemePlugin`] keeps it).
    pub theme_shows_focus: bool,
    pub font_size: f32,
    /// The HUD's aiming reticle: its size with nothing drawn, its line (px), and its size at full draw as a share of the first.
    pub reticle: f32,
    pub reticle_line: f32,
    pub reticle_closed: f32,
    /// The HUD's sneak eye: its width and height wide open, its line and how far above the crosshair it ends (px).
    pub eye: [f32; 2],
    pub eye_line: f32,
    pub eye_above: f32,
}

impl Default for ScreenColors {
    fn default() -> Self {
        Self {
            text: Color::srgb(0.93, 0.9, 0.82),
            muted: Color::srgb(0.55, 0.53, 0.5),
            new: Color::srgb(0.98, 0.82, 0.45),
            link: Color::srgb(0.62, 0.75, 0.95),
            unavailable: Color::srgb(0.5, 0.5, 0.58),
            highlight: Color::srgba(0.9, 0.75, 0.3, 0.35),
            panel: Color::srgba(0.06, 0.05, 0.04, 0.88),
            cell: Color::srgba(0.2, 0.18, 0.15, 0.9),
            bar_track: Color::srgba(0.0, 0.0, 0.0, 0.6),
            bar_fill: Color::srgb(0.75, 0.2, 0.15),
            scrim: Color::srgba(0.03, 0.03, 0.04, 0.88),
            plate: Color::srgba(1.0, 1.0, 1.0, 0.05),
            accent: Color::srgb(0.94, 0.71, 0.36),
            ink: Color::srgb(0.08, 0.08, 0.1),
            better: Color::srgb(0.5, 0.84, 0.65),
            worse: Color::srgb(1.0, 0.58, 0.52),
            owned: Color::srgb(1.0, 0.45, 0.38),
            map_cover: Color::srgb(0.89, 0.82, 0.66),
            map_pin: Color::srgb(0.69, 0.17, 0.13),
            focus_ring: Some(Color::srgb(0.98, 0.82, 0.45)),
            theme_shows_focus: false,
            font_size: 18.0,
            reticle: 48.0,
            reticle_line: 2.0,
            reticle_closed: 0.3,
            eye: [34.0, 18.0],
            eye_line: 2.0,
            eye_above: 32.0,
        }
    }
}

impl ScreenColors {
    pub fn font(&self, scale: f32) -> TextFont {
        TextFont {
            font_size: FontSize::Px(self.font_size * scale),
            ..TextFont::default()
        }
    }
}

/// A length for a box that holds text: `px` at the text size 100 %, and more or less with the player's text size (`RemSize`).
pub const fn text_px(px: f32) -> Val {
    Val::Rem(px / bevy_text::DEFAULT_REM_SIZE_PX)
}

/// The most of the screen a window takes, however large its text: what is inside scrolls or shrinks. Of the screen, not of the
/// parent: a percentage of a root that is not placed absolutely follows its own content.
pub const WINDOW_MAX_WIDTH: Val = Val::Vw(96.0); // tunables: const (layout)
/// See [`WINDOW_MAX_WIDTH`].
pub const WINDOW_MAX_HEIGHT: Val = Val::Vh(94.0); // tunables: const (layout)

/// A line breaks inside a word that has no room of its own, so a long word stays in its box. A button's words have it; a
/// [`label`] takes it next to its bundle.
pub fn breaks_words() -> TextLayout {
    TextLayout::linebreak(LineBreak::WordOrCharacter)
}

/// [`breaks_words`] for a running text that fills a part of a shared width. Layout measures a text at its exact width, but Bevy
/// breaks it again at the width in whole pixels: up to a pixel less, so perhaps a line more than the node has room for. Without
/// rounding both are the same. For a text at a whole place in its parent, or its letters blur.
pub(crate) fn breaks_as_measured() -> (TextLayout, LayoutConfig) {
    (breaks_words(), LayoutConfig { use_rounding: false })
}

/// A text part in another colour than the default.
pub fn label_in(
    name: &'static str,
    text: impl Into<String>,
    color: Color,
    colors: &ScreenColors,
) -> impl Bundle {
    (
        part(name),
        Text::new(text),
        colors.font(1.0),
        TextColor(color),
    )
}

/// A text part.
pub fn label(name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    (
        part(name),
        Text::new(text),
        colors.font(1.0),
        TextColor(colors.text),
    )
}

/// A focusable button part with a text label (`Activate` on click, Enter, or the router's
/// confirm).
pub fn button(name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    button_with(part(name), text, colors)
}

/// A [`button`] drawn with a frame ([`role::FRAMED`]).
pub fn framed_button(name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    button_with(part_as(name, role::FRAMED), text, colors)
}

/// [`spawn_button`] drawn with a frame ([`role::FRAMED`]).
pub fn spawn_framed_button(
    commands: &mut Commands,
    parent: Option<Entity>,
    name: &'static str,
    text: impl Into<String>,
    colors: &ScreenColors,
) -> (Entity, Entity) {
    let (button, text) = spawn_button(commands, parent, name, text, colors);
    commands.entity(button).insert(UiClass(format!("{name} {}", role::FRAMED)));
    (button, text)
}

fn button_with(part: (Name, UiPart, UiClass), text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    (
        part,
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            ..Node::default()
        },
        Button,
        UiFocusable,
        children![(Text::new(text), colors.font(1.0), TextColor(colors.text), breaks_words())],
    )
}

/// [`button`] spawned under `parent`, returning the button and its text entity (to relabel
/// it in place).
pub fn spawn_button(
    commands: &mut Commands,
    parent: Option<Entity>,
    name: &'static str,
    text: impl Into<String>,
    colors: &ScreenColors,
) -> (Entity, Entity) {
    let button = commands
        .spawn((
            part(name),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                flex_shrink: 0.0,
                ..Node::default()
            },
            Button,
            UiFocusable,
        ))
        .id();
    if let Some(parent) = parent {
        commands.entity(button).insert(ChildOf(parent));
    }
    let text = commands
        .spawn((
            Text::new(text),
            colors.font(1.0),
            TextColor(colors.text),
            breaks_words(),
            ChildOf(button),
        ))
        .id();
    (button, text)
}

/// Sets the text and colour of `entity`'s first child (a button's label), in place.
pub fn relabel(commands: &mut Commands, entity: Entity, text: String, color: Color) {
    commands.queue(move |world: &mut World| {
        let Some(child) = world
            .get::<Children>(entity)
            .and_then(|c| c.first().copied())
        else {
            return;
        };
        write_label(world, child, text, color);
    });
}

/// The unthemed colour a text entity was last given ([`set_label`]).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct LabelFallback(Color);

/// Sets the text and unthemed colour of the text entity `entity`, in place. The colour is written only when it
/// changes: a theme writes a label's colour only when its own value changes, so a second write here would stay
/// over it (BG-386).
pub fn set_label(commands: &mut Commands, entity: Entity, text: String, color: Color) {
    commands.queue(move |world: &mut World| write_label(world, entity, text, color));
}

fn write_label(world: &mut World, entity: Entity, text: String, color: Color) {
    let Ok(mut e) = world.get_entity_mut(entity) else { return };
    if e.get::<Text>().is_none_or(|t| t.0 != text) {
        e.insert(Text::new(text));
    }
    if e.get::<LabelFallback>() != Some(&LabelFallback(color)) {
        e.insert((TextColor(color), LabelFallback(color)));
    }
}

/// A panel part: `node` with the fallback background.
pub fn panel(name: &'static str, node: Node, colors: &ScreenColors) -> impl Bundle {
    (part(name), node, BackgroundColor(colors.panel))
}

/// A [`panel`] with a [`role`] class (`sf-window` for a screen's main panel, `sf-box` inside).
pub fn panel_as(name: &'static str, role: &str, node: Node, colors: &ScreenColors) -> impl Bundle {
    (part_as(name, role), node, BackgroundColor(colors.panel))
}

/// The default place of a window screen root: centred on the screen whatever its size (the CSS
/// `left: 50%; top: 50%; transform: translate(-50%, -50%)` idiom; the translation is a
/// fraction of the node's own size). A theme may still size or move it.
pub fn centred_window(node: Node) -> (Node, UiTransform) {
    let node = Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(50.0),
        top: Val::Percent(50.0),
        ..node
    };
    (node, UiTransform::from_translation(Val2::percent(-50.0, -50.0)))
}

/// A menu window's frame (menus.md §7 "Fixed window frame"): its size comes from the layout, a
/// share of the viewport clamped in px, never from its content, so hovering a row, changing a
/// value or switching a page never resizes or moves it. Layout constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame {
    pub width: Val,
    pub height: Val,
    pub min_width: Val,
    pub min_height: Val,
    pub max_width: Val,
    pub max_height: Val,
}

impl WindowFrame {
    /// `width` x `height` percent of the viewport, clamped to `min` and `max` px at the text size 100 %.
    pub const fn share(width: f32, height: f32, min: [f32; 2], max: [f32; 2]) -> Self {
        Self {
            width: Val::Percent(width),
            height: Val::Percent(height),
            min_width: text_px(min[0]),
            min_height: text_px(min[1]),
            max_width: text_px(max[0]),
            max_height: text_px(max[1]),
        }
    }
}

/// A window screen root in a [`WindowFrame`], centred by anchoring: absolute with auto
/// margins, which share the viewport's free space (Taffy places an absolute child without
/// insets by its alignment in the viewport's grid, auto margins included; with insets it would
/// ignore them), instead of a translation by its own size. A theme may still size or move it.
pub fn framed_window(frame: WindowFrame, node: Node) -> Node {
    Node {
        position_type: PositionType::Absolute,
        margin: UiRect::all(Val::Auto),
        width: frame.width,
        height: frame.height,
        min_width: frame.min_width,
        min_height: frame.min_height,
        max_width: frame.max_width,
        max_height: frame.max_height,
        ..node
    }
}

/// A yes/no question modal inside a window: a hidden overlay with the question's text and two
/// answer buttons (yes, then the cancelling one). The screen sets the text every frame; an
/// empty text hides it. Used by the save/load screen and the pause menu.
#[derive(Debug)]
pub struct Question {
    dim: Entity,
    pub overlay: Entity,
    pub text: Entity,
    /// Yes, then the cancelling answer.
    pub buttons: [Entity; 2],
    shown: String,
}

impl Question {
    /// Spawns the hidden question under `root`. `names`: the overlay, its text and the row of
    /// answers; `answers`: each answer's part name, label and marker component.
    pub fn spawn<B: Bundle>(
        commands: &mut Commands,
        root: Entity,
        names: [&'static str; 3],
        answers: [(&'static str, String, B); 2],
        colors: &ScreenColors,
    ) -> Self {
        // Over the whole screen and under the question: what is behind is dim and takes no click.
        let dim = commands
            .spawn((
                part("sf-question-dim"),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    display: Display::None,
                    ..Node::default()
                },
                BackgroundColor(colors.scrim),
                ZIndex(9),
                ChildOf(root),
            ))
            .id();
        let overlay = commands
            .spawn((
                part_as(names[0], &format!("{} {}", role::WINDOW, role::QUESTION)),
                centred_window(Node {
                    padding: UiRect::all(text_px(crate::kit::GAP[2])),
                    row_gap: text_px(crate::kit::GAP[2]),
                    flex_direction: FlexDirection::Column,
                    display: Display::None,
                    ..Node::default()
                }),
                BackgroundColor(colors.panel),
                ZIndex(10),
                ChildOf(root),
            ))
            .id();
        let text = commands
            .spawn((label(names[1], "", colors), ChildOf(overlay)))
            .id();
        let choices = commands
            .spawn((
                part(names[2]),
                Node {
                    column_gap: Val::Px(8.0),
                    ..Node::default()
                },
                ChildOf(overlay),
            ))
            .id();
        let buttons = answers.map(|(name, text, kind)| {
            commands
                .spawn((framed_button(name, text, colors), kind, ChildOf(choices)))
                .id()
        });
        Self {
            dim,
            overlay,
            text,
            buttons,
            shown: String::new(),
        }
    }

    /// Shows `question` (empty: hidden). Writes only when it changes.
    pub fn set(
        &mut self,
        commands: &mut Commands,
        nodes: &mut Query<&mut Node>,
        question: String,
        colors: &ScreenColors,
    ) {
        if self.shown == question {
            return;
        }
        for part in [self.dim, self.overlay] {
            if let Ok(mut node) = nodes.get_mut(part) {
                show(&mut node, !question.is_empty());
            }
        }
        commands
            .entity(self.text)
            .insert((Text::new(question.clone()), TextColor(colors.text)));
        self.shown = question;
    }
}

/// Disabled state: `InteractionDisabled` (headless widgets ignore it) and the `disabled` class.
pub fn set_disabled(commands: &mut Commands, entity: Entity, disabled: bool) {
    if disabled {
        commands.entity(entity).insert(InteractionDisabled);
    } else {
        commands.entity(entity).remove::<InteractionDisabled>();
    }
}

/// Shows or hides a node (`display: none` keeps its entity and children). Writes (and so
/// triggers change detection and relayout) only when the value changes.
pub fn show(node: &mut Mut<Node>, visible: bool) {
    let display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
}

/// Sets `node`'s position (`left`, `top`) and size (`width`, `height`) fields that are `Some`,
/// writing only what changes.
pub fn place(
    node: &mut Mut<Node>,
    left: Option<Val>,
    top: Option<Val>,
    width: Option<Val>,
    height: Option<Val>,
) {
    if left.is_some_and(|v| node.left != v)
        || top.is_some_and(|v| node.top != v)
        || width.is_some_and(|v| node.width != v)
        || height.is_some_and(|v| node.height != v)
    {
        let node = &mut **node;
        node.left = left.unwrap_or(node.left);
        node.top = top.unwrap_or(node.top);
        node.width = width.unwrap_or(node.width);
        node.height = height.unwrap_or(node.height);
    }
}

/// A value bar (health, magicka, fatigue, encumbrance): a track with a fill child whose width
/// is `current / max`. Classes: `sf-bar`, the bar's part name, its `kind`, `low` under a
/// quarter, `over` above the maximum (encumbrance).
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Node)]
pub struct StatBar {
    pub current: f32,
    pub max: f32,
    /// An extra class naming the value (`health`); may be empty.
    pub kind: String,
}

impl StatBar {
    /// Filled fraction, clamped to 0..=1 (0 when `max` is not positive).
    pub fn fraction(&self) -> f32 {
        if self.max > 0.0 {
            (self.current / self.max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// The fill node of a [`StatBar`] (its first child).
#[derive(Component, Clone, Copy, Debug)]
pub struct StatBarFill;

/// Spawns a bar under `parent`; returns the bar entity.
pub fn spawn_bar(
    commands: &mut Commands,
    parent: Entity,
    name: &'static str,
    bar: StatBar,
    colors: &ScreenColors,
) -> Entity {
    spawn_bar_in(commands, parent, name, bar, colors.bar_fill, colors)
}

/// [`spawn_bar`] with another fill than the default.
pub fn spawn_bar_in(
    commands: &mut Commands,
    parent: Entity,
    name: &'static str,
    bar: StatBar,
    fill: Color,
    colors: &ScreenColors,
) -> Entity {
    commands
        .spawn((
            part(name),
            bar,
            Node {
                width: Val::Px(160.0),
                height: Val::Px(10.0),
                ..Node::default()
            },
            BackgroundColor(colors.bar_track),
            ChildOf(parent),
            children![(
                part("sf-bar-fill"),
                StatBarFill,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..Node::default()
                },
                BackgroundColor(fill),
            )],
        ))
        .id()
}

/// A column that may be smaller than what is in it.
pub(crate) fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), min_height: Val::Px(0.0), ..Node::default() }
}

/// A line of controls.
pub(crate) fn line() -> Node {
    Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..Node::default() }
}

/// The node of a framed area that takes what is left and scrolls (with a `ScrollArea`).
pub(crate) fn scroll_box() -> Node {
    Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), overflow: Overflow::scroll_y(), padding: UiRect::all(Val::Px(8.0)), ..column(4.0) }
}

/// A one-line text field, Bevy's own; the framework's router leaves the typing keys to it (`sf_ui_bevy` "Typing").
pub(crate) fn text_field(commands: &mut Commands, parent: Entity, name: &'static str, most: usize, colors: &ScreenColors) -> Entity {
    let mut text = EditableText::new("");
    text.max_characters = Some(most);
    commands
        .spawn((
            part_as(name, role::BOX),
            Node { flex_grow: 1.0, padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), ..Node::default() },
            BorderColor::all(colors.muted),
            TextInput,
            text,
            colors.font(1.0),
            TextColor(colors.text),
            UiFocusable,
            ChildOf(parent),
        ))
        .id()
}

/// The slider thumb's width (px); it travels the track less its width, so it never overhangs.
const THUMB_WIDTH: f32 = 10.0; // tunables: const (UI layout width, px)

/// A bar that is a [`Slider`]: the [`StatBar`] track (its fill shows the value), a travel node inset by the thumb's width,
/// and the [`SliderThumb`] in it (slider.rs: the widget measures the thumb and reduces the travel by it). `names`: the
/// bar's part and the thumb's. Returns the slider and the thumb.
pub(crate) fn spawn_slider(
    commands: &mut Commands,
    parent: Entity,
    names: [&'static str; 2],
    bar: StatBar,
    (range, step, value): (SliderRange, SliderStep, SliderValue),
    colors: &ScreenColors,
) -> (Entity, Entity) {
    let slider = spawn_bar(commands, parent, names[0], bar, colors);
    commands.entity(slider).insert((
        // Click the track to jump there (the settings-slider norm), then drag on.
        Slider { track_click: TrackClick::Snap, orientation: SliderOrientation::Horizontal },
        range,
        step,
        value,
    ));
    let across = |left: Val, right: Val| Node { position_type: PositionType::Absolute, left, right, ..Node::default() };
    let travel = Node { top: Val::Px(0.0), bottom: Val::Px(0.0), ..across(Val::Px(0.0), Val::Px(THUMB_WIDTH)) };
    let travel = commands.spawn((travel, ChildOf(slider))).id();
    let thumb = Node { top: Val::Px(-4.0), width: Val::Px(THUMB_WIDTH), height: Val::Px(18.0), ..across(thumb_left(range, value), Val::Auto) };
    let thumb = commands.spawn((part(names[1]), SliderThumb, thumb, BackgroundColor(colors.text), ChildOf(travel))).id();
    (slider, thumb)
}

/// The thumb's offset in its travel node.
pub(crate) fn thumb_left(range: SliderRange, value: SliderValue) -> Val {
    Val::Percent(range.thumb_position(value.0).clamp(0.0, 1.0) * 100.0)
}

/// Bars → fill widths and state classes, on change only.
pub(crate) fn sync_bars(
    mut commands: Commands,
    bars: Query<(Entity, &StatBar, &UiPart, &Children), Changed<StatBar>>,
    mut fills: Query<&mut Node, With<StatBarFill>>,
) {
    for (entity, bar, part, children) in &bars {
        for child in children {
            if let Ok(mut node) = fills.get_mut(*child) {
                let width = Val::Percent(bar.fraction() * 100.0);
                if node.width != width {
                    node.width = width;
                }
            }
        }
        let ratio = if bar.max > 0.0 {
            bar.current / bar.max
        } else {
            0.0
        };
        commands.entity(entity).insert(classes(
            &format!("sf-bar {} {}", part.0, bar.kind),
            &[("low", ratio < 0.25), ("over", ratio > 1.0)],
        ));
    }
}

/// The fallback focus ring: an outline on the focused part while focus is visible (pad or key
/// navigation, never after the mouse: `InputFocusVisible`). Themes restyle `:focus-visible`;
/// [`ScreenColors::theme_shows_focus`] turns the outline off for a theme that does.
pub(crate) fn focus_ring(
    mut commands: Commands,
    focus: Res<InputFocus>,
    visible: Option<Res<InputFocusVisible>>,
    colors: Res<ScreenColors>,
    parts: Query<(), With<UiPart>>,
    mut ringed: Local<Option<Entity>>,
) {
    let shown = colors.focus_ring.is_some() && !colors.theme_shows_focus && visible.is_some_and(|v| v.0);
    let now = focus
        .get()
        .filter(|e| shown && parts.contains(*e));
    if now == *ringed {
        return;
    }
    if let Some(old) = ringed.take()
        && let Ok(mut e) = commands.get_entity(old)
    {
        e.try_remove::<Outline>();
    }
    if let Some(new) = now
        && let Some(ring) = colors.focus_ring
    {
        commands
            .entity(new)
            .insert(Outline::new(Val::Px(2.0), Val::Px(1.0), ring));
    }
    *ringed = now;
}

/// Keeps the focused part in view: a newly focused part that is laid out gets Bevy's
/// `ScrollIntoView`, which its nearest `ScrollArea` ancestor answers (the minimal scroll).
pub(crate) fn scroll_to_focus(
    mut commands: Commands,
    focus: Res<InputFocus>,
    nodes: Query<&ComputedNode, With<UiPart>>,
    mut done: Local<Option<Entity>>,
) {
    let Some(focused) = focus.get() else {
        *done = None;
        return;
    };
    if *done == Some(focused) {
        return;
    }
    // Not one of ours, or not laid out yet (retried next frame).
    let Ok(node) = nodes.get(focused) else {
        return;
    };
    if node.size().y > 0.0 {
        commands.trigger(ScrollIntoView { entity: focused });
        *done = Some(focused);
    }
}
