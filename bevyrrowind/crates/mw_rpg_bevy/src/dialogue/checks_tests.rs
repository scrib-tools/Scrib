//! DQ-42b on the real install, the reachability proof of the owner check DJ-11: the talk lab's
//! trader (Arrille) offers the showcase set under his greeting and "latest rumors" with the
//! player's real stats (a `Locked` Mercantile gate with have/need, a Speechcraft check with its
//! odds, a way out), a passive at a high Speechcraft, picks that resolve and answer with their
//! effects, the retry lock after a failure; `player.stat.speechcraft` reads what the
//! `PcSpeechcraft` filter reads; the percentile odds are even at `dc` and move 1 % per point.

use std::sync::Arc;

use mw_game_core::player::HOST_KEY;
use mw_install::MorrowindInstall;
use mw_rpg::{MwRuleDialogue, MwSheets, MwView};
use mw_stats::{MwGmst, MwTable};
use sf_records::{RecordDb, RecordId};
use sf_rpg::checks::{self as c, CheckMode, CheckSpec};
use sf_rpg::rules::{Concept, DialogueMemory, DialogueTick, MemoryParams, NoMemory, Query, QueryCtx};
use sf_rpg::{ActorKey, ConversationCtx, PlayerId};
use sf_rpg_ui::{DialogueRequest, DialogueView, EntryKind};
use sf_stats_bevy::sf_stats::{Inputs, Sheet, StatOp, StatOwner};
use tes3::esp::{FilterFunction, Npc};

use super::super::{Rpg, Talk, View};
use super::OptionSettings;
use crate::stats::MwStats;

const ARRILLE: ActorKey = ActorKey(7);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// The host player's sheet (the `player` record's start, `skills` set on top) and Arrille's.
struct LabSheets {
    table: Arc<MwTable>,
    player: Sheet,
    npc: Sheet,
}

impl MwSheets for LabSheets {
    fn table(&self) -> Option<&MwTable> {
        Some(&self.table)
    }

    fn player(&self, player: PlayerId) -> Option<&Sheet> {
        (player == PlayerId::HOST).then_some(&self.player)
    }

    fn actor(&self, actor: ActorKey) -> Option<&Sheet> {
        (actor == ARRILLE).then_some(&self.npc)
    }
}

impl LabSheets {
    fn new(db: &Arc<RecordDb>, skills: &[(&str, f32)]) -> Self {
        let (gmst, _) = MwGmst::from_db(db);
        let stats = MwStats { table: Arc::new(MwTable::from_db(db).unwrap()), gmst, db: db.clone() };
        let rules = mw_stats::openmw_rules(&stats.table, &stats.gmst);
        let mut ops = stats.player_ops(None);
        ops.extend(skills.iter().map(|(s, v)| StatOp::SetBase { stat: stats.table.table.find(s).unwrap(), value: *v }));
        let pc = Inputs { is_player: true, ..Inputs::default() };
        let player = mw_stats::new_sheet(&stats.table, &rules, StatOwner::Player(HOST_KEY), &pc, &ops).0;
        let npc_ops = stats.actor_ops(&id("arrille")).unwrap();
        let npc = mw_stats::new_sheet(&stats.table, &rules, StatOwner::Actor(ARRILLE), &Inputs::default(), &npc_ops).0;
        Self { table: stats.table, player, npc }
    }

    /// The player's modified stat, truncated (what `Pc<Skill>` reads).
    fn stat(&self, name: &str) -> f64 {
        let t = &self.table.table;
        f64::from(self.player.view(t).modified(t.find(name).unwrap()).trunc())
    }
}

/// An open conversation with Arrille, after the host's first frame.
struct Lab {
    rpg: Rpg,
    talk: Talk,
    view: DialogueView,
    mem: DialogueMemory,
    sheets: LabSheets,
    settings: OptionSettings,
    now: DialogueTick,
}

impl Lab {
    fn open(db: &Arc<RecordDb>, skills: &[(&str, f32)]) -> Self {
        let sheets = LabSheets::new(db, skills);
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(rpg.add_actor(ARRILLE, &id("arrille"), "Seyda Neen"));
        let (talk, view) = rpg.open(ARRILLE, &sheets).expect("Arrille talks");
        let mem = DialogueMemory::new(MemoryParams::defaults(64.0));
        let mut lab = Self { rpg, talk, view, mem, sheets, settings: OptionSettings::default(), now: DialogueTick(10) };
        lab.frame();
        lab
    }

