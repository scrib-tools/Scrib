//! Recall anchors (travel.md "Teleport anchors and gates"): set, recall through the instant executor.

use sf_ids::PlayerId;

use crate::book::QuoteCtx;
use crate::model::{Pose, RecallAnchor, TravelCost};
use crate::plan::{PlanError, PlanRequest, TravelEffect, TravelEvent, instant_effects};
use crate::rules::GateCtx;

/// Every player's anchors, oldest first. Saved as `TravelSave::anchors` ([`RecallAnchors::as_slice`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecallAnchors {
    list: Vec<RecallAnchor>,
}

impl RecallAnchors {
    pub fn from_saved(list: Vec<RecallAnchor>) -> Self {
        Self { list }
    }

    pub fn as_slice(&self) -> &[RecallAnchor] {
        &self.list
    }

    /// The anchor becomes the player's newest; past `cap` (`travel.recall.anchors_count`) the oldest of
    /// that player goes. Returns the replaced anchors.
    pub fn set(&mut self, player: PlayerId, at: Pose, cap: u32) -> Vec<RecallAnchor> {
        self.list.push(RecallAnchor { player, at });
        let mut dropped = Vec::new();
        while self.of(player).count() > cap.max(1) as usize {
            let i = self.list.iter().position(|a| a.player == player).expect("counted above");
            dropped.push(self.list.remove(i));
        }
        dropped
    }

    /// A player's anchors, oldest first.
    pub fn of(&self, player: PlayerId) -> impl Iterator<Item = &RecallAnchor> {
        self.list.iter().filter(move |a| a.player == player)
    }

    /// The player's `back`-th newest anchor (0 = the latest).
    pub fn newest(&self, player: PlayerId, back: usize) -> Option<&RecallAnchor> {
        let mine: Vec<_> = self.of(player).collect();
        mine.len().checked_sub(back + 1).map(|i| mine[i])
    }
}

/// What a recall does: the same effects as instant travel, without followers and in 0 ms.
#[derive(Clone, Debug, PartialEq)]
pub struct RecallPlan {
    pub effects: Vec<TravelEffect>,
    pub departed: TravelEvent,
}

/// Recalls `req.player` to their `back`-th newest anchor: the gates first (a recall has no route, stops or
/// price, so only the gates that need none apply), then the shared executor with `with_followers: false`
/// and 0 ms. `req.followers` is ignored.
pub fn plan_recall(
    anchors: &RecallAnchors,
    back: usize,
    ctx: &QuoteCtx<'_>,
    req: &PlanRequest<'_>,
) -> Result<RecallPlan, PlanError> {
    let anchor = anchors.newest(req.player, back).ok_or(PlanError::Gone)?;
    let cost = TravelCost::default();
    let gate = GateCtx { network: None, from: None, to: None, route: None, cost: &cost };
    if let Some(r) = ctx.gate.check(&gate) {
        return Err(PlanError::Refused(r));
    }
    let (effects, departed) = instant_effects(ctx, req, 0, 0, anchor.at.clone(), false);
    Ok(RecallPlan { effects, departed })
}
