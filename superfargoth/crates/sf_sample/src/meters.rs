//! What items do by themselves (`records/meters.ron`; `sf_effects::item`): a blade that dulls with its blows, a lamp that burns
//! its fuel. Only the piece in the hand; where it stands is on its stack, so it is saved, and [`crate::Laid`] keeps it while the
//! piece lies in the world. The numbers a meter can give here: `damage` (times the player's attack) and `light` (times the
//! lamps' brightness).

use bevy::prelude::*;
use sf_action_bevy::ActionSystems;
use sf_combat_bevy::{CombatSystems, Combatant, HitLanded};
use sf_effects::When;
use sf_effects::item::{ItemTables, Moved};
use sf_interaction_bevy::InteractionTick;
use sf_records::{RecordDb, RecordId};
use sf_rpg::ItemStack;
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_ui_screens::SheetRow;

use crate::Player;
use crate::fight::Cast;
use crate::items::{Belongings, Held, Items};

/// The host's numbers a meter can give.
const DAMAGE: &str = "damage"; // content: code (a number this module asks for)
const LIGHT: &str = "light"; // content: code (a number this module asks for)

/// What every kind of item does.
#[derive(Resource)]
pub(crate) struct Doings(pub ItemTables);

/// How bright the item in the hand is, 1 as a lamp of the level; on the [`Held`] one, only if it gives light.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Shines(pub f32);

impl Doings {
    /// # Errors
    /// What an item does names what is not there; the message names the record and who wrote it.
    pub fn read(records: &RecordDb, items: &Items) -> Result<Self, String> {
        let (tables, issues) = ItemTables::build(records, |id| items.0.contains_key(id), |when| matches!(when, When::Strikes | When::Struck | When::Every(_)));
        let numbers = |id: &RecordId| tables.get(id).into_iter().flat_map(|d| &d.meters).flat_map(|(_, m)| m.gives.keys());
        if let Some((id, name)) = items.0.keys().flat_map(|id| numbers(id).map(move |n| (id, n))).find(|(_, n)| ![DAMAGE, LIGHT].contains(&n.as_str())) {
            return Err(format!("{} `{id}`: nothing here asks for the number `{name}`, only `{DAMAGE}` and `{LIGHT}`", sf_effects::item::ITEM_RECORD));
        }
        if issues.is_empty() { Ok(Self(tables)) } else { Err(issues.iter().map(|i| format!("{i} (written by {})", i.by)).collect::<Vec<_>>().join("\n")) }
    }

    fn number(&self, stack: &ItemStack, name: &str) -> Option<f32> {
        self.0.number(&stack.item, &stack.attrs, name)
    }

    /// The meters of `stack` on its row of the list: the first as the line under it, all of them in words.
    pub fn show(&self, stack: &ItemStack, words: impl Fn(&str) -> String, row: &mut SheetRow) {
        let Some(data) = self.0.get(&stack.item) else { return };
        row.progress = data.meters.iter().next().map(|(name, m)| m.read(&stack.attrs, name) / m.max);
        let lines = data.meters.iter().map(|(name, m)| {
            let unit = if m.unit.is_empty() { String::new() } else { format!(" {}", words(&m.unit)) };
            format!("{}: {:.0} / {:.0}{unit}", words(&m.title), m.read(&stack.attrs, name), m.max)
        });
        // After what stands there already, such as that it is a page to read.
        row.detail = std::mem::take(&mut row.detail).lines().map(str::to_owned).chain(lines).collect::<Vec<_>>().join("\n");
    }
}

pub(crate) fn add(app: &mut App, doings: Doings) {
    app.insert_resource(doings)
        .add_systems(FixedUpdate, (work.after(CombatSystems::Apply), sharpen.after(ActionSystems::Command).before(CombatSystems::Gate).run_if(resource_changed::<Belongings>.or_else(any_match_filter::<(Added<Combatant>, With<Player>)>))))
        .add_systems(Update, shine.after(crate::items::carry).run_if(resource_changed::<Belongings>.or_else(any_match_filter::<Added<Held>>)));
}

/// The item in the hand works: with every blow given and taken, and with time.
#[allow(clippy::too_many_arguments)] // system parameters
fn work(
    doings: Res<Doings>,
    (tick, time): (Res<InteractionTick>, Res<Time>),
    mut hits: MessageReader<HitLanded>,
    players: Query<(), With<Player>>,
    items: Res<Items>,
    strings: Res<UiLocalizer>,
    mut has: ResMut<Belongings>,
    mut toasts: Option<ResMut<Toasts>>,
) {
    let blows = hits.read().flat_map(|h| [(h.attacker, When::Strikes), (h.defender, When::Struck)]);
    let blows: Vec<When> = blows.filter(|(who, _)| players.contains(*who)).map(|(_, when)| when).collect();
    if has.held().is_none_or(|s| doings.0.get(&s.item).is_none()) {
        return;
    }
    // Only what moves counts as a change: the list and the drawn item follow it.
    let mine = has.bypass_change_detection();
    let mut moved: Vec<Moved> = Vec::new();
    // Asked anew each time: the last blow may have used it up.
    let moments = blows.into_iter().map(Some).chain([None]);
    for moment in moments {
        let Some(stack) = mine.held().map(|s| s.id) else { break };
        let loadout = &mut mine.0.loadout;
        let done = match moment {
            Some(when) => doings.0.happened(loadout, stack, when),
            None => doings.0.ticked(loadout, stack, tick.0.0, time.delta_secs()),
        };
        match done {
            Ok(done) => moved.extend(done),
            Err(e) => warn!("the item in the hand: {e}"),
        }
    }
    if moved.is_empty() {
        return;
    }
    has.set_changed();
    let words = |key: &str| strings.0.text(key).unwrap_or_else(|| key.to_owned());
    for Moved { item, meter, change } in moved.iter().filter(|m| m.change.warned || m.change.emptied) {
        let title = doings.0.get(item).map_or(meter, |d| &d.meters[meter].title);
        let name = items.0.get(item).map_or_else(|| item.to_string(), |i| words(&i.name));
        let told = format!("{name}: {} {}", words(title), words(if change.emptied { "meter-empty" } else { "meter-low" }));
        info!("{told}");
        if let Some(toasts) = &mut toasts {
            toasts.push(told);
        }
    }
}

/// The player hits as hard as the item in the hand lets them.
fn sharpen(has: Res<Belongings>, doings: Res<Doings>, cast: Res<Cast>, mut players: Query<&mut Combatant, With<Player>>) {
    let attack = cast.player.attack * has.held().and_then(|s| doings.number(s, DAMAGE)).unwrap_or(1.0);
    for mut player in &mut players {
        player.fighter.offense.attack = attack;
    }
}

fn shine(mut commands: Commands, has: Res<Belongings>, doings: Res<Doings>, held: Query<(Entity, Option<&Shines>), With<Held>>) {
    let now = has.held().and_then(|s| doings.number(s, LIGHT)).map(Shines);
    for (entity, _) in held.iter().filter(|(_, before)| *before != now.as_ref()) {
        match now {
            Some(shines) => _ = commands.entity(entity).insert(shines),
            // With the light the view hung on it: the next item in the hand may look the same and keep the entity.
            None => _ = commands.entity(entity).remove::<(Shines, PointLight)>(),
        }
    }
}
