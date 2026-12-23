//! Reports reach Morrowind's bounty (crime roadmap `LW9b`; crime-adapter.md "Bounty stats (`LW9b`)",
//! "Jurisdictions (A3b)"; superfargoth `crime.md` "Reports and recognition").
//!
//! - **Rules** ([`law_rules`]): the host's `CrimeLawRules` with Morrowind's offence table
//!   (`mw_crime::mw_offence_table` from the install's GMSTs) and the timeout policy of the preset (Modern
//!   `Cancel`, Classic `Deliver`).
//! - **Where the player is** ([`MwJurisdictions`]): every cell resolved once at load
//!   (`MwJurisdictionMap::from_records`); the current jurisdiction is the one at the player's place (the
//!   arrest session's and the dialogue law actor's come with LW14 and DQ-15).
//! - **Bounty in** ([`sync_bounties`], each fixed tick after the stat commands, before the reports): the
//!   current jurisdiction into `CrimeView::current` (`LW-AI1`: "wanted" reads its bounty), the
//!   player's counters (`bounty.<id>` in Modern, `bounty` in Classic) into `CrimeView::bounties`, and
//!   Modern's single `bounty` kept as the current jurisdiction's ([`mw_crime::MwBountyMirror`]: a script's
//!   `SetPCCrimeLevel` goes into the current counter, a move into another authority shows its bounty).
//! - **Bounty out** ([`apply_law_effects`], after the reports): `LawEffect(SetBounty)` into the
//!   jurisdiction's counter (and into `bounty` when it is the current one), as `StatOp::CounterSet` stat
//!   commands; `LawEffect(Pardon)` is logged (the witnesses' calm-down is the AI lane's). One `crime: bounty`
//!   line per change.
//! - **Not here**: the assess system (`mw_assess` over the AI lane's `WitnessQuery`, `AiWitnesses`): no
//!   witness query on this branch until the AI merge.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_crime::{MwBountyMirror, MwCrimeGmst, MwJurisdictionMap, bounty_stat_of, mw_offence_table};
use mw_game_core::player::PlayerCharacter;
use sf_crime::{CrimeEffect, JurisdictionId, JurisdictionRules, TimeoutPolicy};
use sf_crime_bevy::{CrimeLawRules, CrimeView, LawEffect};
use sf_ids::PlayerId;
use sf_records::RecordDb;
use sf_stats_bevy::sf_stats::{CauseKind, StatIdx, StatKey, StatOp, StatOwner, StatTable};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};

/// Every cell's jurisdiction (module docs).
#[derive(Resource, Clone)]
pub struct MwJurisdictions(pub Arc<MwJurisdictionMap>);

impl MwJurisdictions {
    /// Resolves the records' cells with vanilla's rows; `classic`: one jurisdiction, `bounty`.
    #[must_use]
    pub fn from_records(db: &RecordDb, classic: bool) -> Self {
        Self(Arc::new(MwJurisdictionMap::from_records(db, mw_crime::MwJurisdictionRows::vanilla(), classic)))
    }

    /// The stat a jurisdiction's bounty lives in, in `table` (`None`: no such row or stat).
    #[must_use]
    pub fn stat(&self, table: &StatTable, j: &JurisdictionId) -> Option<StatIdx> {
        bounty_stat_of(&self.0.rows, j, self.0.classic).and_then(|k| table.idx(&k))
    }
}

/// The host's law rules for Morrowind (module docs).
#[must_use]
pub fn law_rules(gmst: &MwCrimeGmst, classic: bool) -> CrimeLawRules {
    CrimeLawRules {
        offences: mw_offence_table(gmst),
        // tunables: const (preset rule: crime-adapter.md Options `report_cancel`; Classic is A8)
        on_timeout: if classic { TimeoutPolicy::Deliver } else { TimeoutPolicy::Cancel },
        ..CrimeLawRules::default()
    }
}

/// The mirror's state and the jurisdiction it last saw the player in. Marked as changed only when it is: a change is one
/// more step (`crate::rest`).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MwBountyState {
    pub mirror: MwBountyMirror,
    pub current: Option<JurisdictionId>,
}

