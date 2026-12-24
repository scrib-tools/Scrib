//! The inventory's two views as one place with two tabs (inventory.md "Two views"): a header with the tabs "Character" and
//! "Bag" and the switch key's glyph, the same node in both views, and the sliding of the pages: Character on the left, Bag on
//! the right. The leaving view stays until it is out ([`ViewSlide`]), takes no input, and takes its stage with it.

use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_text::TextColor;
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ActivateOnPress};
use sf_ui_bevy::motion::{UiFeel, UiMotion};
use sf_ui_bevy::{GamepadFamily, InputMode, UiAction, UiFocusable, UiKeymap};

use crate::carry;
use crate::inventory::{InventoryLayout, InventoryScreen};
use crate::labels::ScreenLabels;
use crate::screen_of;
use crate::wear::WearStage;
use crate::widgets::{ScreenColors, part, show};

/// The room the header takes at the top of both views, percent of the screen's height.
// tunables: const (layout proportion of the shipped screen, as the views')
pub(crate) const HEADER_ROOM: f32 = 9.0;
/// The tabs' type size, percent of the screen's height.
// tunables: const (layout proportion, as above)
const TAB_SIZE: f32 = 2.4;
/// The `ui.feel` row of a switch: its time is the slide's.
// content: code (an action the screen reports; what it plays is its `ui.feel` row)
pub(crate) const SWITCH_ACTION: &str = "inventory.switch_view";

/// A tab of the header: the view it shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewTab(pub InventoryLayout);

/// On the screen's root: the header (a child of the root, over both views).
#[derive(Component, Debug)]
pub struct ViewHeader {
    row: Entity,
    tabs: [Entity; 2],
    names: [Entity; 2],
    glyph: Entity,
    plate: Entity,
    seen: Option<(InventoryLayout, bool, String, [String; 2])>,
}

impl ViewHeader {
    /// The header's node, the tab of each view (Character, Bag) and the key's glyph.
    #[must_use]
    pub fn parts(&self) -> (Entity, [Entity; 2], Entity) {
        (self.row, self.tabs, self.glyph)
    }
}

/// A page on its way out. It is never moved by its own clock: it is placed one width from the page coming in, so the two
/// stay exactly that far apart whatever the frames' times.
#[derive(Debug)]
struct Leaving {
    wrapper: Entity,
    /// Logical pixels between the pages' places: positive, the leaving page is to the right of the arriving one.
    gap: f32,
    elapsed: f32,
    seconds: f32,
    /// The arriving page has been seen with its motion.
    armed: bool,
    stage: Option<Entity>,
}

/// On the screen's root: the page that shows and the pages on their way out.
#[derive(Component, Debug, Default)]
pub struct ViewSlide {
    current: Option<Entity>,
    leaving: Vec<Leaving>,
    /// The full-screen node behind both pages (the dim of the Wear view's stage, the Carry view's scrim).
    dim: Option<Entity>,
}

impl ViewSlide {
    #[must_use]
    pub(crate) fn new(current: Entity, dim: Entity) -> Self {
        Self { current: Some(current), leaving: Vec::new(), dim: Some(dim) }
    }

    /// The full-screen node behind both pages, which stays while they slide.
    #[must_use]
    pub fn dim(&self) -> Option<Entity> {
        self.dim
    }

    pub(crate) fn show(&mut self, wrapper: Entity) {
        self.current = Some(wrapper);
    }

    /// The pages on their way out.
    #[must_use]
    pub fn leaving(&self) -> Vec<Entity> {
        self.leaving.iter().map(|l| l.wrapper).collect()
    }

    /// The Wear view is on its way out: its stage still draws.
    #[must_use]
    pub fn keeps_stage(&self) -> bool {
        self.leaving.iter().any(|l| l.stage.is_some())
    }

    /// The page that shows now.
    #[must_use]
    pub fn current(&self) -> Option<Entity> {
        self.current
    }
}

