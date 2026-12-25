//! Wear in ordinary fights, headless over made-up gear: what each blow costs which piece, the last point, and what never
//! wears. Hits are written by hand; `StruckMaterial` picks the struck place as in the game.
use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mw_actors::NPC_KIND;
use sf_action::TagId;
use sf_action_bevy::ActionTick;
use sf_combat::{Dealt, DamageType, Side, Tier};
use sf_combat_bevy::HitMaterial;
use sf_coords::WorldPos;
use sf_rpg::Holder;
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_ui_inventory::InventoryView;
use sf_ui_screens::InventoryScreen;
use tes3::esp::{Armor, ArmorType, WeaponType};

use super::*;
use crate::inventory::ItemRecords;
use crate::item_use::UseItemRequest;

const SWORD: &str = "zz_sword";
const CLAYMORE: &str = "zz_claymore";
const DARTS: &str = "zz_darts";
const SHIELD: &str = "zz_shield";
const HELM: &str = "zz_helm";
const CUIRASS: &str = "zz_cuirass";
const MAX: i32 = 100;

fn db() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(crate::effects::test_records::db(&[])).expect("unshared");
    let src = db.add_source("gear", &[]);
    for (id, kind) in [(SWORD, WeaponType::LongBladeOneHand), (CLAYMORE, WeaponType::LongBladeTwoClose), (DARTS, WeaponType::MarksmanThrown)] {
        let mut w = Weapon { id: id.into(), name: "Moss Blade".into(), ..Default::default() };
        (w.data.weapon_type, w.data.health) = (kind, 100);
        db.define(src, RecordId::new(id), w).unwrap();
    }
    if db.get::<Armor>(&RecordId::new(HELM)).is_none() {
        let _ = db.register::<Armor>("ARMO");
    }
    for (id, kind) in [(SHIELD, ArmorType::Shield), (HELM, ArmorType::Helmet), (CUIRASS, ArmorType::Cuirass)] {
        let mut a = Armor { id: id.into(), name: id.into(), ..Default::default() };
        (a.data.armor_type, a.data.health) = (kind, 100);
        db.define(src, RecordId::new(id), a).unwrap();
    }
    Arc::new(db)
}

struct Fight {
    app: App,
    player: Entity,
    foe: Entity,
}

