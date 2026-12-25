//! `memory`: who knows what, how word travels and fades, on made-up deeds.

use sf_ids::{ActorKey, PlayerKey};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::GameTime;
use sf_rpg::recall::RecallSource;
use smallvec::SmallVec;

use crate::memory::*;

const ANN: ActorKey = ActorKey(1);
const BEN: ActorKey = ActorKey(2);
const CAT: ActorKey = ActorKey(3);
const DAN: ActorKey = ActorKey(4);
const EVE: ActorKey = ActorKey(5);
const PLAYER: PlayerKey = PlayerKey(9);
const CONFIG: MemoryConfig =
    MemoryConfig { per_npc: 32, facts_max: 100, forget_below: 0.05, confidence_mul: 0.7, max_hops: 3, swap_n: 2, min_share_confidence: 64 };

fn kinds() -> FactKinds {
    let mut db = RecordDb::new();
    FactKinds::register(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[
        define(kind: "sf.ai.fact_kind", id: "broke_pot", value: (shareable: true, max_hops: 3, salience: 0.8, half_life_days: 10.0, aggregate: true)),
        define(kind: "sf.ai.fact_kind", id: "sang", value: (shareable: true, max_hops: 1, salience: 0.4, half_life_days: 1.0)),
        define(kind: "sf.ai.fact_kind", id: "secret", value: (shareable: false, max_hops: 3, salience: 1.0, half_life_days: 10.0)),
        define(kind: "sf.ai.fact_kind", id: "wrong", value: (shareable: true, max_hops: 3, salience: 1.0, half_life_days: 0.0)),
    ]"#;
    let report = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let (kinds, refused) = FactKinds::from_db(&db);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("wrong"));
    kinds
}

fn deed(kind: &str) -> Deed {
    Deed { kind: RecordId::new(kind), subject: ActorKey::player(PLAYER), about: Some(EVE), place: Some(RecordId::new("mill")), value: 1 }
}

fn day(day: u32) -> GameTime {
    GameTime { day, minute: 0 }
}

struct World {
    kinds: FactKinds,
    config: MemoryConfig,
    store: MemoryStore,
}

impl World {
    fn new() -> Self {
        Self { kinds: kinds(), config: CONFIG, store: MemoryStore::default() }
    }
    /// The store and the rules at `now`.
    fn at(&mut self, now: GameTime) -> (&mut MemoryStore, MemoryRules<'_>) {
        (&mut self.store, MemoryRules { kinds: &self.kinds, config: &self.config, now })
    }
    fn seen(&mut self, kind: &str, by: ActorKey, now: GameTime) -> FactId {
        let (store, rules) = self.at(now);
        let id = store.record(deed(kind), &rules).unwrap();
        assert!(store.witness(by, id, 255, &rules));
        id
    }
    fn swap(&mut self, a: ActorKey, b: ActorKey, now: GameTime) -> Vec<(ActorKey, FactId)> {
        let (store, rules) = self.at(now);
        store.swap(a, b, &rules)
    }
    fn knows(&mut self, who: ActorKey, now: GameTime) -> Vec<Known> {
        let (store, rules) = self.at(now);
        store.known(who, &rules)
    }
}

#[test]
fn word_goes_from_mouth_to_mouth_and_ends() {
    let mut w = World::new();
    let pot = w.seen("broke_pot", ANN, day(1));
    assert!(w.knows(BEN, day(1)).is_empty(), "nobody knows what has not reached them");
    assert_eq!(w.swap(ANN, BEN, day(1)), [(BEN, pot)]);
    assert_eq!(w.swap(BEN, CAT, day(1)), [(CAT, pot)]);
    assert_eq!(w.swap(DAN, CAT, day(1)), [(DAN, pot)], "either side tells");
    let hops: Vec<_> = [ANN, BEN, CAT, DAN].map(|a| w.knows(a, day(1))[0]).iter().map(|k| (k.hops, k.confidence, k.heard_from)).collect();
    assert_eq!(hops, [(0, 255, None), (1, 179, Some(ANN)), (2, 125, Some(BEN)), (3, 88, Some(CAT))]);
    assert!(w.swap(DAN, EVE, day(1)).is_empty(), "three mouths are the end of it");
    assert!(w.swap(ANN, BEN, day(1)).is_empty(), "nothing is told twice");
}

#[test]
fn a_secret_stays_and_a_kind_may_stop_sooner() {
    let mut w = World::new();
    w.seen("secret", ANN, day(1));
    let song = w.seen("sang", ANN, day(1));
    assert_eq!(w.swap(ANN, BEN, day(1)), [(BEN, song)]);
    assert!(w.swap(BEN, CAT, day(1)).is_empty());
}

