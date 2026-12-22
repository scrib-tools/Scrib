//! Items cast by hand headless, over made-up rings and a scroll: chosen, cast on the cast move's cues, spent, refilled,
//! dropped and picked up, saved, and switched off.

#![allow(clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_player_bevy::combat::{NextSpell, ReadiedCast};
use mw_scripts_bevy::{ActivePlacement, ActivePlacements};
use sf_action::TagId;
use sf_combat_bevy::{CastCue, CastMoment};
use sf_effects_bevy::sf_effects::{CastFailReason, EffectOp};
use sf_effects_bevy::{EffectCommand, Effects};
use sf_sky_bevy::GameClock;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, Loadout, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp};
use sf_stats_bevy::{StatCommand, StatTableRes};
use sf_tunables_bevy::Tunables;
use tes3::esp::{
    AttributeId2, Book, Clothing, ClothingData, ClothingType, Effect, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, SkillId2,
};

use super::items::PickItem;
use super::readied::{Readied, reason_key};
use super::tests::{HERO, learn, player, stat};
use crate::breakable::charge_left;
use crate::dialogue::Rpg;
use crate::effects::test_records::HEAL_SPELL;
use crate::inventory::{ItemRecords, TakeKind, TakeRequest, apply_takes};
use crate::item_use::UseItemRequest;

/// Fortify Strength 7 on self, 20 charge of 50 a use before the skill.
pub(crate) const RING: &str = "test_band_used";
/// Fortify Strength 9 on self, cast once.
pub(crate) const SCROLL: &str = "test_scroll";
pub(crate) const MAX: f32 = 50.0;

struct Rig {
    app: App,
    body: Entity,
    hero: Entity,
}

/// [`RING`] and [`SCROLL`] with their magic.
pub(crate) fn define_items(d: &mut RecordDb) {
    let src = d.add_source("magic items", &[]);
    for (item, enchant_type, strength) in [(RING, EnchantType::CastWhenUsed, 7), (SCROLL, EnchantType::CastOnce, 9)] {
        let ench = format!("{item}_e");
        let effect = Effect {
            magic_effect: EffectId2::FortifyAttribute,
            skill: SkillId2::None,
            attribute: AttributeId2::Strength,
            range: EffectRange::OnSelf,
            area: 0,
            duration: 600,
            min_magnitude: strength,
            max_magnitude: strength,
        };
        let data = EnchantingData { enchant_type, cost: 20, max_charge: 50, ..EnchantingData::default() };
        d.define(src, RecordId::new(&ench), Enchanting { id: ench, effects: vec![effect], data, ..Enchanting::default() }).unwrap();
    }
    let data = ClothingData { clothing_type: ClothingType::Ring, ..ClothingData::default() };
    d.define(src, RecordId::new(RING), Clothing { id: RING.into(), enchanting: format!("{RING}_e"), data, ..Clothing::default() }).unwrap();
    d.define(src, RecordId::new(SCROLL), Book { id: SCROLL.into(), enchanting: format!("{SCROLL}_e"), ..Book::default() }).unwrap();
}

/// The bag's hosts over `db`, with [`define_items`] in it.
pub(crate) fn add_bag(app: &mut App, db: Arc<RecordDb>) {
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db.clone()));
    crate::created::add(app, db);
    crate::item_use::add(app);
    app.insert_resource(sf_world_bevy::WorldOverlay::default());
}

/// Where the player stands.
pub(crate) fn stand(app: &mut App) -> Entity {
    let at = sf_coords::WorldPos::ORIGIN;
    let stands = sf_action_bevy::ActionBody::new(sf_controller::Locomotion::new(at, 0.0), sf_controller::MoverParams::default(), at);
    app.world_mut().spawn((PlayerBody, stands)).id()
}

/// Sets `magic.items.enabled`.
pub(crate) fn switch(app: &mut App, on: bool) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id("magic.items.enabled").expect("registered");
    t.set_text(id, if on { "true" } else { "false" }).expect("a switch value");
}