/// What a switch needs to know about the screen.
pub(crate) struct Switch {
    pub root: Entity,
    /// Logical pixels.
    pub width: f32,
    /// The view coming in is the Wear view.
    pub to_wear: bool,
    /// The seconds of the slide (`ui.feel` row `inventory.switch_view`); 0: the old page goes at once.
    pub seconds: f32,
    pub stage: Option<Entity>,
}

/// The slide's seconds, from the feel rows.
pub(crate) fn seconds_of(feel: Option<&UiFeel>) -> (f32, bool) {
    let Some(feel) = feel else { return (0.0, false) };
    if feel.style.reduce {
        return (feel.style.reduced_fade_s, true);
    }
    let row = feel.table.resolve(SWITCH_ACTION, None);
    (row.motion.and(row.time).and_then(|t| feel.times.get(&t)).copied().unwrap_or(0.0), false)
}

fn px(transform: &UiTransform) -> f32 {
    match transform.translation.x {
        Val::Px(v) => v,
        _ => 0.0,
    }
}

/// The page and everything on it takes no more input.
fn disarm(commands: &mut Commands, node: Entity, children: &Query<&Children>) {
    commands.entity(node).try_insert(Pickable::IGNORE).try_remove::<UiFocusable>();
    for child in children.get(node).into_iter().flatten() {
        disarm(commands, *child, children);
    }
}

impl ViewSlide {
    /// The page that shows goes out; the answer is where the page coming in starts (px from its place): the full width, or,
    /// when the player turns round in mid-slide, where the page it brings back had got to.
    pub(crate) fn retire(
        &mut self,
        commands: &mut Commands,
        switch: &Switch,
        children: &Query<&Children>,
        transforms: &Query<&UiTransform>,
    ) -> f32 {
        let resume = self.leaving.last().and_then(|l| transforms.get(l.wrapper).ok()).map(px);
        for old in self.leaving.drain(..) {
            commands.entity(old.wrapper).try_despawn();
        }
        if let Some(old) = self.current.take() {
            disarm(commands, old, children);
            if switch.seconds > 0.0 {
                // Its own motion would move it too: from now the new page places it.
                commands.entity(old).try_remove::<UiMotion>();
                self.leaving.push(Leaving {
                    wrapper: old,
                    gap: if switch.to_wear { switch.width } else { -switch.width },
                    elapsed: 0.0,
                    seconds: switch.seconds,
                    armed: false,
                    stage: switch.stage,
                });
            } else {
                commands.entity(old).try_despawn();
                if switch.stage.is_some() {
                    commands.entity(switch.root).try_remove::<WearStage>();
                }
            }
        }
        resume.unwrap_or(if switch.to_wear { -switch.width } else { switch.width })
    }
}

/// Run condition: a page is going out.
pub(crate) fn leaves(slides: Query<&ViewSlide>) -> bool {
    slides.iter().any(leaves_of)
}

pub(crate) fn leaves_of(slide: &ViewSlide) -> bool {
    !slide.leaving.is_empty()
}

/// Places the pages that are leaving one width from the page coming in, and takes them (and the stage of the Wear view)
/// away when that page has arrived. Runs after the motions have moved the page coming in.
pub(crate) fn advance_leaving(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut roots: Query<(Entity, &mut ViewSlide, Option<&WearStage>)>,
    mut transforms: Query<&mut UiTransform>,
    moving: Query<(), With<UiMotion>>,
) {
    for (root, mut slide, stage) in &mut roots {
        if slide.leaving.is_empty() {
            continue;
        }
        let current = slide.current;
        let arrived_at = current.and_then(|c| transforms.get(c).ok()).map_or(0.0, px);
        let moving_now = current.is_some_and(|c| moving.contains(c));
        let mut stage_gone = false;
        slide.leaving.retain_mut(|l| {
            l.elapsed += time.delta_secs();
            l.armed |= moving_now;
            // Arrived: its motion has ended; the clock only guards a motion that never came.
            let done = (l.armed && !moving_now) || l.elapsed >= l.seconds * 2.0 + 1.0;
            if done {
                commands.entity(l.wrapper).try_despawn();
                stage_gone |= l.stage.is_some() && stage.is_some_and(|s| Some(s.stage) == l.stage);
            } else if let Ok(mut t) = transforms.get_mut(l.wrapper) {
                t.translation = Val2::px(arrived_at + l.gap, 0.0);
            }
            !done
        });
        if stage_gone {
            commands.entity(root).try_remove::<WearStage>();
        }
    }
}