#[test]
fn a_meeting_passes_on_the_most_telling_first() {
    let mut w = World::new();
    w.config.swap_n = 1;
    let song = w.seen("sang", ANN, day(1));
    let pot = w.seen("broke_pot", ANN, day(1));
    assert_eq!(w.swap(ANN, BEN, day(1)), [(BEN, pot)]);
    assert_eq!(w.swap(ANN, BEN, day(1)), [(BEN, song)]);
}

#[test]
fn it_fades_by_half_and_is_forgotten() {
    let mut w = World::new();
    w.seen("broke_pot", ANN, day(1));
    let kind = w.kinds.get(&RecordId::new("broke_pot")).unwrap();
    assert!((kind.salience_at(day(1), day(11)) - 0.4).abs() < 1e-6);
    // 0.8 halves every 10 days: 0.05 after exactly 40.
    assert_eq!(w.knows(ANN, day(41)).len(), 1);
    assert!(w.knows(ANN, day(42)).is_empty());
    assert!(w.swap(ANN, BEN, day(42)).is_empty());
}

#[test]
fn a_repeat_counts_up_and_its_news_replaces_the_old() {
    let mut w = World::new();
    let pot = w.seen("broke_pot", ANN, day(1));
    w.swap(ANN, BEN, day(1));
    assert_eq!(w.seen("broke_pot", CAT, day(2)), pot, "one fact for the same deed to the same person");
    assert_eq!(w.knows(BEN, day(2))[0].value, 1, "Ben has not heard of the second pot");
    assert_eq!(w.swap(BEN, CAT, day(2)), [(BEN, pot)]);
    let ben = w.knows(BEN, day(2))[0];
    assert_eq!((ben.value, ben.hops, ben.heard_from), (2, 1, Some(CAT)));
    assert_eq!(w.swap(BEN, ANN, day(2)), [(ANN, pot)], "news of the second beats having seen the first");
}

#[test]
fn a_pardon_reaches_everybody_and_a_bribe_one() {
    let mut w = World::new();
    let pot = w.seen("broke_pot", ANN, day(1));
    w.swap(ANN, BEN, day(1));
    assert!(w.store.forget_one(ANN, pot));
    assert!(!w.store.forget_one(ANN, pot));
    assert_eq!((w.knows(ANN, day(1)).len(), w.knows(BEN, day(1)).len()), (0, 1));
    assert!(w.store.retract(pot));
    assert!(w.knows(BEN, day(1)).is_empty());
    let next = w.seen("broke_pot", ANN, day(1));
    assert_ne!(next, pot, "an id is not used again");
    assert_eq!(w.knows(BEN, day(1)), []);
}

#[test]
fn a_full_head_and_a_full_world_drop_the_least() {
    let mut w = World::new();
    w.config.per_npc = 2;
    let first = w.seen("secret", ANN, day(1));
    let pot = w.seen("broke_pot", ANN, day(1));
    let (store, rules) = w.at(day(1));
    let song = store.record(deed("sang"), &rules).unwrap();
    assert!(!store.witness(ANN, song, 255, &rules), "the song is the least telling of three");
    assert_eq!(w.knows(ANN, day(1)).iter().map(|k| k.fact).collect::<Vec<_>>(), [first, pot]);

    w.config.facts_max = 2;
    let new = w.seen("sang", BEN, day(2));
    assert!(w.store.fact(song).is_none(), "nobody knew the song");
    assert!(w.store.fact(new).is_some());
    assert_eq!([first, pot].iter().filter(|f| w.store.fact(**f).is_some()).count(), 1);
}

#[test]
fn dialogue_hears_only_what_the_speaker_knows_of_that_player() {
    let mut w = World::new();
    w.seen("broke_pot", ANN, day(1));
    w.swap(ANN, BEN, day(2));
    let (store, rules) = w.at(day(4));
    let recall = Recall { store, rules };
    let ask = |who, player| {
        let mut out = SmallVec::new();
        recall.known_about(who, player, &mut out);
        out
    };
    let ben = ask(BEN, PLAYER);
    assert_eq!(ben.len(), 1);
    assert_eq!((ben[0].kind.as_str(), ben[0].hops, ben[0].age_days, ben[0].teller), ("broke_pot", 1, 3, Some(ANN)));
    assert_eq!(ben[0].place, Some(RecordId::new("mill")));
    assert!(ask(CAT, PLAYER).is_empty());
    assert!(ask(BEN, PlayerKey(8)).is_empty(), "another player did nothing");
    let mut own = SmallVec::new();
    recall.deeds_of(PLAYER, &mut own);
    assert_eq!((own.len(), own[0].conf, own[0].teller), (1, 255, None));
}

#[test]
fn a_save_keeps_it_all() {
    let mut w = World::new();
    w.seen("broke_pot", ANN, day(1));
    w.swap(ANN, BEN, day(1));
    let bytes = postcard::to_allocvec(&w.store).unwrap();
    assert_eq!(postcard::from_bytes::<MemoryStore>(&bytes).unwrap(), w.store);
}
