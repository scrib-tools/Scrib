//! The HUD (ui.md "Screens": HUD shell with slots): value bars, a compass slot, the crosshair
//! and the "press to use" prompt the action layer reports (`sf_action::Prompt`).
//!
//! The game writes [`HudView`]; the HUD screen root ([`HudScreen`]) mirrors it, bars keyed by
//! id. The prompt's glyph comes from the player's keymap for the last-used device and pad
//! family, so a rebind or a pad pick-up relabels it the same frame.
//!
//! Quiet marks ([`HudMarks`]): any system shows a short line in the top-right corner while a state lasts (a level-up
//! ready); keyed by id, in id order, one muted text each (`.sf-hud-mark.<id>`).
//!
//! The reticle ([`HudReticle`]): a ring round the screen's centre while a shot is aimed or drawn. It closes in as the draw
//! grows and at full draw it takes the accent's colour (`.sf-hud-reticle-ring.full`). `#sf-hud-reticle` is its box at no
//! draw, so a theme sets its size there; how small it gets is [`ScreenColors::reticle_closed`].

use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use sf_action::{Prompt, TagId, TargetId};
use sf_ui::{ActionRef, HudShows};
use sf_ui_bevy::{ClearOfToasts, GamepadFamily, HUD_EDGE_PERCENT, HudPart, InputMode, UiKeymap};
use sf_ui_css::UiClass;

use crate::hud_shown::ShownParts;
use crate::keyed::KeyedChildren;
use crate::widgets::{ScreenColors, StatBar, classes, label, label_in, part, show, spawn_bar};

/// A value bar of the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct HudBar {
    /// Stable id, also a class on the bar (`health` → `.sf-hud-bar.health`).
    pub id: String,
    /// Shown beside the bar (already localized); empty hides it.
    pub label: String,
    pub current: f32,
    pub max: f32,
}

/// What a "press to use" prompt says (interaction-actions.md "The model": two verbs, the
/// secondary's commit ring, the hold list, state tags).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsePrompt {
    /// The verb (`Open`, `Talk`, `Take`), localized.
    pub verb: String,
    /// What it acts on, when it has a name.
    pub target: Option<String>,
    /// A press now is accepted (else the prompt shows greyed: the current move blocks it).
    pub ready: bool,
    /// The keymap action whose glyph the prompt shows (the game's activate action); `None` is a
    /// name-only prompt with no glyph (a target that can be looked at, not used).
    pub action: Option<ActionRef>,
    /// The second verb, on its own key (`None`: no second valid verb).
    pub secondary: Option<SecondaryPrompt>,
    /// How far the secondary's commit hold has filled (0-1), while it runs.
    pub commit_progress: Option<f32>,
    /// The hold list's rows, localized, in their stable order; empty while the list is closed.
    pub rows: Vec<String>,
    /// The highlighted row (`None`: none, a release cancels).
    pub highlight: Option<usize>,
    /// The target's state as icon tags (`lit`, `locked`, `owned`): classes on the prompt.
    pub state: Vec<String>,
}

/// The prompt's second verb.
#[derive(Clone, Debug, PartialEq)]
pub struct SecondaryPrompt {
    /// The verb, localized.
    pub verb: String,
    /// The keymap action whose glyph it shows (the game's secondary-use action).
    pub action: ActionRef,
    /// It must be held to commit: the prompt shows the ring.
    pub commit: bool,
}

/// Names for prompts (the content pack's: what a tag is called, what a target is).
pub trait PromptLabels {
    fn verb(&self, tag: TagId) -> String;
    fn target_name(&self, target: TargetId) -> Option<String>;
}

impl UsePrompt {
    /// The prompt of the local player's `ActionOutput::prompt`.
    pub fn from_action(prompt: &Prompt, labels: &dyn PromptLabels, action: ActionRef) -> Self {
        Self {
            verb: labels.verb(prompt.tag),
            target: labels.target_name(prompt.target),
            ready: prompt.ready,
            action: Some(action),
            ..Self::default()
        }
    }
}

/// The HUD's view-model, written by the game.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HudView {
    pub bars: Vec<HudBar>,
    /// Facing in degrees clockwise from north; `None` hides the heading (the compass slot stays
    /// for content that fills it).
    pub heading: Option<f32>,
    pub crosshair: bool,
    pub prompt: Option<UsePrompt>,
}

