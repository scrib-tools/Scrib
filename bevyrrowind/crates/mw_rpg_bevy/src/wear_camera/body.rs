//! The mouse on the body of the Wear view: which worn item is under it, and which places the body covers, for the screen's
//! drag and drop (`sf_ui_screens` `BodyAsk`). The stage knows the records it draws; here they become the player's stacks.

use std::time::Instant;

use bevy_ecs::prelude::*;
use bevy_ui::ComputedNode;
use sf_records::RecordId;
use sf_rpg::StackId;
use sf_stage_bevy::{StageAsk, StageLens};
use sf_ui_screens::{BodyAsk, InventoryScreen, WearStage};

/// The equipped stack of `owner`, a wearable's or a held item's record on the body.
fn stack_of(screen: &InventoryScreen, owner: &RecordId) -> Option<StackId> {
    let item = mw_actors::wearable_item(owner);
    screen.view.rows().iter().find(|(_, row)| row.is_equipped() && row.stack.item == item).map(|(id, _)| *id)
}

/// The question that has no answer yet, and the cameras the body's places were told for and were seen through a frame ago.
#[derive(Default)]
pub(crate) struct Told {
    waiting: Option<BodyAsk>,
    through: Option<StageLens>,
    last: Option<StageLens>,
}

/// Answers the screen's questions: one look at the posed body each. One asked before the stage has its camera or the body is
/// prepared waits for them. A drag that began while the camera was on its way gets the places once more when it stands.
pub(crate) fn answer(
    mut asks: MessageReader<BodyAsk>,
    mut screens: Query<(Entity, &mut InventoryScreen, &WearStage)>,
    sizes: Query<&ComputedNode>,
    stages: StageAsk,
    mut told: Local<Told>,
) {
    let aspect = |stage: Entity| sizes.get(stage).map_or(1.0, |n| n.size().x / n.size().y.max(1.0));
    let newest = asks.read().last().copied();
    if let Some(ask) = newest.or(told.waiting.take())
        && let Ok((_, mut screen, nodes)) = screens.get_mut(ask.screen)
    {
        let started = Instant::now();
        if let Some(seen) = stages.look(nodes.stage) {
            let owner = ask.at.and_then(|at| seen.item_at(at));
            let piece = owner.as_ref().and_then(|o| stack_of(&screen, o));
            screen.answer_body(piece, Some(seen.area(aspect(nodes.stage))));
            told.through = stages.lens(nodes.stage);
            bevy_log::debug!("the body was asked at {:?}: {owner:?}, {:.2} ms", ask.at, started.elapsed().as_secs_f32() * 1000.0);
        } else {
            if newest.is_some() {
                screen.body_not_ready();
            }
            told.waiting = Some(ask);
        }
    }
    for (_, mut screen, nodes) in &mut screens {
        if screen.dragged().is_none() {
            continue;
        }
        let Some(now) = stages.lens(nodes.stage) else { continue };
        let stands = told.last.is_some_and(|l| l.same(&now));
        told.last = Some(now);
        if stands
            && !told.through.is_some_and(|l| l.same(&now))
            && let Some(seen) = stages.look(nodes.stage)
        {
            screen.place_body(Some(seen.area(aspect(nodes.stage))));
            told.through = Some(now);
        }
    }
}
