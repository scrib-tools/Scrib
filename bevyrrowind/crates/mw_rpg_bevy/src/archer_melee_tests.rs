//! An archer whose arrows are gone, or whose target stands on top of it (superfargoth combat-delivery.md "Ranged fighters (C8e)", "Hand
//! to hand"), through the game's own chain: the record's roll, the arming, `mw_actors_bevy::held` that shows it, the rules' numbers, the AI.

use mw_actors_bevy::actors::MwCharacters;
use mw_actors_bevy::held::EquippedHeld;
use mw_player_bevy::combat::ModernRules;
use mw_player_bevy::fighter_arms::{Crowd, PutAway};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_combat_bevy::CombatantDied;
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};

use super::*;

/// The model every weapon of the test records has.
pub(crate) const MODEL: &str = "made_up.nif";

/// A second in ticks.
const S: usize = 60;

impl Rig {
    /// [`Self::with_minds`], and what somebody holds is what the game's held items make of it. The store's folder goes with the guard.
    fn with_hands(on: bool) -> (Self, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut rig = Self::with_minds(on);
        let mut models = sf_vfs::MemSource::new("models");
        models.insert(&mw_world::model_path(MODEL).unwrap(), b"no model".to_vec()).unwrap();
        let vfs = std::sync::Arc::new(sf_vfs::Vfs::builder().mount(models).build());
        let db = rig.app.world().resource::<ItemRecords>().0.clone();
        let store = sf_bake::Store::open(dir.path()).unwrap();
        let content = MwCharacters::new(db, vfs, store, sf_bake::Manifest::default(), mw_physics::ClothMode::default());
        rig.app.init_resource::<bevy_asset::Assets<bevy_pbr::StandardMaterial>>();
        mw_actors_bevy::held::add(&mut rig.app, std::sync::Arc::new(content));
        rig.set("combat.npc.aim.base_deg", 0.0);
        rig.set("mw.combat.weapon_damage.enabled", true);
        (rig, dir)
    }

    /// `record` 20 m ahead, fighting the player with its bow.
    fn archer(&mut self, record: &str) -> Entity {
        let who = self.person(record, 20.0);
        self.hurt(who);
        assert_eq!(self.sheet_of(who), "bow");
        who
    }

    /// What `who` shows in its hands; `None`: what its record's own look holds.
    fn shows(&self, who: Entity) -> Option<Vec<&str>> {
        let Character::Record { state, .. } = self.app.world().get(who).unwrap() else { unreachable!() };
        state.held.as_ref().map(|h| h.iter().map(|h| h.item.as_str()).collect())
    }

    /// The chop of the weapon `who`'s blows count with.
    fn chop(&self, who: Entity) -> Option<(f32, f32)> {
        let id = self.app.world().get::<ActionCharacter>(who)?.id;
        self.app.world().resource::<ModernRules>().0.stats.get(&id)?.attack.as_ref().map(|a| a.weapon.ranges[0])
    }

    /// The player stands `m` off `who`, on the side it is on.
    fn stand_off(&mut self, who: Entity, m: f32) {
        let at = self.app.world().get::<ActionBody>(who).unwrap().loco.position;
        let towards = self.app.world().get::<ActionBody>(self.body).unwrap().loco.position.delta_f32(at).with_y(0.0).normalize_or(Vec3::Z);
        let to = at.offset(-towards * m);
        self.app.world_mut().get_mut::<ActionBody>(self.body).unwrap().loco.position = to;
    }

    /// `n` ticks with the player always `m(tick)` off and never worn down (nobody fights on over a body, BG-323); how often
    /// `who` took up another weapon.
    fn kept_off(&mut self, who: Entity, n: usize, m: impl Fn(u16) -> f32) -> usize {
        let mut changes = 0;
        for tick in (0..).take(n) {
            let before = self.sheet_of(who);
            let drew = self.draws(who);
            self.stand_off(who, m(tick));
            let world = self.app.world_mut();
            let pool = world.resource::<sf_stats_bevy::StatTableRes>().0.idx(&sf_stats_bevy::sf_stats::StatKey::new("health")).unwrap();
            let heal = StatOp::PoolAdjust { pool, delta: 1000.0, below_zero: false, above_max: false };
            world.write_message(StatCommand::new(StatOwner::Player(mw_game_core::player::HOST_KEY), CauseKind::Script, vec![heal]));
            self.ticks(1);
            if self.sheet_of(who) != before {
                changes += 1;
                assert!(!drew, "never in a draw");
            }
        }
        changes
    }

