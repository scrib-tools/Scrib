//! What the on-sight Fight check and the flee rating read of an actor, kept current (`MA10a`; `mw_walkers_bevy` `fight_sight`, "Input" and
//! "Disposition"), as `OpenMW`'s `getFightTerm` (`apps/openmw/mwmechanics/combat.cpp` @ 4e718b50, :556-565) reads it.
//! Each fixed tick, before the check puts anyone on watch; written only when it changed:
//!
//! - **Fight**: [`FightSetting::fight`] becomes the *modified* Fight of the actor's sheet (`getAiSetting(Fight).getModified()`),
//!   so `SetFight`, `ModFight` and a taunt count. An NPC or a creature; an actor without a sheet keeps its record's value.
//! - **Flee**: [`FightSetting::flee`] likewise, so `SetFlee`, `ModFlee` and an intimidation count (`flee_rating`;
//!   `vanillaRateFlee`, `apps/openmw/mwmechanics/aicombataction.cpp` @ 5f3aafb, :457-488, reads the modified Flee).
//! - **Disposition**: a registered NPC's [`FightSetting::disposition`] becomes [`Rpg::disposition_toward`] the host (the
//!   dialogue's model: race, Personality, faction standing, bounty, `ModDisposition`); a creature's stays 50.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_rpg::MwSheets;
use sf_rpg::{ActorKey, PlayerId};
use mw_walkers_bevy::fight_sight::{FightSetting, FightSettingSystems};
use sf_character_bevy::CharacterPlacement;

use super::{DialogueSheets, Rpg, key};

/// Adds the copy (the dialogue plugin does; a test of who attacks adds it alone).
pub fn add(app: &mut App) {
    app.add_systems(FixedUpdate, derive_fight_setting.in_set(FightSettingSystems));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn derive_fight_setting(
    rpg: Option<Res<Rpg>>,
    sheets: DialogueSheets,
    mut actors: Query<(Entity, Option<&CharacterPlacement>, &mut FightSetting)>,
) {
    let Some(rpg) = rpg else { return };
    for (e, placement, mut setting) in &mut actors {
        let actor = key(e, placement);
        if let Some((fight, flee)) = sheet_ratings(&sheets, actor)
            && (setting.fight, setting.flee) != (fight, flee)
        {
            (setting.fight, setting.flee) = (fight, flee);
        }
        if !setting.npc {
            continue;
        }
        let Some(d) = rpg.disposition_toward(actor, &sheets, PlayerId::HOST) else { continue };
        if setting.disposition != d {
            setting.disposition = d;
        }
    }
}

/// `actor`'s modified Fight and Flee; `None`: it has no sheet (or the game has no stats).
#[allow(clippy::cast_possible_truncation, reason = "AI settings are whole numbers stored as f32 on the sheet")]
fn sheet_ratings(sheets: &DialogueSheets, actor: ActorKey) -> Option<(i32, i32)> {
    let t = sheets.table()?;
    let [_, fight, flee, _] = t.idx.ai_settings;
    let sheet = sheets.actor(actor)?.view(&t.table);
    Some((sheet.modified(fight) as i32, sheet.modified(flee) as i32))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_records::{RecordDb, RecordId};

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
        app.insert_resource(rpg).add_systems(bevy_app::Update, derive_fight_setting);
        app.update();
        assert_eq!(app.world().get::<FightSetting>(e).unwrap().disposition, 80, "derived, not the record's 10");
        assert_eq!(app.world().get::<FightSetting>(creature).unwrap().disposition, 50, "a creature stays 50");
    }
}