/// The HUD's quiet marks (module docs): id → text, shown in id order while listed. Any system writes its own id.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct HudMarks(pub std::collections::BTreeMap<String, String>);

/// The aiming reticle: the draw's share, 0 nothing drawn to 1 full; `None` hides it. Of its own, as it changes every frame of
/// a draw and [`HudView`] is synced whole.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct HudReticle(pub Option<f32>);

/// On the HUD screen's root (a `UiScreenRoot` on the HUD layer): builds and syncs the HUD.
#[derive(Component, Clone, Copy, Debug, Default)]
#[require(Node)]
pub struct HudScreen;

/// A named anchor content may fill (ui.md "Extension slots": `hud.compass`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudSlot(pub &'static str);

/// The HUD's parts.
#[derive(Component, Debug)]
pub struct HudParts {
    bars: KeyedChildren<String>,
    compass_heading: Entity,
    crosshair: Entity,
    reticle: [Entity; 2],
    prompt: Entity,
    prompt_glyph: Entity,
    prompt_text: Entity,
    secondary_glyph: Entity,
    secondary_text: Entity,
    ring: Entity,
    ring_fill: Entity,
    list: Entity,
    shown: Option<(HudView, [Option<String>; 2])>,
    marks: KeyedChildren<String>,
    marks_shown: Option<HudMarks>,
    pub(crate) shown_parts: ShownParts,
}

impl HudParts {
    /// The node of a part only its record makes (`ui.hud_part` with `shows`).
    pub fn shown_part(&self, id: &str) -> Option<Entity> {
        self.shown_parts.get(id).map(|part| part.node)
    }

    /// Has the bars and marks written again: another set of parts takes some out of the columns.
    pub(crate) fn fill_again(&mut self) {
        (self.shown, self.marks_shown) = (None, None);
    }

    /// The bar entity of a bar id, in the common column.
    pub fn bar(&self, id: &str) -> Option<Entity> {
        self.bars.get(&id.to_owned())
    }

    pub fn prompt(&self) -> Entity {
        self.prompt
    }

    pub fn prompt_glyph(&self) -> Entity {
        self.prompt_glyph
    }

    /// The prompt's verb and target text.
    pub fn prompt_text(&self) -> Entity {
        self.prompt_text
    }

    /// The secondary verb's glyph.
    pub fn secondary_glyph(&self) -> Entity {
        self.secondary_glyph
    }

    /// The secondary verb's text.
    pub fn secondary_text(&self) -> Entity {
        self.secondary_text
    }

    /// The secondary's commit ring (its child is the fill).
    pub fn ring(&self) -> Entity {
        self.ring
    }

    /// The hold list (one text child per row, in order).
    pub fn list(&self) -> Entity {
        self.list
    }

    /// The mark of an id, in the common column.
    pub fn mark(&self, id: &str) -> Option<Entity> {
        self.marks.get(&id.to_owned())
    }

    pub fn crosshair(&self) -> Entity {
        self.crosshair
    }

    /// The reticle's box and its ring.
    pub fn reticle(&self) -> [Entity; 2] {
        self.reticle
    }
}