    fn off(&self, who: Entity) -> f32 {
        let at = |e: Entity| self.app.world().get::<ActionBody>(e).unwrap().loco.position;
        at(who).delta_f32(at(self.body)).length()
    }

    /// `who` plays an attack of the sword's sheet (in this rig nobody's blade strikes, for its made-up clips have no arc).
    fn swings(&self, who: Entity) -> bool {
        let sheet = self.app.world().resource::<PlayerCombat>().sheet.as_ref().unwrap();
        self.app.world().get::<ActionCharacter>(who).is_some_and(|c| sheet.moves.moves.contains_key(&c.state.mov))
    }

    fn draws(&self, who: Entity) -> bool {
        let combat = self.app.world().resource::<PlayerCombat>();
        let bow = &combat.classes.iter().find(|c| c.sheet.id == "bow").unwrap().sheet;
        self.app.world().get::<ActionCharacter>(who).unwrap().state.mov == bow.rule_key("draw")
    }
}

#[test]
fn after_its_last_arrow_it_takes_its_best_blade_and_comes_to_swing_it() {
    let (mut rig, _dir) = Rig::with_hands(true);
    let who = rig.archer("one_shot");
    assert_eq!((rig.shows(who), rig.chop(who)), (None, Some((2.0, 10.0))), "the bow of its record");
    assert!(rig.until(15 * S, |r| r.quiver(who) == Some(("blunt_twig", 0))));
    assert!(rig.until(2 * S, |r| r.sheet_of(who) == "sword_1h"));
    rig.ticks(2);
    assert_eq!((rig.shows(who), rig.chop(who)), (Some(vec!["flat_stick"]), Some((2.0, 9.0))));
    assert!(rig.app.world().get::<AiCombatReach>(who).is_none() && rig.app.world().get::<Wielded>(who).is_none());
    assert!(rig.until(15 * S, |r| r.swings(who)), "it comes and swings");
    assert!(rig.off(who) < 2.0, "{} m", rig.off(who));

    // Dead, it keeps what it held last.
    rig.app.world_mut().get_mut::<Combatant>(who).unwrap().fighter.vitals.health.cur = 0.0;
    rig.app.world_mut().write_message(CombatantDied { who, killer: None });
    assert!(rig.until(S, |r| !r.is_fighter(who)), "buried");
    rig.ticks(3);
    assert_eq!(rig.shows(who), Some(vec!["flat_stick"]));
    assert!(rig.app.world().get::<PutAway>(who).is_none() && rig.app.world().get::<Crowd>(who).is_none());
}

#[test]
fn without_another_weapon_it_uses_its_bare_hands() {
    for (record, sheet) in [("stick_bender", "bow"), ("stick_flinger", "thrown")] {
        let (mut rig, _dir) = Rig::with_hands(true);
        let who = rig.person(record, 12.0);
        rig.hurt(who);
        assert_eq!(rig.sheet_of(who), sheet);
        rig.app.world_mut().get_mut::<Quiver>(who).unwrap().left = 0;
        assert!(rig.until(3 * S, |r| r.sheet_of(who) == "sword_1h"));
        rig.ticks(2);
        assert_eq!((rig.shows(who), rig.chop(who)), (Some(vec![]), None), "{record}: nothing in its hands, no weapon's numbers");
    }
}