/// Builds the header under `root`: Character, the switch key, Bag.
pub(crate) fn spawn_header(commands: &mut Commands, root: Entity, colors: &ScreenColors) -> ViewHeader {
    let row = commands
        .spawn((
            part("sf-inventory-header"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Vh(2.6),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: Val::Vh(2.4),
                ..Node::default()
            },
            ZIndex(5),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let tab = |commands: &mut Commands, layout| {
        let tab = commands
            .spawn((
                part("sf-inventory-view-tab"),
                Node { padding: UiRect::axes(Val::Vh(1.6), Val::Vh(0.6)), border: UiRect::bottom(Val::Px(3.0)), ..Node::default() },
                BorderColor::all(Color::NONE),
                bevy_ui_widgets::Button,
                ActivateOnPress,
                ViewTab(layout),
                ChildOf(row),
            ))
            .id();
        (tab, carry::text(commands, tab, "sf-inventory-view-tab-name", TAB_SIZE, colors.muted))
    };
    let (character, character_name) = tab(commands, InventoryLayout::Wear);
    let (plate, glyph) = carry::spawn_key(commands, row, colors);
    let (bag, bag_name) = tab(commands, InventoryLayout::Carry);
    // The key stands between the tabs: the order of the row is the order of the pages.
    ViewHeader { row, tabs: [character, bag], names: [character_name, bag_name], glyph, plate, seen: None }
}

/// A press on a tab shows its view.
pub(crate) fn on_view_tab(
    press: On<Activate>,
    tabs: Query<&ViewTab>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(tab) = tabs.get(press.entity) else { return };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.count_dialog().is_none()
        && screen.layout != tab.0
    {
        screen.switch_view();
    }
}

/// The header: both names, the open one marked with the focus accent, the key's glyph; hidden when there is nothing to dress.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn sync_header(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    keys: (Option<Res<UiKeymap>>, Option<Res<InputMode>>, Option<Res<GamepadFamily>>),
    mut screens: Query<(&InventoryScreen, &mut ViewHeader)>,
    mut nodes: Query<&mut Node>,
) {
    let glyph = carry::glyphs(keys.0.as_deref(), keys.1.as_deref(), keys.2.as_deref());
    for (screen, mut header) in &mut screens {
        let key = glyph(UiAction::SwitchView);
        let names = [labels.view_wear.clone(), labels.view_carry.clone()];
        let seen = (screen.layout, screen.has_wear(), key.clone(), names.clone());
        if header.seen.as_ref() == Some(&seen) || !nodes.contains(header.row) {
            continue;
        }
        if let Ok(mut node) = nodes.get_mut(header.row) {
            show(&mut node, seen.1);
        }
        if let Ok(mut node) = nodes.get_mut(header.plate) {
            show(&mut node, !key.is_empty());
        }
        commands.entity(header.glyph).insert(Text::new(key));
        for (i, layout) in [InventoryLayout::Wear, InventoryLayout::Carry].into_iter().enumerate() {
            let open = screen.layout == layout;
            commands.entity(header.names[i]).insert((
                Text::new(names[i].clone()),
                TextColor(if open { colors.text } else { colors.muted }),
            ));
            commands.entity(header.tabs[i]).insert(BorderColor::all(if open { colors.text } else { Color::NONE }));
        }
        header.seen = Some(seen);
    }
}