pub(crate) fn spawn_hud(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    roots: Query<Entity, Added<HudScreen>>,
) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-hud"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..Node::default()
            },
            // A full-screen layout box, never a click target: picked, it swallowed every click on UI drawn under the
            // HUD layer (BG-128: the test-scene panel and the perf panel ignored the mouse).
            Pickable::IGNORE,
        ));
        let bars = commands
            .spawn((
                (part("sf-hud-bars"), HudPart::new("hud.bars")),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(HUD_EDGE_PERCENT),
                    bottom: Val::Percent(HUD_EDGE_PERCENT),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let compass = commands
            .spawn((
                (part("sf-hud-compass"), HudPart::new("hud.compass")),
                HudSlot("hud.compass"),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Percent(HUD_EDGE_PERCENT),
                    bottom: Val::Percent(HUD_EDGE_PERCENT),
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let compass_heading = commands
            .spawn((
                label("sf-hud-compass-heading", "", &colors),
                ChildOf(compass),
            ))
            .id();
        let crosshair = commands
            .spawn((
                (part("sf-hud-crosshair"), HudPart::new("hud.crosshair")),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    width: Val::Px(4.0),
                    height: Val::Px(4.0),
                    margin: UiRect::all(Val::Px(-2.0)),
                    ..Node::default()
                },
                BackgroundColor(colors.text),
                ChildOf(root),
            ))
            .id();
        let reticle = spawn_reticle(&mut commands, root, &colors);
        let prompt = commands
            .spawn((
                (part("sf-hud-prompt"), HudPart::new("hud.prompt"), ClearOfToasts),
                // A full-width row centred under the crosshair, whatever the text's width.
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    top: Val::Percent(56.0),
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    display: Display::None,
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let [prompt_glyph, prompt_text, secondary_glyph, secondary_text, ring, ring_fill, list] =
            spawn_prompt_parts(&mut commands, root, prompt, &colors);
        let marks = spawn_marks(&mut commands, root);
        commands.entity(root).insert(HudParts {
            bars: KeyedChildren::new(bars),
            compass_heading,
            crosshair,
            reticle,
            prompt,
            prompt_glyph,
            prompt_text,
            secondary_glyph,
            secondary_text,
            ring,
            ring_fill,
            list,
            shown: None,
            marks: KeyedChildren::new(marks),
            marks_shown: None,
            shown_parts: ShownParts::new(),
        });
    }
}

/// The prompt row's parts: glyph, text, the second verb's glyph and text, the commit ring (a
/// bar that fills while the key is held; the ring art is the theme's) and its fill, and the hold
/// list (one row per offered verb, under the prompt).
fn spawn_prompt_parts(
    commands: &mut Commands,
    root: Entity,
    prompt: Entity,
    colors: &ScreenColors,
) -> [Entity; 7] {
    let mut text = |name: &'static str| {
        commands
            .spawn((label(name, "", colors), ChildOf(prompt)))
            .id()
    };
    let glyph = text("sf-glyph");
    let words = text("sf-hud-prompt-text");
    let secondary_glyph = text("sf-glyph");
    let secondary_text = text("sf-hud-prompt-secondary");
    let ring = commands
        .spawn((
            part("sf-hud-prompt-ring"),
            Node {
                width: Val::Px(24.0),
                height: Val::Px(4.0),
                align_self: AlignSelf::Center,
                display: Display::None,
                ..Node::default()
            },
            BackgroundColor(colors.muted),
            ChildOf(prompt),
        ))
        .id();
    let ring_fill = commands
        .spawn((
            part("sf-hud-prompt-ring-fill"),
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..Node::default()
            },
            BackgroundColor(colors.text),
            ChildOf(ring),
        ))
        .id();
    let list = commands
        .spawn((
            part("sf-hud-prompt-list"),
            // 4 % of the height under the prompt, as the two nodes stand.
            HudPart::below("hud.prompt", 43.2),
            ClearOfToasts,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Percent(60.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(2.0),
                display: Display::None,
                ..Node::default()
            },
            ChildOf(root),
        ))
        .id();
    [glyph, words, secondary_glyph, secondary_text, ring, ring_fill, list]
}

/// An 8-point compass label (`NE`).
pub fn heading_label(degrees: f32) -> String {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let d = degrees.rem_euclid(360.0);
    // In 0..360, so the casts can't truncate or lose sign.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let point = ((d + 22.5) / 45.0) as usize % 8;
    POINTS[point].to_owned()
}

/// Run condition: a HUD is new, or its parts were made anew (`HudParts::fill_again`), and there is something to show in it.
pub(crate) fn to_fill(huds: Query<&HudParts>, view: Option<Res<HudView>>) -> bool {
    view.is_some() && huds.iter().any(|hud| hud.shown.is_none())
}

/// The same for the marks, which are drawn without [`HudMarks`] too: as none.
pub(crate) fn marks_to_fill(huds: Query<&HudParts>) -> bool {
    huds.iter().any(|hud| hud.marks_shown.is_none())
}

/// [`HudView`] (and the prompt glyph's device, pad family and keymap) → the HUD's nodes, only
/// when something changed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_hud(
    mut commands: Commands,
    view: Option<Res<HudView>>,
    keymap: Option<Res<UiKeymap>>,
    mode: Option<Res<InputMode>>,
    family: Option<Res<GamepadFamily>>,
    colors: Res<ScreenColors>,
    mut huds: Query<&mut HudParts>,
    mut nodes: Query<&mut Node>,
) {
    let Some(view) = view else {
        return;
    };
    // An action's glyph: its label and its last icon class (`icon-<name>`).
    let glyph_of = |action: Option<&ActionRef>| {
        let keymap = keymap.as_ref()?;
        let device = mode.as_ref().map(|m| m.0).unwrap_or_default();
        let family = family.as_ref().map(|f| f.0).unwrap_or_default();
        let g = keymap.0.glyph(action?, device, family)?;
        Some((g.label.clone(), g.icons.last().map(|i| format!("icon-{i}"))))
    };
    let prompt = view.prompt.as_ref();
    let glyph = prompt.and_then(|p| glyph_of(p.action.as_ref()));
    let second = prompt.and_then(|p| glyph_of(p.secondary.as_ref().map(|s| &s.action)));
    let labels = [
        glyph.as_ref().map(|g| g.0.clone()),
        second.as_ref().map(|g| g.0.clone()),
    ];
    for mut hud in &mut huds {
        let hud = &mut *hud;
        if hud
            .shown
            .as_ref()
            .is_some_and(|(v, g)| v == &*view && g == &labels)
        {
            continue;
        }
        // Bars, keyed by id: a bar that stays keeps its entity; values update in place. One with a part of its own
        // (`hud_shown.rs`) is drawn there.
        let colors = &*colors;
        let own = |id: &str| hud.shown_parts.values().any(|part| matches!(&part.shows, HudShows::Bar(bar) if bar == id));
        let column = view.bars.iter().filter(|b| !own(&b.id)).map(|b| b.id.clone());
        hud.bars.sync(&mut commands, column, |commands, id| spawn_bar_row(commands, id, colors));
        let mut rows: Vec<(Entity, &HudBar)> = view.bars.iter().filter_map(|b| Some((hud.bars.get(&b.id)?, b))).collect();
        for part in hud.shown_parts.values() {
            let HudShows::Bar(id) = &part.shows else { continue };
            let bar = view.bars.iter().find(|b| b.id == *id);
            if let Ok(mut node) = nodes.get_mut(part.node) {
                show(&mut node, bar.is_some());
            }
            rows.extend(bar.map(|bar| (part.content, bar)));
        }
        for (row, bar) in rows {
            let (text, current, max) = (bar.label.clone(), bar.current, bar.max);
            commands
                .queue(move |world: &mut World| update_bar_row(world, row, &text, current, max));
        }

        // Compass heading.
        commands.entity(hud.compass_heading).insert(Text::new(
            view.heading.map(heading_label).unwrap_or_default(),
        ));
        if let Ok(mut node) = nodes.get_mut(hud.crosshair) {
            show(&mut node, view.crosshair);
        }
        sync_prompt(
            &mut commands,
            hud,
            prompt,
            [glyph.as_ref(), second.as_ref()],
            colors,
            &mut nodes,
        );
        hud.shown = Some((view.clone(), labels.clone()));
    }
}