    fn frame(&mut self) {
        self.now = DialogueTick(self.now.0 + 1);
        self.rpg.options_tick(&mut self.talk, &mut self.view, &mut self.mem, self.now, &self.settings, &self.sheets);
    }

    fn rows(&self) -> Vec<(String, bool)> {
        self.view.options().iter().map(|r| (r.text(), r.enabled)).collect()
    }

    fn value_of(&self, label: &str) -> i32 {
        self.view.options().iter().find(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}: {:?}", self.rows())).value
    }

    fn pick(&mut self, label: &str) -> Option<c::CheckTry> {
        let value = self.value_of(label);
        self.now = DialogueTick(self.now.0 + 1);
        let tried = self.rpg.pick_option(&mut self.talk, &mut self.view, value, &mut self.mem, self.now, &self.settings, &self.sheets);
        tried.unwrap_or_else(|e| panic!("pick {label}: {e}"))
    }

    fn ask(&mut self, topic: &str) {
        self.rpg.request(&mut self.talk, &mut self.view, &DialogueRequest::Ask(id(topic)), &self.sheets);
        self.frame();
    }

    fn last_line(&self) -> String {
        self.view.entries().rev().find_map(|e| if let EntryKind::Line(l) = &e.kind { Some(l.text()) } else { None }).unwrap_or_default()
    }

    fn interjections(&self) -> Vec<(String, String)> {
        self.view
            .entries()
            .filter_map(|e| if let EntryKind::Interjection { skill, text } = &e.kind { Some((skill.clone(), text.clone())) } else { None })
            .collect()
    }

    fn disposition_change(&self) -> i32 {
        self.rpg.state.npcs.modifier(ARRILLE)
    }
}

fn real_db() -> Option<Arc<RecordDb>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db))
}

const BACK: &str = "You keep the good stock in the back, don't you?";
const HAGGLE: &str = "Surely you can do better on prices for a friend.";
const LEAVE: &str = "Never mind.";
const HAGGLE_PASS: &str = "For you? All right. A little better, then.";
const HAGGLE_FAIL: &str = "Friend? We met a minute ago.";