/// A player with an empty book.
fn rig(on: bool) -> Rig {
    let mut db = crate::effects::test_records::spell_db(&[]);
    define_items(Arc::get_mut(&mut db).expect("not shared yet"));
    let mut clock = GameClock::default();
    // Only skipped time passes: the refill is exact.
    clock.paused = true;
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(clock);
    crate::stats::add(&mut app, Some(db.clone()));
    add_bag(&mut app, db);
    app.init_resource::<ActivePlacements>().init_resource::<sf_world_bevy::PlacementSpawners>();
    app.add_message::<TakeRequest>().add_message::<crate::inventory::ItemsTaken>().add_message::<crate::inventory::ContainerOpened>();
    app.add_systems(bevy_app::Update, apply_takes);
    app.update();
    let hero = player(&mut app);
    let body = stand(&mut app);
    let forget = app.world().get::<Effects>(hero).unwrap().book.known().iter().map(|id| EffectOp::Forget { source: id.clone() }).collect();
    app.world_mut().write_message(EffectCommand::new(HERO, forget));
    let mut rig = Rig { app, body, hero };
    rig.switch(on);
    rig
}

impl Rig {
    fn run(&mut self) {
        for _ in 0..3 {
            self.app.update();
        }
    }

    fn switch(&mut self, on: bool) {
        switch(&mut self.app, on);
        self.run();
    }

    fn bag(&self) -> &Loadout {
        &self.app.world().resource::<Rpg>().state.pc.loadout
    }

    fn give(&mut self, item: &str, count: u32) -> StackId {
        self.app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(item), count, Attrs::new()).unwrap()
    }

    fn pick(&mut self, stack: StackId) {
        self.app.world_mut().write_message(PickItem(stack));
        self.run();
    }

    fn cast(&mut self) {
        for at in [CastMoment::Start, CastMoment::Release] {
            self.app.world_mut().write_message(CastCue { who: self.body, at });
            self.run();
        }
    }

    fn strength(&self) -> f32 {
        stat(&self.app, self.hero, "strength").0
    }

    fn item(&self) -> Option<StackId> {
        self.app.world().resource::<Readied>().item
    }

    fn variant(&self) -> Option<TagId> {
        self.app.world().get::<ReadiedCast>(self.body).unwrap().variant
    }

    fn charge(&self, stack: StackId) -> Option<f32> {
        charge_left(&self.bag().inventory().get(stack).expect("in the bag").attrs)
    }

    fn cost(&self) -> f32 {
        mw_effects::cast_charge(20.0, stat(&self.app, self.hero, "enchant").0)
    }

    fn wait(&mut self, minutes: u64) {
        self.app.world_mut().resource_mut::<GameClock>().skip(minutes * 60_000);
        self.run();
    }
}

#[test]
fn a_chosen_ring_is_worn_cast_spent_refused_and_refilled() {
    let mut r = rig(true);
    let (base, magicka, cost) = (r.strength(), stat(&r.app, r.hero, "magicka").1, r.cost());
    let ring = r.give(RING, 1);
    r.pick(ring);
    assert!(r.bag().is_equipped(ring), "choosing puts it on");
    assert_eq!((r.item(), r.variant()), (Some(ring), Some(TagId::of("self"))));
    assert_eq!(r.app.world().resource::<Readied>().source, None);

    r.cast();
    assert_eq!((r.strength(), r.charge(ring)), (base + 7.0, Some(MAX - cost)));
    assert_eq!(stat(&r.app, r.hero, "magicka").1, magicka, "no magicka");
    r.cast();
    let left = MAX - cost - cost;
    assert_eq!((r.strength(), r.charge(ring)), (base + 7.0, Some(left)), "the same ring replaces its own effect");

    let refused = r.app.world().resource::<Readied>().refused;
    assert_eq!((refused, r.variant()), (Some(CastFailReason::NoCharge), None), "{left} is too little");
    assert_eq!(reason_key(CastFailReason::NoCharge), "item-no-charge");
    r.app.world_mut().write_message(super::items::ItemCastRequest { player: PlayerId::HOST, stack: ring, target: None });
    r.run();
    assert_eq!(r.charge(ring), Some(left), "a request all the same spends nothing");

    // 30 game seconds a second: an hour is 120 s of play, at 0.05 a second.
    r.wait(60);
    assert_eq!((r.charge(ring), r.item()), (Some(left + 6.0), Some(ring)));
    r.wait(24 * 60);
    assert_eq!((r.charge(ring), r.variant()), (None, Some(TagId::of("self"))), "full is no attribute, and it casts again");
}