/// A glyph's label and icon class.
type GlyphShown = (String, Option<String>);

/// The prompt line: `<glyph> <verb> <target>  <glyph> <secondary>`, the ring while the
/// secondary commits, the hold list's rows (the highlighted one classed `highlight`), state tags
/// as classes; greyed when not ready.
fn sync_prompt(
    commands: &mut Commands,
    hud: &HudParts,
    prompt: Option<&UsePrompt>,
    [glyph, second]: [Option<&GlyphShown>; 2],
    colors: &ScreenColors,
    nodes: &mut Query<&mut Node>,
) {
    let secondary = prompt.and_then(|p| p.secondary.as_ref());
    let rows = prompt.map_or(&[][..], |p| p.rows.as_slice());
    for (entity, on) in [
        (hud.prompt, prompt.is_some()),
        (hud.prompt_glyph, glyph.is_some()),
        (hud.secondary_glyph, secondary.is_some() && second.is_some()),
        (hud.secondary_text, secondary.is_some()),
        (hud.ring, secondary.is_some_and(|s| s.commit)),
        (hud.list, !rows.is_empty()),
    ] {
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, on);
        }
    }
    let Some(prompt) = prompt else {
        commands.entity(hud.list).despawn_related::<Children>();
        return;
    };
    let text = match &prompt.target {
        Some(target) if prompt.verb.is_empty() => target.clone(),
        Some(target) => format!("{} {target}", prompt.verb),
        None => prompt.verb.clone(),
    };
    let owned = prompt.state.iter().any(|s| s == "owned");
    let color = if prompt.ready && owned {
        colors.owned
    } else if prompt.ready {
        colors.text
    } else {
        colors.muted
    };
    commands
        .entity(hud.prompt_text)
        .insert((Text::new(text), TextColor(color)));
    let mut tags: Vec<(&str, bool)> = vec![("blocked", !prompt.ready)];
    tags.extend(prompt.state.iter().map(|s| (s.as_str(), true)));
    commands
        .entity(hud.prompt)
        .insert(classes("sf-hud-prompt", &tags));
    for (entity, glyph) in [(hud.prompt_glyph, glyph), (hud.secondary_glyph, second)] {
        let icon = glyph.and_then(|g| g.1.as_deref());
        commands.entity(entity).insert((
            Text::new(glyph.map(|g| g.0.clone()).unwrap_or_default()),
            classes("sf-glyph", &[(icon.unwrap_or(""), icon.is_some())]),
        ));
    }
    commands.entity(hud.secondary_text).insert((
        Text::new(secondary.map(|s| s.verb.clone()).unwrap_or_default()),
        TextColor(color),
    ));
    if let Ok(mut node) = nodes.get_mut(hud.ring_fill) {
        node.width = Val::Percent(prompt.commit_progress.unwrap_or(0.0).clamp(0.0, 1.0) * 100.0);
    }
    // The rows, rebuilt on a change (a handful of labels, only while the list is open).
    commands.entity(hud.list).despawn_related::<Children>();
    for (i, row) in rows.iter().enumerate() {
        let lit = prompt.highlight == Some(i);
        let color = if lit { colors.text } else { colors.muted };
        commands
            .spawn((
                label_in("sf-hud-prompt-row", row.clone(), color, colors),
                ChildOf(hud.list),
            ))
            .insert(classes("sf-hud-prompt-row", &[("highlight", lit)]));
    }
}

