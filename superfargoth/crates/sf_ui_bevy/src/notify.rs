//! Message boxes and toasts on screen (ui-text.md "Notifications").
//!
//! - [`MessageBoxes`] wraps `sf_ui::MessageBoxQueue`. The front box is drawn
//!   as a modal: a full-screen backdrop that is the root of the
//!   [`MessageBoxConfig::screen`] screen, pushed on the Modal layer while a
//!   box is up (when the registry has that screen), so input routes to it
//!   and focus stays on its buttons. A button's `Activate` (click, Enter,
//!   gamepad confirm) or Back (its cancel button) answers it as a
//!   [`MessageBoxAnswer`] message.
//! - [`Toasts`] wraps `sf_ui::ToastQueue`, ticked on real time (it keeps
//!   counting while the game is paused) and drawn in one `#sf-toasts`
//!   column on the Notification layer, oldest first; opacity follows the
//!   fades (none with the reduce-motion setting). In play the column stands
//!   at the upper left; over a full screen, whose title is there, at the
//!   lower middle ([`ScreenOverPlay`]).
//! - [`Subtitles`] are what people say, with a queue, a column (`#sf-subtitles`,
//!   lower middle) and a HUD part of their own. None shows over a full screen.
//!
//! Parts carry `Name`s and [`UiPart`]s for theme sheets; text uses the
//! [`RichTextTheme`] body face at the player's text scale.

use bevy_picking::Pickable;
use bevy_color::{Alpha, Color};
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use bevy_text::{TextColor, TextLayout, TextSpan};
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui::LayoutConfig;
use bevy_ui_widgets::{Activate, Button};
use sf_ui::{
    MessageBox, MessageBoxChoice, MessageBoxId, MessageBoxQueue, RunStyle, ScreenId, Toast, ToastConfig,
    ToastId, ToastQueue,
};

use crate::hud_layout::{HudPart, HudShaped};
use crate::nav::{UiDefaultFocus, UiFocusable};
use crate::reader::UiPart;
use crate::router::{UiActionEvent, UiHandlesBack, UiScreenRoot, UiStyleRoot};
use crate::text_measure::RichTextTheme;
use crate::{ScreenStackRes, UiAction, UiRegistryRes, UiSettings};

/// Queued message boxes; the front one is on screen.
#[derive(Resource, Debug, Default)]
pub struct MessageBoxes(pub MessageBoxQueue);

impl MessageBoxes {
    /// Queues a box (buttons already localized; empty gets the OK label).
    pub fn show(
        &mut self,
        text: impl Into<String>,
        buttons: Vec<String>,
        config: &MessageBoxConfig,
    ) -> MessageBoxId {
        self.0.show(text, buttons, &config.ok_label)
    }

