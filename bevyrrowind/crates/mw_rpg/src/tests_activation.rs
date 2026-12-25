//! The use of a scripted object (`activation.rs`): made-up scripts on made-up placements, ticked as the game
//! ticks them.

use mw_script::ast::VarType;
use mw_script::{
    FunctionTable, GlobalInstances, Interpreter, LocalInstances, LocalKey, MemberLookup, ScriptSet, first_unbound,
};
use sf_records::RecordId;
use sf_rpg::{ActorKey, CharacterRpg, ConversationCtx, PlayerId, WorldRpg};

use crate::questions::{AnswerRule, Asker, Question, ScriptQuestions, listens};
use crate::{
    ActivationFlags, GameOp, GameView, GlobalNumber, MwWorld, ScriptHost, ScriptPose, ScriptReport, ScriptReports, ScriptVar, Target,
    UseRule,
};

/// The global `g_seen` (long), nothing else.
struct TestWorld;

impl MwWorld for TestWorld {
    fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        (name.as_str() == "g_seen").then_some(GlobalNumber::Int(0))
    }
    fn var(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> Option<ScriptVar> {
        None
    }
    fn item_count(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> u64 {
        0
    }
    /// The lever, by itself and by name; a tick is half a second.
    fn script_pose(&self, ctx: &ConversationCtx, target: &Target) -> Option<(u128, ScriptPose, ScriptPose)> {
        let start = ScriptPose { angle: [0.0, 0.0, 30.0], ..ScriptPose::default() };
        (self.actor(ctx, target) == Some(ActorKey(LEVER))).then_some((LEVER, start, start))
    }
    fn world_read(&self, _: &ConversationCtx, _: &Target, read: mw_script::WorldRead<'_>) -> f64 {
        if read == mw_script::WorldRead::SecondsPassed { 0.5 } else { 0.0 }
    }
    fn disabled(&self, ctx: &ConversationCtx, target: &Target) -> bool {
        self.actor(ctx, target) == Some(ActorKey(BANNER))
    }
    fn actor(&self, _: &ConversationCtx, target: &Target) -> Option<ActorKey> {
        match target {
            Target::Ref(placement) => Some(ActorKey(*placement)),
            Target::Actor(name) => match name.as_str() {
                "old_lever" => Some(ActorKey(LEVER)),
                "banner" => Some(ActorKey(BANNER)),
                _ => None,
            },
            _ => None,
        }
    }
}

struct TestEnv;

impl mw_script::Env for TestEnv {
    fn global(&self, key: &str) -> Option<VarType> {
        (key == "g_seen").then_some(VarType::Long)
    }
    fn object_exists(&self, _: &str) -> Option<bool> {
        Some(true)
    }
    fn member(&self, _: &str, _: &str) -> MemberLookup {
        MemberLookup::Unknown
    }
}

/// The placement every script here sits on.
const LEVER: u128 = 7;
/// Another placement, `banner`, hidden before the script runs.
const BANNER: u128 = 8;

/// One script on [`LEVER`], its flags and reports.
struct Lever {
    set: ScriptSet,
    locals: LocalInstances,
    flags: ActivationFlags,
    reports: ScriptReports,
    missing: Option<String>,
    always: bool,
    questions: ScriptQuestions,
}

impl Lever {
    fn new(body: &str) -> Self {
        let table = FunctionTable::vanilla();
        let mut set = ScriptSet::default();
        assert!(set.parse_insert("dq_lever", &format!("Begin dq_lever\n{body}\nEnd\n"), table, &TestEnv), "inert");
        let mut locals = LocalInstances::default();
        locals.insert(&set, LocalKey::Placement(LEVER), "dq_lever");
        let missing = first_unbound(set.get("dq_lever").unwrap(), table);
        let (flags, reports, questions) = (ActivationFlags::default(), ScriptReports::default(), ScriptQuestions::default());
        Self { set, locals, flags, reports, missing, always: false, questions }
    }

    /// One tick's ops.
    fn tick(&mut self) -> Vec<GameOp> {
        let (world, player) = (WorldRpg::default(), CharacterRpg::default());
        let ctx = ConversationCtx {
            player: PlayerId::HOST,
            speaker: ActorKey(0),
            speaker_base: RecordId::new(""),
            choice: None,
        };
        let view = GameView { ctx: &ctx, world: &world, player: &player, env: &TestWorld };
        let rule = |_| UseRule { blocked: self.missing.as_deref(), always: self.always };
        let mut interp = Interpreter::new(FunctionTable::vanilla());
        interp.step_limit = 200;
        let listens = listens(self.set.get("dq_lever").unwrap(), interp.table());
        let answers = |_: &str| AnswerRule { barred: self.missing.as_deref(), listens };
        let mut host = ScriptHost::new(view, &mut self.reports)
            .with_uses(&mut self.flags, &rule)
            .with_questions(&mut self.questions, &answers);
        self.locals.tick(&self.set, &interp, &mut GlobalInstances::default(), &mut host);
        host.into_ops()
    }
}

fn seen(value: f32) -> GameOp {
    GameOp::SetGlobal { name: RecordId::new("g_seen"), value }
}

fn runs(verb: Option<u32>) -> GameOp {
    GameOp::Activate { placement: LEVER, verb }
}

#[test]
fn a_use_reads_one_once_and_the_default_waits_for_activate() {
    let mut lever = Lever::new("set g_seen to OnActivate");
    assert!(!lever.flags.press(LEVER, None), "before the script read OnActivate the default runs");
    assert_eq!(lever.tick(), [seen(0.0)], "a use the default answered is not the script's");
    assert!(lever.flags.press(LEVER, Some(3)), "now the script answers it");
    assert_eq!(lever.tick(), [seen(1.0)]);
    assert_eq!(lever.tick(), [seen(0.0)]);
    assert!(lever.flags.press(LEVER, None), "the default stays away until Activate");
}

#[test]
fn activate_runs_the_waiting_use_once_with_its_verb() {
    let mut lever = Lever::new("if ( OnActivate == 1 )\nActivate\nendif\nif ( MenuMode )\nendif");
    assert_eq!(lever.tick(), []);
    assert!(lever.flags.press(LEVER, Some(3)));
    assert_eq!(lever.tick(), [runs(Some(3))]);
    assert_eq!(lever.tick(), [], "the use ran once");
    assert!(lever.flags.press(LEVER, None), "read again: the next use is the script's too");
    assert_eq!(lever.tick(), [runs(None)]);
}

#[test]
fn activate_without_a_waiting_use_runs_only_what_holds_things() {
    let mut lever = Lever::new("Activate");
    assert_eq!(lever.tick(), [], "an ordinary object");
    assert!(!lever.flags.press(LEVER, None), "Activate gave the default back");
    lever.always = true;
    assert_eq!(lever.tick(), [runs(None)], "a container or an actor");
}

#[test]
fn a_script_with_a_missing_function_leaves_the_default_alone() {
    let mut lever = Lever::new("set g_seen to OnActivate\nif ( GetWeaponDrawn == 1 )\nActivate\nendif");
    for _ in 0..2 {
        assert_eq!(lever.tick(), [seen(0.0)]);
        assert!(!lever.flags.press(LEVER, None));
    }
    let kept = ScriptReport::UseKept { script: "dq_lever".into(), missing: "GetWeaponDrawn".into() };
    let reports = lever.reports.drain();
    assert_eq!(reports.iter().filter(|r| **r == kept).count(), 1, "{reports:?}");

    let mut lever = Lever::new("Activate\nset g_seen to GetWeaponDrawn");
    lever.always = true;
    assert_eq!(lever.tick(), [seen(0.0)], "a container does not open by a half-working script");
}

/// The runaway's writes are gone, and once the host drops its flags the object is an ordinary one again.
#[test]
fn a_failed_script_gives_its_object_back() {
    let mut lever = Lever::new("short n\nif ( OnActivate == 1 )\nActivate\nShowRestMenu\nwhile ( 1 )\nset n to 1\nendwhile\nendif");
    assert_eq!(lever.tick(), []);
    assert!(lever.flags.press(LEVER, None));
    assert_eq!(lever.tick(), [], "rolled back");
    let running = lever.locals.is_running(LocalKey::Placement(LEVER));
    assert!(!running);
    lever.flags.retain(|_| running);
    assert!(!lever.flags.press(LEVER, None), "the default runs again");
}

#[test]
fn a_bed_offers_the_rest_screen_once_per_use() {
    let mut bed = Lever::new("if ( MenuMode == 1 )\nreturn\nendif\nif ( OnActivate == 1 )\nShowRestMenu\nendif");
    assert_eq!(bed.tick(), []);
    assert!(bed.flags.press(LEVER, None));
    assert_eq!(bed.tick(), [GameOp::ShowRestMenu { bed: true }]);
    assert_eq!(bed.tick(), []);
}

/// An object's script greets as that object, or names someone else; asked again every tick, it says so every tick.
#[test]
fn an_objects_script_forces_a_greeting() {
    let mut speaker = Lever::new("ForceGreeting\n\"sela\"->ForceGreeting");
    assert_eq!(speaker.missing, None, "a script that greets runs as written");
    let greet = |target| GameOp::ForceGreeting { target };
    for _ in 0..2 {
        assert_eq!(speaker.tick(), [greet(Target::Ref(LEVER)), greet(Target::Actor(RecordId::new("sela")))]);
    }
    assert_eq!(speaker.reports.drain(), []);
}

fn enabled(target: Target, on: bool) -> GameOp {
    GameOp::SetEnabled { target, on }
}

/// A script that hides its object reads it as hidden in the same run, by itself and by the object's name; saying it again
/// changes nothing.
#[test]
fn an_object_hides_itself_once() {
    let mut lever = Lever::new("Disable\nset g_seen to GetDisabled\nset g_seen to \"old_lever\"->GetDisabled\n\"old_lever\"->Disable\nEnable\nset g_seen to GetDisabled");
    assert_eq!(lever.missing, None, "a script that hides things runs as written");
    let me = || Target::Ref(LEVER);
    assert_eq!(lever.tick(), [enabled(me(), false), seen(1.0), seen(1.0), enabled(me(), true), seen(0.0)]);
}

/// What the world already hides reads so and is not hidden again; the player is never hidden; an unknown name is said once.
#[test]
fn hiding_asks_the_world_first() {
    let mut lever = Lever::new("\"banner\"->Disable\nset g_seen to \"banner\"->GetDisabled\n\"banner\"->Enable\nplayer->Disable\n\"nobody\"->Disable");
    for _ in 0..2 {
        assert_eq!(lever.tick(), [seen(1.0), enabled(Target::Actor(RecordId::new("banner")), true)]);
    }
    let unknown = ScriptReport::NamesNothing { script: "dq_lever".into(), function: "Disable".into(), name: "nobody".into() };
    assert_eq!(lever.reports.drain(), [unknown]);
}

/// A failed run hides nothing.
#[test]
fn a_failed_script_hides_nothing() {
    let mut lever = Lever::new("short n\nDisable\nwhile ( 1 )\nset n to 1\nendwhile");
    assert_eq!(lever.tick(), []);
}

fn turned(z: f64) -> GameOp {
    GameOp::MoveObject { placement: LEVER, pose: ScriptPose { angle: [0.0, 0.0, z], ..ScriptPose::default() } }
}

/// By itself and by its name a script moves one thing, and reads it where it has it; what changes nothing is not said.
#[test]
fn an_objects_script_turns_it() {
    let mut lever = Lever::new(
        "Rotate Z 10\n\"old_lever\"->Rotate Z 10\nset g_seen to GetAngle Z\nset g_seen to GetStartingAngle Z\nSetAngle Z 40\nSetAtStart\nMove X 0",
    );
    assert_eq!(lever.tick(), [turned(35.0), turned(40.0), seen(40.0), seen(30.0), turned(30.0)]);
    assert_eq!(lever.reports.drain(), []);
}

/// What the game does not move is said once, as a call that does not run, and an object whose script moves things keeps its
/// default use until the game does.
#[test]
fn a_script_that_moves_what_does_not_move_leaves_things_alone() {
    let mut lever = Lever::new("set g_seen to OnActivate\n\"banner\"->Rotate Z 10\nset g_seen to \"banner\"->GetPos X");
    for _ in 0..2 {
        assert_eq!(lever.tick(), [seen(0.0), seen(0.0)]);
        assert!(!lever.flags.press(LEVER, None), "the default runs");
    }
    let kept = ScriptReport::UseKept { script: "dq_lever".into(), missing: "Rotate".into() };
    assert_eq!(lever.reports.drain(), [kept, ScriptReport::Unhandled("Rotate".into()), ScriptReport::Unhandled("GetPos".into())]);
}

/// A failed run moves nothing.
#[test]
fn a_failed_script_moves_nothing() {
    let mut lever = Lever::new("short n\nRotate Z 10\nwhile ( 1 )\nset n to 1\nendwhile");
    assert_eq!(lever.tick(), []);
}

/// An item in an inventory is not used in the world, and another object's use is not this script's.
#[test]
fn a_carried_item_reads_no_use_and_a_named_object_is_unhandled() {
    let mut lever = Lever::new("set g_seen to OnActivate\nActivate");
    let stack = LocalKey::Stack { holder: 1, stack: 2 };
    lever.locals.remove(LocalKey::Placement(LEVER));
    lever.locals.insert(&lever.set, stack, "dq_lever");
    lever.always = true;
    assert_eq!(lever.tick(), [seen(0.0)]);
    assert_eq!(lever.reports.drain(), []);

    let mut lever = Lever::new("\"dq_door\"->Activate");
    lever.missing = None;
    assert_eq!(lever.tick(), []);
    assert_eq!(lever.reports.drain(), [ScriptReport::Unhandled("Activate".into())]);
}

/// The lever's question, as the game poses it.
fn asked(text: &str) -> GameOp {
    let asker = Some(Asker::Local(LocalKey::Placement(LEVER)));
    GameOp::MessageBox { text: text.into(), buttons: vec!["Yes".into(), "No".into()], asker }
}

/// The game's side of a tick: the questions among `ops` posed and put on screen, as boxes `from`, `from + 1`, ...
fn show(lever: &mut Lever, ops: Vec<GameOp>, from: u64) -> u64 {
    let mut next = from;
    for op in ops {
        if let GameOp::MessageBox { text, buttons, asker } = op {
            lever.questions.pose(asker, Question { text, buttons });
        }
    }
    lever.questions.show_due(|_, _| {
        next += 1;
        next - 1
    });
    next
}

const ASKS_ONCE: &str = "short asked\nif ( asked == 0 )\nset asked to 1\nMessageBox \"Pull?\" \"Yes\" \"No\"\nendif\nset g_seen to GetButtonPressed";

#[test]
fn an_answer_reads_once_then_minus_one() {
    let mut lever = Lever::new(ASKS_ONCE);
    let ops = lever.tick();
    assert_eq!(ops, [asked("Pull?"), seen(-1.0)]);
    assert_eq!(show(&mut lever, ops, 1), 2);
    assert_eq!(lever.tick(), [seen(-1.0)], "not chosen yet");
    assert!(lever.questions.answer(1, 1));
    assert_eq!(lever.tick(), [seen(1.0)]);
    assert_eq!(lever.tick(), [seen(-1.0)]);
    assert!(!lever.questions.answer(1, 0), "the box is answered");
}

/// Also inside the run that asks.
#[test]
fn a_new_question_forgets_the_old_answer() {
    let mut lever = Lever::new("short n\nset n to n + 1\nMessageBox \"Pull %g?\" n \"Yes\" \"No\"\nset g_seen to GetButtonPressed");
    let ops = lever.tick();
    show(&mut lever, ops, 1);
    assert!(lever.questions.answer(1, 0));
    assert_eq!(lever.tick(), [asked("Pull 2?"), seen(-1.0)]);
    assert_eq!(lever.questions.answers(), []);
}

/// Asked again before the click was heard: the same question keeps its answer, another one does not.
#[test]
fn a_question_asked_again_keeps_the_answer_of_its_box() {
    let me = || Some(Asker::Global("dq_clerk".into()));
    let of = |text: &str| Question { text: text.into(), buttons: vec!["Yes".into(), "No".into()] };
    for (again, heard) in [("Pay?", true), ("Pay more?", false)] {
        let mut questions = ScriptQuestions::default();
        questions.pose(me(), of("Pay?"));
        questions.show_due(|_, _| 1);
        questions.pose(me(), of(again));
        assert_eq!(questions.answer(1, 1), heard, "{again}");
        assert_eq!(questions.is_due(), !heard, "{again}");
        assert_eq!(questions.answers().len(), usize::from(heard));
    }
}

/// Of one asker the box that is up and its replacement can both be open; nobody's boxes all stand for themselves. A save has
/// the last of the one, all of the others, none whose asker stopped.
#[test]
fn a_save_keeps_the_last_question_of_each_asker_and_all_of_nobodys() {
    let who = |id: &str| Some(Asker::Global(id.into()));
    let of = |text: &str| Question { text: text.into(), buttons: vec!["Yes".into(), "No".into()] };
    let mut questions = ScriptQuestions::default();
    let mut next = 0;
    for (asker, text) in [(who("a"), "Old?"), (None, "One?"), (None, "Two?"), (who("gone"), "Gone?"), (None, "Three?")] {
        questions.pose(asker, of(text));
        questions.show_due(|_, _| {
            next += 1;
            next
        });
    }
    questions.pose(who("a"), of("New?"));
    questions.retain(|asker| *asker != Asker::Global("gone".into()));
    // One of nobody's is answered, the others are not.
    assert!(questions.answer(2, 1));
    let open: Vec<_> = questions.unanswered().map(|o| (o.asker.clone(), o.question.clone())).collect();
    assert_eq!(open, [(None, of("Two?")), (None, of("Three?")), (who("a"), of("New?"))]);

    let mut answers = questions.answers().to_vec();
    answers.push((who("gone"), of("Gone?"), 0));
    // An answer thrown away leaves its question, unless its asker asks another one or is gone.
    let thrown = ["kept", "a", "gone"].map(|id| (Asker::Global(id.into()), of("Thrown?")));
    let mut loaded = ScriptQuestions::default();
    loaded.pose(who("b"), of("The other game's?"));
    let mut with_gone = open.clone();
    with_gone.push((who("gone"), of("Gone?")));
    loaded.restore(with_gone, answers, thrown.to_vec(), |asker| *asker != Asker::Global("gone".into()));
    assert_eq!(loaded.unanswered().map(|o| (o.asker.clone(), o.question.clone())).collect::<Vec<_>>(), open);
    assert_eq!(loaded.answers(), [(None, of("One?"), 1)]);
    assert_eq!(loaded.kept(), &thrown[..1]);
    let mut shown = Vec::new();
    loaded.show_due(|old, question| {
        assert_eq!(old, None);
        shown.push(question.text.clone());
        shown.len() as u64
    });
    assert_eq!(shown, ["Two?", "Three?", "New?"]);
}

/// A "yes" could cost something and give nothing (a shrine's offering).
#[test]
fn a_script_that_does_not_run_whole_never_hears_a_yes() {
    let mut lever = Lever::new(&format!("{ASKS_ONCE}\nif ( GetWeaponDrawn == 1 )\nendif"));
    let ops = lever.tick();
    show(&mut lever, ops, 1);
    lever.questions.answer(1, 0);
    assert_eq!(lever.tick(), [seen(-1.0)]);
    assert_eq!(lever.questions.answers(), []);
    let kept = Question { text: "Pull?".into(), buttons: vec!["Yes".into(), "No".into()] };
    assert_eq!(lever.questions.kept(), [(Asker::Local(LocalKey::Placement(LEVER)), kept)], "a build that runs it whole asks again");
    let kept = ScriptReport::AnswerKept { script: "dq_lever".into(), missing: "GetWeaponDrawn".into() };
    assert_eq!(lever.reports.drain().iter().filter(|r| **r == kept).count(), 1, "said once");
}

/// A dialogue result asks, a script that shows no buttons itself reads the answer; one that asks for itself does not.
#[test]
fn an_answer_to_nobodys_question_goes_to_who_only_listens() {
    let reads = "MessageBox \"No %g buttons %s.\" 1 \"here\"\nset g_seen to GetButtonPressed";
    for (body, hears) in [(reads, 1.0), (ASKS_ONCE, -1.0)] {
        let mut lever = Lever::new(body);
        lever.tick();
        lever.questions.pose(None, Question { text: "Pay?".into(), buttons: vec!["Yes".into(), "No".into()] });
        lever.questions.show_due(|_, _| 9);
        assert!(lever.questions.answer(9, 1));
        assert_eq!(lever.tick().last(), Some(&seen(hears)), "{body}");
        assert_eq!(lever.tick().last(), Some(&seen(-1.0)), "{body}");
    }
}