/// A bar's label and the bar, without a parent yet.
pub(crate) fn spawn_bar_row(commands: &mut Commands, id: &str, colors: &ScreenColors) -> Entity {
    let row = commands
        .spawn((
            Name::new("sf-hud-bar-row"),
            sf_ui_bevy::UiPart("sf-hud-bar-row"),
            UiClass(format!("sf-hud-bar-row {id}")),
            Node {
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..Node::default()
            },
        ))
        .id();
    commands.spawn((label("sf-hud-bar-label", "", colors), ChildOf(row)));
    let bar = StatBar {
        current: 0.0,
        max: 0.0,
        kind: id.to_owned(),
    };
    spawn_bar(commands, row, "sf-hud-bar", bar, colors);
    row
}

/// Writes one bar row's label and values (children: label, bar).
fn update_bar_row(world: &mut World, row: Entity, label: &str, current: f32, max: f32) {
    let Some(children) = world.get::<Children>(row).map(|c| c.to_vec()) else {
        return;
    };
    for child in children {
        if let Some(mut text) = world.get_mut::<Text>(child) {
            if text.0 != label {
                label.clone_into(&mut text.0);
            }
        } else if let Some(mut bar) = world.get_mut::<StatBar>(child) {
            let kind = bar.kind.clone();
            bar.set_if_neq(StatBar { current, max, kind });
        }
    }
}

