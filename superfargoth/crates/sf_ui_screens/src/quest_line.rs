//! The followed quest on the HUD (quests.md "Tracked quest"): its name, and under it what it asks for now, top right
//! below the quiet marks.
//!
//! The game writes [`QuestLineView`] and counts a change up when the player should notice it; [`QuestLineSettings`] says
//! when the line shows ([`TrackedLine`]). The time since a change stands still while the HUD is hidden or the world is
//! paused, so a quest that moved on in a conversation is seen after it. A step longer than the settings' lines ends in an
//! ellipsis: cut on the lines the text system drew, whatever font a theme gives, and hidden for those few frames.
//!
//! Its own node under the HUD root, in the slot `hud.quest`: [`QuestLineStyle`] places it once, at spawn, and a sheet
//! (`.sf-hud-quest`, `.changed` while highlighted) or whoever fills the slot may move it after that.

use bevy_app::{App, Plugin, PostUpdate, Update};
use bevy_camera::visibility::Visibility;
use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_text::{ComputedTextBlock, Justify, TextColor, TextFont, TextLayout};
use bevy_time::Time;
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, UiSystems};
use sf_ui_bevy::HUD_EDGE_PERCENT;
use sf_rpg_ui::tracked_line::{FADE_S, FLASH_S, LINES, LineLook, TRACKED_LINE, TrackedLine};

use crate::ScreenSystems;
use crate::hud::{HudScreen, HudSlot};
use crate::widgets::{ScreenColors, classes, label, label_in, part, show, text_px};

/// The followed quest as the player reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestLine {
    pub quest: String,
    /// What it asks for now; may be empty.
    pub step: String,
}

/// What the line says, written by the game.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestLineView {
    /// `None`: no quest is followed.
    pub line: Option<QuestLine>,
    /// Counted up by a change the player should notice, not by a load or another language.
    pub changes: u32,
}

/// When and how long the line shows (the `quests.hud.*` tunables, bound by the game).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct QuestLineSettings {
    pub shown: TrackedLine,
    pub lines: u32,
    pub flash_s: f32,
    pub fade_s: f32,
}

impl Default for QuestLineSettings {
    fn default() -> Self {
        Self {
            shown: TrackedLine::from_choice(TRACKED_LINE.default_value()),
            lines: LINES.default_value(),
            flash_s: FLASH_S.default_value(),
            fade_s: FADE_S.default_value(),
        }
    }
}

/// Where the line stands before a theme or a layout moves it: `right` in percent of the screen's width, the rest in logical
/// pixels.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct QuestLineStyle {
    pub right: f32,
    /// Under the HUD's upper edge: below two quiet marks (`HudMarks`: a ready level, the readied spell).
    pub top: f32,
    pub width: f32,
    pub gap: f32,
}

impl Default for QuestLineStyle {
    fn default() -> Self {
        Self {
            right: HUD_EDGE_PERCENT,
            top: 64.0,
            width: 320.0, // tunables: const (UI layout width, px)
            gap: 2.0,
        }
    }
}

/// The line's parts, on its node.
#[derive(Component, Debug)]
pub struct QuestLineParts {
    quest: Entity,
    step: Entity,
    seen: u32,
    /// Seconds the line could be seen since the last change.
    since: Option<f32>,
    line: QuestLine,
    look: Option<LineLook>,
    cut: Cut,
}

impl QuestLineParts {
    /// The text of the quest's name.
    pub fn quest(&self) -> Entity {
        self.quest
    }

    /// The text of the step.
    pub fn step(&self) -> Entity {
        self.step
    }
}

/// How much of the step fits.
#[derive(Clone, Debug, Default, PartialEq)]
struct Cut {
    /// What it was made for; another one starts over from the whole text.
    made_for: Option<MadeFor>,
    /// Bytes of the step that stay before the ellipsis; `None`: all of it.
    kept: Option<usize>,
    done: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct MadeFor {
    lines: u32,
    width: f32,
    scale: f32,
    font: TextFont,
}

/// The followed quest's line; the game adds it beside [`crate::SfScreensPlugin`].
pub struct QuestLinePlugin;

impl Plugin for QuestLinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<QuestLineView>()
            .init_resource::<QuestLineSettings>()
            .init_resource::<QuestLineStyle>()
            .add_systems(
                Update,
                (
                    spawn.in_set(ScreenSystems::Spawn).run_if(any_match_filter::<Added<HudScreen>>),
                    sync.in_set(ScreenSystems::Sync).run_if(moves),
                ),
            )
            .add_systems(PostUpdate, clamp_step.after(UiSystems::PostLayout).run_if(shows));
    }
}

fn spawn(
    mut commands: Commands,
    view: Res<QuestLineView>,
    style: Res<QuestLineStyle>,
    colors: Res<ScreenColors>,
    roots: Query<Entity, Added<HudScreen>>,
) {
    for root in &roots {
        let node = Node {
            position_type: PositionType::Absolute,
            right: Val::Percent(style.right),
            top: Val::Percent(HUD_EDGE_PERCENT),
            margin: UiRect::top(Val::Px(style.top)),
            width: text_px(style.width),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(style.gap),
            display: Display::None,
            ..Node::default()
        };
        let line = commands.spawn((part("sf-hud-quest"), HudSlot("hud.quest"), sf_ui_bevy::HudPart::new("hud.quest"), node, Pickable::IGNORE, ChildOf(root))).id();
        let right = || (TextLayout { justify: Justify::End, ..TextLayout::default() }, Node { width: Val::Percent(100.0), ..Node::default() });
        let quest = commands.spawn((label_in("sf-hud-quest-name", "", colors.muted, &colors), right(), Pickable::IGNORE, ChildOf(line))).id();
        let step = commands.spawn((label("sf-hud-quest-step", "", &colors), right(), Pickable::IGNORE, ChildOf(line))).id();
        let parts = QuestLineParts { quest, step, seen: view.changes, since: None, line: QuestLine::default(), look: None, cut: Cut::default() };
        commands.entity(line).insert(parts);
    }
}

