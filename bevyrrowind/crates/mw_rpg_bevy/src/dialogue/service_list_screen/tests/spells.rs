//! Buying spells over the dialogue, headless, with the real effects layer: an autocalc seller of made-up records, its
//! book and the player's, the host's own prices.

use mw_rpg::spell_effects_label;
use sf_effects_bevy::sf_effects::{EffectEvent, EffectKey, EffectOp};
use sf_effects_bevy::{EffectCommand, EffectMessage, Effects};
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::CauseKind;
use tes3::esp::{Class, NpcFlags};

use super::*;
use crate::cast::CastRequest;
use crate::effects::test_records::{AUTO_SPELL, CASTER, CASTER_CLASS, HEAL_SPELL, NPC_SPELL, RACE_POWER, TARGET_SPELL, add_caster};

/// The seller (100 gold, autocalc, of a race with a power; its record lists [`NPC_SPELL`] and gives it [`AUTO_SPELL`]) and the
/// player with `gold`. The seller's book holds `book`, the player's nothing.
fn seller(gold: u32, book: &[&str]) -> (App, Entity) {
    seller_of(ServiceFlags::OFFERS_SPELLS, gold, book, |_| ())
}

/// [`seller`] of `services`, with more records over the made-up ones.
pub(super) fn seller_of(services: ServiceFlags, gold: u32, book: &[&str], more: impl FnOnce(&mut RecordDb)) -> (App, Entity) {
    let (mut app, dialogue) = app_with(gold, services, |db, src| {
        add_caster(db, src);
        let caster = db.get::<Npc>(&id(CASTER)).unwrap().clone();
        assert!(caster.npc_flags.contains(NpcFlags::AUTO_CALCULATE));
        let mut trainer = Npc { id: "trainer".into(), name: "Trainer".into(), ..caster };
        (trainer.data.gold, trainer.data.disposition) = (100, 50);
        let later = db.add_source("seller", &[]);
        // An autocalc NPC's services are its class's.
        let mut class = db.get::<Class>(&id(CASTER_CLASS)).unwrap().clone();
        class.data.services = services;
        db.define(later, id(CASTER_CLASS), class).unwrap();
        db.define(later, id("trainer"), trainer).unwrap();
        more(db);
    });
    let owners: Vec<_> = app.world_mut().query::<(Entity, &Stats)>().iter(app.world()).map(|(e, s)| (e, s.owner)).collect();
    for (e, owner) in owners {
        app.world_mut().entity_mut(e).insert(Effects::new(owner));
    }
    stat_tick(&mut app);
    learn(&mut app, StatOwner::Actor(TRAINER), book);
    (app, dialogue)
}

pub(super) fn learn(app: &mut App, owner: StatOwner, spells: &[&str]) {
    let ops = spells.iter().map(|s| EffectOp::Learn { source: id(s) }).collect();
    app.world_mut().write_message(EffectCommand::new(owner, ops));
    stat_tick(app);
}

pub(super) fn knows(app: &mut App, spell: &str) -> usize {
    let mut q = app.world_mut().query::<(&Stats, &Effects)>();
    let (_, fx) = q.iter(app.world()).find(|(s, _)| s.owner == StatOwner::Player(HOST_KEY)).unwrap();
    fx.book.known().iter().filter(|s| **s == id(spell)).count()
}

/// Whether the player, with magicka, casts `spell` by the game's own request.
pub(super) fn casts(app: &mut App, spell: &str) -> bool {
    // The made-up sheet has no health (the dead don't cast) and no magicka; the pools take their points once they have room.
    let idx = app.world().resource::<MwStats>().table.idx.clone();
    let full = |pool| StatOp::PoolSetCurrent { pool, value: 50.0 };
    let room = |stat| StatOp::SetBase { stat, value: 50.0 };
    for ops in [vec![room(idx.health), room(idx.attributes[1])], vec![full(idx.health), full(idx.magicka)]] {
        app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops));
        stat_tick(app);
    }
    let mut seen = app.world_mut().resource_mut::<Messages<EffectMessage>>().get_cursor_current();
    app.world_mut().write_message(CastRequest { player: PlayerId::HOST, source: id(spell), target: None });
    app.update();
    stat_tick(app);
    let events = app.world().resource::<Messages<EffectMessage>>();
    seen.read(events).any(|m| matches!(&m.0, EffectEvent::CastSucceeded { source, .. } if *source == id(spell)))
}

