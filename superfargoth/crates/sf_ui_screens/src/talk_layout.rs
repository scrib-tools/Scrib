//! The layouts of the talk screen (`ui.talk_layout` records, [`sf_ui::talk_layout`]): the one in use, its boxes under the open
//! screen, and the choices of the options row `ui.dialogue.layout`. A change moves the parts of an open talk; none is made anew.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_ui::prelude::*;
use sf_records::RecordDb;
use sf_rpg_ui::LAYOUT;
use sf_tunables_bevy::Tunables;
use sf_ui::talk_layout::{TALK_LAYOUTS, TalkBox, TalkGround, TalkLayoutDef, TalkPart, talk_layouts};
use sf_ui::{SettingOption, SettingValue};
use sf_ui_bevy::{UiLocalizer, UiSettingsStore};

use crate::dialogue::DialogueParts;
use crate::kit::GAP;
use crate::theme::{missing, name};
use crate::widgets::{ScreenColors, classes, part_with, text_px};

/// The layouts of the loaded records and the one in use. The game hands in its records ([`Self::set_records`]).
#[derive(Resource, Default)]
pub struct TalkLayouts {
    layouts: BTreeMap<String, TalkLayoutDef>,
    chosen: String,
    fallback: TalkLayoutDef,
}

impl TalkLayouts {
    /// The layouts of `db`; one that cannot be used is left out and named in the log.
    pub fn set_records(&mut self, db: &RecordDb) {
        let (layouts, issues) = talk_layouts(db);
        for issue in issues {
            warn!("talk layout {issue}");
        }
        self.layouts = layouts;
    }

    /// The one in use: the player's, else the game's first, else one frame at the right.
    #[must_use]
    pub fn current(&self) -> &TalkLayoutDef {
        let first = || self.layouts.values().min_by_key(|l| l.order);
        self.layouts.get(&self.chosen).or_else(first).unwrap_or(&self.fallback)
    }

    /// Where the camera leaves the person, from -1 (left edge) over 0 (middle) to 1.
    #[must_use]
    pub fn person(&self) -> f32 {
        self.current().person / 50.0 - 1.0
    }
}

/// `ui.dialogue.layout` to the layout in use.
pub(crate) fn follow_choice(tunables: Res<Tunables>, mut layouts: ResMut<TalkLayouts>) {
    let Some(id) = tunables.id(LAYOUT.name()) else { return };
    if layouts.chosen != tunables.text(id) {
        tunables.text(id).clone_into(&mut layouts.chosen);
    }
}

/// On a box of the open talk.
#[derive(Component)]
pub struct TalkBoxNode;

fn node(of: &TalkBox) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(of.left),
        top: Val::Percent(of.top),
        width: Val::Percent(of.width),
        height: Val::Percent(of.height),
        flex_direction: FlexDirection::Column,
        row_gap: text_px(GAP[1]),
        padding: if of.ground == TalkGround::Bare { UiRect::ZERO } else { UiRect::all(text_px(GAP[2])) },
        ..Node::default()
    }
}

/// Run condition: a talk opened, or its layout changed.
pub(crate) fn moved(layouts: Res<TalkLayouts>, opened: Query<(), Added<DialogueParts>>) -> bool {
    layouts.is_changed() || !opened.is_empty()
}

/// The boxes of the layout in use, with the talk's parts moved into them.
pub(crate) fn arrange(
    mut commands: Commands,
    layouts: Res<TalkLayouts>,
    colors: Res<ScreenColors>,
    talks: Query<&DialogueParts>,
    children: Query<&Children>,
    boxes: Query<(), With<TalkBoxNode>>,
    mut nodes: Query<&mut Node>,
) {
    for parts in &talks {
        let old: Vec<Entity> = children.get(parts.body()).into_iter().flatten().copied().filter(|e| boxes.contains(*e)).collect();
        for of in &layouts.current().boxes {
            let ground = match of.ground {
                TalkGround::Framed => "framed",
                TalkGround::Dark => "dark",
                TalkGround::Bare => "bare",
            };
            let mut holder = commands.spawn((part_with("sf-dialogue-box", classes("sf-dialogue-box", &[(ground, true)])), node(of), TalkBoxNode, ChildOf(parts.body())));
            if of.ground != TalkGround::Bare {
                holder.insert(BackgroundColor(colors.scrim));
            }
            let holder = holder.id();
            for part in &of.parts {
                let entity = parts.placed(*part);
                let share = match part {
                    TalkPart::Words => of.shares.0,
                    TalkPart::Answers => of.shares.1,
                    TalkPart::Name | TalkPart::Goodbye => 0.0,
                };
                if share > 0.0
                    && let Ok(mut node) = nodes.get_mut(entity)
                {
                    (node.flex_grow, node.flex_basis) = (share, Val::Px(0.0));
                }
                commands.entity(entity).insert(ChildOf(holder));
            }
        }
        // Empty by now.
        for gone in old {
            commands.entity(gone).despawn();
        }
    }
}

/// The layouts as choices of the options screen, by `order`; a stored one that is gone stays, last.
pub(crate) fn offer(layouts: Res<TalkLayouts>, localizer: Option<Res<UiLocalizer>>, store: Option<ResMut<UiSettingsStore>>) {
    let Some(mut store) = store else { return };
    if layouts.layouts.is_empty() {
        return;
    }
    let words = localizer.as_ref().map(|l| &l.0);
    let mut sorted: Vec<_> = layouts.layouts.iter().collect();
    sorted.sort_by_key(|(_, def)| def.order);
    let mut offered: Vec<_> =
        sorted.into_iter().map(|(id, def)| SettingOption { id: id.clone(), label: name(if def.label.is_empty() { id } else { &def.label }, words) }).collect();
    if let Some(SettingValue::Text(stored)) = store.0.get(LAYOUT.name())
        && !layouts.layouts.contains_key(stored)
    {
        offered.push(SettingOption { id: stored.clone(), label: missing(stored, "hud-layout-not-installed", words) });
    }
    if store.0.offered(TALK_LAYOUTS).unwrap_or_default() != offered {
        for issue in store.0.offer_options(TALK_LAYOUTS, offered) {
            warn!("talk layouts: {issue}");
        }
    }
}