#[test]
fn crowded_long_enough_it_takes_its_blade_and_with_room_its_bow_again() {
    let (mut rig, _dir) = Rig::with_hands(true);
    let who = rig.archer("many_shots");
    assert_eq!(rig.kept_off(who, S, |_| 2.0), 0, "a second is not long enough");
    assert_eq!(rig.kept_off(who, S, |_| 5.0), 0);
    assert_eq!(rig.kept_off(who, S, |_| 2.0), 0, "nor is another one");
    assert_eq!(rig.kept_off(who, 3 * S, |_| 2.0), 1);
    assert_eq!((rig.sheet_of(who).as_str(), rig.shows(who)), ("sword_1h", Some(vec!["flat_stick"])));
    assert!(rig.app.world().get::<AiCombatReach>(who).is_none());
    let left = rig.quiver(who).unwrap().1;
    assert!(left > 40);

    assert_eq!(rig.kept_off(who, 4 * S, |_| 6.5), 0, "nearer than the bow shoots from: no room");
    assert_eq!(rig.kept_off(who, 4 * S, |_| 12.0), 1);
    let world = rig.app.world();
    assert_eq!((rig.sheet_of(who).as_str(), rig.shows(who), rig.chop(who)), ("bow", None, Some((2.0, 10.0))));
    assert!(world.get::<PutAway>(who).is_none() && world.get::<EquippedHeld>(who).is_none() && world.get::<AiCombatReach>(who).is_some());
    assert!(rig.until(10 * S, |r| r.quiver(who).unwrap().1 < left), "and it shoots");
}

#[test]
fn a_target_at_either_edge_does_not_make_it_change_to_and_fro() {
    for (edge, most) in [(3.0, 1), (7.0, 2)] {
        let (mut rig, _dir) = Rig::with_hands(true);
        let who = rig.archer("many_shots");
        if edge > 3.0 {
            assert_eq!(rig.kept_off(who, 5 * S, |_| 2.0), 1);
        }
        // Mostly nearer, then mostly farther, back and forth.
        let changes = rig.kept_off(who, 20 * S, |t| edge + 0.4 * (f32::from(t) / 23.0).sin() + 0.3 * (f32::from(t) / 200.0).sin());
        assert!(changes <= most, "{changes} at {edge} m");
    }
}

#[test]
fn the_distance_and_the_wait_are_the_tunables() {
    let changes = |name: &str, value: f32, off: f32, ticks: usize| {
        let (mut rig, _dir) = Rig::with_hands(true);
        let who = rig.archer("many_shots");
        rig.set(name, value);
        rig.kept_off(who, ticks, |_| off)
    };
    assert_eq!(changes("mw.combat.ranged.npc.melee_m", 3.0, 5.0, 4 * S), 0);
    assert_eq!(changes("mw.combat.ranged.npc.melee_m", 6.0, 5.0, 4 * S), 1);
    assert_eq!(changes("mw.combat.ranged.npc.melee_s", 8.0, 2.0, 5 * S), 0);
    assert_eq!(changes("mw.combat.ranged.npc.melee_s", 0.0, 2.0, 5 * S), 1);
}

#[test]
fn out_of_the_fight_or_switched_off_it_has_its_bow_again() {
    let ours = |r: &Rig, who: Entity| {
        let e = r.app.world().entity(who);
        e.contains::<PutAway>() || e.contains::<Crowd>() || e.contains::<EquippedHeld>() || e.contains::<Wielded>()
    };
    let (mut rig, _dir) = Rig::with_hands(true);
    let who = rig.archer("many_shots");
    assert_eq!(rig.kept_off(who, 5 * S, |_| 2.0), 1);
    rig.set("mw.combat.ranged.npc.enabled", false);
    assert!(rig.until(3 * S, |r| !ours(r, who)));
    assert_eq!((rig.shows(who), rig.sheet_of(who).as_str()), (None, "sword_1h"));

    let (mut rig, _dir) = Rig::with_hands(true);
    let who = rig.archer("one_shot");
    rig.app.world_mut().get_mut::<Quiver>(who).unwrap().left = 0;
    assert!(rig.until(3 * S, |r| r.shows(who).is_some()));
    rig.app.world_mut().resource_mut::<AiHostilities>().restore([], 0);
    assert!(rig.until(15 * S, |r| !r.is_fighter(who)), "it calmed down");
    rig.ticks(2);
    assert_eq!((rig.shows(who), ours(&rig, who)), (None, false));

    // Never switched on: nothing of this, however near.
    let (mut rig, _dir) = Rig::with_hands(false);
    let who = rig.person("many_shots", 20.0);
    rig.app.world_mut().entity_mut(who).insert(StruckByShot);
    rig.hurt(who);
    assert_eq!(rig.kept_off(who, 4 * S, |_| 2.0), 0);
    assert_eq!((rig.shows(who), ours(&rig, who)), (None, false));
}