impl Fight {
    /// The player with `gear` on at its condition, the wear switched on through the store.
    fn new(gear: &[(&str, u32)]) -> Self {
        let mut app = App::new();
        app.add_plugins((TimePlugin, TunablesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .init_resource::<ActionTick>()
            .init_resource::<Toasts>()
            .add_message::<HitLanded>();
        let db = db();
        crate::stats::add(&mut app, Some(db.clone()));
        let mut rpg = Rpg::new(db.clone()).expect("rpg host");
        for (item, condition) in gear {
            put_on(&mut rpg, item, Some(*condition)).expect("worn");
        }
        app.insert_resource(rpg).insert_resource(ItemRecords(db));
        crate::item_use::add(&mut app);
        add(&mut app);
        let wielded = gear.first().map(|(item, _)| RecordId::new(item));
        let body = HitMaterial { body: vec![TagId::of("flesh"); ARMOUR_SLOTS.len()], guard: None };
        let player = app.world_mut().spawn((PlayerBody, Wielded { weapon: wielded, class: 0 }, body)).id();
        let foe = app.world_mut().spawn(Character::record(NPC_KIND, RecordId::new("zz_bandit"))).id();
        app.update();
        let mut fight = Self { app, player, foe };
        fight.switch(true);
        fight
    }

    fn switch(&mut self, on: bool) {
        let mut store = self.app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&ENABLED).expect("registered");
        store.write(id, on, SetBy::Console).expect("a bool");
        self.app.update();
    }

    /// One hit: `raw` before the defender, `dealt` in the end, `absorbed` by the armour; then two fixed ticks.
    fn hit(&mut self, attacker: Entity, defender: Entity, guard: GuardResult, (raw, dealt, absorbed): (f32, f32, f32)) {
        let mut damage = Dealt::<DamageType>::default();
        if dealt > 0.0 {
            damage = Dealt::from_packet(&[(DamageType::default(), dealt)]);
        }
        let world = self.app.world_mut();
        world.write_message(HitLanded {
            attacker,
            defender,
            hit: 0,
            point: WorldPos::ORIGIN,
            kind: TagId::of("slash"),
            tier: Tier::Small,
            side: Side::Front,
            guard,
            feel: TagId::of("medium"),
            credit: Some(attacker),
            damage,
            buildup: Dealt::default(),
            push: 0.0,
            raw,
            absorbed,
            note: None,
            token: None,
        });
        for _ in 0..3 {
            self.app.update();
        }
    }

    fn strike(&mut self, raw: f32) {
        self.hit(self.player, self.foe, GuardResult::Unguarded, (raw, raw, 0.0));
    }

    /// Hurts the player until each place of the body was met at least once.
    fn hurts(&mut self, attacker: Entity, numbers: (f32, f32, f32)) {
        for tick in 0..64 {
            self.app.world_mut().resource_mut::<ActionTick>().0.0 = tick;
            self.hit(attacker, self.player, GuardResult::Unguarded, numbers);
        }
    }

    /// The condition of what `slot` holds.
    fn worn(&self, slot: MwSlot) -> Option<i32> {
        let pc = &self.app.world().resource::<Rpg>().state.pc;
        Some(item_health(&pc.loadout.inventory().get(pc.loadout.slot(slot.id())?)?.attrs, MAX))
    }

    /// The condition of the first `item` in the bag, worn or not, and its stack.
    fn bag(&self, item: &str) -> (i32, StackId) {
        let pc = &self.app.world().resource::<Rpg>().state.pc;
        let stack = pc.loadout.inventory().stacks().iter().find(|s| s.item == RecordId::new(item)).expect("in the bag");
        (item_health(&stack.attrs, MAX), stack.id)
    }

    fn toasts(&self) -> Vec<String> {
        self.app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect()
    }
}

#[test]
fn a_hit_wears_the_weapon_by_its_damage() {
    let mut f = Fight::new(&[(SWORD, 50), (HELM, 50)]);
    f.strike(35.0);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(47), "35 x 0.1, cut to whole points");
    assert_eq!(f.worn(MwSlot::Helmet), Some(50));
}

#[test]
fn a_weak_hit_still_costs_one_point() {
    let mut f = Fight::new(&[(SWORD, 50)]);
    f.strike(2.0);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(49));
}

#[test]
fn a_block_wears_the_shield_and_not_the_armour() {
    let mut f = Fight::new(&[(SWORD, 50), (SHIELD, 50), (CUIRASS, 50)]);
    f.hit(f.foe, f.player, GuardResult::Held, (12.9, 1.0, 5.0));
    assert_eq!((f.worn(MwSlot::CarriedLeft), f.worn(MwSlot::Cuirass), f.worn(MwSlot::CarriedRight)), (Some(38), Some(50), Some(50)));
    // With a weapon in both hands the shield is on the back.
    let mut two = Fight::new(&[(CLAYMORE, 50), (SHIELD, 50)]);
    two.hit(two.foe, two.player, GuardResult::Held, (12.9, 1.0, 5.0));
    assert_eq!(two.worn(MwSlot::CarriedLeft), Some(50));
}

#[test]
fn a_hurt_wears_the_piece_it_met() {
    let mut f = Fight::new(&[(SWORD, 100), (SHIELD, 100), (HELM, 100), (CUIRASS, 100)]);
    let (mut before, mut met) = ((100, 100), (0, 0));
    for tick in 0..40 {
        f.app.world_mut().resource_mut::<ActionTick>().0.0 = tick;
        f.hit(f.foe, f.player, GuardResult::Unguarded, (10.0, 8.0, 1.2));
        let now = (f.worn(MwSlot::Helmet).unwrap(), f.worn(MwSlot::Cuirass).unwrap());
        let lost = (before.0 - now.0, before.1 - now.1);
        assert!([(0, 0), (2, 0), (0, 2)].contains(&lost), "1.2 rounds up, on one piece or an empty place: {lost:?}");
        (met.0, met.1) = (met.0 + lost.0, met.1 + lost.1);
        before = now;
    }
    assert!(met.0 > 0 && met.1 > 0 && met.0 + met.1 < 80, "both met, and some hits met nothing worn: {met:?}");
    assert_eq!((f.worn(MwSlot::CarriedLeft), f.worn(MwSlot::CarriedRight)), (Some(100), Some(100)));
}

