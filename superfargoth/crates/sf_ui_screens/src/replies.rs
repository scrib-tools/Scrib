//! The quick-reply panel on the HUD (quick-replies.md "Presentation", DQ-39d): under the bark
//! subtitle (the toast column, `sf_ui_bevy::notify`), bottom-centre, one row per option
//! (`<key> <label>`) and one shrinking bar over the offer's window. A picked row stays
//! highlighted, an ignored panel fades, then it closes: the view-model
//! ([`sf_rpg_ui::ReplyPanel`]) decides, this widget only draws it. The panel never takes the
//! cursor, the camera or the clock.
//!
//! The game's reply host writes [`ReplyPanelView`] (a new panel per offer, the host's tick, the
//! keymap context of the reply actions) and forwards each offer's end to
//! [`ReplyPanel::resolved`]; the widget advances the confirmation and fade in local time and
//! drops the panel once closed. A row's key is the glyph of its action for the last-used
//! device and pad family, so a pad pick-up relabels it the same frame (as the HUD prompt);
//! the row's own `key` is the fallback when the keymap has no glyph.

use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_text::TextColor;
use bevy_time::Time;
use bevy_ui::prelude::*;
use sf_rpg::rules::DialogueTick;
use sf_rpg_ui::ReplyPanel;
use sf_ui::ActionRef;
use sf_ui_bevy::{GamepadFamily, InputMode, UiKeymap, UnderToasts};

use crate::hud::HudScreen;
use crate::kit::{GAP, reading_width};
use crate::widgets::{ScreenColors, classes, label_in, part, show, text_px};

/// The quick-reply panel's view-model, written by the game's reply host.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ReplyPanelView {
    /// The local player's panel; `None` hides it. The widget clears it once closed.
    pub panel: Option<ReplyPanel>,
    /// The host's tick (the bar's clock).
    pub now: DialogueTick,
    /// The keymap context of the rows' actions (`ReplyRow::action`).
    pub context: String,
}

/// The panel's parts, on its node (a child of the HUD root).
#[derive(Component, Debug)]
pub struct ReplyPanelParts {
    /// The ground behind the rows and the bar: the world behind may be as light as the words.
    plate: Entity,
    rows: Entity,
    track: Entity,
    fill: Entity,
    shown: Option<Shown>,
}

impl ReplyPanelParts {
    /// The rows' column (one child per option: glyph, then label).
    pub fn rows(&self) -> Entity {
        self.rows
    }

    /// The bar's track (its child is the fill).
    pub fn track(&self) -> Entity {
        self.track
    }

    pub fn fill(&self) -> Entity {
        self.fill
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ShownRow {
    glyph: String,
    label: String,
    picked: bool,
    too_far: bool,
}

/// What the panel last drew: nodes are touched only when it changes.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    rows: Vec<ShownRow>,
    /// The bar's fill in thousandths; `None` hides the bar.
    bar: Option<u16>,
    /// Opacity in hundredths.
    alpha: u8,
}

/// One panel node under each new HUD root, hidden until an offer.
pub(crate) fn spawn_reply_panel(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<HudScreen>>) {
    for root in &roots {
        let panel = commands
            .spawn((
                part("sf-hud-replies"),
                sf_ui_bevy::HudPart::new("hud.replies"),
                UnderToasts,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    // Under the subtitle column, which rises above it (`UnderToasts`).
                    bottom: Val::Percent(4.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    display: Display::None,
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let node = Node { flex_direction: FlexDirection::Column, padding: UiRect::all(text_px(GAP[1])), row_gap: text_px(GAP[1]), ..reading_width() };
        let plate = commands.spawn((part("sf-hud-replies-plate"), node, BackgroundColor(colors.scrim), ChildOf(panel))).id();
        let node = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[0]), ..Node::default() };
        let rows = commands.spawn((part("sf-hud-replies-rows"), node, ChildOf(plate))).id();
        // As wide as the plate, so the time left is seen without looking for it.
        let node = Node { height: Val::Px(3.0), ..Node::default() };
        let track = commands.spawn((part("sf-hud-replies-bar"), node, BackgroundColor(colors.bar_track), ChildOf(plate))).id();
        let fill = commands
            .spawn((
                part("sf-hud-replies-bar-fill"),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..Node::default()
                },
                BackgroundColor(colors.text),
                ChildOf(track),
            ))
            .id();
        commands.entity(panel).insert(ReplyPanelParts { plate, rows, track, fill, shown: None });
    }
}

/// Run condition: a panel is there, or still drawn.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn shows(view: Option<Res<ReplyPanelView>>, panels: Query<&ReplyPanelParts>) -> bool {
    view.is_some_and(|v| v.panel.is_some()) || panels.iter().any(|p| p.shown.is_some())
}