/// While playing nothing is skipped: the clock goes on by itself, and each game minute gives its two seconds' worth.
#[test]
fn charge_comes_back_minute_by_minute_while_playing() {
    let mut r = rig(true);
    let ring = r.give(RING, 1);
    r.pick(ring);
    r.cast();
    let spent = r.charge(ring).expect("spent");
    let advance = |time: Res<Time<Fixed>>, mut clock: ResMut<GameClock>| clock.advance(time.delta());
    r.app.add_systems(bevy_app::FixedUpdate, advance.in_set(sf_sky_bevy::SkySystems::Clock));
    r.app.world_mut().resource_mut::<GameClock>().paused = false;
    let mut seen = vec![spent];
    // 10 s of play at 60 ticks a second, and a few ticks for the first minute's start.
    for _ in 0..610 {
        r.app.update();
        let now = r.charge(ring).expect("not full yet");
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    assert_eq!(seen.len(), 6, "once a game minute: {seen:?}");
    for pair in seen.windows(2) {
        assert!((pair[1] - pair[0] - 0.1).abs() < 1e-3, "2 s at 0.05 a second: {seen:?}");
    }
    r.app.world_mut().resource_mut::<Time<bevy_time::Virtual>>().pause();
    for _ in 0..240 {
        r.app.update();
    }
    assert_eq!(r.charge(ring), seen.last().copied(), "nothing while the game is paused");
}

/// An enchantment made in play: its item is cast, costs its charge, and is gone with the game it was made in.
#[test]
fn a_ring_enchanted_in_play_is_cast_and_spent() {
    let mut r = rig(true);
    let (base, cost) = (r.strength(), r.cost());
    let db = r.app.world().resource::<ItemRecords>().0.clone();
    let mut magic = db.get::<Enchanting>(&RecordId::new(&format!("{RING}_e"))).unwrap().clone();
    (magic.effects[0].min_magnitude, magic.effects[0].max_magnitude) = (13, 13);
    let ench = crate::created::get_or_create(r.app.world_mut(), "ENCH", "enchantment", &magic).unwrap();
    let item = Clothing { enchanting: ench.as_str().into(), ..db.get::<Clothing>(&RecordId::new(RING)).unwrap().clone() };
    let item = crate::created::get_or_create(r.app.world_mut(), "CLOT", "ring", &item).unwrap();
    let ring = r.give(item.as_str(), 1);
    r.pick(ring);
    assert!(r.bag().is_equipped(ring), "choosing puts it on");
    r.cast();
    assert_eq!((r.strength(), r.charge(ring)), (base + 13.0, Some(MAX - cost)));
    r.wait(24 * 60);
    assert_eq!(r.charge(ring), None, "it refills");
    crate::created::replace(r.app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
    r.run();
    assert_eq!((r.item(), r.variant()), (None, None), "another game's records");
}

#[test]
fn an_item_trains_enchant_and_no_school() {
    let mut r = rig(true);
    let ring = r.give(RING, 1);
    r.pick(ring);
    let mut seen = r.app.world().resource::<Messages<StatCommand>>().get_cursor_current();
    let mut uses = Vec::new();
    for at in [CastMoment::Start, CastMoment::Release] {
        r.app.world_mut().write_message(CastCue { who: r.body, at });
        for _ in 0..3 {
            r.app.update();
            let sent = r.app.world().resource::<Messages<StatCommand>>();
            uses.extend(seen.read(sent).flat_map(|c| c.ops.clone()).filter(|op| matches!(op, StatOp::UseSkill { .. })));
        }
    }
    let skill = r.app.world().resource::<StatTableRes>().0.find("enchant").unwrap();
    assert_eq!(uses, [StatOp::UseSkill { skill, use_kind: 1, scale: 1.0 }]);
}

#[test]
fn scrolls_are_used_up_and_the_last_leaves_the_spell_or_nothing() {
    let mut r = rig(true);
    let base = r.strength();
    let scrolls = r.give(SCROLL, 2);
    r.pick(scrolls);
    r.cast();
    assert_eq!((r.strength(), r.bag().count(&RecordId::new(SCROLL)), r.item()), (base + 9.0, 1, Some(scrolls)));
    r.cast();
    assert_eq!((r.bag().count(&RecordId::new(SCROLL)), r.item(), r.variant()), (0, None, None), "nothing readied");
    r.cast();

    learn(&mut r.app, HEAL_SPELL);
    let more = r.give(SCROLL, 1);
    r.pick(more);
    r.cast();
    assert_eq!(r.app.world().resource::<Readied>().source, Some(RecordId::new(HEAL_SPELL)), "the book's spell is back");
}

#[test]
fn the_next_spell_key_goes_on_to_the_items_at_hand() {
    let mut r = rig(true);
    learn(&mut r.app, HEAL_SPELL);
    let (ring, scroll) = (r.give(RING, 1), r.give(SCROLL, 1));
    r.run();
    let mut next = || {
        r.app.world_mut().write_message(NextSpell);
        r.run();
        (r.item(), r.app.world().resource::<Readied>().source.is_some())
    };
    assert_eq!(next(), (Some(scroll), false), "past the ring in the bag");
    assert_eq!(next(), (None, true), "round to the spell");
    r.pick(ring);
    assert_eq!(r.item(), Some(ring));
    r.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack: ring, slot: None });
    r.run();
    assert_eq!(r.item(), None, "taken off");
}