/// Run condition: the line has a text, or had one until this frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn shows(view: Res<QuestLineView>) -> bool {
    view.line.is_some() || view.is_changed()
}

/// Run condition: what the line says or how it looks may differ from the last frame. A change is lit and fades; after that
/// the line stands still.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn moves(view: Res<QuestLineView>, settings: Res<QuestLineSettings>, lines: Query<Ref<QuestLineParts>>) -> bool {
    let fading = |parts: &QuestLineParts| parts.since.is_some_and(|s| s < settings.flash_s + settings.fade_s);
    view.is_changed() || settings.is_changed() || lines.iter().any(|parts| parts.is_added() || fading(&parts))
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn sync(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<QuestLineView>,
    settings: Res<QuestLineSettings>,
    colors: Res<ScreenColors>,
    mut lines: Query<(Entity, &ChildOf, &mut QuestLineParts)>,
    roots: Query<&Visibility, With<HudScreen>>,
    mut nodes: Query<&mut Node>,
    mut texts: Query<(&mut Text, &mut TextColor)>,
) {
    for (entity, root, mut parts) in &mut lines {
        let parts = &mut *parts;
        if roots.get(root.parent()).is_ok_and(|v| *v != Visibility::Hidden) {
            parts.since = parts.since.map(|s| s + time.delta_secs());
        }
        if parts.seen != view.changes {
            parts.seen = view.changes;
            parts.since = Some(0.0);
        }
        let look = view.line.as_ref().and_then(|_| settings.shown.look(parts.since, settings.flash_s, settings.fade_s));
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, look.is_some());
        }
        if let Some(line) = view.line.as_ref().filter(|line| **line != parts.line) {
            parts.line = line.clone();
            parts.cut = Cut::default();
            if let Ok((mut text, _)) = texts.get_mut(parts.quest) {
                text.0.clone_from(&line.quest);
            }
            if let Ok((mut text, _)) = texts.get_mut(parts.step) {
                text.0.clone_from(&line.step);
            }
            if let Ok(mut node) = nodes.get_mut(parts.step) {
                show(&mut node, !line.step.is_empty());
            }
        }
        if let Some(look) = look.filter(|look| parts.look != Some(*look)) {
            let changed = |l: &LineLook| l.changed;
            if parts.look.as_ref().is_some_and(changed) != look.changed {
                commands.entity(entity).insert(classes("sf-hud-quest", &[("changed", look.changed)]));
                if let Ok((_, mut color)) = texts.get_mut(parts.step) {
                    color.0 = if look.changed { colors.new } else { colors.text };
                }
            }
            for text in [parts.quest, parts.step] {
                if let Ok((_, mut color)) = texts.get_mut(text) {
                    color.0.set_alpha(look.alpha);
                }
            }
        }
        // The colours stay as they were while the line is hidden.
        parts.look = look.or(parts.look);
    }
}

/// Cuts a shown step to its lines, a word at a time once the ellipsis itself goes over.
fn clamp_step(
    settings: Res<QuestLineSettings>,
    mut lines: Query<&mut QuestLineParts>,
    mut steps: Query<(&mut Text, &mut Visibility, &ComputedTextBlock, &ComputedNode, &TextFont)>,
) {
    for mut parts in &mut lines {
        let Ok((mut text, mut visibility, block, node, font)) = steps.get_mut(parts.step) else { continue };
        let width = node.content_box().size().x;
        if width <= 0.0 {
            continue; // not shown, or not laid out yet
        }
        let made_for = MadeFor { lines: settings.lines, width, scale: node.inverse_scale_factor(), font: font.clone() };
        if parts.cut.made_for.as_ref() != Some(&made_for) {
            // Cut before for something else: the whole text is laid out again first.
            let whole = parts.cut.kept.is_none();
            parts.cut = Cut { made_for: Some(made_for), kept: None, done: false };
            if !whole {
                text.0.clone_from(&parts.line.step);
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            }
        }
        if parts.cut.done || block.needs_rerender(false, false) {
            continue;
        }
        let end = block.buffer().lines().nth(settings.lines as usize - 1).map(|l| l.text_range().end);
        let over = block.buffer().len() > settings.lines as usize;
        let kept = parts.cut.kept.unwrap_or(parts.line.step.len());
        if let Some(end) = end.filter(|_| over && kept > 0) {
            let next = shorter(&parts.line.step[..kept], end);
            text.0 = format!("{}\u{2026}", &parts.line.step[..next]);
            parts.cut.kept = Some(next);
        } else {
            parts.cut.done = true;
        }
        visibility.set_if_neq(if parts.cut.done { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// How much of `kept` to try next: up to `end`, or without its last word when `end` takes nothing off. Always less.
fn shorter(kept: &str, end: usize) -> usize {
    let cut = kept.get(..end).filter(|cut| cut.len() < kept.len());
    let cut = cut.or_else(|| kept.trim_end().rsplit_once(char::is_whitespace).map(|(rest, _)| rest));
    // One long word: letter by letter.
    let cut = cut.unwrap_or_else(|| kept.char_indices().next_back().map_or("", |(at, _)| &kept[..at]));
    cut.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':')).len()
}