    /// Drops every box unanswered; the drawn one goes with the next draw and
    /// its screen closes.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// How message boxes open.
#[derive(Resource, Clone, Debug)]
pub struct MessageBoxConfig {
    /// The Modal-layer `ui.screen` a box opens as (its input context gets
    /// the box's actions). Without that record the box still draws but input
    /// is not routed to it.
    pub screen: ScreenId,
    /// Label of the single button of a box asked without buttons.
    pub ok_label: String,
}

impl Default for MessageBoxConfig {
    fn default() -> Self {
        Self {
            // content: code (the default screen of the engine's own message boxes; `MessageBoxConfig::screen` takes another)
            screen: ScreenId::from("sf.message_box"),
            ok_label: "OK".into(),
        }
    }
}

/// A message box was answered.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageBoxAnswer(pub MessageBoxChoice);

/// The drawn box (backdrop root), with the box it shows.
#[derive(Component, Clone, Copy, Debug)]
pub struct MessageBoxView(pub MessageBoxId);

/// A message box button.
#[derive(Component, Clone, Copy, Debug)]
pub struct MessageBoxButton {
    pub id: MessageBoxId,
    pub index: usize,
}

/// Colours of the notification widgets (CSS styles the rest).
#[derive(Resource, Clone, Debug)]
pub struct NotifyColors {
    pub text: Color,
    pub toast_background: Color,
    pub backdrop: Color,
}

impl Default for NotifyColors {
    fn default() -> Self {
        Self {
            text: Color::srgb(0.95, 0.92, 0.85),
            toast_background: Color::srgba(0.05, 0.04, 0.03, 0.8),
            backdrop: Color::srgba(0.0, 0.0, 0.0, 0.45),
        }
    }
}

/// Draw order of the notification widgets above other UI roots.
pub const MESSAGE_BOX_Z: i32 = 1 << 20;
pub const TOAST_Z: i32 = (1 << 20) + 1;

fn part(name: &'static str) -> (Name, UiPart) {
    (Name::new(name), UiPart(name))
}

/// At its own size: the player's text size comes on top (`text_size.rs`).
fn text_font(theme: &RichTextTheme) -> bevy_text::TextFont {
    theme.text_font(&RunStyle::default(), 1.0)
}

/// Draws the front message box when it changes and keeps its screen open.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_message_box(
    mut commands: Commands,
    boxes: Res<MessageBoxes>,
    config: Res<MessageBoxConfig>,
    theme: Res<RichTextTheme>,
    colors: Res<NotifyColors>,
    registry: Option<Res<UiRegistryRes>>,
    mut stack: Option<ResMut<ScreenStackRes>>,
    views: Query<(Entity, &MessageBoxView)>,
    mut seen: Local<Option<u64>>,
) {
    if *seen == Some(boxes.0.version()) {
        return;
    }
    *seen = Some(boxes.0.version());
    let current = boxes.0.current();
    for (entity, view) in &views {
        if current.is_none_or(|b| b.id != view.0) {
            commands.entity(entity).despawn();
        }
    }
    let screen = config.screen.as_str();
    if let Some(stack) = stack.as_mut() {
        let open = stack.0.is_open(screen);
        match (current.is_some(), open, registry.as_ref()) {
            (true, false, Some(registry)) if registry.0.screen(screen).is_some() => {
                let _ = stack.0.push(&registry.0, screen);
            }
            (false, true, _) => {
                stack.0.close(screen);
            }
            _ => {}
        }
    }
    let Some(shown) = current else {
        return;
    };
    if views.iter().any(|(_, v)| v.0 == shown.id) {
        return;
    }
    let font = text_font(&theme);
    spawn_message_box(&mut commands, shown, &config, &colors, &font);
}

/// Backdrop (the screen root), panel, text and one button per label.
fn spawn_message_box(
    commands: &mut Commands,
    shown: &MessageBox,
    config: &MessageBoxConfig,
    colors: &NotifyColors,
    font: &bevy_text::TextFont,
) {
    let root = commands
        .spawn((
            part("sf-message-box"),
            MessageBoxView(shown.id),
            UiScreenRoot(config.screen.clone()),
            UiHandlesBack,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Node::default()
            },
            BackgroundColor(colors.backdrop),
            GlobalZIndex(MESSAGE_BOX_Z),
        ))
        .id();
    let panel = commands
        .spawn((
            part("sf-message-box-panel"),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(16.0),
                padding: UiRect::all(Val::Px(24.0)),
                max_width: Val::Rem(560.0 / bevy_text::DEFAULT_REM_SIZE_PX),
                ..Node::default()
            },
            BackgroundColor(colors.toast_background),
            ChildOf(root),
        ))
        .id();
    commands.spawn((
        part("sf-message-box-text"),
        Text::new(shown.text.clone()),
        font.clone(),
        TextColor(colors.text),
        TextLayout::justify(bevy_text::Justify::Center),
        ChildOf(panel),
    ));
    // Two answers side by side; more of them under each other, all as wide as the widest.
    let few = shown.buttons.len() <= 2;
    let row = commands
        .spawn((
            part("sf-message-box-buttons"),
            Node {
                flex_direction: if few { FlexDirection::Row } else { FlexDirection::Column },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Stretch,
                max_width: Val::Percent(100.0),
                column_gap: Val::Px(12.0),
                row_gap: Val::Px(8.0),
                ..Node::default()
            },
            ChildOf(panel),
        ))
        .id();
    for (index, label) in shown.buttons.iter().enumerate() {
        let mut button = commands.spawn((
            part("sf-message-box-button"),
            Node {
                padding: UiRect::axes(Val::Px(24.0), Val::Px(6.0)),
                // As high as a row of the shared parts, and more with a larger text.
                min_height: Val::Rem(40.0 / bevy_text::DEFAULT_REM_SIZE_PX),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Node::default()
            },
            Button,
            UiFocusable,
            MessageBoxButton {
                id: shown.id,
                index,
            },
            ChildOf(row),
            children![(
                Text::new(label.clone()),
                font.clone(),
                TextColor(colors.text)
            )],
        ));
        if index == 0 {
            button.insert(UiDefaultFocus);
        }
    }
}