/// The single value every single-value reader reads (`MwIdx::bounty`, the `bounty` role).
pub(crate) fn single_stat(table: &StatTable) -> Option<StatIdx> {
    table.idx(&StatKey::new(mw_crime::CLASSIC_BOUNTY))
}

#[allow(clippy::cast_possible_truncation)] // bounty is a whole number kept as f32 on the sheet
pub(crate) fn whole(v: f32) -> i32 {
    v.trunc() as i32
}

#[allow(clippy::cast_precision_loss)] // bounties stay far below 2^24
fn set(owner: StatOwner, stat: StatIdx, value: i32) -> StatCommand {
    StatCommand::new(owner, CauseKind::Rules, vec![StatOp::CounterSet { stat, value: value as f32 }])
}

/// Bounty in (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn sync_bounties(
    mut view: ResMut<CrimeView>,
    map: Res<MwJurisdictions>,
    table: Option<Res<StatTableRes>>,
    mut state: ResMut<MwBountyState>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut out: MessageWriter<StatCommand>,
) {
    view.bounties.clear();
    let Some(player) = view.player(PlayerId::HOST).cloned() else {
        view.current.clear();
        return;
    };
    let current = map.0.at(&player.place);
    view.current.insert(PlayerId::HOST, current.clone());
    let (Some(table), Some((character, player_stats))) = (table, sheets.iter().next()) else { return };
    let table = &table.0;
    let owner = StatOwner::Player(character.key);
    let value = |j: &JurisdictionId| map.stat(table, j).map_or(0, |i| whole(player_stats.sheet.view(table).modified(i)));
    let mut bounties: Vec<(JurisdictionId, i32)> = if map.0.classic {
        vec![(map.0.rows.default.clone(), value(&map.0.rows.default))]
    } else {
        map.0.rows.defs.iter().map(|d| (d.id.clone(), value(&d.id))).collect()
    };
    let mut next = state.clone();
    if !map.0.classic
        && let Some(single) = single_stat(table)
    {
        let step = next.mirror.step(&current, whole(player_stats.sheet.view(table).modified(single)), value);
        if let Some((j, v)) = step.fold {
            if let Some(i) = map.stat(table, &j) {
                out.write(set(owner, i, v));
            }
            if let Some(b) = bounties.iter_mut().find(|b| b.0 == j) {
                b.1 = v;
            }
        }
        if let Some(v) = step.single {
            out.write(set(owner, single, v));
        }
    }
    next.current = Some(current);
    state.set_if_neq(next);
    view.bounties.extend(bounties.into_iter().filter(|b| b.1 != 0).map(|(j, v)| ((PlayerId::HOST, j), v)));
}

/// Bounty out (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn apply_law_effects(
    mut effects: MessageReader<LawEffect>,
    map: Res<MwJurisdictions>,
    table: Option<Res<StatTableRes>>,
    mut state: ResMut<MwBountyState>,
    characters: Query<&PlayerCharacter>,
    mut out: MessageWriter<StatCommand>,
) {
    let (Some(table), Some(character)) = (table, characters.iter().next()) else {
        effects.clear();
        return;
    };
    let table = &table.0;
    let owner = StatOwner::Player(character.key);
    for LawEffect(e) in effects.read() {
        match e {
            CrimeEffect::SetBounty { player, jurisdiction, value } => {
                // Other players' sheets are not in the game yet (co-op).
                if *player != PlayerId::HOST {
                    continue;
                }
                let Some(i) = map.stat(table, jurisdiction) else { continue };
                info!("crime: bounty {} = {value}", jurisdiction.0.as_str());
                out.write(set(owner, i, *value));
                if !map.0.classic
                    && state.current.as_ref() == Some(jurisdiction)
                    && let Some(single) = single_stat(table)
                {
                    out.write(set(owner, single, *value));
                    state.mirror.wrote(*value);
                }
            }
            CrimeEffect::Pardon(p) => info!("crime: pardon {p:?}"),
            _ => {}
        }
    }
}