/// Advances the confirmation or the fade; a closed panel leaves the view.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn tick_reply_panel(view: Option<ResMut<ReplyPanelView>>, time: Res<Time>) {
    let Some(mut view) = view else { return };
    let Some(panel) = view.panel.as_ref() else { return };
    let mut next = panel.clone();
    next.update(time.delta_secs());
    if next.is_closed() {
        view.panel = None;
    } else if &next != panel {
        view.panel = Some(next);
    }
}

/// [`ReplyPanelView`] → the panel's nodes, only when what it shows changed.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
pub(crate) fn sync_reply_panel(
    mut commands: Commands,
    view: Option<Res<ReplyPanelView>>,
    keymap: Option<Res<UiKeymap>>,
    mode: Option<Res<InputMode>>,
    family: Option<Res<GamepadFamily>>,
    colors: Res<ScreenColors>,
    mut panels: Query<(Entity, &mut ReplyPanelParts)>,
    mut nodes: Query<&mut Node>,
    mut fills: Query<&mut BackgroundColor>,
    children: Query<&Children>,
    mut texts: Query<&mut TextColor>,
) {
    let want = view.as_deref().and_then(|v| shown(v, keymap.as_deref(), mode.as_deref(), family.as_deref()));
    for (entity, mut parts) in &mut panels {
        if parts.shown == want {
            continue;
        }
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, want.is_some());
        }
        let Some(want) = want.clone() else {
            commands.entity(parts.rows).despawn_related::<Children>();
            parts.shown = None;
            continue;
        };
        let alpha = f32::from(want.alpha) / 100.0;
        if parts.shown.as_ref().is_none_or(|s| s.rows != want.rows) {
            commands.entity(parts.rows).despawn_related::<Children>();
            let look = RowLook {
                answered: want.rows.iter().any(|r| r.picked),
                keys: want.rows.iter().map(|r| r.glyph.chars().count()).max().unwrap_or(0),
            };
            for row in &want.rows {
                spawn_row(&mut commands, parts.rows, row, look, &colors);
            }
        } else if parts.shown.as_ref().is_some_and(|s| s.alpha != want.alpha) {
            // The rows stay while they fade: a sheet colours a new text, whatever it was given.
            for part in children.iter_descendants(parts.rows) {
                if let Ok(mut text) = texts.get_mut(part) {
                    text.0 = text.0.with_alpha(alpha);
                }
            }
        }
        if parts.shown.as_ref().is_none_or(|s| s.alpha != want.alpha) {
            if let Ok(mut plate) = fills.get_mut(parts.plate) {
                plate.0 = faded(colors.scrim, alpha);
            }
            if let Ok(mut track) = fills.get_mut(parts.track) {
                track.0 = faded(colors.bar_track, alpha);
            }
            if let Ok(mut fill) = fills.get_mut(parts.fill) {
                fill.0 = faded(colors.text, alpha);
            }
        }
        if let Ok(mut track) = nodes.get_mut(parts.track) {
            show(&mut track, want.bar.is_some());
        }
        if let (Some(bar), Ok(mut fill)) = (want.bar, nodes.get_mut(parts.fill)) {
            fill.width = Val::Percent(f32::from(bar) / 10.0);
        }
        parts.shown = Some(want);
    }
}