/// A message box button was activated: answer the box.
pub(crate) fn on_message_box_button(
    activate: On<Activate>,
    buttons: Query<&MessageBoxButton>,
    mut boxes: ResMut<MessageBoxes>,
    mut out: MessageWriter<MessageBoxAnswer>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if boxes.0.current().is_some_and(|b| b.id == button.id)
        && let Some(choice) = boxes.0.choose(button.index)
    {
        out.write(MessageBoxAnswer(choice));
    }
}

/// Back on the message box screen picks its cancel button.
pub(crate) fn message_box_back(
    mut actions: MessageReader<UiActionEvent>,
    config: Res<MessageBoxConfig>,
    mut boxes: ResMut<MessageBoxes>,
    mut out: MessageWriter<MessageBoxAnswer>,
) {
    for event in actions.read() {
        if event.action == UiAction::Back
            && event.screen == config.screen
            && let Some(choice) = boxes.0.cancel()
        {
            out.write(MessageBoxAnswer(choice));
        }
    }
}

/// Timed notifications. Push with [`Toasts::push`]; tune with
/// [`Toasts::config`] (the reduce-motion setting drops fades on top).
#[derive(Resource, Debug, Default)]
pub struct Toasts {
    queue: ToastQueue,
    config: ToastConfig,
}

impl Toasts {
    pub fn new(config: ToastConfig) -> Self {
        Self {
            queue: ToastQueue::new(config),
            config,
        }
    }

    pub fn push(&mut self, text: impl Into<String>) -> ToastId {
        self.queue.push(text)
    }

    pub fn dismiss(&mut self, id: ToastId) {
        self.queue.dismiss(id);
    }

    pub fn queue(&self) -> &ToastQueue {
        &self.queue
    }

    pub fn config(&self) -> &ToastConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: ToastConfig) {
        self.config = config;
    }
}

/// What people say, as text. Push with [`Subtitles::push`]; a line that waited too long is dropped, and one said again is
/// not counted, only shown longer.
#[derive(Resource, Debug)]
pub struct Subtitles(Toasts);

impl Default for Subtitles {
    fn default() -> Self {
        // Two people at once are as many as one can read; a third line takes the place of the oldest.
        Self(Toasts::new(ToastConfig { max_visible: 2, max_queued: 2, ..ToastConfig::default() }))
    }
}

impl Subtitles {
    pub fn push(&mut self, text: impl Into<String>) -> ToastId {
        self.0.push(text)
    }

    pub fn queue(&self) -> &ToastQueue {
        self.0.queue()
    }

    pub fn config(&self) -> &ToastConfig {
        self.0.config()
    }

    pub fn set_config(&mut self, config: ToastConfig) {
        self.0.set_config(config);
    }
}

/// Written by the game: a full screen lies over play. Notices then leave the upper left, where its title stands, and
/// nobody's subtitle is drawn over it. The HUD's own edit mode is no such screen: it shows the parts where play has them.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenOverPlay(pub bool);

/// Run condition of [`fade_lines`]: a line is drawn.
pub(crate) fn lines_drawn<L: Lines>(views: Query<(), With<L::View>>) -> bool {
    !views.is_empty()
}

/// The column of the notices.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ToastStack;

/// The column of the subtitles.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SubtitleStack;

/// One drawn notice.
#[derive(Component, Clone, Copy, Debug)]
pub struct ToastView(pub ToastId);

/// One drawn subtitle.
#[derive(Component, Clone, Copy, Debug)]
pub struct SubtitleView(pub ToastId);

/// On what fades with a line (its plate, its text): the colour its writer gave it, a theme sheet or [`NotifyColors`], and
/// the one drawn from it. A colour that is not the drawn one is a new one of the writer's.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct LineColor {
    own: Color,
    drawn: Option<Color>,
}

impl LineColor {
    /// The colour to draw where `now` stands, `None` when it is that already.
    fn fade(&mut self, now: Color, opacity: f32) -> Option<Color> {
        if self.drawn != Some(now) {
            self.own = now;
        }
        let drawn = self.own.with_alpha(self.own.alpha() * opacity);
        self.drawn = Some(drawn);
        (drawn != now).then_some(drawn)
    }
}

