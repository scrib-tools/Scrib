//! What the on-sight Fight check and the flee rating read of an actor, kept current (`MA10a`; `mw_walkers_bevy` `fight_sight`, "Input" and
//! "Disposition"), as `OpenMW`'s `getFightTerm` (`apps/openmw/mwmechanics/combat.cpp` @ 4e718b50, :556-565) reads it.
//! Each fixed tick, before the check puts anyone on watch; written only when it changed. Fight and Flee are two reads of the
//! sheet; the disposition is worked out for everyone when the RPG state or the player's standing
//! ([`mw_rpg::player_standing`]) changed, else only for an actor whose setting is new or was written by somebody else, or
//! who was away (`Disabled`: the parked exterior while the player is indoors) when everyone's was worked out:
//!
//! - **Fight**: [`FightSetting::fight`] becomes the *modified* Fight of the actor's sheet (`getAiSetting(Fight).getModified()`),
//!   so `SetFight`, `ModFight` and a taunt count. An NPC or a creature; an actor without a sheet keeps its record's value.
//! - **Flee**: [`FightSetting::flee`] likewise, so `SetFlee`, `ModFlee` and an intimidation count (`flee_rating`;
//!   `vanillaRateFlee`, `apps/openmw/mwmechanics/aicombataction.cpp` @ 5f3aafb, :457-488, reads the modified Flee).
//! - **Disposition**: a registered NPC's [`FightSetting::disposition`] becomes [`Rpg::disposition_toward`] the host (the
//!   dialogue's model: race, Personality, faction standing, bounty, `ModDisposition`); a creature's stays 50.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use mw_rpg::{MwSheets, PlayerStanding, player_standing};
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
    away: Query<Entity, (With<FightSetting>, With<Disabled>)>,
    mut missed: Local<EntityHashSet>,
    mut last: Local<Option<PlayerStanding>>,
) {
    let Some(rpg) = rpg else { return };
    let standing = player_standing(&sheets, PlayerId::HOST);
    let everyone = rpg.is_changed() || *last != standing;
    *last = standing;
    if everyone {
        missed.clear();
        missed.extend(&away);
    }
    for (e, placement, mut setting) in &mut actors {
        let actor = key(e, placement);
        // Before the writes below, which count as changes too.
        let look = everyone || setting.is_changed() || (!missed.is_empty() && missed.remove(&e));
        if let Some((fight, flee)) = sheet_ratings(&sheets, actor)
            && (setting.fight, setting.flee) != (fight, flee)
        {
            (setting.fight, setting.flee) = (fight, flee);
        }
        if !setting.npc || !look {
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

    use super::super::{DispositionCtx, DispositionModel};
    use super::*;

    /// Record and changes, counting how often it was asked.
    struct Counting(Arc<std::sync::atomic::AtomicU32>);

    impl DispositionModel for Counting {
        fn disposition(&self, cx: &DispositionCtx<'_>) -> i32 {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            cx.base + cx.modifier
        }
    }

    /// Nothing changed: nobody's disposition is worked out. A changed RPG state asks for everyone, a newcomer for one.
    #[test]
    fn dispositions_rest_until_something_they_read_changed() {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let npc = tes3::esp::Npc { id: "fd_townsman".into(), name: "Tam".into(), ..Default::default() };
        db.define(src, RecordId::new("fd_townsman"), npc).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
        rpg.content.disposition = Box::new(Counting(asked.clone()));
        let mut app = App::new();
        let setting = FightSetting { fight: 30, flee: 0, disposition: 50, npc: true, ignore_height: false };
        let people: Vec<Entity> = (0..20).map(|_| app.world_mut().spawn(setting).id()).collect();
        let late = app.world_mut().spawn_empty().id();
        for e in people.iter().chain([&late]) {
            assert!(rpg.add_actor(key(*e, None), &RecordId::new("fd_townsman"), ""));
        }
        app.insert_resource(rpg).add_systems(bevy_app::Update, derive_fight_setting);
        let took = |app: &mut App, frames: u32| {
            asked.store(0, std::sync::atomic::Ordering::Relaxed);
            (0..frames).for_each(|_| app.update());
            asked.load(std::sync::atomic::Ordering::Relaxed)
        };
        assert_eq!(took(&mut app, 1), 20, "everyone once");
        assert_eq!(took(&mut app, 100), 0, "a hundred ticks with nothing changed");
        app.world_mut().entity_mut(late).insert(setting);
        assert_eq!(took(&mut app, 10), 1, "the newcomer");
        app.world_mut().resource_mut::<Rpg>().state.npcs.set(key(people[3], None), 0, 80);
        assert_eq!(took(&mut app, 10), 21, "everyone once more");
        assert_eq!(app.world().get::<FightSetting>(people[3]).unwrap().disposition, 80);
    }

    /// Whoever is parked with the exterior while the player is indoors (`Disabled`) has what changed meanwhile on the first
    /// tick back outside, and is asked for once, not in every tick.
    #[test]
    fn a_parked_person_catches_up_when_the_player_is_back_outside() {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let npc = tes3::esp::Npc { id: "fd_townsman".into(), name: "Tam".into(), ..Default::default() };
        db.define(src, RecordId::new("fd_townsman"), npc).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
        rpg.content.disposition = Box::new(Counting(asked.clone()));
        let mut app = App::new();
        let setting = FightSetting { fight: 30, flee: 0, disposition: 50, npc: true, ignore_height: false };
        let [outside, gone] = [(); 2].map(|()| app.world_mut().spawn(setting).id());
        for e in [outside, gone] {
            assert!(rpg.add_actor(key(e, None), &RecordId::new("fd_townsman"), ""));
        }
        app.insert_resource(rpg).add_systems(bevy_app::Update, derive_fight_setting);
        app.update();
        let was = app.world().get::<FightSetting>(outside).unwrap().disposition;
        for e in [outside, gone] {
            app.world_mut().entity_mut(e).insert(Disabled);
        }
        app.update();
        app.world_mut().resource_mut::<Rpg>().state.npcs.set(key(outside, None), 0, 80);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().get::<FightSetting>(outside).unwrap().disposition, was, "parked: left alone");
        app.world_mut().despawn(gone);
        app.world_mut().entity_mut(outside).remove::<Disabled>();
        asked.store(0, std::sync::atomic::Ordering::Relaxed);
        app.update();
        assert_eq!(app.world().get::<FightSetting>(outside).unwrap().disposition, 80);
        for _ in 0..100 {
            app.update();
        }
        assert_eq!(asked.load(std::sync::atomic::Ordering::Relaxed), 1, "asked for once");
    }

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
