//! The quick-reply panel's feed (quick-replies.md "Presentation", DQ-39d): the host player's open
//! offer becomes a [`ReplyPanel`] on the HUD (`sf_ui_screens` [`ReplyPanelView`]), its labels
//! from the pack's text ([`Rpg::reply_text`]), and every offer end ([`ReplyResolved`]) reaches
//! it, so a pick stays highlighted, an ignore fades and a cancel closes. The bar runs on the
//! host's [`DialogueTick`]. The keys are the host's (`replies.rs`, context [`CONTEXT`]); the
//! panel only shows them.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_rpg::PlayerId;
use sf_rpg::replies::{ReplyOffers, ReplyResolved};
use sf_rpg::rules::DialogueTick;
use sf_rpg_ui::ReplyPanel;
use sf_ui_screens::{ReplyPanelView, ScreenSystems};

use super::Rpg;
use super::replies::{CONTEXT, ReplySettings};

/// Registers the feed (called by `replies::add`).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<ReplyPanelView>().add_systems(Update, feed_panel.before(ScreenSystems::Sync));
}

/// Offer ends first (a replaced offer's cancel closes the old panel), then a new offer opens a
/// new panel; the tick follows the host's. The view is written only when something changed.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn feed_panel(
    mut view: ResMut<ReplyPanelView>,
    mut ends: MessageReader<ReplyResolved>,
    offers: Option<Res<ReplyOffers>>,
    tick: Option<Res<DialogueTick>>,
    settings: Res<ReplySettings>,
    rpg: Option<Res<Rpg>>,
) {
    for end in ends.read() {
        if let Some(panel) = view.panel.as_mut() {
            let mut next = panel.clone();
            next.resolved(end);
            if next != *panel {
                *panel = next;
            }
        }
    }
    if let Some(now) = tick.as_deref()
        && view.now != *now
    {
        view.now = *now;
    }
    if view.context != CONTEXT {
        CONTEXT.clone_into(&mut view.context);
    }
    let Some(offer) = offers.as_deref().and_then(|o| o.current(PlayerId::HOST)) else { return };
    if let Some(panel) = view.panel.as_ref().filter(|p| p.offer() == offer.id) {
        let mut next = panel.clone();
        if next.refresh(offer) {
            view.panel = Some(next);
        }
        return;
    }
    let label = |line: &sf_rpg::rules::LineRef| rpg.as_deref().and_then(|r| r.reply_text(line)).map(str::to_owned);
    let key = |action: &str| action.trim_start_matches("reply_").to_owned();
    view.panel = Some(ReplyPanel::new(offer, &label, &key, settings.confirm_s));
}