#[test]
fn one_piece_of_a_stack_is_spent_and_joins_it_again_when_full() {
    let mut r = rig(true);
    let rings = r.give(RING, 3);
    let mut bag = r.bag().clone();
    let used = super::items::spend_charge(&mut bag, rings, 20.0, MAX).unwrap();
    let pieces: Vec<_> = bag.inventory().stacks().iter().map(|s| (s.count, charge_left(&s.attrs))).collect();
    assert_eq!((used, pieces), (rings, vec![(1, Some(30.0)), (2, None)]));
    let bytes = postcard::to_stdvec(&bag).unwrap();
    assert_eq!(postcard::from_bytes::<Loadout>(&bytes).unwrap(), bag, "saved with the bag");
    r.app.world_mut().resource_mut::<Rpg>().state.pc.loadout = bag;
    r.wait(24 * 60);
    let pieces: Vec<_> = r.bag().inventory().stacks().iter().map(|s| (s.count, charge_left(&s.attrs))).collect();
    assert_eq!(pieces, [(3, None)]);
}

#[test]
fn a_dropped_ring_comes_back_with_its_charge() {
    let mut r = rig(true);
    let ring = r.give(RING, 1);
    r.pick(ring);
    r.cast();
    let left = r.charge(ring);
    let ws = sf_world::WorldspaceId::new("test");
    let lies = crate::item_drop::drop_stack(r.app.world_mut(), ring, 1, &ws, sf_coords::WorldTransform::IDENTITY).expect("dropped");
    r.run();
    assert_eq!((r.bag().count(&RecordId::new(RING)), r.item(), r.variant()), (0, None, None));
    // The streaming would show it: here it is active by hand.
    let shown = r.app.world().resource::<sf_world_bevy::WorldOverlay>().0.read().unwrap().placed(lies).expect("lies there").1.clone();
    let placement = sf_world::IndexedPlacement { placement: shown.clone(), radius: 0.0 };
    let entry = ActivePlacement { placement, worldspace: ws, cell: bevy_math::IVec3::ZERO, cell_entity: Entity::PLACEHOLDER };
    r.app.world_mut().resource_mut::<ActivePlacements>().0.insert(lies, entry);
    r.app.world_mut().write_message(TakeRequest { player: PlayerId::HOST, target: lies, record: RecordId::new(RING), kind: TakeKind::Item });
    r.run();
    let back = r.bag().inventory().stacks().iter().find(|s| s.item == RecordId::new(RING)).expect("picked up");
    assert_eq!((charge_left(&back.attrs), left.is_some()), (left, true));
}

#[test]
fn the_dead_and_the_switched_off_cast_nothing_and_a_load_forgets_the_choice() {
    let mut r = rig(false);
    let (base, ring) = (r.strength(), r.give(RING, 1));
    r.pick(ring);
    r.cast();
    assert_eq!((r.item(), r.strength(), r.bag().is_equipped(ring), r.charge(ring)), (None, base, false, None), "off");

    r.switch(true);
    r.pick(ring);
    crate::stats::restore_player_sheet(r.app.world_mut(), HOST_KEY, None, None);
    assert_eq!(r.item(), None, "loaded");
    r.run();
    r.pick(ring);
    r.switch(false);
    assert_eq!(r.item(), None, "switched off");

    r.switch(true);
    r.pick(ring);
    let health = r.app.world().resource::<StatTableRes>().0.find("health").unwrap();
    r.app.world_mut().write_message(StatCommand::new(HERO, CauseKind::Rules, vec![StatOp::PoolSetCurrent { pool: health, value: 0.0 }]));
    r.run();
    r.cast();
    assert_eq!((r.item(), r.charge(ring)), (Some(ring), None), "dead");
}
