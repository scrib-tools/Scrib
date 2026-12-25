//! Result runner over `sf_rpg` state with a world test double (synthetic scripts).

use std::collections::HashMap;

use sf_records::RecordId;
use sf_rpg::{
    ActorKey, Attrs, CharacterRpg, Choice, ConversationCtx, PlayerId, RpgCommand, StageFlags,
    WorldRpg,
};

use crate::{
    CrimeCall, GlobalNumber, MwResults, MwWorld, ResultCall, ResultEffect, ResultError, ResultReport,
    ResultRunner, ResultState, ScriptVar, Target, VarType,
};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// World test double: globals, script variables and world-held items in maps.
#[derive(Default)]
struct TestWorld {
    globals: HashMap<RecordId, GlobalNumber>,
    vars: HashMap<(Target, RecordId), ScriptVar>,
    items: HashMap<(Target, RecordId), u64>,
    /// `GetPCInJail`'s world answer.
    jailed: bool,
    /// `GetPCTraveling`'s world answer.
    traveling: bool,
    /// `GetDeadCount`'s world answers.
    deaths: HashMap<RecordId, i32>,
    /// Whose `OnDeath` is unread.
    died: Vec<Target>,
    /// Whose script line is not over.
    speaking: Vec<Target>,
}

impl MwWorld for TestWorld {
    fn pc_in_jail(&self, _: &ConversationCtx) -> bool {
        self.jailed
    }
    fn pc_traveling(&self, _: &ConversationCtx) -> bool {
        self.traveling
    }
    fn roll(&self, sides: u32) -> Option<u32> {
        Some(sides - 1)
    }
    fn ask(&self, _: &ConversationCtx, target: &Target, call: &mw_script::AskCall) -> Option<f64> {
        (call.function == mw_script::AskFn::HasSpell && *target == Target::Player).then_some(0.0)
    }
    fn deaths(&self, base: &RecordId) -> i32 {
        self.deaths.get(base).copied().unwrap_or(0)
    }
    fn died_unseen(&self, _: &ConversationCtx, target: &Target) -> bool {
        self.died.contains(target)
    }
    fn say_done(&self, _: &ConversationCtx, target: &Target, said: &[&Target]) -> bool {
        !self.speaking.contains(target) && !said.contains(&target)
    }
    fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        self.globals.get(name).copied()
    }
    fn var(&self, _: &ConversationCtx, target: &Target, name: &RecordId) -> Option<ScriptVar> {
        self.vars.get(&(target.clone(), name.clone())).copied()
    }
    fn item_count(&self, _: &ConversationCtx, target: &Target, item: &RecordId) -> u64 {
        self.items
            .get(&(target.clone(), item.clone()))
            .copied()
            .unwrap_or(0)
    }
}

fn world() -> TestWorld {
    let mut w = TestWorld::default();
    w.globals.insert(id("g_count"), GlobalNumber::Int(0));
    w.globals.insert(id("g_ratio"), GlobalNumber::Float(0.5));
    w.vars.insert(
        (Target::Speaker, id("state")),
        ScriptVar {
            ty: VarType::Short,
            value: 0.0,
        },
    );
    w.vars.insert(
        (Target::Actor(id("other_npc")), id("met")),
        ScriptVar {
            ty: VarType::Long,
            value: 3.0,
        },
    );
    w.items.insert((Target::Speaker, id("gem")), 4);
    w
}

fn ctx() -> ConversationCtx {
    ConversationCtx {
        player: PlayerId::HOST,
        speaker: ActorKey(1),
        speaker_base: id("test_npc"),
        choice: None,
    }
}

struct Fixture {
    world: WorldRpg,
    pc: CharacterRpg,
    env: TestWorld,
    results: MwResults,
}

impl Fixture {
    fn new() -> Self {
        Self {
            world: WorldRpg::default(),
            pc: CharacterRpg::default(),
            env: world(),
            results: MwResults::new(),
        }
    }

    fn run_as(&mut self, response: &str, script: &str) -> Result<Vec<ResultEffect>, ResultError> {
        let state = ResultState {
            world: &self.world,
            player: &self.pc,
            env: &self.env,
        };
        let (ctx, topic, response) = (ctx(), id("topic"), id(response));
        self.results.runner(state).run(ResultCall {
            ctx: &ctx,
            topic: &topic,
            response: &response,
            script,
        })
    }

    fn run(&mut self, script: &str) -> Vec<ResultEffect> {
        self.run_as("r", script).unwrap()
    }
}