/// Timed lines with a column of their own: the notices and the subtitles.
pub(crate) trait Lines: Resource<Mutability = Mutable> {
    type Stack: Component + Default;
    type View: Component;
    const COLUMN: &'static str;
    const LINE: &'static str;
    const PART: &'static str;
    /// How wide a line may get, in percent of the screen's width: a share of the column's own would wrap a moved one.
    const WIDEST: f32;
    fn lines(&self) -> &Toasts;
    fn lines_mut(&mut self) -> &mut Toasts;
    fn view(id: ToastId) -> Self::View;
    fn id(view: &Self::View) -> ToastId;
    fn label(toast: &Toast) -> String;
    fn place(node: &mut Node, screen_over: bool);
}

impl Lines for Toasts {
    type Stack = ToastStack;
    type View = ToastView;
    const COLUMN: &'static str = "sf-toasts";
    const LINE: &'static str = "sf-toast";
    const PART: &'static str = "hud.toasts";
    // tunables: const (layout: two long ones at the largest text still fit under each other)
    const WIDEST: f32 = 60.0;
    fn lines(&self) -> &Toasts {
        self
    }
    fn lines_mut(&mut self) -> &mut Toasts {
        self
    }
    fn view(id: ToastId) -> ToastView {
        ToastView(id)
    }
    fn id(view: &ToastView) -> ToastId {
        view.0
    }
    fn label(toast: &Toast) -> String {
        toast.label()
    }
    fn place(node: &mut Node, screen_over: bool) {
        if screen_over {
            low(node);
        } else {
            (node.left, node.top, node.bottom) = (Val::Percent(HUD_EDGE_PERCENT), Val::Percent(HUD_EDGE_PERCENT), Val::Auto);
            node.width = Val::Auto;
            node.align_items = AlignItems::FlexStart;
        }
    }
}

impl Lines for Subtitles {
    type Stack = SubtitleStack;
    type View = SubtitleView;
    const COLUMN: &'static str = "sf-subtitles";
    const LINE: &'static str = "sf-subtitle";
    const PART: &'static str = "hud.subtitles";
    // tunables: const (layout: inside the screen's edges)
    const WIDEST: f32 = 88.0;
    fn lines(&self) -> &Toasts {
        &self.0
    }
    fn lines_mut(&mut self) -> &mut Toasts {
        &mut self.0
    }
    fn view(id: ToastId) -> SubtitleView {
        SubtitleView(id)
    }
    fn id(view: &SubtitleView) -> ToastId {
        view.0
    }
    fn label(toast: &Toast) -> String {
        toast.text.clone()
    }
    fn place(node: &mut Node, screen_over: bool) {
        low(node);
        node.display = if screen_over { Display::None } else { Display::Flex };
    }
}

/// The lower middle, over the line of keys of a screen.
fn low(node: &mut Node) {
    (node.left, node.top, node.bottom) = (Val::Auto, Val::Auto, Val::Percent(TOAST_BOTTOM_PERCENT));
    node.width = Val::Percent(100.0);
    node.align_items = AlignItems::Center;
}

/// Run condition of [`tick_lines`] and [`sync_lines`], asked before both: a line is up, one came or went, or the column
/// is not there yet.
pub(crate) fn lines_live<L: Lines>(lines: Res<L>, mut seen: Local<Option<u64>>) -> bool {
    let queue = &lines.lines().queue;
    let version = Some(queue.version());
    std::mem::replace(&mut *seen, version) != version || !queue.visible().is_empty()
}

/// Something under a column, or a column, that changed its place or its size.
type Moved = (
    Or<(With<UnderToasts>, With<ClearOfToasts>, With<ToastStack>, With<SubtitleStack>)>,
    Or<(
        Changed<ComputedNode>,
        Changed<UiGlobalTransform>,
        Changed<ComputedUiRenderTargetInfo>,
        Changed<HudShaped>,
    )>,
);

/// Run condition of [`lift_lines`]: the lines did something (which they do each frame one is up), or [`Moved`]. The column
/// also follows with no line up, since it comes down only then.
pub(crate) fn column_moved<L: Lines>(
    lines: Res<L>,
    over: Res<ScreenOverPlay>,
    moved: Query<(), Moved>,
    mut gone: RemovedComponents<UnderToasts>,
    mut away: RemovedComponents<ClearOfToasts>,
    mut unshaped: RemovedComponents<HudShaped>,
) -> bool {
    // All of them are read: no `||`.
    (gone.read().count() > 0) | (away.read().count() > 0) | (unshaped.read().count() > 0) | lines.is_changed() | over.is_changed() | !moved.is_empty()
}

