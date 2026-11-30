//! DQ-24a: INFO filters compiled onto the rule database pick what `MwDialogueRules` picks.
//! Synthetic exact cases for each criterion kind, a seeded sweep of world states over them, and
//! the real-install equivalence (sampled NPC and creature speakers x world states x every topic,
//! greeting, Voice topic and the service refusal; skips without an install), which prints rule
//! and criteria counts and µs per query.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, ConversationCtx, DialogueRules, PlayerId, TopicKind};
use tes3::esp::{
    Creature, Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterFunction, FilterType,
    FilterValue, GlobalValue, GlobalVariable, Npc, Sex,
};

use crate::db::info;
use crate::{ActorFacts, GlobalNumber, MwDialogue, MwDialogueRules, MwFacts, MwRuleDialogue, MwView};

const SPEAKER: ActorKey = ActorKey(7);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A seeded world: every view answer is a hash of (seed, question), so a sweep of seeds walks
/// many states, and both sides of the comparison read the same one.
struct Sampled<'a> {
    speaker: ActorFacts,
    player: ActorFacts,
    seed: u64,
    globals: &'a HashMap<RecordId, GlobalNumber>,
}

const CELLS: [&str; 6] = ["Seyda Neen", "Balmora, Guild of Mages", "Vivec, Foreign Quarter", "Caldera", "Ald'ruhn", "Mournhold"];

fn cell(seed: u64) -> &'static str {
    CELLS[usize::try_from(seed % 6).unwrap_or(0)]
}

impl Sampled<'_> {
    fn h(&self, tag: &str, key: &str) -> u64 {
        let mut x = self.seed;
        for b in tag.bytes().chain([0]).chain(key.bytes()) {
            x = splitmix(x ^ u64::from(b));
        }
        x
    }
}

#[expect(clippy::cast_precision_loss, reason = "small sampled values")]
impl MwView for Sampled<'_> {
    fn speaker(&self, _: &ConversationCtx) -> Option<&ActorFacts> {
        Some(&self.speaker)
    }
    fn player(&self, _: PlayerId) -> Option<&ActorFacts> {
        Some(&self.player)
    }
    fn player_rank(&self, _: PlayerId, faction: &RecordId) -> Option<i32> {
        let h = self.h("rank", faction.as_str());
        (!h.is_multiple_of(3)).then_some(((h >> 8) % 10) as i32)
    }
    fn global(&self, gid: &RecordId) -> Option<GlobalNumber> {
        let h = self.h("global", gid.as_str());
        self.globals.get(gid).map(|g| match g {
            GlobalNumber::Int(_) => GlobalNumber::Int((h % 4) as i32),
            GlobalNumber::Float(_) => GlobalNumber::Float((h % 4) as f32),
        })
    }
    fn local(&self, _: ActorKey, name: &RecordId) -> Option<f32> {
        let h = self.h("local", name.as_str());
        (!h.is_multiple_of(3)).then_some(((h >> 4) % 4) as f32)
    }
    fn quest_stage(&self, quest: &RecordId) -> i32 {
        (self.h("quest", quest.as_str()) % 11) as i32 * 10
    }
    fn item_count(&self, _: PlayerId, item: &RecordId) -> u64 {
        self.h("item", item.as_str()) % 3
    }
    fn dead_count(&self, base: &RecordId) -> i32 {
        (self.h("dead", base.as_str()) % 2) as i32
    }
    fn disposition(&self, _: &ConversationCtx) -> i32 {
        (self.h("disposition", "") % 101) as i32
    }
    fn rank_name(&self, _: &RecordId, _: i32) -> Option<String> {
        None
    }
    fn function(&self, _: &ConversationCtx, f: FilterFunction) -> Option<f32> {
        let h = self.h("fn", &format!("{f:?}"));
        match h % 5 {
            0 => None,
            1 | 2 => Some(((h >> 3) % 3) as f32),
            _ => Some(((h >> 3) % 101) as f32),
        }
    }
}