#[test]
fn quest_result_becomes_effects_in_order() {
    let mut f = Fixture::new();
    f.pc.loadout.add(id("lost_ring"), 1, Attrs::new()).unwrap();
    let effects = f.run(
        "Journal \"q_ring\" 100\nAddItem \"lost_ring\" 1\nplayer->RemoveItem \"lost_ring\" 1\n\
         set state to -1\nModDisposition 50\n\"other_npc\"->ModDisposition 40",
    );
    assert_eq!(
        effects,
        [
            ResultEffect::Journal {
                quest: id("q_ring"),
                index: 100
            },
            ResultEffect::AddItem {
                target: Target::Speaker,
                item: id("lost_ring"),
                count: 1
            },
            ResultEffect::RemoveItem {
                target: Target::Player,
                item: id("lost_ring"),
                count: 1
            },
            ResultEffect::SetLocal {
                target: Target::Speaker,
                name: id("state"),
                value: -1.0
            },
            ResultEffect::ModDisposition {
                target: Target::Speaker,
                delta: 50
            },
            ResultEffect::ModDisposition {
                target: Target::Actor(id("other_npc")),
                delta: 40
            },
        ]
    );
    assert!(f.results.drain_reports().is_empty());
}

#[test]
fn journal_reads_see_this_runs_writes() {
    let mut f = Fixture::new();
    f.world
        .apply(RpgCommand::SetStage {
            quest: id("q"),
            stage: 20,
            flags: StageFlags::default(),
            entry: None,
        })
        .unwrap();
    let effects = f.run(
        "Journal q 10\nif ( GetJournalIndex q == 20 )\nAddTopic \"kept\"\nendif\n\
         SetJournalIndex q 5\nif ( GetJournalIndex q == 5 )\nAddTopic \"lowered\"\nendif",
    );
    let topics: Vec<_> = effects
        .iter()
        .filter_map(|e| match e {
            ResultEffect::AddTopic(t) => Some(t.as_str().to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(
        topics,
        ["kept", "lowered"],
        "Journal only raises; SetJournalIndex sets"
    );
}

#[test]
fn item_counts_read_player_world_and_overlay() {
    let mut f = Fixture::new();
    f.pc.loadout.add(id("gem"), 2, Attrs::new()).unwrap();
    let effects = f.run(
        "set state to player->GetItemCount gem\nset met_total to 0\n\
         AddItem gem 1\nif ( GetItemCount gem == 5 )\nset state to state + 10\nendif\n\
         player->RemoveItem gem 9\nif ( player->GetItemCount gem == 0 )\nset state to state + 100\nendif",
    );
    let removed = effects.iter().find_map(|e| match e {
        ResultEffect::RemoveItem { count, .. } => Some(*count),
        _ => None,
    });
    assert_eq!(removed, Some(2), "RemoveItem takes what the holder has");
    assert_eq!(
        effects.last(),
        Some(&ResultEffect::SetLocal {
            target: Target::Speaker,
            name: id("state"),
            value: 112.0
        })
    );
    assert_eq!(
        f.results.drain_reports(),
        [ResultReport::UnknownVariable("speaker.met_total".into())]
    );
}

#[test]
fn removing_nothing_and_adding_nothing_are_no_ops() {
    let mut f = Fixture::new();
    assert!(
        f.run("player->RemoveItem gem 1\nAddItem gem 0\nAddItem gem -3")
            .is_empty()
    );
}

#[test]
fn globals_and_members_convert_and_overlay() {
    let mut f = Fixture::new();
    let effects = f.run(
        "set g_count to 2.9\nset g_ratio to g_ratio + 0.25\nset other_npc.met to other_npc.met * 2\n\
         if ( g_count == 2 )\nset state to g_ratio * 4\nendif",
    );
    assert_eq!(
        effects,
        [
            ResultEffect::SetGlobal {
                name: id("g_count"),
                value: 2.0
            },
            ResultEffect::SetGlobal {
                name: id("g_ratio"),
                value: 0.75
            },
            ResultEffect::SetLocal {
                target: Target::Actor(id("other_npc")),
                name: id("met"),
                value: 6.0
            },
            ResultEffect::SetLocal {
                target: Target::Speaker,
                name: id("state"),
                value: 3.0
            },
        ]
    );
}

#[test]
fn ui_session_and_sound_effects() {
    let mut f = Fixture::new();
    let effects = f.run(
        "Choice \"No.\" 1 \"Yes.\" 2\nMessageBox \"%g drakes\" 25\nPlaySound \"Item Gold Up\"\n\
         SetDisposition 60\nGoodbye",
    );
    assert_eq!(
        effects,
        [
            ResultEffect::Choices(vec![
                Choice {
                    label: "No.".into(),
                    value: 1
                },
                Choice {
                    label: "Yes.".into(),
                    value: 2
                },
            ]),
            ResultEffect::MessageBox {
                text: "25 drakes".into(),
                buttons: vec![],
                asker: None,
            },
            ResultEffect::PlaySound(id("item gold up")),
            ResultEffect::SetDisposition {
                target: Target::Speaker,
                value: 60
            },
            ResultEffect::Goodbye,
        ]
    );
}

/// DQ-14: `Say` names its speaker and the normalized voice path under `sound/` (`OpenMW`
/// `correctSoundPath`), the text kept as the subtitle; `StreamMusic` the track under `music/`.
#[test]
fn say_and_stream_music_effects() {
    let mut f = Fixture::new();
    let effects = f.run(
        "Say \"Vo\\Misc\\Yagrum_1.MP3\" \"Welcome, %PCName.\"\nplayer->Say \"\\vo\\.\\x.wav\" \"\"\n\
         StreamMusic \"Special\\MW_Triumph.mp3\"",
    );
    assert_eq!(
        effects,
        [
            ResultEffect::Say {
                target: Target::Speaker,
                path: "sound/vo/misc/yagrum_1.mp3".into(),
                subtitle: "Welcome, %PCName.".into()
            },
            ResultEffect::Say { target: Target::Player, path: "sound/vo/x.wav".into(), subtitle: String::new() },
            ResultEffect::StreamMusic { path: "music/special/mw_triumph.mp3".into() },
        ]
    );
}

#[test]
fn unhandled_functions_are_reported_once() {
    let mut f = Fixture::new();
    let effects = f.run("SetResistFire 30\nif ( GetCurrentWeather < 60 )\nGoodbye\nendif");
    assert_eq!(
        effects,
        [ResultEffect::Goodbye],
        "an unknown read is neutral"
    );
    f.run_as("other", "SetResistFire 10").unwrap();
    assert_eq!(
        f.results.drain_reports(),
        [
            ResultReport::Unhandled("SetResistFire".into()),
            ResultReport::Unhandled("GetCurrentWeather".into())
        ]
    );
    f.run("SetResistFire 20");
    assert!(f.results.drain_reports().is_empty());
}

#[test]
fn inert_results_never_run_and_are_reported_once() {
    let mut f = Fixture::new();
    let text = "AddTopic \"a\"\nNoSuchFunction 3";
    assert!(f.run(text).is_empty());
    assert!(f.run(text).is_empty());
    let reports = f.results.drain_reports();
    assert!(
        matches!(&reports[..], [ResultReport::Inert { response, .. }] if response.as_str() == "r"),
        "{reports:?}"
    );
}

#[test]
fn edited_text_is_parsed_again() {
    let mut f = Fixture::new();
    assert_eq!(f.run("AddTopic a"), [ResultEffect::AddTopic(id("a"))]);
    assert_eq!(f.run("AddTopic b"), [ResultEffect::AddTopic(id("b"))]);
}

#[test]
fn runaway_loops_fail_the_run() {
    let mut f = Fixture::new();
    f.results.set_step_limit(50);
    let err = f
        .run_as("loop", "while ( 1 )\nAddTopic a\nendwhile")
        .unwrap_err();
    assert!(matches!(err, ResultError::Failed { response, .. } if response.as_str() == "loop"));
}

#[test]
fn message_box_formats_as_openmw() {
    // `%s` takes text (a bare word or a quoted string, never a button); after the values, the
    // button count is the number of quoted strings, labels taken from the front (issue 8129).
    let mut f = Fixture::new();
    let effects = f.run(
        "MessageBox \"Hi %s, %.1f gold\" Fargoth 5 Yes \"No\" \"Maybe\"\nMessageBox \"Go %s?\" \"north\"",
    );
    assert_eq!(
        effects,
        [
            ResultEffect::MessageBox {
                text: "Hi Fargoth, 5.0 gold".into(),
                buttons: vec!["Yes".into(), "No".into()],
                asker: None,
            },
            ResultEffect::MessageBox {
                text: "Go north?".into(),
                buttons: vec![],
                asker: None,
            },
        ]
    );
}

/// The box shows and somebody else may hear it ([`crate::questions`]); the result itself is over before anybody can choose.
#[test]
fn a_result_script_reads_minus_one() {
    let mut f = Fixture::new();
    let effects = f.run("MessageBox \"Pay?\" \"Yes\" \"No\"\nif ( GetButtonPressed == -1 )\nMessageBox \"Not yet.\"\nendif");
    let says = |text: &str, buttons: &[&str]| ResultEffect::MessageBox {
        text: text.into(),
        buttons: buttons.iter().map(|b| (*b).into()).collect(),
        asker: None,
    };
    assert_eq!(effects, [says("Pay?", &["Yes", "No"]), says("Not yet.", &[])]);
}

/// `GetPCTraveling` reads the world's answer, 0 or 1.
#[test]
fn get_pc_traveling_reads_the_world() {
    let mut f = Fixture::new();
    let state = |v: f32| ResultEffect::SetLocal { target: Target::Speaker, name: id("state"), value: v };
    assert_eq!(f.run_as("home", "set state to GetPCTraveling").unwrap(), [state(0.0)]);
    f.env.traveling = true;
    assert_eq!(f.run_as("away", "set state to GetPCTraveling").unwrap(), [state(1.0)]);
}

/// `GetDeadCount` reads the world's count; `OnDeath` reads 1 once, and says the death was seen.
#[test]
fn deaths_are_counted_and_each_is_seen_once() {
    let mut f = Fixture::new();
    let state = |v: f32| ResultEffect::SetLocal { target: Target::Speaker, name: id("state"), value: v };
    f.env.deaths.insert(id("rat_cave_fgrh"), 3);
    f.env.died.push(Target::Speaker);
    assert_eq!(
        f.run("set state to GetDeadCount \"rat_cave_fgrh\"
set state to GetDeadCount \"rat\"
set state to OnDeath
set state to OnDeath"),
        [state(3.0), state(0.0), ResultEffect::DeathSeen { target: Target::Speaker }, state(1.0), state(0.0)]
    );
}

/// `SayDone` reads 0 while the world says its target speaks, and from a `Say` of the same result on.
#[test]
fn say_done_waits_for_the_line() {
    let mut f = Fixture::new();
    let state = |v: f32| ResultEffect::SetLocal { target: Target::Speaker, name: id("state"), value: v };
    f.env.speaking.push(Target::Player);
    let ops = f.run("set state to SayDone
Say \"vo\\a.mp3\" \"\"
set state to SayDone
set state to player->SayDone
set state to other_npc->SayDone");
    let said = ResultEffect::Say { target: Target::Speaker, path: "sound/vo/a.mp3".into(), subtitle: String::new() };
    assert_eq!(ops, [state(1.0), said, state(0.0), state(0.0), state(1.0)]);
}

/// DQ-15a: the crime calls and `ShowMap` become effects in call order; `GetPCInJail` reads the
/// world, and 1 after a `GoToJail` earlier in the same result; an empty prefix is reported once
/// and dropped.
#[test]
fn crime_calls_show_map_and_jail_reads() {
    let mut f = Fixture::new();
    let state = |v: f32| ResultEffect::SetLocal { target: Target::Speaker, name: id("state"), value: v };
    assert_eq!(
        f.run("set state to GetPCInJail
PayFine
PayFineThief
GoToJail
set state to GetPCInJail
ShowMap \"Vivec\""),
        [
            state(0.0),
            ResultEffect::Crime(CrimeCall::PayFine),
            ResultEffect::Crime(CrimeCall::PayFineThief),
            ResultEffect::Crime(CrimeCall::GoToJail),
            state(1.0),
            ResultEffect::ShowMap { prefix: "Vivec".into() },
        ]
    );
    f.env.jailed = true;
    assert_eq!(f.run_as("in_jail", "set state to GetPCInJail").unwrap(), [state(1.0)]);
    assert_eq!(f.run_as("empty", "ShowMap \"\"
PayFine").unwrap(), [ResultEffect::Crime(CrimeCall::PayFine)]);
    assert_eq!(f.results.drain_reports(), [ResultReport::EmptyShowMap]);
}

/// Dice, roots and the spell book: a run sees the spells it gave and took, and asks for each once in call order.
#[test]
fn scripts_throw_dice_and_change_books() {
    let mut f = Fixture::new();
    let effects = f.run(
        "if ( Random 5 == 4 )\nif ( Random 0 == 0 )\nif ( GetSquareRoot 81 == 9 )\nPlayer->AddSpell \"made up rash\"\nendif\nendif\nendif\n\
         if ( Player->GetSpell \"made up rash\" == 1 )\nPlayer->RemoveSpell \"made up rash\"\nendif\n\
         if ( Player->GetSpell \"made up rash\" == 0 )\nGoodbye\nendif",
    );
    let spell = |learn| ResultEffect::Spell { target: Target::Player, spell: id("made up rash"), learn };
    assert_eq!(effects, [spell(true), spell(false), ResultEffect::Goodbye]);
    assert!(f.results.drain_reports().is_empty());
}
