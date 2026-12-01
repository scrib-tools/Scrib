//! `MA8f` (Modern, owner 2026-12-01 Q2): shops whose keeper keeps hours lock at night
//! (`docs/specs/ai-adapter.md` "Schedules for vanilla NPCs", "Night locks").
//!
//! - **Which shops:** the interiors of [`ScheduleIndex::keepers`] (NPCs whose rule has a
//!   [`ScheduleRule::night_lock`](crate::schedules::ScheduleRule::night_lock)), never one in
//!   [`ScheduleIndex::always_open`] (someone serves there without such hours).
//! - **Which doors** ([`ShopDoors::build`]): the entrances, i.e. `Door` references placed outside the shop whose
//!   destination is the shop, that have **no lock of their own** (no level above 0, no key), no trap and no
//!   script (a scripted door answers activation itself: left as authored). The shop's own door out is never
//!   locked: nobody inside is shut in.
//! - **When** ([`ShopDoors::locked_at`]): while none of the shop's keepers is in one of its post windows, on the
//!   rules' own (staggered) schedule; a keeper the rules do not schedule keeps the shop open. Derived from the
//!   clock, so nothing is saved and every peer computes the same set.
//! - **Who passes:** the keepers ([`NightLock::keepers`]), like an owner passes its own locked door (`MA8g1`).

use std::collections::{BTreeMap, BTreeSet};

use mw_world::ids::{interior, placement_id, worldspace_of};
use sf_ai::{ActorKey, ScheduleRules};
use sf_calendar::CalendarView;
use sf_ids::GameInstant;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::{PlacementId, WorldspaceId};
use tes3::esp::{Cell, Door};

use crate::schedules::ScheduleIndex;

/// One night-locked entrance: its level and who passes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NightLock {
    /// The highest level among the shop's keepers' rules.
    pub level: i32,
    /// The shop's keepers' NPC ids, lowercase, sorted.
    pub keepers: Vec<String>,
}

/// The lockable entrances of every interior, by the interior's worldspace (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShopDoors(pub BTreeMap<WorldspaceId, Vec<PlacementId>>);

impl ShopDoors {
    /// Every unlocked, untrapped, unscripted `Door` reference whose destination is an interior other than its
    /// own cell, by that interior (ids sorted).
    #[must_use]
    pub fn build(db: &RecordDb) -> Self {
        let mut out: BTreeMap<WorldspaceId, Vec<PlacementId>> = BTreeMap::new();
        for (_, cell) in db.iter::<Cell>() {
            let here = worldspace_of(cell);
            for (&(source, refr_index), r) in &cell.references {
                let Some(dest) = &r.destination else { continue };
                let name = dest.cell.trim();
                if r.deleted == Some(true) || name.is_empty() {
                    continue;
                }
                let Some(door) = db.get::<Door>(&RecordId::new(&r.id)) else { continue };
                let own_lock = r.lock_level.is_some_and(|l| l > 0) || r.key.as_deref().is_some_and(|k| !k.trim().is_empty());
                let trapped = r.trap.as_deref().is_some_and(|t| !t.trim().is_empty());
                if own_lock || trapped || !door.script.trim().is_empty() {
                    continue;
                }
                let Some(to) = db.get::<Cell>(&RecordId::new(name)).filter(|c| c.is_interior()) else { continue };
                let shop = interior(&to.name);
                if shop == here {
                    continue;
                }
                out.entry(shop).or_default().push(placement_id(&db.source(SourceId(source)).name, refr_index));
            }
        }
        for doors in out.values_mut() {
            doors.sort_unstable();
        }
        Self(out)
    }

    /// The entrances locked at `t`: those of every shop in `index` none of whose keepers is at its post on
    /// `rules` (module docs).
    #[must_use]
    pub fn locked_at(
        &self,
        index: &ScheduleIndex,
        rules: &dyn ScheduleRules,
        cal: &CalendarView,
        t: GameInstant,
    ) -> BTreeMap<PlacementId, NightLock> {
        // Shop -> (a keeper is on post, level, keepers).
        let mut shops: BTreeMap<&WorldspaceId, (bool, i32, BTreeSet<&str>)> = BTreeMap::new();
        for (actor, k) in &index.keepers {
            if index.always_open.contains(&k.shop) {
                continue;
            }
            let on_post = on_post(rules, cal, t, *actor, &k.open);
            let shop = shops.entry(&k.shop).or_insert((false, 0, BTreeSet::new()));
            shop.0 |= on_post;
            shop.1 = shop.1.max(k.level);
            shop.2.insert(&k.npc);
        }
        let mut out = BTreeMap::new();
        for (shop, (open, level, keepers)) in shops {
            if open {
                continue;
            }
            let lock = NightLock { level, keepers: keepers.into_iter().map(str::to_owned).collect() };
            for door in self.0.get(shop).into_iter().flatten() {
                out.insert(*door, lock.clone());
            }
        }
        out
    }
}

/// Whether `actor` is in one of its `open` windows at `t`; an actor the rules do not schedule counts as on post.
fn on_post(rules: &dyn ScheduleRules, cal: &CalendarView, t: GameInstant, actor: ActorKey, open: &[usize]) -> bool {
    rules.schedule_of(actor).is_none_or(|s| s.active_window(cal, t).is_some_and(|w| open.contains(&w.index)))
}