fn ctx(base: &RecordId, choice: Option<i32>) -> ConversationCtx {
    ConversationCtx { player: PlayerId::HOST, speaker: SPEAKER, speaker_base: base.clone(), choice }
}

#[derive(Default)]
struct Tally {
    queries: u64,
    /// Session-path comparisons (DQ-24b).
    session: u64,
    mismatches: Vec<String>,
    picked: u64,
    refusals: u64,
    oracle: Duration,
    rules: Duration,
}

/// Every topic, the greeting, every Voice topic and the service refusal: rules vs oracle.
#[expect(clippy::many_single_char_names, reason = "a, b: the oracle's and the rules' answers")]
fn compare_all(dlg: &MwDialogue, view: &dyn MwView, c: &ConversationCtx, t: &mut Tally) {
    let oracle = MwDialogueRules::new(dlg, view);
    let facts = MwFacts::new(&dlg.rules, view);
    let mut check = |what: &str, a: Option<(RecordId, RecordId)>, b: Option<(RecordId, RecordId)>, ta: Duration, tb: Duration| {
        t.queries += 1;
        t.oracle += ta;
        t.rules += tb;
        if a.is_some() {
            t.picked += 1;
        }
        if a.as_ref().is_some_and(|(topic, _)| topic.as_str() == crate::db::INFO_REFUSAL) {
            t.refusals += 1;
        }
        if a != b && t.mismatches.len() < 20 {
            t.mismatches.push(format!("{what} speaker {} choice {:?}: oracle {a:?} rules {b:?}", c.speaker_base, c.choice));
        }
    };
    for (topic, entry) in dlg.db.topics() {
        let s = Instant::now();
        let (a, b, tb);
        match entry.kind {
            TopicKind::Greeting => {}
            TopicKind::Bark => {
                a = dlg.db.select(&oracle, c, topic).map(|r| (topic.clone(), r));
                let ta = s.elapsed();
                let s = Instant::now();
                b = dlg.rules.voice(c, topic.as_str(), &facts);
                tb = s.elapsed();
                check(topic.as_str(), a, b, ta, tb);
            }
            TopicKind::Conversation | TopicKind::Service => {
                a = dlg.db.select(&oracle, c, topic).map(|r| (topic.clone(), r)).or_else(|| oracle.fallback(c, topic));
                let ta = s.elapsed();
                let s = Instant::now();
                b = dlg.rules.topic(c, topic, &facts);
                tb = s.elapsed();
                check(topic.as_str(), a, b, ta, tb);
            }
        }
    }
    let s = Instant::now();
    let a = dlg.db.select_greeting(&oracle, c);
    let ta = s.elapsed();
    let s = Instant::now();
    let b = dlg.rules.greeting(c, &facts);
    check("greeting", a, b, ta, s.elapsed());
    let topic = id(crate::barter::SERVICE_REFUSAL_TOPIC);
    let s = Instant::now();
    let a = oracle.service_refusal(c).map(|r| (topic.clone(), r));
    let ta = s.elapsed();
    let s = Instant::now();
    let b = dlg.rules.service_refusal(c, &facts).map(|r| (topic.clone(), r));
    check("service refusal", a, b, ta, s.elapsed());
    compare_session(dlg, view, c, t);
}

/// DQ-24b: the session's calls through [`MwRuleDialogue`] (`DialogueDb::select` /
/// `select_greeting`, `fallback`, `speaker_answers`, `service_refusal`) answer as the oracle's.
fn compare_session(dlg: &MwDialogue, view: &dyn MwView, c: &ConversationCtx, t: &mut Tally) {
    let oracle = MwDialogueRules::new(dlg, view);
    let ruled = MwRuleDialogue::new(dlg, view);
    let mut check = |what: &str, a: &dyn std::fmt::Debug, b: &dyn std::fmt::Debug, same: bool| {
        t.session += 1;
        if !same && t.mismatches.len() < 20 {
            t.mismatches.push(format!("session {what} speaker {} choice {:?}: oracle {a:?} rules {b:?}", c.speaker_base, c.choice));
        }
    };
    for (topic, entry) in dlg.db.topics() {
        let a = dlg.db.select(&oracle, c, topic);
        let b = dlg.db.select(&ruled, c, topic);
        check(topic.as_str(), &a, &b, a == b);
        if entry.kind == TopicKind::Conversation {
            let (a, b) = (oracle.fallback(c, topic), ruled.fallback(c, topic));
            // The session asks `fallback` only after `select` found nothing.
            if dlg.db.select(&oracle, c, topic).is_none() {
                check("fallback", &a, &b, a == b);
            }
            let (a, b) = (oracle.speaker_answers(c, topic), ruled.speaker_answers(c, topic));
            check("speaker_answers", &a, &b, a == b);
        }
    }
    let (a, b) = (dlg.db.select_greeting(&oracle, c), dlg.db.select_greeting(&ruled, c));
    check("greeting", &a, &b, a == b);
    let (a, b) = (oracle.service_refusal(c), ruled.service_refusal(c));
    check("service refusal", &a, &b, a == b);
}

