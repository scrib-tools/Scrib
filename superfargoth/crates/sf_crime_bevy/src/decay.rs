//! The daily bounty decay on the host (`docs/specs/crime.md` "Jurisdictions, bounty and heat";
//! slice `LW5d`). A bounty cools with time (RDR2): each game day passed lowers it by the
//! jurisdiction's `decay_per_day`, never below its `murder_floor` while a murder is on that
//! jurisdiction's ledger ([`sf_crime::decay`]; Classic jurisdictions have no decay).
//!
//! - **Clock** ([`CrimeDecayClock`]): the last [`CrimeView::day`] seen. The first day seen only
//!   starts it; a later day decays `day - last` days at once (a rest, a wait, a jail stay); an
//!   earlier day restarts it there. Not saved: `crime_load` restarts it at the loaded day.
//! - **Decay** ([`decay_bounties`], [`CrimeHostSystems::Arrest`] after the arrests): every bounty
//!   of a player in the view, from the newest value: this tick's `LawEffect(SetBounty)` (a
//!   delivery or a settlement the game has not applied yet), else the game's. A lowered bounty is
//!   one more `LawEffect(SetBounty)`, the stream the game already writes into its bounty stats.
//!
//! [`CrimeHostSystems::Arrest`]: crate::CrimeHostSystems::Arrest

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use sf_crime::{CrimeEffect, JurisdictionId, decay};
use sf_ids::PlayerId;

use crate::arrest::{CrimeArrestSettings, CrimeJurisdictions};
use crate::host::CrimeView;
use crate::reports::{CrimeLaw, LawEffect};

/// The last game day the decay saw (module docs). Not saved.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrimeDecayClock {
    pub last_day: Option<u32>,
}

/// Lowers every bounty by the days passed since the last tick (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn decay_bounties(
    view: Res<CrimeView>,
    law: Res<CrimeLaw>,
    jurisdictions: Res<CrimeJurisdictions>,
    settings: Res<CrimeArrestSettings>,
    mut clock: ResMut<CrimeDecayClock>,
    mut effects: ResMut<Messages<LawEffect>>,
    mut cursor: Local<MessageCursor<LawEffect>>,
) {
    // This tick's bounty writes, newest last: the base a same-tick decay starts from.
    let mut latest: BTreeMap<(PlayerId, JurisdictionId), i32> = BTreeMap::new();
    for LawEffect(e) in cursor.read(&effects) {
        if let CrimeEffect::SetBounty { player, jurisdiction, value } = e {
            latest.insert((*player, jurisdiction.clone()), *value);
        }
    }
    let day = view.day;
    if clock.last_day == Some(day) {
        return;
    }
    let last = clock.last_day.replace(day);
    let Some(days) = last.and_then(|l| day.checked_sub(l)) else { return };

    let mut keys: Vec<_> = view.bounties.keys().chain(latest.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let (player, j) = &key;
        if view.player(*player).is_none() {
            continue;
        }
        let bounty = latest.get(&key).or_else(|| view.bounties.get(&key)).copied().unwrap_or(0);
        let jurisdiction = jurisdictions.get(j, &settings);
        let murder = jurisdictions.murder_on_record(law.ledger(*player, j));
        let value = decay(&jurisdiction, bounty, days, murder);
        if value != bounty {
            effects.write(LawEffect(CrimeEffect::SetBounty { player: *player, jurisdiction: j.clone(), value }));
        }
    }
}
