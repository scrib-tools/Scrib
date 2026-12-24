//! Making at a table without its window: what one has in the hand is thrown in with the use key; with nothing fitting in the hand
//! the same key throws in what lies near, and with nothing there either it makes something of what is in. Which verb a table offers
//! is its record's (`objects.ron`), by three state tags kept here. The rules are the engine's (`sf_crafting::Pot`); what is in lies
//! with the level's changes, so a save has it.

use std::sync::PoisonError;

use bevy::prelude::*;
use sf_crafting::{Maker, Pot, Refusal};
use sf_death_bevy::DeathSystems;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, InteractionStateTags, UseApproved};
use sf_save_bevy::sf_save::{decode, encode};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world::{Placement, PlacementId, PlacementOverlay};
use sf_world_bevy::WorldOverlay;

use crate::Feel;
use crate::death::alive;
use crate::items::{self, Authored, Belongings, Items, Lying};
use crate::making::{Book, Stands, Tables, Words};

/// The verbs this module runs; their words are records.
const THROW_IN: &str = "throw-in"; // content: code (a verb this module runs)
const GATHER: &str = "gather"; // content: code (a verb this module runs)
const MIX: &str = "mix"; // content: code (a verb this module runs)
/// The state tag of a table that takes what is in the player's hand; records test it in `requires`.
pub(crate) const TAKES: &str = "pot.takes"; // content: code (a state kept here)
/// The same for one that takes something lying near it.
pub(crate) const NEAR: &str = "pot.near"; // content: code (a state kept here)
/// The same for one with something in it.
pub(crate) const FILLED: &str = "pot.filled"; // content: code (a state kept here)
/// Whose words what is in a table are in the overlay.
const IN: &str = "sample/in"; // content: code (a key of the save)

pub(crate) fn add(app: &mut App) {
    let changed = resource_changed::<Belongings>.or_else(resource_changed::<WorldOverlay>).or_else(any_match_filter::<Added<Stands>>);
    // What `act` throws in is gone, and what lies there is what the overlay says, before `tag` looks.
    let act = act.run_if(on_message::<UseApproved>).run_if(alive).after(DeathSystems).before(items::lay);
    app.add_systems(Update, (act, tag.run_if(changed).after(items::lay)).chain().after(ActivationSystems::Default));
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

/// Of `lying`, what is near enough to `table` to go in, the nearest first. No made thing with powers on it, which would be lost:
/// that one goes in by hand alone.
fn near<'a>(table: &Stands, world: &PlacementOverlay, lying: impl Iterator<Item = &'a Placement>) -> Vec<&'a Placement> {
    let far = |thing: &Placement| table.at.delta(thing.transform.pos).length();
    let mut near: Vec<_> = lying.filter(|p| far(p) < f64::from(table.near) && items::plain(world, p)).collect();
    near.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)));
    near
}

#[allow(clippy::too_many_arguments)] // system parameters
fn act(
    mut uses: MessageReader<UseApproved>,
    stands: Query<&Stands>,
    lying: Query<&Lying>,
    authored: Res<Authored>,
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
    let [throw_in, gather, mix] = [THROW_IN, GATHER, MIX].map(TagId::of);
    let inside = |pot: &Pot| format!("{} {}", words.say("making-in"), pot.things().iter().map(|i| words.item(i)).collect::<Vec<_>>().join(", "));
    for used in uses.read() {
        let Some(verb) = used.verb.filter(|v| [throw_in, gather, mix].contains(v)) else { continue };
        let Some(table) = stands.iter().find(|t| t.placement.0 == used.activation.target.0) else { continue };
        let mut pot = pot(&overlay, table.placement);
        let done = if verb == throw_in {
            let Some(held) = has.held().map(|s| s.id) else { continue };
            pot.throw_in(making, &table.way, held, &mut has.0.loadout).map(|()| inside(&pot))
        } else if verb == gather {
            let mut world = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
            let there = near(table, &world, lying.iter().map(|l| &l.0).filter(|p| items::lies(&world, &authored, p)));
            let went = pot.gather(making, &table.way, there.into_iter().map(|p| (p.id, p.base.id.clone())));
            for id in &went {
                world.remove(*id);
            }
            if went.is_empty() { Err(Refusal::Gone) } else { Ok(inside(&pot)) }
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

/// Each table's tags follow the hand, what lies near and what is in it.
fn tag(stands: Query<&Stands>, lying: Query<&Lying>, tables: Res<Tables>, has: Res<Belongings>, overlay: Res<WorldOverlay>, mut tags: ResMut<InteractionStateTags>) {
    for table in &stands {
        let pot = pot(&overlay, table.placement);
        let takes = |item| pot.takes(&tables.making, &table.way, item).is_ok();
        let lies = near(table, &overlay.0.read().unwrap_or_else(PoisonError::into_inner), lying.iter().map(|l| &l.0)).iter().any(|p| takes(&p.base.id));
        let now = [(TAKES, has.held().is_some_and(|held| takes(&held.item))), (NEAR, lies), (FILLED, !pot.things().is_empty())];
        tags.set(table.placement, now.into_iter().filter(|(_, on)| *on).map(|(tag, _)| TagId::of(tag)));
    }
}