#[test]
fn the_talk_lab_trader_offers_checks_and_gated_options() {
    let Some(db) = real_db() else { return };
    assert!(mw_base::GAME.text("levels/talk-lab.ron").contains("(id: \"arrille\""), "Arrille is in the talk lab");
    assert!(db.get::<Npc>(&id("arrille")).is_some(), "an NPC record");
    let names = mw_rpg::checks::stat_names(&db);
    let (merc_name, speech_name) = (&names[&id("mercantile")], &names[&id("speechcraft")]);

    // The player's start: a locked gate with the real Mercantile, the check's real odds.
    let mut lab = Lab::open(&db, &[]);
    let (merc, speech) = (lab.sheets.stat("mercantile"), lab.sheets.stat("speechcraft"));
    eprintln!("start: Mercantile {merc}, Speechcraft {speech}");
    assert!(merc < 50.0 && speech < 25.0, "the start is below the gate and the passive");
    let rolls = lab.settings.check_rules();
    let odds = c::odds(&rolls, CheckSpec { dc: 20, mode: CheckMode::Roll }, speech);
    let band = lab.settings.edges.band(odds);
    let band = sf_rpg_ui::OptionLabels::default().band(band).to_owned();
    assert_eq!(
        lab.rows(),
        [
            (format!("[{merc_name} {merc}/50] {BACK}"), false),
            (format!("[{speech_name}: {band} {}%] {HAGGLE}", (odds + 5) / 10), true),
            (LEAVE.to_owned(), true),
        ],
        "under the greeting"
    );
    assert!(lab.interjections().is_empty(), "no passive at Speechcraft {speech}");

    // `player.stat.speechcraft` is the `PcSpeechcraft` filter's value.
    {
        let v = View { c: &lab.rpg.content, s: &lab.rpg.state, g: &lab.rpg.script_locals, sheets: &lab.sheets };
        let dlg = &lab.rpg.content.dialogue;
        let rules = MwRuleDialogue::new(dlg, &v);
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ARRILLE, speaker_base: id("arrille"), choice: None };
        let key = dlg.rules.db.table().key("player.stat.speechcraft").expect("interned by the pack");
        let q = Query::new(Concept::Greeting, QueryCtx::from(&ctx), DialogueTick(0));
        let fact = dlg.rules.db.read_fact(key, &q, rules.facts(), &NoMemory).number();
        assert_eq!(fact, v.function(&ctx, FilterFunction::PcSpeechcraft).map(f64::from));
        assert_eq!(fact, Some(speech));
    }

    // The percentile odds: even at dc, 1 % per point at k = 1.
    assert_eq!(c::odds(&rolls, CheckSpec { dc: 20, mode: CheckMode::Roll }, 20.0), 500);
    assert_eq!(c::odds(&rolls, CheckSpec { dc: 20, mode: CheckMode::Roll }, 21.0), 510);
    assert_eq!(c::odds(&rolls, CheckSpec { dc: 20, mode: CheckMode::Roll }, 19.0), 490);

    // A locked option is refused; the check resolves and answers with its effect.
    let gate = lab.value_of(BACK);
    let refused = lab.rpg.pick_option(&mut lab.talk, &mut lab.view, gate, &mut lab.mem, lab.now, &lab.settings, &lab.sheets);
    assert!(refused.is_err(), "the gate is locked");
    let tried = lab.pick(HAGGLE).expect("a check option rolls");
    eprintln!("haggle: roll {} at {} permille, passed {}", tried.roll, tried.odds, tried.passed);
    assert_eq!(tried.odds, odds);
    assert_eq!(lab.last_line(), if tried.passed { HAGGLE_PASS } else { HAGGLE_FAIL });
    assert_eq!(lab.disposition_change(), if tried.passed { 10 } else { -2 });
    lab.frame();
    assert!(lab.rows().is_empty(), "the answer carries no options");

    // Asked again under "latest rumors": a failure stays locked, a pass is spent.
    lab.ask("latest rumors");
    let rows = lab.rows();
    if tried.passed {
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.iter().all(|(t, _)| !t.contains(HAGGLE)));
    } else {
        assert!(rows.contains(&(format!("[Failed] {HAGGLE}"), false)), "{rows:?}");
    }
    assert!(lab.pick(LEAVE).is_none());
    assert_eq!(lab.last_line(), "As you like.");

    // High skills: the gate opens and answers, the passive speaks once.
    let mut lab = Lab::open(&db, &[("mercantile", 60.0), ("speechcraft", 40.0)]);
    assert_eq!(lab.rows()[0], (BACK.to_owned(), true));
    let said = lab.interjections();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, *speech_name);
    assert!(said[0].1.starts_with("He smiles"), "{said:?}");
    assert!(lab.pick(BACK).is_none());
    assert_eq!(lab.last_line(), "Hah. A trader's eye. For you, the back room is open.");
    assert_eq!(lab.disposition_change(), 5);
    // `once` per speaker: the next greeting has no passive.
    let (talk, view) = lab.rpg.open(ARRILLE, &lab.sheets).unwrap();
    (lab.talk, lab.view) = (talk, view);
    lab.frame();
    assert!(lab.interjections().is_empty(), "the passive spoke once");
    assert_eq!(lab.rows().len(), 3, "the set again");
}

/// DQ-45b: a `Learn` effect (an overheard exchange line, a session rule) teaches as `AddTopic`.
#[test]
fn learn_effect_is_add_topic() {
    let op = super::effect_op(&sf_rpg::rules::DialogueEffect::Learn(id("ashlanders")), &mw_rpg::NoSheets);
    assert_eq!(op, Some(mw_rpg::ResultEffect::AddTopic(id("ashlanders"))));
}

/// A `Stage` effect is the journal's own operation, which knows the entry and what finishes.
#[test]
fn stage_effect_is_journal() {
    let op = super::effect_op(&sf_rpg::rules::DialogueEffect::Stage { quest: id("lost_kettle"), stage: 40, finish: false }, &mw_rpg::NoSheets);
    assert_eq!(op, Some(mw_rpg::ResultEffect::Journal { quest: id("lost_kettle"), index: 40 }));
}

/// An `Item` effect gives with a positive count and takes with a negative one.
#[test]
fn item_effect_gives_and_takes() {
    let op = |count| super::effect_op(&sf_rpg::rules::DialogueEffect::Item { item: id("test_stone"), count }, &mw_rpg::NoSheets);
    let (target, item) = (mw_rpg::Target::Player, id("test_stone"));
    assert_eq!(op(2), Some(mw_rpg::ResultEffect::AddItem { target: target.clone(), item: item.clone(), count: 2 }));
    assert_eq!(op(-3), Some(mw_rpg::ResultEffect::RemoveItem { target, item, count: 3 }));
}
