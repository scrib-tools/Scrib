//! People of the world who shoot (superfargoth combat-delivery.md "Ranged fighters (C8e)"): what their record carries decides what
//! they fight with, and the game's own AI brings them to their shot. Nothing is put in their hands or quivers here.

use std::f32::consts::PI;

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::{PlayerCombat, Stance, Wielded};
use mw_player_bevy::fighter_arms::{Quiver, RecordWeapon};
use mw_player_bevy::npc_fighters::{NpcFighter, StruckByShot};
use sf_ai_bevy::{AiActor, AiCombat, AiCombatConfig, AiCombatReach, AiDamaged, AiHostilities};
use sf_character_bevy::CharacterPlacement;
use sf_combat_bevy::Combatant;
use sf_combat_bevy::npc::{NpcEngage, NpcSteer};
use sf_controller::MoverParams;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_rpg::ActorKey;
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::PlacementId;

use super::{Heard, Rig, Yard, hear};
use crate::body_loot::body_store;
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;

#[path = "archer_melee_tests.rs"]
pub(super) mod melee;

/// The people of the test records and what they carry.
pub(super) const PEOPLE: [(&str, &[(i32, &str)]); 5] = [
    // More bolts than arrows, and no crossbow: the arrows are what counts.
    ("stick_bender", &[(1, "bent_stick"), (2, "blunt_twig"), (7, "wrong_twig"), (1, "blunt_twig")]),
    ("stick_waver", &[(1, "flat_stick")]),
    ("stick_flinger", &[(4, "flung_stick")]),
    ("one_shot", &[(1, "bent_stick"), (1, "blunt_twig"), (1, "other_flat_stick"), (1, "flat_stick")]),
    ("many_shots", &[(1, "bent_stick"), (50, "blunt_twig"), (1, "flat_stick")]),
];

/// The far edge of the shipped bow's band less `combat.delivery.ranged.band_margin_m`: where an archer stops.
const BOW_RING_M: f32 = 29.0;
/// The placement of [`Rig::placed`].
const PLACED: u128 = (0xA1 << 64) | 9;

impl Rig {
    /// The player, their weapon away, in a world with the game's perception and combat AI; people shoot when `on`.
    fn with_minds(on: bool) -> Self {
        let mut rig = Self::with(true, "blunt_twig", |app, db| {
            crate::stats::add(app, Some(db.clone()));
            app.init_resource::<Heard>().add_message::<AiDamaged>();
            mw_walkers_bevy::sight::add::<Yard>(app);
            app.add_systems(bevy_app::FixedUpdate, hear.after(sf_ai_bevy::AiPerceptionSystems::Damage));
        });
        rig.app.world_mut().despawn(rig.target);
        *rig.app.world_mut().get_mut::<Stance>(rig.body).unwrap() = Stance::Sheathed;
        rig.set("mw.combat.ranged.npc.enabled", on);
        rig
    }

    pub(super) fn set(&mut self, tunable: &str, value: impl ToString) {
        self.app.world_mut().write_message(SetTunable::new(tunable.to_owned(), value.to_string(), SetBy::Console));
        self.ticks(1);
    }