// ---- synthetic ----

fn dial(name: &str, kind: DialogueType2) -> Dialogue {
    Dialogue { id: name.into(), dialogue_type: kind, ..Dialogue::default() }
}

fn filter(kind: FilterType, name: &str, op: FilterComparison, value: i32) -> Filter {
    Filter { filter_type: kind, id: name.into(), comparison: op, value: FilterValue::Integer(value), ..Filter::default() }
}

fn function(f: FilterFunction, op: FilterComparison, value: i32) -> Filter {
    Filter { function: f, ..filter(FilterType::Function, "", op, value) }
}

fn with(mut i: DialogueInfo, edit: impl FnOnce(&mut DialogueInfo)) -> DialogueInfo {
    edit(&mut i);
    i
}

/// One INFO per criterion kind, in topics of every kind.
fn synthetic() -> MwDialogue {
    use FilterComparison::{Equal, Greater, GreaterEqual, Less, NotEqual};
    use FilterType::{Dead, Global, Item, Journal, Local, NotCell, NotClass, NotFaction, NotId, NotLocal, NotRace};
    let t = |list: Vec<DialogueInfo>| list;
    let topic = t(vec![
        with(info("named", "", "a"), |i| i.speaker_id = "fargoth".into()),
        with(info("race", "named", "b"), |i| {
            i.speaker_race = "dark elf".into();
            i.speaker_class = "guard".into();
            i.data.disposition = 40;
        }),
        with(info("faction", "race", "c"), |i| {
            i.speaker_faction = "hlaalu".into();
            i.data.speaker_rank = 3;
            i.data.speaker_sex = Sex::Female;
        }),
        with(info("pc", "faction", "d"), |i| {
            i.player_faction = "fighters guild".into();
            i.data.player_rank = 2;
        }),
        with(info("pcrank", "pc", "e"), |i| i.data.player_rank = 4),
        with(info("cell", "pcrank", "f"), |i| i.speaker_cell = "Balmora".into()),
        with(info("selects", "cell", "g"), |i| {
            i.filters = vec![
                filter(Journal, "ms_q", GreaterEqual, 30),
                filter(Item, "gold_001", Greater, 0),
                filter(Dead, "vedam", Equal, 0),
                filter(Global, "g_int", NotEqual, 2),
                filter(Global, "nonexistent", Equal, 9),
                filter(Local, "state", Less, 3),
            ];
        }),
        with(info("nots", "selects", "h"), |i| {
            i.filters = vec![
                filter(NotId, "fargoth", Equal, 0),
                filter(NotFaction, "hlaalu", Equal, 0),
                filter(NotClass, "guard", Equal, 0),
                filter(NotRace, "dark elf", Equal, 0),
                filter(NotCell, "Vivec", Equal, 0),
                filter(NotLocal, "nolore", Equal, 0),
            ];
            i.data.disposition = 70;
        }),
        with(info("choice", "nots", "i"), |i| i.filters = vec![function(FilterFunction::Choice, Equal, 1)]),
        with(info("fn", "choice", "j"), |i| {
            i.filters = vec![function(FilterFunction::PcSex, Equal, 1), function(FilterFunction::ReactionLow, Less, 50)];
        }),
        with(info("disp", "fn", "k"), |i| i.data.disposition = 90),
    ]);
    let refusal = vec![with(info("ir", "", "no"), |_| {})];
    let service = vec![
        with(info("sr_choice", "", "no trade"), |i| {
            i.filters = vec![function(FilterFunction::Choice, Equal, 2)];
            i.data.disposition = 30;
        }),
        with(info("sr", "sr_choice", "no"), |i| i.data.disposition = 0),
    ];
    MwDialogue::from_topics([
        (dial("Greeting 0", DialogueType2::Greeting), vec![with(info("g0", "", "hi"), |i| i.data.disposition = 60)]),
        (dial("Greeting 3", DialogueType2::Greeting), vec![with(info("g3", "", "yo"), |i| i.speaker_id = "rat".into())]),
        (dial("Greeting 5", DialogueType2::Greeting), topic.clone()),
        (dial("Topic", DialogueType2::Topic), topic.clone()),
        (dial("Hello", DialogueType2::Voice), topic),
        (dial("Info Refusal", DialogueType2::Persuasion), refusal),
        (dial("Service Refusal", DialogueType2::Persuasion), service),
    ])
    .expect("synthetic dialogue")
}

