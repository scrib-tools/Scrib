//! The global-script host over the game API (DQ-4b1b): synthetic scripts, a world test double.

use std::collections::HashMap;

use mw_script::ast::VarType;
use mw_script::{
    Env, FunctionTable, GlobalInstances, Interpreter, MemberLookup, Report, ScriptSet,
};
use sf_records::RecordId;
use sf_rpg::{ActorKey, CharacterRpg, ConversationCtx, PlayerId, WorldRpg};

use crate::{
    CrimeCall, GameOp, GameRun, GameView, GlobalNumber, MwWorld, ScriptHost, ScriptReport, ScriptReports, ScriptVar,
    Target,
};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// Globals `g_count` and `g_seen` (long); no script variables, no world-held items.
struct TestWorld {
    globals: HashMap<RecordId, GlobalNumber>,
}

impl TestWorld {
    fn new() -> Self {
        let globals = [("g_count", 0), ("g_seen", 0)]
            .into_iter()
            .map(|(k, v)| (id(k), GlobalNumber::Int(v)))
            .collect();
        Self { globals }
    }
}

impl MwWorld for TestWorld {
    fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        self.globals.get(name).copied()
    }
    fn var(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> Option<ScriptVar> {
        None
    }
    fn item_count(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> u64 {
        0
    }
    fn say_done(&self, _: &ConversationCtx, target: &Target, said: &[&Target]) -> bool {
        !said.contains(&target)
    }
}

/// Script-compile names: the test globals, every object exists.
struct TestEnv;

impl Env for TestEnv {
    fn global(&self, key: &str) -> Option<VarType> {
        matches!(key, "g_count" | "g_seen").then_some(VarType::Long)
    }
    fn object_exists(&self, _: &str) -> Option<bool> {
        Some(true)
    }
    fn member(&self, _: &str, _: &str) -> MemberLookup {
        MemberLookup::Unknown
    }
}

fn set_of(scripts: &[(&str, &str)]) -> ScriptSet {
    let mut set = ScriptSet::default();
    for (name, text) in scripts {
        assert!(
            set.parse_insert(name, text, FunctionTable::vanilla(), &TestEnv),
            "{name} inert"
        );
    }
    set
}

/// The context of a global tick: the host player; the speaker is unused.
fn ctx() -> ConversationCtx {
    ConversationCtx {
        player: PlayerId::HOST,
        speaker: ActorKey(0),
        speaker_base: id(""),
        choice: None,
    }
}

/// One tick of `instances` over a fresh view: the ops and the new reports.
fn tick(
    set: &ScriptSet,
    interp: &Interpreter,
    instances: &mut GlobalInstances,
    reports: &mut ScriptReports,
) -> Vec<GameOp> {
    let (world, player, env, ctx) = (
        WorldRpg::default(),
        CharacterRpg::default(),
        TestWorld::new(),
        ctx(),
    );
    let view = GameView {
        ctx: &ctx,
        world: &world,
        player: &player,
        env: &env,
    };
    let mut host = ScriptHost::new(view, reports);
    instances.tick(set, interp, &mut host);
    host.into_ops()
}

#[test]
fn a_global_tick_yields_its_ops_in_call_order() {
    let quest = "Begin dq_quest\nSetJournalIndex \"dq_q\" 20\nPlayer->AddItem \"dq_gem\" 2\nEnd\n";
    let set = set_of(&[("dq_quest", quest)]);
    let interp = Interpreter::new(FunctionTable::vanilla());
    let mut instances = GlobalInstances::default();
    instances.start(&set, "dq_quest", None);
    let mut reports = ScriptReports::default();
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(
        ops,
        [
            GameOp::SetJournalIndex {
                quest: id("dq_q"),
                index: 20,
            },
            GameOp::AddItem {
                target: Target::Player,
                item: id("dq_gem"),
                count: 2,
            },
        ]
    );
    assert_eq!(reports.drain(), []);
}

#[test]
fn a_step_limit_run_leaves_no_ops_and_later_runs_see_only_committed_writes() {
    let first = "Begin dq_a\nset g_count to 1\nJournal \"dq_q\" 10\nEnd\n";
    let runaway = "Begin dq_loop\nset g_count to 7\nPlayer->AddItem \"dq_gem\" 1\nwhile ( 1 )\nset g_count to g_count + 1\nendwhile\nEnd\n";
    let reader = "Begin dq_c\nset g_seen to g_count\nEnd\n";
    let set = set_of(&[("dq_a", first), ("dq_loop", runaway), ("dq_c", reader)]);
    let mut interp = Interpreter::new(FunctionTable::vanilla());
    interp.step_limit = 1000;
    let mut instances = GlobalInstances::default();
    for script in ["dq_a", "dq_loop", "dq_c"] {
        instances.start(&set, script, None);
    }
    let mut reports = ScriptReports::default();
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(
        ops,
        [
            GameOp::SetGlobal {
                name: id("g_count"),
                value: 1.0,
            },
            GameOp::Journal {
                quest: id("dq_q"),
                index: 10,
            },
            // dq_c reads dq_a's write, not the dropped run's.
            GameOp::SetGlobal {
                name: id("g_seen"),
                value: 1.0,
            },
        ]
    );
    assert_eq!(
        instances.take_reports(),
        [Report::StepLimit {
            script: "dq_loop".into(),
            line: 4,
        }]
    );
    assert!(!instances.is_running("dq_loop"));
}

/// A hundred runs that only read share one overlay; the first write copies it once, and a rollback drops that copy.
#[test]
fn a_run_copies_the_earlier_writes_only_when_it_writes() {
    let (world, player, env, ctx) = (WorldRpg::default(), CharacterRpg::default(), TestWorld::new(), ctx());
    let mut run = GameRun::new(GameView { ctx: &ctx, world: &world, player: &player, env: &env });
    let (count, seen) = (id("g_count"), id("g_seen"));
    assert!(run.set_global(&count, 7.0));
    let first = run.checkpoint();
    for _ in 0..100 {
        let checkpoint = run.checkpoint();
        assert_eq!((run.global(&count), run.quest_stage(&id("q"))), (Some(7.0), 0));
        assert!(checkpoint.shares(&run) && first.shares(&run), "nothing written, nothing copied");
    }
    assert!(run.set_global(&seen, 1.0));
    assert!(!first.shares(&run));
    run.rollback(first);
    assert_eq!((run.global(&count), run.global(&seen)), (Some(7.0), Some(0.0)));
    assert_eq!(run.ops().len(), 1);
}

#[test]
fn ref_start_script_targets_resolve_as_self() {
    let starter = "Begin dq_start\nshort done\nif ( done == 0 )\n\"dq_fargoth\"->StartScript dq_self\nPlayer->StartScript dq_pc\nStartScript dq_plain\nset done to 1\nendif\nEnd\n";
    let on_self = "Begin dq_self\nAddItem \"dq_gem\" 1\nif ( ( GetItemCount \"dq_gem\" ) == 1 )\nRemoveItem \"dq_gem\" 1\nendif\nEnd\n";
    let on_pc = "Begin dq_pc\nAddItem \"dq_coin\" 3\nEnd\n";
    let plain = "Begin dq_plain\nAddItem \"dq_gem\" 1\nJournal \"dq_q\" 5\nEnd\n";
    let set = set_of(&[
        ("dq_start", starter),
        ("dq_self", on_self),
        ("dq_pc", on_pc),
        ("dq_plain", plain),
    ]);
    let interp = Interpreter::new(FunctionTable::vanilla());
    let mut instances = GlobalInstances::default();
    instances.start(&set, "dq_start", None);
    let mut reports = ScriptReports::default();
    assert_eq!(tick(&set, &interp, &mut instances, &mut reports), []);
    assert_eq!(
        instances.get("dq_self").unwrap().target.as_deref(),
        Some("dq_fargoth")
    );
    // The started scripts first run on the next tick.
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    let fargoth = Target::Actor(id("dq_fargoth"));
    assert_eq!(
        ops,
        [
            GameOp::AddItem {
                target: fargoth.clone(),
                item: id("dq_gem"),
                count: 1,
            },
            // GetItemCount on self reads the run's own AddItem.
            GameOp::RemoveItem {
                target: fargoth,
                item: id("dq_gem"),
                count: 1,
            },
            GameOp::AddItem {
                target: Target::Player,
                item: id("dq_coin"),
                count: 3,
            },
            // A plain global has no self: its AddItem is reported, its Journal still runs.
            GameOp::Journal {
                quest: id("dq_q"),
                index: 5,
            },
        ]
    );
    assert_eq!(
        reports.drain(),
        [ScriptReport::NoSelf {
            script: "dq_plain".into(),
            function: "AddItem".into(),
        }]
    );
    tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(reports.drain(), [], "reported once");
}

/// DQ-14: a global script's `fargoth->Say` and `StreamMusic` are ops; a bare `Say` in a plain
/// global has no self: reported, dropped.
#[test]
fn global_say_and_stream_music() {
    let script = concat!(
        "Begin dq_music\n",
        r#"fargoth->Say "Vo\x.mp3" "Hi""#,
        "\n",
        r#"Say "vo\y.mp3" "Lost""#,
        "\n",
        r#"StreamMusic "Explore\a.mp3""#,
        "\nEnd\n",
    );
    let set = set_of(&[("dq_music", script)]);
    let interp = Interpreter::new(FunctionTable::vanilla());
    let mut instances = GlobalInstances::default();
    instances.start(&set, "dq_music", None);
    let mut reports = ScriptReports::default();
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(
        ops,
        [
            GameOp::Say { target: Target::Actor(id("fargoth")), path: "sound/vo/x.mp3".into(), subtitle: "Hi".into() },
            GameOp::StreamMusic { path: "music/explore/a.mp3".into() },
        ],
        "{:?}",
        reports.drain()
    );
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(ops.len(), 2, "runs every tick");
    assert_eq!(reports.drain(), [ScriptReport::NoSelf { script: "dq_music".into(), function: "Say".into() }]);
}

/// A line another script of the same tick gave is not over; a bare `SayDone` in a plain global has no self: reported, done.
#[test]
fn say_done_counts_the_lines_of_the_tick() {
    let set = set_of(&[
        ("dq_a_says", "Begin dq_a_says\nfargoth->Say \"a.mp3\" \"\"\nEnd\n"),
        ("dq_b_waits", "Begin dq_b_waits\nset g_count to fargoth->SayDone\nset g_seen to SayDone\nEnd\n"),
    ]);
    let interp = Interpreter::new(FunctionTable::vanilla());
    let mut instances = GlobalInstances::default();
    instances.start(&set, "dq_a_says", None);
    instances.start(&set, "dq_b_waits", None);
    let mut reports = ScriptReports::default();
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    let count = |v: f32| GameOp::SetGlobal { name: id("g_count"), value: v };
    let seen = |v: f32| GameOp::SetGlobal { name: id("g_seen"), value: v };
    assert_eq!(ops[1..], [count(0.0), seen(1.0)], "{ops:?}");
    assert_eq!(reports.drain(), [ScriptReport::NoSelf { script: "dq_b_waits".into(), function: "SayDone".into() }]);
}

/// DQ-15a: a global script's crime calls and `ShowMap` become ops; an empty prefix is reported
/// and dropped; `GetPCInJail` sees a `GoToJail` committed earlier in the tick, not a rolled-back
/// one.
#[test]
fn global_crime_calls_show_map_and_jail_read_back() {
    let fine = "Begin dq_fine
PayFineThief
ShowMap \"Vivec\"
ShowMap \"\"
End
";
    let runaway = "Begin dq_jail
GoToJail
while ( 1 )
set g_count to g_count + 1
endwhile
End
";
    let reader = "Begin dq_read
set g_seen to GetPCInJail
End
";
    let jail = "Begin dq_jok
GoToJail
End
";
    let set = set_of(&[("dq_fine", fine), ("dq_jail", runaway), ("dq_read", reader), ("dq_jok", jail)]);
    let mut interp = Interpreter::new(FunctionTable::vanilla());
    interp.step_limit = 1000;
    let mut instances = GlobalInstances::default();
    for script in ["dq_fine", "dq_jail", "dq_read"] {
        instances.start(&set, script, None);
    }
    let mut reports = ScriptReports::default();
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(
        ops,
        [
            GameOp::Crime(CrimeCall::PayFineThief),
            GameOp::ShowMap { prefix: "Vivec".into() },
            // dq_jail hit the step limit: its GoToJail is gone, so dq_read sees no jail.
            GameOp::SetGlobal { name: id("g_seen"), value: 0.0 },
        ]
    );
    assert_eq!(reports.drain(), [ScriptReport::EmptyShowMap { script: "dq_fine".into() }]);

    let mut instances = GlobalInstances::default();
    for script in ["dq_jok", "dq_read"] {
        instances.start(&set, script, None);
    }
    let ops = tick(&set, &interp, &mut instances, &mut reports);
    assert_eq!(
        ops,
        [GameOp::Crime(CrimeCall::GoToJail), GameOp::SetGlobal { name: id("g_seen"), value: 1.0 }]
    );
}
