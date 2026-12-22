//! An NPC's on-sight Fight check reads its derived disposition toward the player (`MA10a`; `mw_walkers_bevy`
//! `fight_sight`, "Disposition"): `OpenMW`'s `getFightTerm` (`apps/openmw/mwmechanics/combat.cpp`, master 34994ca6)
//! takes `getDerivedDisposition(actor)` for an NPC, 50 for a creature. Each fixed tick, before the check, every
//! registered NPC's [`FightSetting::disposition`] becomes [`Rpg::disposition_toward`] the host (the dialogue's model:
//! race, Personality, faction standing, bounty, `ModDisposition`); written only when it changed.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_rpg::PlayerId;
use mw_walkers_bevy::fight_sight::{FightSetting, FightSightSystems};
use sf_character_bevy::CharacterPlacement;

use super::{DialogueSheets, Rpg, key};

pub(super) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, derive_fight_disposition.before(FightSightSystems));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn derive_fight_disposition(
    rpg: Option<Res<Rpg>>,
    sheets: DialogueSheets,
    mut actors: Query<(Entity, Option<&CharacterPlacement>, &mut FightSetting)>,
) {
    let Some(rpg) = rpg else { return };
    for (e, placement, mut setting) in &mut actors {
        if !setting.npc {
            continue;
        }
        let Some(d) = rpg.disposition_toward(key(e, placement), &sheets, PlayerId::HOST) else { continue };
        if setting.disposition != d {
            setting.disposition = d;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_records::{RecordDb, RecordId};
    use sf_rpg::ActorKey;

    use super::*;

    /// A town NPC whose record disposition is low but whose disposition toward the player was raised
    /// (`ModDisposition`; without stats the model is record + changes) reaches the Fight check with the raised value.
    #[test]
    fn the_fight_check_reads_the_derived_disposition_not_the_record_one() {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let mut npc = tes3::esp::Npc { id: "fd_townsman".into(), name: "Tam".into(), ..Default::default() };
        npc.data.disposition = 10;
        db.define(src, RecordId::new("fd_townsman"), npc).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        let mut app = App::new();
        let e = app.world_mut().spawn(FightSetting { fight: 70, flee: 0, disposition: 10, npc: true, ignore_height: false }).id();
        let creature = app.world_mut().spawn(FightSetting { fight: 90, flee: 0, disposition: 50, npc: false, ignore_height: false }).id();
        let k: ActorKey = key(e, None);
        assert!(rpg.add_actor(k, &RecordId::new("fd_townsman"), "Balmora"));
        rpg.state.npcs.set(k, 10, 80);
        app.insert_resource(rpg).add_systems(bevy_app::Update, derive_fight_disposition);
        app.update();
        assert_eq!(app.world().get::<FightSetting>(e).unwrap().disposition, 80, "derived, not the record's 10");
        assert_eq!(app.world().get::<FightSetting>(creature).unwrap().disposition, 50, "a creature stays 50");
    }
}
