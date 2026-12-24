//! A thief's trade, headless: the game's own trade requests (open, stage, quote, accept) with the real veto over made-up
//! people, goods and fence rows.

use bevy_app::{App, FixedUpdate};
use mw_rpg::NoSheets;
use mw_rpg_bevy::dialogue::Talk;
use sf_crime::{Cooling, Taken, VetoPolicy};
use sf_records::RecordFormat;
use sf_rpg::service::{ServiceEventKind, ServiceRequest, SessionId, Side, TradeRefusal};
use sf_rpg::{Attrs, StackId};
use sf_rpg_ui::DialogueView;
use sf_tunables_bevy::{SetBy, SetTunable};
use tes3::esp::{MiscItem, MiscItemData, Npc, ServiceFlags};

use super::*;

const ME: Holder = Holder::Player(PlayerId::HOST);
const MARA: ActorKey = ActorKey(501);
const OLEK: ActorKey = ActorKey(502);
const VICTIM: ActorKey = ActorKey(900);

/// Two merchants of the class `ragman` and the faction `night market`; a bell worth 11, a horn worth 7; `rows` as fences.
fn records(rows: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::default();
    mw_records::register_kinds(&mut db).expect("the TES3 kinds");
    sf_crime::stolen::register_kinds(&mut db).expect("the fence kind");
    let src = db.add_source("made up", &[]);
    for who in ["mara", "olek"] {
        let mut npc = Npc { id: who.into(), name: who.into(), class: "Ragman".into(), faction: "Night Market".into(), ..Npc::default() };
        npc.ai_data.services = ServiceFlags::BARTERS_MISC_ITEMS;
        npc.data.gold = 1000;
        db.define(src, RecordId::new(who), npc).expect("a merchant");
    }
    for (what, value) in [("bell", 11), ("horn", 7)] {
        let item = MiscItem { id: what.into(), data: MiscItemData { value, ..MiscItemData::default() }, ..MiscItem::default() };
        db.define(src, RecordId::new(what), item).expect("an item");
    }
    let read = sf_records::apply_record_file(&mut db, src, &format!("[{rows}]"), RecordFormat::Ron).expect("the rows parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    Arc::new(db)
}

fn fence(id: &str, value: &str) -> String {
    format!(r#"define(kind: "sf.crime.fence", id: "{id}", value: ({value})),"#)
}

struct Shop {
    app: App,
    with: ActorKey,
    talk: Talk,
    view: DialogueView,
    session: SessionId,
}

impl Shop {
    /// The game over `rows` with the switch at `on`; the player holds `held` of the bell in stacks, `stolen` of them from
    /// `owner`, and barters with `with`.
    fn open(rows: &str, on: bool, with: ActorKey, owner: ActorKey, held: &[u32], stolen: u32) -> Self {
        Self::under(rows, on, with, owner, held, stolen, |_| {})
    }

    fn under(rows: &str, on: bool, with: ActorKey, owner: ActorKey, held: &[u32], stolen: u32, setup: impl FnOnce(&mut App)) -> Self {
        let db = records(rows);
        let mut app = tests::app(db.clone());
        let mut rpg = Rpg::new(db).expect("an Rpg");
        assert!(rpg.add_actor(MARA, &RecordId::new("mara"), "a cellar") && rpg.add_actor(OLEK, &RecordId::new("olek"), "a cellar"));
        for (i, n) in held.iter().enumerate() {
            // A mark of its own keeps each a stack.
            let mark = Attrs::new().with("mark", sf_rpg::AttrValue::Int(i64::try_from(i).expect("few")));
            rpg.state.pc.loadout.add(RecordId::new("bell"), *n, mark).expect("bells");
        }
        app.insert_resource(rpg);
        setup(&mut app);
        let taken = Taken {
            item: RecordId::new("bell"),
            owner: OwnerKey::Actor(owner),
            count: stolen,
            day: 0,
            at: WorldPos::ORIGIN,
            currency: false,
            victim_dead: false,
        };
        assert!(app.world_mut().resource_mut::<StolenLedgers>().of_mut(PlayerId::HOST).record_taken(taken));
        if on {
            app.world_mut().write_message(SetTunable::new("crime.fence.enabled", "true", SetBy::Console));
            app.update();
        }
        tick(&mut app);
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        let (mut talk, mut view) = rpg.open(with, &NoSheets).expect("a talk");
        let open = ServiceRequest::Open { provider: with, kind: mw_rpg::MwService::Barter.kind() };
        rpg.service_request(&mut talk, &mut view, &open, &NoSheets, 1);
        let session = rpg.take_service_events().into_iter().find_map(|e| match e.kind {
            ServiceEventKind::ServiceOpened { session, .. } => session,
            _ => None,
        });
        Self { app, with, talk, view, session: session.expect("a trade") }
    }

    fn send(&mut self, request: &ServiceRequest) -> ServiceEventKind {
        let mut rpg = self.app.world_mut().resource_mut::<Rpg>();
        rpg.service_request(&mut self.talk, &mut self.view, request, &NoSheets, 1);
        for v in rpg.take_vetoed_sales() {
            self.app.world_mut().write_message(v);
        }
        for s in self.app.world_mut().resource_mut::<Rpg>().take_goods_sold() {
            self.app.world_mut().write_message(s);
        }
        self.app.world_mut().resource_mut::<Rpg>().take_service_events().remove(0).kind
    }

    /// Puts `count` of the `n`-th stack of bells on the table; the prices of the lines then.
    fn stage(&mut self, n: usize, count: u32) -> Vec<i64> {
        let stack = self.stacks()[n];
        let kind = self.send(&ServiceRequest::Stage { session: self.session, side: Side::Sell, source: ME, stack, count });
        prices(kind)
    }

    /// Puts `count` honest bells of the merchant's own in its store and on the table; the prices of the lines then.
    fn buy(&mut self, count: u32) -> Vec<i64> {
        let (item, with) = (RecordId::new("bell"), self.with);
        let mut rpg = self.app.world_mut().resource_mut::<Rpg>();
        let store = &mut rpg.state.inventories.get_mut(&with).expect("a store").loadout;
        let stack = store.add(item, count, Attrs::new()).expect("bells of its own");
        let source = Holder::Actor(with);
        let kind = self.send(&ServiceRequest::Stage { session: self.session, side: Side::Buy, source, stack, count });
        let ServiceEventKind::TradeQuoted { lines, .. } = kind else { panic!("{kind:?}") };
        lines.iter().map(|l| l.price).collect()
    }

    fn give_gold(&mut self, count: u32) {
        let mut rpg = self.app.world_mut().resource_mut::<Rpg>();
        rpg.state.pc.loadout.add(RecordId::new("gold_001"), count, Attrs::new()).expect("gold");
    }

    fn unstage(&mut self, line: u32, count: u32) -> Vec<i64> {
        prices(self.send(&ServiceRequest::Unstage { session: self.session, line, count }))
    }

    fn accept(&mut self) -> ServiceEventKind {
        let answer = self.send(&ServiceRequest::Accept { session: self.session });
        tick(&mut self.app);
        answer
    }

    fn stacks(&self) -> Vec<StackId> {
        let pc = &self.app.world().resource::<Rpg>().state.pc.loadout;
        pc.inventory().stacks().iter().filter(|s| s.item.as_str() == "bell").map(|s| s.id).collect()
    }

    /// The price column of the player's bells.
    fn column(&self) -> Vec<Option<i64>> {
        let quotes = self.app.world().resource::<Rpg>().trade_quotes(self.session, &NoSheets, 1).expect("a session");
        self.stacks().iter().filter_map(|s| quotes.player.iter().find(|(id, _)| id == s)).map(|p| p.1).collect()
    }

    /// The player's gold, bells and stolen bells; the merchant's money.
    fn have(&self) -> (u64, u64, u32, Option<i64>) {
        let rpg = self.app.world().resource::<Rpg>();
        let (pc, bell) = (&rpg.state.pc.loadout, RecordId::new("bell"));
        let stolen = self.app.world().resource::<StolenLedgers>().get(PlayerId::HOST).map_or(0, |l| l.stolen_count(&bell));
        (pc.count(&RecordId::new("gold_001")), pc.count(&bell), stolen, rpg.services.gold(self.with))
    }
}

fn tick(app: &mut App) {
    for _ in 0..2 {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn prices(kind: ServiceEventKind) -> Vec<i64> {
    let ServiceEventKind::TradeQuoted { lines, merchant_offer, .. } = kind else { panic!("{kind:?}") };
    let prices: Vec<i64> = lines.iter().map(|l| l.price).collect();
    assert_eq!(prices.iter().sum::<i64>(), merchant_offer);
    prices
}

fn done(kind: &ServiceEventKind) -> i64 {
    let ServiceEventKind::TradeDone { balance, .. } = kind else { panic!("{kind:?}") };
    *balance
}

fn refused(kind: &ServiceEventKind) -> &str {
    let ServiceEventKind::TradeRefused { reason: TradeRefusal::Vetoed(veto), .. } = kind else { panic!("{kind:?}") };
    veto.reason.0.as_str()
}

#[test]
fn a_fence_pays_what_the_window_said_and_the_goods_are_nobodys() {
    let mut shop = Shop::open(&fence("faction:night market", ""), true, MARA, VICTIM, &[2], 2);
    assert_eq!(shop.column(), [Some(11)], "half of 22");
    assert_eq!(shop.stage(0, 2), [11]);
    assert_eq!(done(&shop.accept()), 11);
    assert_eq!(shop.have(), (11, 0, 0, Some(989)));
}

#[test]
fn honest_pieces_sell_first_and_at_the_full_price_also_over_two_lines() {
    // Five bells in two stacks, two of them stolen: three are honest.
    let mut shop = Shop::open(&fence("class:ragman", "price: Some(0.3)"), true, MARA, VICTIM, &[4, 1], 2);
    assert_eq!(shop.stage(0, 4), [33 + 3], "3 honest, 1 hot at 11 x 0.3");
    assert_eq!(shop.stage(1, 1), [36, 3], "the last one is hot");
    assert_eq!(shop.unstage(0, 2), [22, 11], "two off the first line: the other is honest now");
    assert_eq!(shop.stage(0, 2), [36, 3]);
    assert_eq!(shop.unstage(0, 4), [11], "alone on the table");
    assert_eq!(shop.stage(0, 4), [11, 22 + 6], "the other way round: 2 honest, 2 hot");
    assert_eq!(done(&shop.accept()), 39);
    assert_eq!(shop.have(), (39, 0, 0, Some(961)));
}

/// The stolen bell goes and an honest one comes, in one deal: what the player has then is honest.
#[test]
fn an_honest_piece_bought_in_the_same_deal_is_not_stolen() {
    let mut shop = Shop::open(&fence("npc:mara", ""), true, MARA, VICTIM, &[1], 1);
    shop.give_gold(20);
    assert_eq!((shop.stage(0, 1), shop.buy(1)), (vec![5], vec![5, 11]));
    assert_eq!(done(&shop.accept()), -6);
    assert_eq!(shop.have(), (14, 1, 0, Some(1006)));
}

/// Three of five are stolen: selling three takes the two honest ones and one stolen, whatever is bought with them.
#[test]
fn what_was_paid_as_stolen_is_what_leaves_the_ledger() {
    let mut shop = Shop::open(&fence("npc:mara", ""), true, MARA, VICTIM, &[4, 1], 3);
    assert_eq!(shop.stage(0, 2), [22], "honest");
    assert_eq!(shop.stage(1, 1), [22, 5], "stolen");
    shop.buy(2);
    assert_eq!(done(&shop.accept()), 5);
    assert_eq!(shop.have(), (5, 4, 2, Some(995)));
}

#[test]
fn a_refused_swap_leaves_the_marks_alone() {
    // One who is no fence says no.
    let mut shop = Shop::open(&fence("npc:mara", ""), true, OLEK, VICTIM, &[1], 1);
    shop.give_gold(20);
    shop.stage(0, 1);
    shop.buy(1);
    assert_eq!(refused(&shop.accept()), REFUSED);
    assert_eq!(shop.have(), (20, 1, 1, Some(1000)));
    // A fence says no to a greedy offer.
    let mut shop = Shop::open(&fence("npc:mara", ""), true, MARA, VICTIM, &[1], 1);
    shop.stage(0, 1);
    shop.buy(1);
    shop.send(&ServiceRequest::SetBalance { session: shop.session, balance: 3 });
    let ServiceEventKind::TradeRefused { reason: TradeRefusal::HaggleFailed { .. }, .. } = shop.accept() else { panic!("sold") };
    assert_eq!(shop.have(), (0, 1, 1, Some(1000)));
}

#[test]
fn a_fence_who_was_robbed_takes_its_own_back() {
    let mut shop = Shop::open(&fence("npc:mara", ""), true, MARA, MARA, &[2], 2);
    shop.stage(0, 2);
    assert_eq!(refused(&shop.accept()), CONFISCATE_LABEL);
    assert_eq!(shop.have(), (0, 0, 0, Some(1000)));
}

/// One more record is one more fence, and a row of one's own beats the faction's. Loaded live, as a reload does.
#[test]
fn one_record_makes_a_fence_and_one_unmakes_it() {
    let mut shop = Shop::open(&fence("npc:mara", ""), true, OLEK, VICTIM, &[1], 1);
    assert_eq!(shop.stage(0, 1), [11], "the plain price, and then a no");
    assert_eq!(refused(&shop.accept()), REFUSED);
    let market = fence("faction:night market", "");
    for (rows, sells) in [(market.clone(), true), (market + &fence("npc:olek", "buys: false"), false)] {
        shop.unstage(0, 1);
        read_fences(shop.app.world_mut(), &records(&rows));
        tick(&mut shop.app);
        assert_eq!(shop.stage(0, 1), [if sells { 5 } else { 11 }]);
        if !sells {
            assert_eq!(refused(&shop.accept()), REFUSED);
        }
    }
    assert_eq!(shop.have(), (0, 1, 1, Some(1000)));
}

const REFUSED: &str = sf_crime::REFUSE_LABEL;

#[test]
fn with_the_switch_off_everybody_refuses_at_the_plain_price() {
    let mut shop = Shop::open(&fence("npc:mara", ""), false, MARA, VICTIM, &[3], 2);
    assert_eq!((shop.column(), shop.stage(0, 3)), (vec![Some(33)], vec![33]));
    assert_eq!(refused(&shop.accept()), REFUSED);
    assert_eq!(shop.have(), (0, 3, 2, Some(1000)));
}

#[test]
fn classic_sells_anywhere_at_the_plain_price_though_there_are_fences() {
    let classic = |app: &mut App| {
        let mut rules = app.world_mut().resource_mut::<CrimeHostRules>();
        (rules.veto, rules.cooling) = (VetoPolicy::VictimOnly, Some(Cooling::Permanent));
        app.insert_resource(MwStolenMode { reconcile: false });
    };
    let mut shop = Shop::under(&fence("npc:mara", ""), true, MARA, VICTIM, &[2], 2, classic);
    assert_eq!(shop.stage(0, 2), [22]);
    assert_eq!(done(&shop.accept()), 22);
    assert_eq!(shop.have(), (22, 0, 2, Some(978)), "stolen forever");
    // Also with an honest one bought in the same deal.
    let mut shop = Shop::under(&fence("npc:mara", ""), true, MARA, VICTIM, &[1], 1, classic);
    shop.stage(0, 1);
    shop.buy(1);
    assert_eq!(done(&shop.accept()), 0);
    assert_eq!(shop.have(), (0, 1, 1, Some(1000)));
}

/// The shipped rows are read, and the game starts with them switched off.
#[test]
fn the_shipped_fences_wait_behind_the_switch() {
    let text = mw_base::GAME.text("records/fences.ron");
    let mut db = RecordDb::default();
    sf_crime::stolen::register_kinds(&mut db).expect("the fence kind");
    let src = db.add_source("mw", &[]);
    let read = sf_records::apply_record_file(&mut db, src, &text, RecordFormat::Ron).expect("fences.ron parses");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let mut app = tests::app(Arc::new(db));
    let fences = app.world().resource::<CrimeFences>().0.clone();
    assert!(!fences.is_empty());
    let refused = tests_witness::start_with_the_shipped_values(&mut app);
    assert!(!refused.iter().any(|r| r.contains(" crime.")), "{refused:?}");
    let settings = *app.world().resource::<CrimeHostSettings>();
    assert!(!settings.fences);
    let guild = MerchantView { actor: MARA, faction: None, keys: vec![RecordId::new("faction:thieves guild")] };
    let price = |s: &CrimeHostSettings| {
        fence_rules(&mw_rules(), s, &CrimeFences(fences.clone())).price_mult(&guild, &RecordId::new("bell"))
    };
    assert_eq!((price(&settings), price(&CrimeHostSettings { fences: true, ..settings })), (None, Some(settings.fence_price_mult)));
}