/// Advances lines on real time.
pub(crate) fn tick_lines<L: Lines>(
    time: Res<Time<Real>>,
    settings: Option<Res<UiSettings>>,
    mut lines: ResMut<L>,
) {
    let reduce = settings.is_some_and(|s| s.reduce_motion);
    let lines = lines.lines_mut();
    lines.queue.config = if reduce { lines.config.without_fades() } else { lines.config };
    lines.queue.tick(time.delta_secs());
}

/// Moves the columns when a full screen opens over play and when the last one closes.
pub(crate) fn place_column<L: Lines>(over: Res<ScreenOverPlay>, mut stacks: Query<&mut Node, With<L::Stack>>) {
    for mut node in &mut stacks {
        L::place(&mut node, over.0);
    }
}

/// On a bottom-centre node: while it is shown, a column at the lower middle stands above it instead of over it
/// (a reply panel, a minigame's key line).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct UnderToasts;

/// On a node in the middle of the screen: while it is shown, a column at the lower middle that would reach into it stands
/// above it instead (the thing one looks at and its list of verbs). One that has room under it stays there.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ClearOfToasts;

/// How far from the screen's edges the HUD's parts at its corners stand, in percent: the edge of a full screen.
// tunables: const (layout, `ui-style.md` "The grid of a full screen")
pub const HUD_EDGE_PERCENT: f32 = 6.0;
/// The height of a column at the lower middle above the bottom of the screen with nothing under it.
// tunables: const (layout, with the column's node)
const TOAST_BOTTOM_PERCENT: f32 = 12.0;
/// The gap between a node under a column and the column.
// tunables: const (layout, the column's own row gap)
const TOAST_GAP: f32 = 6.0;