fn row(spell: &str) -> EntryId {
    EntryId(id(spell))
}

fn listed(app: &mut App, screen: Entity) -> Vec<EntryId> {
    view(app, screen).order().to_vec()
}

fn price(app: &mut App, screen: Entity, spell: &str) -> i64 {
    view(app, screen).row(&row(spell)).expect("listed").entry.price
}

fn less(gold: u64, price: i64) -> u64 {
    gold - u64::try_from(price).unwrap()
}

#[test]
fn buying_a_spell_puts_it_in_the_book_and_moves_the_gold() {
    let (mut app, dialogue) = seller(1000, &[HEAL_SPELL]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    assert_eq!(view(&mut app, screen).title(), &label("sSpells"));
    let cost = price(&mut app, screen, HEAL_SPELL);
    assert!(cost > 0);
    let bought = view(&mut app, screen).activate(&row(HEAL_SPELL)).expect("buys at once");
    send(&mut app, screen, bought);
    app.update();
    assert_eq!((gold(&app), app.world().resource::<Rpg>().services.gold(TRAINER)), (less(1000, cost), Some(100 + cost)));
    stat_tick(&mut app);
    assert_eq!(knows(&mut app, HEAL_SPELL), 1);
    app.update();
    assert!(app.world().resource::<Rpg>().paid_spells.is_empty());
    assert!(casts(&mut app, HEAL_SPELL), "castable at once");
    assert!(!casts(&mut app, NPC_SPELL), "not one that was not bought");
}

#[test]
fn the_bought_spell_leaves_the_list() {
    let (mut app, dialogue) = seller(1000, &[HEAL_SPELL]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    assert!(listed(&mut app, screen).contains(&row(HEAL_SPELL)));
    buy_from(&mut app, screen, MwService::Spells, row(HEAL_SPELL));
    app.update();
    let paid = gold(&app);
    // Before the book has it, and ever after.
    for _ in 0..4 {
        assert!(!listed(&mut app, screen).contains(&row(HEAL_SPELL)));
        stat_tick(&mut app);
        app.update();
    }
    // The stale row again: refused, no gold.
    let again = buy_from(&mut app, screen, MwService::Spells, row(HEAL_SPELL));
    assert_eq!((refused(&again), gold(&app), knows(&mut app, HEAL_SPELL)), (vec![EntryRefusal::Unknown], paid, 1));
}

/// Two presses in one frame, and one more before the book's next tick.
#[test]
fn a_second_click_does_not_pay_twice() {
    let (mut app, dialogue) = seller(1000, &[HEAL_SPELL]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    let cost = price(&mut app, screen, HEAL_SPELL);
    let request = ServiceRequest::BuyEntry { provider: TRAINER, kind: MwService::Spells.kind(), entry: row(HEAL_SPELL) };
    for _ in 0..2 {
        app.world_mut().write_message(ServiceScreenEvent { screen, intent: ServiceIntent::Request(request.clone()) });
    }
    app.update();
    assert_eq!(knows(&mut app, HEAL_SPELL), 0, "no tick yet");
    let third = buy_from(&mut app, screen, MwService::Spells, row(HEAL_SPELL));
    assert_eq!((refused(&third), gold(&app)), (vec![EntryRefusal::Unknown], less(1000, cost)));
    stat_tick(&mut app);
    assert_eq!(knows(&mut app, HEAL_SPELL), 1);
}

/// A load between the payment and the tick: the book never gets the spell, which is for sale again.
/// The real reset is `mw_saves_bevy`'s `forget_commands` (tested there through a load); this clears the queue by hand.
#[test]
fn a_spell_lost_on_its_way_is_for_sale_again() {
    let (mut app, dialogue) = seller(1000, &[HEAL_SPELL]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    buy_from(&mut app, screen, MwService::Spells, row(HEAL_SPELL));
    app.update();
    app.world_mut().resource_mut::<Messages<EffectCommand>>().clear();
    stat_tick(&mut app);
    app.update();
    assert!(!listed(&mut app, screen).contains(&row(HEAL_SPELL)), "one tick: still on its way");
    stat_tick(&mut app);
    app.update();
    app.update();
    assert!(listed(&mut app, screen).contains(&row(HEAL_SPELL)));
}

/// The seller's book is empty, as an older save has it: its record gives the spells, never the race's power.
#[test]
fn an_autocalc_seller_offers_its_spells() {
    for book in [&[][..], &[RACE_POWER, AUTO_SPELL, NPC_SPELL]] {
        let (mut app, dialogue) = seller(1000, book);
        let screen = open_service(&mut app, dialogue, MwService::Spells);
        let mut rows = listed(&mut app, screen);
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(rows, [row(AUTO_SPELL), row(NPC_SPELL)], "book {book:?}");
    }
}

#[test]
fn known_spells_are_not_offered_and_an_empty_list_says_so() {
    let (mut app, dialogue) = seller(1000, &[]);
    app.insert_resource(words());
    learn(&mut app, StatOwner::Player(HOST_KEY), &[AUTO_SPELL, NPC_SPELL]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    assert!(listed(&mut app, screen).is_empty());
    let texts = app.world().get::<ServiceListScreen>(screen).unwrap().texts.clone();
    let labels = app.world().resource::<ServiceLabels>();
    assert_eq!(labels.text(&texts.empty.unwrap().0), "This person has no more spells to sell you.");
    assert!(plain(&labels.text(&texts.bought.unwrap().0)).starts_with("You learned {entry} for {price}"));
}

#[test]
fn the_rows_show_the_name_and_what_the_spell_does() {
    let (mut app, dialogue) = seller(1000, &[]);
    app.insert_resource(words());
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    let entry = view(&mut app, screen).row(&row(AUTO_SPELL)).unwrap().entry.clone();
    assert_eq!(entry.detail, EntryDetail::Text(spell_effects_label(&id(AUTO_SPELL))));
    let labels = app.world().resource::<ServiceLabels>();
    assert_eq!(labels.text(&entry.label.0), AUTO_SPELL, "the record's name");
    let about = plain(&labels.text(&spell_effects_label(&id(AUTO_SPELL)).0));
    assert_eq!(about, "restorehealth, 10 points, for 2 s, on yourself");
}

#[test]
fn a_spell_is_refused_when_the_gold_is_short() {
    let (mut app, dialogue) = seller(1, &[]);
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    let v = view(&mut app, screen);
    assert_eq!(v.row(&row(AUTO_SPELL)).unwrap().reason, Some(RowReason::TooExpensive));
    let events = buy_from(&mut app, screen, MwService::Spells, row(AUTO_SPELL));
    assert_eq!((refused(&events), gold(&app)), (vec![EntryRefusal::TooExpensive], 1));
    stat_tick(&mut app);
    assert_eq!(knows(&mut app, AUTO_SPELL), 0);
}

/// The same for a spell whose effect is built but switched off.
#[test]
fn a_spell_whose_effect_is_switched_off_is_shown_and_not_sold() {
    for off in [false, true] {
        let (mut app, dialogue) = seller(1000, &[HEAL_SPELL]);
        app.world_mut().get_resource_or_init::<crate::cast::EffectsOff>().set(EffectKey::new("restorehealth"), off);
        let screen = open_service(&mut app, dialogue, MwService::Spells);
        let refused = off.then(|| RowReason::Refused(label("magic-no-effect")));
        assert_eq!(view(&mut app, screen).row(&row(HEAL_SPELL)).unwrap().reason, refused);
    }
}

/// BG-450: a spell the game cannot cast yet is in the list with why, once, and costs nobody anything.
#[test]
fn a_spell_that_does_nothing_yet_is_shown_and_not_sold() {
    let (mut app, dialogue) = seller(1000, &[TARGET_SPELL]);
    app.insert_resource(words());
    let screen = open_service(&mut app, dialogue, MwService::Spells);
    let why = label("magic-not-yet");
    assert_eq!(view(&mut app, screen).row(&row(TARGET_SPELL)).unwrap().reason, Some(RowReason::Refused(why.clone())));
    let labels = app.world().resource::<ServiceLabels>();
    assert_eq!(labels.text(&why.0), "Spells that fly at a target cannot be cast yet.");
    assert!(!labels.text(&spell_effects_label(&id(TARGET_SPELL)).0).contains("cannot be cast"), "said once");
    let events = buy_from(&mut app, screen, MwService::Spells, row(TARGET_SPELL));
    assert_eq!((refused(&events), gold(&app)), (vec![EntryRefusal::Refused(why)], 1000));
    stat_tick(&mut app);
    assert_eq!(knows(&mut app, TARGET_SPELL), 0);
}