    /// `record` as a walker `z` m ahead who looks at the player and has a mind.
    fn person(&mut self, record: &str, z: f32) -> Entity {
        let who = self.walker_facing(mw_actors::NPC_KIND, record, z, PI);
        self.app.world_mut().entity_mut(who).insert((AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
        self.ticks(1);
        who
    }

    /// [`Self::person`] with a place in the world, always the same.
    fn placed(&mut self, record: &str, z: f32) -> Entity {
        let who = self.person(record, z);
        self.app.world_mut().entity_mut(who).insert(CharacterPlacement(PlacementId(PLACED)));
        who
    }

    /// How many `item`s a search of the placed `record` would find.
    fn carries(&mut self, record: &str, item: &str) -> u32 {
        let records = self.app.world().resource::<ItemRecords>().0.clone();
        let mut rpg = self.app.world_mut().resource_mut::<Rpg>();
        let store = body_store(&mut rpg.state, &records, ActorKey(PLACED), mw_actors::NPC_KIND, &RecordId::new(record));
        u32::try_from(store.loadout.count(&RecordId::new(item))).unwrap()
    }

    /// The player hurt `who`, as perception hears of it; what that starts is the AI's.
    fn hurt(&mut self, who: Entity) {
        self.app.world_mut().write_message(AiDamaged { victim: who, by: Some(self.body), at: WorldPos::ORIGIN, harm: 0.1 });
        self.ticks(60);
        assert!(self.app.world().get::<AiCombat>(who).is_some(), "it fights back");
    }

    fn is_fighter(&self, who: Entity) -> bool {
        self.app.world().get::<NpcFighter>(who).is_some()
    }

    /// The name of the sheet `who` fights by.
    fn sheet_of(&self, who: Entity) -> String {
        let key = self.app.world().get::<Combatant>(who).unwrap().fighter.moveset;
        let combat = self.app.world().resource::<PlayerCombat>();
        combat.classes.iter().map(|c| &c.sheet).find(|s| s.key == key).unwrap().id.clone()
    }

    fn quiver(&self, who: Entity) -> Option<(&str, u32)> {
        self.app.world().get::<Quiver>(who).map(|q| (q.ammo.as_str(), q.left))
    }

    /// Up to `n` ticks, until `done`.
    fn until(&mut self, n: usize, done: impl Fn(&Self) -> bool) -> bool {
        (0..n).any(|_| {
            self.ticks(1);
            done(self)
        })
    }
}

#[test]
fn a_person_fights_with_what_its_record_carries() {
    for (record, sheet, quiver) in [("stick_bender", "bow", Some(("blunt_twig", 3))), ("stick_waver", "sword_1h", None), ("stick_flinger", "thrown", Some(("flung_stick", 4)))] {
        let mut rig = Rig::with_minds(true);
        let who = rig.person(record, 20.0);
        // Struck: a fighter wherever it stands, engaged or not.
        rig.app.world_mut().entity_mut(who).insert(StruckByShot);
        rig.ticks(3);
        assert_eq!((rig.sheet_of(who).as_str(), rig.quiver(who)), (sheet, quiver), "{record}");
        assert_eq!(rig.app.world().get::<Wielded>(who).is_some(), quiver.is_some(), "{record}");
    }
}

#[test]
fn an_archer_becomes_a_fighter_where_its_bow_reaches_and_a_blade_does_not() {
    for (record, z, fighter) in [("stick_bender", 20.0, true), ("stick_bender", 40.0, false), ("stick_waver", 20.0, false)] {
        let mut rig = Rig::with_minds(true);
        let who = rig.person(record, z);
        rig.hurt(who);
        assert_eq!(rig.is_fighter(who), fighter, "{record} at {z} m");
        let stands = rig.app.world().get::<AiCombat>(who).unwrap().ring_m;
        let engage = rig.app.world().resource::<AiCombatConfig>().0.engage_m;
        assert_eq!(stands, if record == "stick_bender" { BOW_RING_M } else { engage }, "{record}");
    }
}

/// The whole way: hurt by the player it fights back, is promoted where its bow reaches, and shoots until it hits.
#[test]
fn the_ai_brings_an_archer_from_a_walk_to_a_hit() {
    let mut rig = Rig::with_minds(true);
    // It shoots straight: how wide a poor one misses is another test's.
    rig.set("combat.npc.aim.base_deg", 0.0);
    let who = rig.person("stick_bender", 20.0);
    assert!(rig.app.world().get::<Mover>(who).is_some() && !rig.is_fighter(who));
    rig.hurt(who);
    let world = rig.app.world();
    let player = world.get::<sf_action_bevy::ActionCharacter>(rig.body).unwrap().id;
    assert_eq!(world.get::<NpcEngage>(who).map(|e| e.target), Some(Some(player)), "the AI named the player");
    assert!(world.get::<NpcSteer>(who).is_some(), "and says where to stand");
    assert!(rig.until(600, |r| !r.heard().hits.is_empty()), "nothing hit within 10 s, quiver {:?}", rig.quiver(who));
    let hit = &rig.heard().hits[0];
    assert_eq!((hit.attacker, hit.defender), (who, rig.body));
    assert!(hit.damage.total() > 0.0);
    assert!(rig.app.world().get::<PlayerBody>(hit.defender).is_some());
}

/// Its quiver holds what its record gave it: three arrows, then none, however often it stops and begins to fight.
#[test]
fn three_arrows_are_all_it_has() {
    let mut rig = Rig::with_minds(true);
    let who = rig.person("stick_bender", 20.0);
    rig.hurt(who);
    for left in [2, 1, 0] {
        assert!(rig.until(900, |r| r.quiver(who) == Some(("blunt_twig", left))), "{left} left: {:?}", rig.quiver(who));
    }
    assert!(rig.until(120, |r| r.sheet_of(who) == "sword_1h"), "empty, it fights as before");
    assert!(rig.app.world().get::<AiCombatReach>(who).is_none(), "and comes close");
    // The AI forgets the fight: a walker again.
    rig.app.world_mut().resource_mut::<AiHostilities>().restore([], 0);
    assert!(rig.until(900, |r| !r.is_fighter(who)), "it calmed down");
    assert_eq!(rig.quiver(who), Some(("blunt_twig", 0)));
    // `walkers::attach`, which this app lacks, makes it a body that walks again.
    let mover = Mover::new(WorldPos::ORIGIN.offset(Vec3::Z * 10.0), PI, MoverParams::default(), WorldPos::ORIGIN);
    rig.app.world_mut().entity_mut(who).insert((mover, StruckByShot));
    rig.hurt(who);
    assert!(rig.is_fighter(who));
    assert!(!rig.until(600, |r| r.flying() > 0), "no arrow came back");
    assert_eq!((rig.quiver(who), rig.sheet_of(who).as_str()), (Some(("blunt_twig", 0)), "sword_1h"));
}

/// Somebody placed in the world shoots out of its own store, the one its body is searched in.
#[test]
fn what_it_shot_is_gone_from_its_store() {
    for (record, z, ammo, others) in [("stick_bender", 20.0, "blunt_twig", ("wrong_twig", 7)), ("stick_flinger", 10.0, "flung_stick", ("bent_stick", 0))] {
        let mut rig = Rig::with_minds(true);
        let who = rig.placed(record, z);
        rig.hurt(who);
        let had = rig.quiver(who).expect("it can shoot").1;
        assert!(rig.until(900, |r| r.quiver(who) == Some((ammo, had - 1))), "{record}: {:?}", rig.quiver(who));
        assert_eq!((rig.carries(record, ammo), rig.carries(record, others.0)), (had - 1, others.1), "{record}");
    }
}

/// Its place left and entered again, or a save loaded: the body is new, the store is not.
#[test]
fn spawned_again_it_has_only_what_it_had_left() {
    let mut rig = Rig::with_minds(true);
    let first = rig.placed("stick_bender", 20.0);
    rig.hurt(first);
    assert!(rig.until(900, |r| r.quiver(first) == Some(("blunt_twig", 2))));
    rig.app.world_mut().despawn(first);
    let again = rig.placed("stick_bender", 20.0);
    rig.hurt(again);
    assert_eq!(rig.quiver(again), Some(("blunt_twig", 2)));

    // Taken from it while it stands there, they are not shot either.
    rig.app.world_mut().resource_mut::<Rpg>().state.inventories.get_mut(&ActorKey(PLACED)).unwrap().loadout.remove(&RecordId::new("blunt_twig"), 2).unwrap();
    rig.ticks(2);
    assert_eq!(rig.quiver(again), Some(("blunt_twig", 0)));
    assert!(rig.until(300, |r| r.sheet_of(again) == "sword_1h"), "it fights as one without arrows");
}

#[test]
fn with_the_switch_off_nobody_is_touched() {
    let ours = |rig: &Rig, who: Entity| {
        let e = rig.app.world().entity(who);
        (e.contains::<RecordWeapon>(), e.contains::<Quiver>(), e.contains::<AiCombatReach>(), e.contains::<Wielded>())
    };
    let mut rig = Rig::with_minds(false);
    let who = rig.person("stick_bender", 20.0);
    rig.hurt(who);
    assert!(!rig.is_fighter(who), "20 m is too far for a fighter without a shot");
    rig.app.world_mut().entity_mut(who).insert(StruckByShot);
    rig.ticks(3);
    assert!(rig.is_fighter(who));
    assert_eq!((ours(&rig, who), rig.sheet_of(who).as_str()), ((false, false, false, false), "sword_1h"));

    // Switched off in mid-fight it comes close like everybody; the arrows it has left stay its own.
    let mut rig = Rig::with_minds(true);
    let who = rig.person("stick_bender", 20.0);
    rig.hurt(who);
    assert_eq!(ours(&rig, who), (true, true, true, true));
    rig.set("mw.combat.ranged.npc.enabled", false);
    assert!(rig.until(300, |r| ours(r, who) == (true, true, false, false)));
    assert_eq!(rig.sheet_of(who), "sword_1h");
    assert_eq!(rig.app.world().get::<Quiver>(who).map(|q| q.ammo.clone()), Some(RecordId::new("blunt_twig")));
}