/// What the view asks the panel to show.
fn shown(view: &ReplyPanelView, keymap: Option<&UiKeymap>, mode: Option<&InputMode>, family: Option<&GamepadFamily>) -> Option<Shown> {
    let panel = view.panel.as_ref().filter(|p| !p.is_closed())?;
    let glyph = |action: &str, fallback: &str| {
        let device = mode.map(|m| m.0).unwrap_or_default();
        let family = family.map(|f| f.0).unwrap_or_default();
        keymap
            .and_then(|k| k.0.glyph(&ActionRef::new(view.context.as_str(), action), device, family))
            .map_or_else(|| fallback.to_owned(), |g| g.label)
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0-1 first")]
    let thousandths = |f: f32| (f.clamp(0.0, 1.0) * 1000.0).round() as u16;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0-1 first")]
    let alpha = (panel.alpha().clamp(0.0, 1.0) * 100.0).round() as u8;
    Some(Shown {
        rows: panel
            .rows()
            .iter()
            .map(|r| ShownRow { glyph: glyph(r.action, &r.key), label: r.label.clone(), picked: r.picked, too_far: r.too_far })
            .collect(),
        bar: panel.bar(view.now).map(thousandths),
        alpha,
    })
}

/// `color`, `alpha` times as solid as it is.
fn faded(color: Color, alpha: f32) -> Color {
    color.with_alpha(color.alpha() * alpha)
}

/// The width a letter of a key's name gets, so that the answers stand under each other whatever their keys are called.
const KEY_LETTER: f32 = 13.0; // tunables: const (layout, no letter of a key's name is wider)
/// The width a key and its answer share, so that the plate stays within a reading width.
const ROW_WORDS: f32 = 590.0; // tunables: const (layout)

/// What all rows of a panel share.
#[derive(Clone, Copy)]
struct RowLook {
    /// One was chosen: the others step back.
    answered: bool,
    /// The letters of the longest key name.
    keys: usize,
}

/// One row: `<glyph> <label>`, classed `picked` (and highlighted) once chosen, `passed` (and muted) when another was, `disabled` (and muted) while too far away.
fn spawn_row(commands: &mut Commands, rows: Entity, shown: &ShownRow, look: RowLook, colors: &ScreenColors) {
    let ShownRow { glyph, label: text, picked, too_far } = shown;
    let passed = look.answered && !*picked;
    let row = commands
        .spawn((
            Name::new("sf-hud-replies-row"),
            sf_ui_bevy::UiPart("sf-hud-replies-row"),
            classes("sf-hud-replies-row", &[("picked", *picked), ("passed", passed), ("disabled", *too_far)]),
            Node {
                column_gap: text_px(GAP[1] * 2.0),
                padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])),
                ..Node::default()
            },
            BackgroundColor(if *picked { colors.highlight } else { Color::NONE }),
            ChildOf(rows),
        ))
        .id();
    let color = if *too_far || passed { colors.muted } else { colors.text };
    #[expect(clippy::cast_precision_loss, reason = "a few letters")]
    let keys = look.keys as f32 * KEY_LETTER;
    // The words wrap at a width of their own: shrunk to the plate's, they broke again by a part of a pixel and stood out of it.
    let words = Node { flex_shrink: 0.0, max_width: text_px((ROW_WORDS - keys).max(ROW_WORDS / 2.0)), ..Node::default() };
    let keys = Node { flex_shrink: 0.0, min_width: text_px(keys), ..Node::default() };
    commands.spawn((label_in("sf-glyph", glyph, color, colors), ChildOf(row))).insert(keys);
    // Broken between words only: a text that may break anywhere is measured one letter wide here.
    commands.spawn((label_in("sf-hud-replies-label", text, color, colors), ChildOf(row))).insert(words);
}