#[test]
fn a_bite_wears_no_armour() {
    let mut f = Fight::new(&[(SWORD, 100), (HELM, 100), (CUIRASS, 100), (SHIELD, 100)]);
    let rat = f.app.world_mut().spawn(Character::record(CREATURE_KIND, RecordId::new("zz_rat"))).id();
    f.hurts(rat, (10.0, 8.0, 2.0));
    assert_eq!((f.worn(MwSlot::Helmet), f.worn(MwSlot::Cuirass)), (Some(100), Some(100)));
    f.hit(rat, f.player, GuardResult::Held, (10.0, 0.0, 0.0));
    assert_eq!(f.worn(MwSlot::CarriedLeft), Some(90), "a shield that stops it wears");
}

#[test]
fn a_blow_that_dealt_nothing_wears_nothing() {
    let mut f = Fight::new(&[(SWORD, 100), (HELM, 100), (CUIRASS, 100)]);
    f.hurts(f.foe, (10.0, 0.0, 2.0));
    f.strike(0.0);
    assert_eq!((f.worn(MwSlot::Helmet), f.worn(MwSlot::Cuirass), f.worn(MwSlot::CarriedRight)), (Some(100), Some(100), Some(100)));
}

#[test]
fn the_last_point_takes_it_off_and_says_so() {
    let mut f = Fight::new(&[(SWORD, 2)]);
    f.strike(10.0);
    assert_eq!((f.worn(MwSlot::CarriedRight), f.toasts().len()), (Some(1), 0));
    f.strike(500.0);
    assert_eq!((f.worn(MwSlot::CarriedRight), f.bag(SWORD).0), (None, 0), "off, and still in the bag");
    assert_eq!(f.toasts(), ["item-broken"], "told once (no texts loaded here: the key)");
    let text = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    assert!(text.contains("item-broken = { $name }") && text.contains("inventory-refuse-broken = "));
}

#[test]
fn a_broken_piece_is_refused_until_repaired() {
    let mut f = Fight::new(&[(SWORD, 1)]);
    let view = InventoryView::new(Holder::Player(PlayerId::HOST), Vec::new(), 1.0, 1.0);
    let screen = f.app.world_mut().spawn(InventoryScreen::new(view)).id();
    f.strike(10.0);
    let stack = f.bag(SWORD).1;
    let ask = |f: &mut Fight| {
        f.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        f.app.update();
    };
    ask(&mut f);
    assert_eq!(f.worn(MwSlot::CarriedRight), None);
    let refused = f.app.world().get::<InventoryScreen>(screen).unwrap().refusal().map(|(s, why)| (s, why.to_owned()));
    assert_eq!(refused, Some((stack, "inventory-refuse-broken".to_owned())));
    let mend = RpgCommand::SetStackAttr { holder: Holder::Player(PlayerId::HOST), stack, key: RecordId::new(ATTR_HEALTH), value: None };
    f.app.world_mut().resource_mut::<Rpg>().state.pc.apply(mend).expect("mended");
    ask(&mut f);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(MAX));
    // A broken piece that is on (an old save) comes off.
    let worn = RpgCommand::SetStackAttr { holder: Holder::Player(PlayerId::HOST), stack, key: RecordId::new(ATTR_HEALTH), value: Some(AttrValue::Int(0)) };
    f.app.world_mut().resource_mut::<Rpg>().state.pc.apply(worn).expect("set");
    ask(&mut f);
    assert_eq!(f.worn(MwSlot::CarriedRight), None);
}

#[test]
fn thrown_weapons_do_not_wear() {
    let mut f = Fight::new(&[(DARTS, 5)]);
    f.strike(500.0);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(5));
}

#[test]
fn a_weapon_from_the_level_wears_nothing_in_the_bag() {
    let mut f = Fight::new(&[(SWORD, 50)]);
    for held in [Some(RecordId::new(CLAYMORE)), None] {
        f.app.world_mut().get_mut::<Wielded>(f.player).unwrap().weapon = held;
        f.strike(500.0);
    }
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(50));
}

