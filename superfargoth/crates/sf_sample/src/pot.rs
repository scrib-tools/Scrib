//! Making at a table without its window: what one has in the hand is thrown in with the use key, and with nothing fitting in the
//! hand the same key makes something of what is in. Which verb a table offers is its record's (`objects.ron`), by two state tags
//! kept here. The rules are the engine's (`sf_crafting::Pot`); what is in lies with the level's changes, so a save has it.

use std::sync::PoisonError;

use bevy::prelude::*;
use sf_crafting::{Maker, Pot};
use sf_death_bevy::DeathSystems;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, InteractionStateTags, UseApproved};
use sf_save_bevy::sf_save::{decode, encode};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;

use crate::Feel;
use crate::death::alive;
use crate::items::{Belongings, Items};
use crate::making::{Book, Stands, Tables, Words};

/// The verbs this module runs; their words are records.
const THROW_IN: &str = "throw-in"; // content: code (a verb this module runs)
const MIX: &str = "mix"; // content: code (a verb this module runs)
/// The state tag of a table that takes what is in the player's hand; records test it in `requires`.
pub(crate) const TAKES: &str = "pot.takes"; // content: code (a state kept here)
/// The same for one with something in it.
pub(crate) const FILLED: &str = "pot.filled"; // content: code (a state kept here)
/// Whose words what is in a table are in the overlay.
const IN: &str = "sample/in"; // content: code (a key of the save)

pub(crate) fn add(app: &mut App) {
    let changed = resource_changed::<Belongings>.or_else(resource_changed::<WorldOverlay>).or_else(any_match_filter::<Added<Stands>>);
    app.add_systems(Update, (act.run_if(on_message::<UseApproved>).run_if(alive).after(DeathSystems), tag.run_if(changed)).chain().after(ActivationSystems::Default));
}

fn pot(overlay: &WorldOverlay, table: PlacementId) -> Pot {
    let kept = overlay.0.read().unwrap_or_else(PoisonError::into_inner).state(table, IN).map(decode::<Pot>);
    kept.transpose().unwrap_or_else(|e| {
        warn!("what is in {table:?} cannot be read: {e}");
        None
    }).unwrap_or_default()
}

fn keep(overlay: &mut ResMut<WorldOverlay>, table: PlacementId, pot: &Pot) {
    {
        let mut world = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        if pot.things().is_empty() { world.clear_state(table, IN) } else { world.set_state(table, IN, encode(pot)) }
    }
    overlay.set_changed();
}

#[allow(clippy::too_many_arguments)] // system parameters
fn act(
    mut uses: MessageReader<UseApproved>,
    stands: Query<&Stands>,
    tables: Res<Tables>,
    feel: Res<Feel>,
    items: Res<Items>,
    strings: Res<UiLocalizer>,
    mut has: ResMut<Belongings>,
    mut book: ResMut<Book>,
    mut overlay: ResMut<WorldOverlay>,
    mut toasts: Option<ResMut<Toasts>>,
) {
    let (making, words) = (&tables.making, Words { strings: &strings.0, items: &items });
    let [throw_in, mix] = [THROW_IN, MIX].map(TagId::of);
    for used in uses.read() {
        let Some(verb) = used.verb.filter(|v| *v == throw_in || *v == mix) else { continue };
        let Some(table) = stands.iter().find(|t| t.placement.0 == used.activation.target.0) else { continue };
        let mut pot = pot(&overlay, table.placement);
        let done = if verb == throw_in {
            let Some(held) = has.held().map(|s| s.id) else { continue };
            pot.throw_in(making, &table.way, held, &mut has.0.loadout).map(|()| {
                let things = pot.things().iter().map(|i| words.item(i)).collect::<Vec<_>>().join(", ");
                format!("{} {things}", words.say("making-in"))
            })
        } else {
            let maker = Maker { skill: feel.skill, table: table.factor };
            pot.make(making, &table.way, maker, &mut has.0.loadout, &mut book.0).map(|done| words.made(&done))
        };
        let told = match done {
            Ok(told) => {
                keep(&mut overlay, table.placement, &pot);
                told
            }
            Err(why) => words.refused(why),
        };
        info!("{told}");
        if let Some(toasts) = &mut toasts {
            toasts.push(told);
        }
    }
}

/// Each table's tags follow the hand and what is in it.
fn tag(stands: Query<&Stands>, tables: Res<Tables>, has: Res<Belongings>, overlay: Res<WorldOverlay>, mut tags: ResMut<InteractionStateTags>) {
    for table in &stands {
        let pot = pot(&overlay, table.placement);
        let takes = has.held().is_some_and(|held| pot.takes(&tables.making, &table.way, &held.item).is_ok());
        let now = [(TAKES, takes), (FILLED, !pot.things().is_empty())];
        tags.set(table.placement, now.into_iter().filter(|(_, on)| *on).map(|(tag, _)| TagId::of(tag)));
    }
}