/// A shown node a column gives way to, and whether it does so only where they would meet.
type InTheWay = (&'static ComputedNode, &'static UiGlobalTransform, Option<&'static HudShaped>, Has<ClearOfToasts>);

/// Raises a column at the lower middle above the shown [`UnderToasts`] nodes, and above the [`ClearOfToasts`] ones it would
/// reach into, from last frame's layout. It comes down only once no line is up, so a line being read never drops, or when
/// it would leave the screen or lie on a [`ClearOfToasts`] node. A column the player moved stays there, and a node the player moved lifts nothing.
#[allow(clippy::type_complexity)]
pub(crate) fn lift_lines<L: Lines>(
    lines: Res<L>,
    others: Query<InTheWay, (Or<(With<UnderToasts>, With<ClearOfToasts>)>, Without<L::Stack>)>,
    mut stacks: Query<(&mut Node, &ComputedNode, &ComputedUiRenderTargetInfo, Option<&HudShaped>), With<L::Stack>>,
) {
    let moved = |shaped: Option<&HudShaped>| shaped.is_some_and(HudShaped::moved);
    for (mut node, column, target, shaped) in &mut stacks {
        let height = target.physical_size().as_vec2().y;
        let scale = target.scale_factor();
        // `Auto`: it hangs from the top.
        if height <= 0.0 || scale <= 0.0 || node.bottom == Val::Auto || moved(shaped) {
            continue;
        }
        // The lower and the upper edge of each, over the bottom of the screen.
        let shown = others.iter().filter(|(n, _, shaped, _)| n.size().x > 0.0 && n.size().y > 0.0 && !moved(*shaped)).map(|(n, at, _, clear)| {
            let half = n.size().y * at.matrix2.y_axis.length() / 2.0;
            let middle = height - at.translation.y;
            ((middle - half) / scale, (middle + half) / scale, clear)
        });
        let (mut clear, under): (Vec<_>, Vec<_>) = shown.partition(|(.., clear)| *clear);
        let base = height / scale * TOAST_BOTTOM_PERCENT / 100.0;
        let mut top = under.iter().map(|(_, top, _)| top + TOAST_GAP).fold(0.0_f32, f32::max);
        clear.sort_by(|a, b| a.0.total_cmp(&b.0));
        let lines_high = column.size().y / scale;
        for &(from, to, _) in &clear {
            let at = top.max(base);
            let over = to + TOAST_GAP;
            // Lines too high for the room above it cover it: a word off the screen is worse.
            if at < to && at + lines_high > from && over + lines_high <= height / scale {
                top = over;
            }
        }
        let lifted = match node.bottom {
            Val::Px(px) => px,
            _ => base,
        };
        let want = if top > base { Val::Px(top) } else { Val::Percent(TOAST_BOTTOM_PERCENT) };
        let lower = top.max(base) < lifted;
        let off = lifted + lines_high > height / scale;
        // The place it was raised to can lie on a list that opened, or a window that changed its size, since.
        let meets = clear.iter().any(|&(from, to, _)| lifted < to && lifted + lines_high > from);
        if node.bottom != want && (!lower || off || meets || lines.lines().queue.visible().is_empty()) {
            node.bottom = want;
        }
    }
}

/// Spawns, relabels and despawns the nodes of the lines.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_lines<L: Lines>(
    mut commands: Commands,
    lines: Res<L>,
    over: Res<ScreenOverPlay>,
    theme: Res<RichTextTheme>,
    colors: Res<NotifyColors>,
    stacks: Query<Entity, With<L::Stack>>,
    views: Query<(Entity, &L::View, &Children)>,
    mut texts: Query<&mut Text, Without<TextSpan>>,
    mut seen: Local<Option<u64>>,
) {
    let queue = &lines.lines().queue;
    if seen.replace(queue.version()) == Some(queue.version()) {
        return;
    }
    let column = stacks.iter().next().unwrap_or_else(|| {
        let mut node = Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..Node::default()
        };
        L::place(&mut node, over.0);
        commands
            .spawn((
                part(L::COLUMN),
                L::Stack::default(),
                // Under no screen's root: without this no sheet reaches it, and its text keeps the engine's own font.
                UiStyleRoot,
                HudPart::new(L::PART),
                node,
                GlobalZIndex(TOAST_Z),
                // Over every menu, and nothing to press: the menu under it gets the pointer.
                Pickable::IGNORE,
            ))
            .id()
    });
    for (entity, view, children) in &views {
        match queue.visible().iter().find(|t| t.id == L::id(view)) {
            None => commands.entity(entity).despawn(),
            Some(toast) => {
                let label = L::label(toast);
                for child in children {
                    if let Ok(mut text) = texts.get_mut(*child)
                        && text.0 != label
                    {
                        text.0.clone_from(&label);
                    }
                }
            }
        }
    }
    let font = text_font(&theme);
    for toast in queue.visible() {
        if views.iter().any(|(_, v, ..)| L::id(v) == toast.id) {
            continue;
        }
        commands.spawn((
            part(L::LINE),
            Pickable::IGNORE,
            L::view(toast.id),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                max_width: Val::Vw(L::WIDEST),
                ..Node::default()
            },
            BackgroundColor(colors.toast_background),
            LineColor::default(),
            ChildOf(column),
            children![(
                Text::new(L::label(toast)),
                font.clone(),
                TextColor(colors.text),
                LineColor::default(),
                // A word wider than the line breaks instead of leaving the plate.
                TextLayout::linebreak(bevy_text::LineBreak::WordOrCharacter),
                // Measured at its exact width and drawn at the rounded one, a long text can need a line more than it got
                // (docs/ledger/ui.md 2026-12-24).
                LayoutConfig { use_rounding: false },
                Pickable::IGNORE,
            )],
        ));
    }
}

/// `Last`, after the theme's sheet: draws the lines as clear as their age says, in the colours they were given.
#[allow(clippy::type_complexity)]
pub(crate) fn fade_lines<L: Lines>(
    lines: Res<L>,
    mut views: Query<(&L::View, &mut BackgroundColor, &mut LineColor, &Children)>,
    mut texts: Query<(&mut TextColor, &mut LineColor), Without<L::View>>,
) {
    let queue = &lines.lines().queue;
    for (view, mut plate, mut color, children) in &mut views {
        let Some(toast) = queue.visible().iter().find(|t| t.id == L::id(view)) else {
            continue;
        };
        let opacity = toast.opacity(&queue.config);
        if let Some(drawn) = color.fade(plate.0, opacity) {
            plate.0 = drawn;
        }
        for child in children {
            if let Ok((mut text, mut color)) = texts.get_mut(*child)
                && let Some(drawn) = color.fade(text.0, opacity)
            {
                text.0 = drawn;
            }
        }
    }
}