#[test]
fn an_npcs_hit_on_an_npc_changes_nothing() {
    let mut f = Fight::new(&[(SWORD, 50), (HELM, 50), (SHIELD, 50)]);
    let other = f.app.world_mut().spawn_empty().id();
    let written = |f: &Fight| f.app.world().resource_ref::<Rpg>().last_changed();
    let before = written(&f);
    for guard in [GuardResult::Unguarded, GuardResult::Held] {
        f.hit(f.foe, other, guard, (50.0, 50.0, 5.0));
    }
    assert_eq!((f.worn(MwSlot::CarriedRight), f.worn(MwSlot::Helmet), f.worn(MwSlot::CarriedLeft)), (Some(50), Some(50), Some(50)));
    assert_eq!(written(&f), before, "and nothing re-dresses");
    f.strike(10.0);
    assert_ne!(written(&f), before);
}

#[test]
fn the_switch_off_changes_nothing() {
    assert!(!ENABLED.default_value(), "off in the game until the owner's look");
    let mut f = Fight::new(&[(SWORD, 50), (SHIELD, 50)]);
    f.switch(false);
    f.strike(35.0);
    f.hit(f.foe, f.player, GuardResult::Held, (12.0, 0.0, 0.0));
    assert_eq!((f.worn(MwSlot::CarriedRight), f.worn(MwSlot::CarriedLeft)), (Some(50), Some(50)));
    f.switch(true);
    f.strike(35.0);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(47), "live, and the hits before it are not counted");
}

#[test]
fn gear_made_in_play_wears_as_the_contents_does() {
    let mut f = Fight::new(&[]);
    let world = f.app.world_mut();
    let content = world.resource::<ItemRecords>().0.clone();
    world.insert_resource(crate::created::CreatedRecords::new(content.clone()));
    let named = |name: &str| format!("{name} of the maker");
    let mut blade = content.get::<Weapon>(&RecordId::new(SWORD)).expect("the sword").clone();
    blade.name = named("Moss Blade");
    let mut guard = content.get::<Armor>(&RecordId::new(SHIELD)).expect("the shield").clone();
    guard.name = named("Shield");
    let blade = crate::created::get_or_create(world, "WEAP", "blade", &blade).expect("made");
    let guard = crate::created::get_or_create(world, "ARMO", "shield", &guard).expect("made");
    for item in [&blade, &guard] {
        put_on(&mut world.resource_mut::<Rpg>(), item.as_str(), Some(50)).expect("worn");
    }
    world.entity_mut(f.player).insert(Wielded { weapon: Some(blade), class: 0 });
    f.strike(35.0);
    assert_eq!(f.worn(MwSlot::CarriedRight), Some(47), "35 x 0.1, cut to whole points");
    f.hit(f.foe, f.player, GuardResult::Held, (12.0, 0.0, 0.0));
    assert_eq!(f.worn(MwSlot::CarriedLeft), Some(38), "the blow's whole 12");
}

/// A blade at 40 of 100 is worth 0.4 of its damage in the hand; worn down in a fight, less (80 points at 0.1 cost 8).
#[test]
#[allow(clippy::cast_precision_loss)] // condition points
fn the_weapon_in_hand_is_worth_its_condition() {
    let share = |f: &Fight| f.app.world().get::<HeldCondition>(f.player).expect("a weapon in hand").share;
    let mut f = Fight::new(&[(SWORD, 40)]);
    f.app.world_mut().run_schedule(FixedUpdate);
    assert!((share(&f) - 0.4).abs() < 1e-6, "{}", share(&f));
    let (player, foe) = (f.player, f.foe);
    f.hit(player, foe, GuardResult::Unguarded, (80.0, 80.0, 0.0));
    f.app.world_mut().run_schedule(FixedUpdate);
    let left = f.app.world().resource::<Rpg>();
    let left = Piece::at(&left.state.pc, left.records(), MwSlot::CarriedRight).unwrap().condition;
    assert!(left < 40 && (share(&f) - left as f32 / 100.0).abs() < 1e-6, "{left}: {}", share(&f));
}