/// [`HudMarks`] → one muted text per mark, in id order (written only when the marks change); one with a part of its own
/// (`hud_shown.rs`) is drawn there.
pub(crate) fn sync_hud_marks(
    mut commands: Commands,
    marks: Option<Res<HudMarks>>,
    colors: Res<ScreenColors>,
    mut huds: Query<&mut HudParts>,
    mut nodes: Query<&mut Node>,
) {
    let marks = marks.map(|m| m.clone()).unwrap_or_default();
    for mut hud in &mut huds {
        let hud = &mut *hud;
        if hud.marks_shown.as_ref() == Some(&marks) {
            continue;
        }
        let own = |id: &str| hud.shown_parts.values().any(|part| matches!(&part.shows, HudShows::Mark(mark) if mark == id));
        let column = marks.0.keys().filter(|id| !own(id)).cloned();
        hud.marks.sync(&mut commands, column, |commands, id| spawn_mark(commands, id, &colors));
        let mut texts: Vec<(Entity, &String)> = marks.0.iter().filter_map(|(id, text)| Some((hud.marks.get(id)?, text))).collect();
        for part in hud.shown_parts.values() {
            let HudShows::Mark(id) = &part.shows else { continue };
            let text = marks.0.get(id);
            if let Ok(mut node) = nodes.get_mut(part.node) {
                show(&mut node, text.is_some());
            }
            texts.extend(text.map(|text| (part.content, text)));
        }
        for (mark, text) in texts {
            commands.entity(mark).insert((Text::new(text.clone()), TextColor(colors.muted)));
        }
        hud.marks_shown = Some(marks.clone());
    }
}

/// A mark's text, without a parent yet.
pub(crate) fn spawn_mark(commands: &mut Commands, id: &str, colors: &ScreenColors) -> Entity {
    let mark = commands.spawn((label("sf-hud-mark", "", colors), Pickable::IGNORE)).id();
    commands.entity(mark).insert(UiClass(format!("sf-hud-mark {id}")));
    mark
}

/// The reticle's box, centred in a full-screen row whatever size a theme gives it, and its ring.
fn spawn_reticle(commands: &mut Commands, root: Entity, colors: &ScreenColors) -> [Entity; 2] {
    let centred = Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..Node::default() };
    let whole = Val::Percent(100.0);
    let screen = commands
        .spawn((
            part("sf-hud-reticle-screen"),
            HudPart::new("hud.crosshair"),
            Node { position_type: PositionType::Absolute, width: whole, height: whole, ..centred.clone() },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let size = Val::Px(colors.reticle);
    let area = commands
        .spawn((part("sf-hud-reticle"), Node { width: size, height: size, display: Display::None, ..centred }, Pickable::IGNORE, ChildOf(screen)))
        .id();
    let ring = commands
        .spawn((
            part("sf-hud-reticle-ring"),
            Node { width: whole, height: whole, border: UiRect::all(Val::Px(colors.reticle_line)), border_radius: BorderRadius::MAX, ..Node::default() },
            BorderColor::all(colors.text),
            Pickable::IGNORE,
            ChildOf(area),
        ))
        .id();
    [area, ring]
}

/// [`HudReticle`] → the ring's size and its `full` look, written only on a change.
pub(crate) fn sync_reticle(
    mut commands: Commands,
    reticle: Option<Res<HudReticle>>,
    colors: Res<ScreenColors>,
    huds: Query<Ref<HudParts>>,
    mut nodes: Query<&mut Node>,
    mut last: Local<Option<HudReticle>>,
) {
    let now = reticle.map(|r| *r).unwrap_or_default();
    let changed = last.replace(now) != Some(now);
    let share = now.0.map(|s| s.clamp(0.0, 1.0));
    for hud in huds.iter().filter(|h| changed || h.is_added()) {
        let [area, ring] = hud.reticle;
        if let Ok(mut node) = nodes.get_mut(area) {
            show(&mut node, share.is_some());
        }
        let Some(share) = share else { continue };
        if let Ok(mut node) = nodes.get_mut(ring) {
            let size = Val::Percent(100.0 * (1.0 - share * (1.0 - colors.reticle_closed)));
            (node.width, node.height) = (size, size);
        }
        let full = share >= 1.0;
        let color = if full { colors.accent } else { colors.text };
        commands.entity(ring).insert((classes("sf-hud-reticle-ring", &[("full", full)]), BorderColor::all(color)));
    }
}

/// The quiet marks' column, top right ([`HudMarks`]).
fn spawn_marks(commands: &mut Commands, root: Entity) -> Entity {
    commands
        .spawn((
            part("sf-hud-marks"),
            HudPart::new("hud.marks"),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Percent(HUD_EDGE_PERCENT),
                top: Val::Percent(HUD_EDGE_PERCENT),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(4.0),
                ..Node::default()
            },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id()
}