fn npc(base: &str, race: &str, class: &str, faction: Option<&str>, rank: i32, female: bool, cell: &str) -> ActorFacts {
    ActorFacts {
        id: id(base),
        npc: true,
        race: Some(id(race)),
        class: Some(id(class)),
        faction: faction.map(id),
        rank: if faction.is_some() { rank } else { -1 },
        female,
        cell: cell.into(),
        ..ActorFacts::default()
    }
}

fn creature(base: &str) -> ActorFacts {
    ActorFacts { id: id(base), cell: "Seyda Neen".into(), ..ActorFacts::default() }
}

fn speakers() -> Vec<ActorFacts> {
    vec![
        npc("fargoth", "wood elf", "commoner", None, -1, false, "Seyda Neen"),
        npc("guard1", "dark elf", "guard", Some("hlaalu"), 5, true, "Balmora"),
        npc("guard2", "dark elf", "guard", Some("hlaalu"), 1, false, "Vivec, Arena"),
        npc("trader", "imperial", "trader", Some("fighters guild"), 0, true, "Caldera"),
        creature("rat"),
        creature("scamp"),
    ]
}

fn synthetic_globals() -> HashMap<RecordId, GlobalNumber> {
    HashMap::from([(id("g_int"), GlobalNumber::Int(0))])
}

#[test]
fn synthetic_sweep_matches_accepts() {
    let dlg = synthetic();
    let globals = synthetic_globals();
    let mut t = Tally::default();
    for speaker in speakers() {
        for seed in 0..400_u64 {
            let player = ActorFacts { id: id("player"), npc: true, cell: cell(seed).into(), ..ActorFacts::default() };
            let view = Sampled { speaker: speaker.clone(), player, seed, globals: &globals };
            for choice in [None, Some(1), Some(2)] {
                compare_all(&dlg, &view, &ctx(&speaker.id, choice), &mut t);
            }
        }
    }
    assert!(t.mismatches.is_empty(), "{:#?}", t.mismatches);
    // The sweep reaches picks and Info Refusals, not only empty answers.
    assert!(t.picked > t.queries / 10, "{} of {}", t.picked, t.queries);
    assert!(t.refusals > 0);
}

/// Exact: a creature passes the NPC-only checks only when an INFO names it; the greeting index
/// runs across `greeting 0..9`; Info Refusal on a disposition-only miss.
#[test]
fn synthetic_exact_cases() {
    let dlg = synthetic();
    let globals = synthetic_globals();
    let view = |speaker: ActorFacts, seed: u64| Sampled {
        speaker,
        player: ActorFacts { id: id("player"), npc: true, cell: "Caldera".into(), ..ActorFacts::default() },
        seed,
        globals: &globals,
    };
    let rat = view(creature("rat"), 1);
    let facts = MwFacts::new(&dlg.rules, &rat);
    let c = ctx(&id("rat"), None);
    // Greeting 0 has no speaker id: creatures fail it; Greeting 3 names the rat.
    assert_eq!(dlg.rules.greeting(&c, &facts), Some((id("greeting 3"), crate::response_id("Greeting 3", "g3"))));
    let scamp = view(creature("scamp"), 1);
    let facts = MwFacts::new(&dlg.rules, &scamp);
    assert_eq!(dlg.rules.topic(&ctx(&id("scamp"), None), &id("topic"), &facts), None);

    // A disposition-only miss gives Info Refusal (find a seed where it happens for guard2).
    let guard2 = speakers().remove(2);
    let refused = (0..2000_u64).find_map(|seed| {
        let v = view(guard2.clone(), seed);
        let f = MwFacts::new(&dlg.rules, &v);
        dlg.rules.topic(&ctx(&id("guard2"), None), &id("topic"), &f).filter(|(t, _)| t.as_str() == "info refusal")
    });
    assert_eq!(refused, Some((id("info refusal"), crate::response_id("Info Refusal", "ir"))));
    // The compiled DB: 11 INFOs x 3 topics + Hello + 2 greetings + refusal + 2 service + 2 inverted.
    assert_eq!(dlg.rules.stats.rules, 11 * 3 + 2 + 1 + 2 + 2);
    assert_eq!(dlg.rules.stats.raw_keys, 0);
}

// ---- real install ----

#[test]
fn real_install_equivalence() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("mount").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("records");
    let records: &RecordDb = &content.db;
    let built = Instant::now();
    let dlg = MwDialogue::from_records(records).expect("dialogue");
    eprintln!(
        "DQ-24a: {} rules, {} criteria, {} raw keys, built with the dialogue in {:?}",
        dlg.rules.stats.rules,
        dlg.rules.stats.criteria,
        dlg.rules.stats.raw_keys,
        built.elapsed()
    );
    let globals: HashMap<RecordId, GlobalNumber> = records
        .iter::<GlobalVariable>()
        .map(|(gid, g)| {
            let v = match g.value {
                GlobalValue::Float(f) => GlobalNumber::Float(f),
                GlobalValue::Long(l) => GlobalNumber::Int(l),
                GlobalValue::Short(s) => GlobalNumber::Int(i32::from(s)),
            };
            (gid.clone(), v)
        })
        .collect();
    let mut speakers: Vec<ActorFacts> =
        records.iter::<Npc>().step_by(25).map(|(_, n)| ActorFacts::from_npc(records, n, CELLS[n.id.len() % 6])).collect();
    speakers.extend(records.iter::<Creature>().step_by(20).map(|(cid, c)| ActorFacts {
        id: cid.clone(),
        name: c.name.clone(),
        cell: CELLS[cid.as_str().len() % 6].into(),
        ..ActorFacts::default()
    }));
    let mut t = Tally::default();
    for (n, speaker) in speakers.iter().enumerate() {
        for (k, choice) in [None, Some(1), Some(2)].into_iter().enumerate() {
            let seed = (u64::try_from(n).unwrap_or(0) << 4) | u64::try_from(k).unwrap_or(0);
            let player = ActorFacts {
                id: id("player"),
                npc: true,
                female: seed % 2 == 0,
                cell: cell(seed).into(),
                ..ActorFacts::default()
            };
            let view = Sampled { speaker: speaker.clone(), player, seed, globals: &globals };
            compare_all(&dlg, &view, &ctx(&speaker.id, choice), &mut t);
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a printed mean")]
    let per = |d: Duration| d.as_secs_f64() * 1e6 / t.queries.max(1) as f64;
    eprintln!(
        "DQ-24a/b: {} speakers, {} queries ({} session checks), {} picked, {} info refusals; µs per query: rules {:.2}, accepts {:.2}",
        speakers.len(),
        t.queries,
        t.session,
        t.picked,
        t.refusals,
        per(t.rules),
        per(t.oracle)
    );
    assert!(t.mismatches.is_empty(), "{:#?}", t.mismatches);
}
