//! The guards' crime hooks, host side (DQ-15b; `bevyrrowind/docs/specs/dialogue-crime-hooks.md` "Host side"):
//! what result and global scripts' `PayFine` / `PayFineThief` / `GoToJail` / `ShowMap` asked for leaves the RPG host
//! as Bevy messages crime and the map consume; `GetPCInJail` reads what crime reports back; the five arrest globals
//! the guards' greetings filter on are written before a conversation opens and after every step of it.
//!
//! - **Out:** [`MwCrimeScriptCall`] per crime call (crime runs `mw_crime::run_crime_script`: bounty 0, pardon,
//!   confiscation, the sentence); [`JailDue`] for `GoToJail`'s second step; [`ShowMapRequest`] (no world map yet:
//!   logged at debug).
//! - **In:** [`JailStatus`] (crime: a sentence ended, or a saved one resumed on load).
//! - **Two-call `GoToJail`** (`OpenMW` `mwworld/worldimp.cpp` `World::goToJail` 3539-3573 at 4e718b50): the first
//!   call settles at once and puts the player in jail for `GetPCInJail`; the jail itself waits until the player has
//!   read the guard's line and left the window (`OpenMW`'s dialogue pauses the world, so its second call runs on the
//!   first frame after it closes). Inside a conversation the talk is marked and `end_closed_talk` arms the jail; outside
//!   one (a global script, a console line) it is sent on the next run of [`send_crime_hooks`].
//! - **Arrest globals** (`worldimp.cpp` `updateDialogueGlobals` 3485-3512, `mwdialogue/dialoguemanagerimp.cpp`
//!   `updateGlobals` 339-342): `mw_crime::MwDialogueGlobals` from the bounty `GetPCCrimeLevel` reads and the gold
//!   carried, at `Rpg::open` and after each `Rpg::after`.

use std::collections::BTreeSet;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::debug;
use mw_crime::{MwCrimeGmst, MwDialogueGlobals};
use mw_rpg::{CrimeCall, MwSheets};
use sf_records::RecordId;
use sf_rpg::rules::DialogueTick;
use sf_rpg::{ActorKey, ConversationCtx, PlayerId};

pub use mw_crime::MwCrimeScript;

use super::{Rpg, Talk, end_closed_talk};

/// A crime script call for crime's Morrowind host (`run_crime_script` with this player's current jurisdiction).
/// `speaker`: the guard talking (`None`: a global script).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct MwCrimeScriptCall {
    pub player: PlayerId,
    pub speaker: Option<ActorKey>,
    pub script: MwCrimeScript,
    pub tick: DialogueTick,
}

/// `GoToJail`'s second step: crime moves the player to the prison and starts the sentence it settled at the call.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct JailDue {
    pub player: PlayerId,
    pub speaker: Option<ActorKey>,
}

/// `ShowMap`: mark the exterior cells whose name starts with `prefix` as visited on the world map.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ShowMapRequest {
    pub prefix: String,
}

/// From crime: whether the player is in jail now (`false` when a sentence ends, `true` when a saved one resumes).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct JailStatus {
    pub player: PlayerId,
    pub in_jail: bool,
}

/// What scripts asked for since the last [`send_crime_hooks`] (not saved: sent within the frame).
#[derive(Debug, Default)]
pub(crate) struct CrimeHooks {
    calls: Vec<(PlayerId, Option<ActorKey>, CrimeCall)>,
    maps: Vec<String>,
    /// Jails due on this run (conversations that closed, outside-dialogue jails armed on the last run).
    due: Vec<JailDue>,
    /// Outside-dialogue jails armed this run: due on the next.
    armed: Vec<JailDue>,
}

impl CrimeHooks {
    fn is_idle(&self) -> bool {
        self.calls.is_empty() && self.maps.is_empty() && self.due.is_empty() && self.armed.is_empty()
    }
}

/// The players `GetPCInJail` reads as jailed (in `Content`, as the AI runs: world-side, not saved).
pub(crate) type InJail = BTreeSet<PlayerId>;

/// The crime script a call maps to (1:1; `mw_rpg` keeps its own enum, free of `mw_crime`).
#[must_use]
pub fn script(call: CrimeCall) -> MwCrimeScript {
    match call {
        CrimeCall::PayFine => MwCrimeScript::PayFine,
        CrimeCall::PayFineThief => MwCrimeScript::PayFineThief,
        CrimeCall::GoToJail => MwCrimeScript::GoToJail,
    }
}

impl Rpg {
    /// A crime call from a script: queued for crime; `GoToJail` also jails the player for `GetPCInJail` and arms the
    /// second step (on the conversation's close, else the next run).
    pub(crate) fn crime_call(&mut self, talk: Option<&mut Talk>, ctx: &ConversationCtx, call: CrimeCall) {
        let speaker = talk.as_ref().map(|t| t.speaker);
        self.crime.calls.push((ctx.player, speaker, call));
        if call != CrimeCall::GoToJail {
            return;
        }
        self.content.in_jail.insert(ctx.player);
        match talk {
            Some(talk) => talk.jail_pending = true,
            None => self.crime.armed.push(JailDue { player: ctx.player, speaker: None }),
        }
    }

    /// A crime or map effect of a script ([`Rpg::crime_call`], or a `ShowMap` for the map); others are ignored.
    pub(crate) fn crime_effect(&mut self, talk: Option<&mut Talk>, ctx: &ConversationCtx, effect: mw_rpg::ResultEffect) {
        match effect {
            mw_rpg::ResultEffect::Crime(call) => self.crime_call(talk, ctx, call),
            mw_rpg::ResultEffect::ShowMap { prefix } => self.crime.maps.push(prefix),
            _ => {}
        }
    }

    /// A conversation closed: its pending jail is due now.
    pub(crate) fn talk_closed(&mut self, talk: &Talk) {
        if talk.jail_pending {
            self.crime.due.push(JailDue { player: talk.session.ctx().player, speaker: Some(talk.speaker) });
        }
    }

    /// Whether `GetPCInJail` reads 1 for `player`.
    #[must_use]
    pub fn pc_in_jail(&self, player: PlayerId) -> bool {
        self.content.in_jail.contains(&player)
    }

    /// The arrest globals for `player` now: bounty as `GetPCCrimeLevel` reads it (0 without sheets), the gold carried.
    /// TODO(co-op): the gold is `RpgState::pc`'s, the host's.
    pub(crate) fn write_arrest_globals(&mut self, player: PlayerId, sheets: &dyn MwSheets) {
        #[allow(clippy::cast_possible_truncation)] // a bounty is a whole number of gold
        let bounty = sheets.table().zip(sheets.player(player)).map_or(0, |(t, s)| s.view(&t.table).modified(t.idx.bounty) as i32);
        let gold = i32::try_from(self.state.pc.loadout.count(&RecordId::new(crate::inventory::GOLD))).unwrap_or(i32::MAX);
        #[allow(clippy::cast_precision_loss)] // small integers
        for (name, value) in MwDialogueGlobals::compute(bounty, gold, &self.content.crime_gmst).pairs() {
            self.state.globals.insert(RecordId::new(name), value as f32);
        }
    }
}

/// Reads the crime GMSTs once at load.
pub(crate) fn gmst(db: &sf_records::RecordDb) -> MwCrimeGmst {
    MwCrimeGmst::from_db(db)
}

/// Sends what scripts asked for and takes crime's jail reports. Checked before taking, so `Rpg` isn't marked changed
/// every frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn send_crime_hooks(
    mut rpg: ResMut<Rpg>,
    tick: Option<Res<DialogueTick>>,
    mut status: MessageReader<JailStatus>,
    mut commands: Commands,
) {
    for s in status.read() {
        if s.in_jail {
            rpg.content.in_jail.insert(s.player);
        } else {
            rpg.content.in_jail.remove(&s.player);
        }
    }
    if rpg.crime.is_idle() {
        return;
    }
    let tick = tick.map_or(DialogueTick(0), |t| *t);
    let hooks = &mut rpg.crime;
    for (player, speaker, call) in hooks.calls.drain(..) {
        commands.write_message(MwCrimeScriptCall { player, speaker, script: script(call), tick });
    }
    for prefix in hooks.maps.drain(..) {
        debug!("ShowMap {prefix:?}: no world map yet");
        commands.write_message(ShowMapRequest { prefix });
    }
    for due in hooks.due.drain(..) {
        commands.write_message(due);
    }
    hooks.due = std::mem::take(&mut hooks.armed);
}

pub(crate) fn add(app: &mut App) {
    app.add_message::<MwCrimeScriptCall>()
        .add_message::<JailDue>()
        .add_message::<ShowMapRequest>()
        .add_message::<JailStatus>()
        .add_systems(Update, send_crime_hooks.after(end_closed_talk));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy_app::{App, Update};
    use mw_game_core::player::HOST_KEY;
    use mw_rpg::NoSheets;
    use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
    use sf_records::RecordDb;
    use sf_rpg_ui::EntryKind;
    use sf_stats_bevy::sf_stats::{Inputs, Sheet, StatOp, StatOwner};
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
    use sf_ui_screens::DialogueScreen;
    use tes3::esp::{
        Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterType, FilterValue, GlobalValue,
        GlobalVariable, MiscItem, Npc,
    };

    use super::super::{
        ActiveTalk, DialogueClose, DialogueRequestEvent, add_ui_router, close_dialogue, host_dialogue, id, registry,
    };
    use super::*;
    use crate::inventory::GOLD;

    const JAILER: ActorKey = ActorKey(1);
    const FINER: ActorKey = ActorKey(2);
    const CLERK: ActorKey = ActorKey(3);

    fn greeting(n: usize, speaker: &str, text: &str, filters: Vec<Filter>, script: &str) -> DialogueInfo {
        let mut info = DialogueInfo {
            id: format!("g{n}"),
            text: text.into(),
            speaker_id: speaker.into(),
            filters,
            script_text: script.into(),
            ..DialogueInfo::default()
        };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        info
    }

    fn crime_gold(value: i32) -> Filter {
        Filter {
            filter_type: FilterType::Global,
            id: "PCHasCrimeGold".into(),
            comparison: FilterComparison::Equal,
            value: FilterValue::Integer(value),
            ..Filter::default()
        }
    }

    /// `jailer` greets with `GoToJail`, `finer` with `PayFine` + `ShowMap`, `clerk` says "Rich" or "Poor" by
    /// `PCHasCrimeGold` (the poor line gives 60 gold); the five arrest globals; gold.
    fn records() -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for npc in ["jailer", "finer", "clerk"] {
            db.define(src, id(npc), Npc { id: npc.into(), name: npc.into(), ..Default::default() }).unwrap();
        }
        for name in MwDialogueGlobals::NAMES {
            let g = GlobalVariable { id: name.into(), value: GlobalValue::Long(0), ..Default::default() };
            db.define(src, id(name), g).unwrap();
        }
        db.define(src, id(GOLD), MiscItem::default()).unwrap();
        let dial = Dialogue { id: "Greeting 0".into(), dialogue_type: DialogueType2::Greeting, ..Dialogue::default() };
        let infos = [
            greeting(1, "jailer", "To the cells.", Vec::new(), "GoToJail"),
            greeting(2, "finer", "Paid in full.", Vec::new(), "PayFine\nShowMap \"Vivec\""),
            greeting(3, "clerk", "Rich", vec![crime_gold(1)], ""),
            greeting(4, "clerk", "Poor", vec![crime_gold(0)], "player->AddItem gold_001 60"),
        ];
        let mut prev = String::new();
        for mut info in infos {
            info.prev_id.clone_from(&prev);
            prev.clone_from(&info.id);
            db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        }
        db.define(src, id("Greeting 0"), dial).unwrap();
        db
    }

    fn rpg() -> Rpg {
        let mut rpg = Rpg::new(Arc::new(records())).unwrap();
        for (key, npc) in [(JAILER, "jailer"), (FINER, "finer"), (CLERK, "clerk")] {
            assert!(rpg.add_actor(key, &id(npc), "Balmora"));
        }
        rpg
    }

    /// Everything the hooks sent, kept across frames.
    #[derive(Resource, Default)]
    struct Sent {
        calls: Vec<MwCrimeScriptCall>,
        jails: Vec<JailDue>,
        maps: Vec<String>,
    }

    fn collect(
        mut calls: MessageReader<MwCrimeScriptCall>,
        mut jails: MessageReader<JailDue>,
        mut maps: MessageReader<ShowMapRequest>,
        mut sent: ResMut<Sent>,
    ) {
        sent.calls.extend(calls.read().cloned());
        sent.jails.extend(jails.read().copied());
        sent.maps.extend(maps.read().map(|m| m.prefix.clone()));
    }

    /// The player talking to `speaker` (its greeting already ran) in an app with the host's dialogue systems.
    fn talking(speaker: ActorKey) -> (App, Entity) {
        let mut rpg = rpg();
        let (talk, view) = rpg.open(speaker, &NoSheets).unwrap();
        let mut app = App::new();
        add_ui_router(&mut app);
        app.add_message::<DialogueRequestEvent>()
            .insert_resource(rpg)
            .insert_resource(UiRegistryRes(registry()))
            .init_resource::<ScreenStackRes>()
            .init_resource::<Sent>()
            .add_systems(Update, (host_dialogue, end_closed_talk).chain());
        add(&mut app);
        app.add_systems(Update, collect.after(send_crime_hooks));
        let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
        app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry(), "dialogue").unwrap();
        app.finish();
        (app, screen)
    }

    fn sent(app: &App) -> &Sent {
        app.world().resource::<Sent>()
    }

    /// `GoToJail` settles at once (one crime call, `GetPCInJail` 1) and leaves the window open for the guard's line;
    /// the jail is due once, when the player leaves it, by Goodbye or Back. Crime's `JailStatus` ends the sentence.
    #[test]
    fn go_to_jail_settles_at_once_and_jails_when_the_window_closes() {
        for how in [DialogueClose::Goodbye, DialogueClose::Back] {
            let (mut app, screen) = talking(JAILER);
            for _ in 0..4 {
                app.update();
            }
            let call = MwCrimeScriptCall {
                player: PlayerId::HOST,
                speaker: Some(JAILER),
                script: MwCrimeScript::GoToJail,
                tick: DialogueTick(0),
            };
            assert_eq!(sent(&app).calls, [call], "{how:?}: settled once, at the call");
            assert!(sent(&app).jails.is_empty(), "{how:?}: no jail while the window is open");
            assert!(app.world().contains_resource::<ActiveTalk>(), "{how:?}: the guard's line stays readable");
            assert!(app.world().resource::<Rpg>().pc_in_jail(PlayerId::HOST), "{how:?}: GetPCInJail 1");
            close_dialogue(&mut app, screen, how);
            for _ in 0..3 {
                app.update();
            }
            assert_eq!(sent(&app).jails, [JailDue { player: PlayerId::HOST, speaker: Some(JAILER) }], "{how:?}");
            app.world_mut().write_message(JailStatus { player: PlayerId::HOST, in_jail: false });
            app.update();
            assert!(!app.world().resource::<Rpg>().pc_in_jail(PlayerId::HOST), "{how:?}: sentence over");
        }
    }

    /// `PayFine` is one crime call and never a jail; `ShowMap` goes to the map.
    #[test]
    fn pay_fine_and_show_map_leave_as_messages() {
        let (mut app, screen) = talking(FINER);
        app.update();
        close_dialogue(&mut app, screen, DialogueClose::Goodbye);
        app.update();
        let s = sent(&app);
        assert_eq!(s.calls.iter().map(|c| (c.script, c.speaker)).collect::<Vec<_>>(), [(MwCrimeScript::PayFine, Some(FINER))]);
        assert_eq!(s.maps, ["Vivec"]);
        assert!(s.jails.is_empty());
        assert!(!app.world().resource::<Rpg>().pc_in_jail(PlayerId::HOST));
    }

    /// A `GoToJail` outside a conversation (a global script) is due on the next run, with no speaker, once.
    #[test]
    fn a_jail_outside_dialogue_is_due_on_the_next_run() {
        let mut app = App::new();
        add_ui_router(&mut app);
        app.init_resource::<ScreenStackRes>().insert_resource(rpg()).init_resource::<Sent>().add_systems(Update, end_closed_talk);
        add(&mut app);
        app.add_systems(Update, collect.after(send_crime_hooks));
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(0), speaker_base: id(""), choice: None };
        app.world_mut().resource_mut::<Rpg>().crime_call(None, &ctx, CrimeCall::GoToJail);
        app.update();
        assert_eq!(sent(&app).calls.len(), 1);
        assert!(sent(&app).jails.is_empty(), "not on the calling run");
        app.update();
        assert_eq!(sent(&app).jails, [JailDue { player: PlayerId::HOST, speaker: None }]);
        app.update();
        assert_eq!(sent(&app).jails.len(), 1, "once");
    }

    /// The player's sheet with a bounty.
    struct Bounty {
        table: MwTable,
        player: Sheet,
    }

    impl MwSheets for Bounty {
        fn table(&self) -> Option<&MwTable> {
            Some(&self.table)
        }
        fn player(&self, player: PlayerId) -> Option<&Sheet> {
            (player == PlayerId::HOST).then_some(&self.player)
        }
        fn actor(&self, _: ActorKey) -> Option<&Sheet> {
            None
        }
    }

    fn bounty(bounty: f32) -> Bounty {
        let table =
            MwTable::with_skills(std::array::from_fn(|_| SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] }))
                .unwrap();
        let rules = openmw_rules(&table, &MwGmst::vanilla());
        let inputs = Inputs { is_player: true, ..Inputs::default() };
        let ops = [StatOp::CounterSet { stat: table.idx.bounty, value: bounty }];
        let player = mw_stats::new_sheet(&table, &rules, StatOwner::Player(HOST_KEY), &inputs, &ops).0;
        Bounty { table, player }
    }

    /// Bounty 100, 50 gold: the greeting is chosen with `PCHasCrimeGold` 0; its result gives 60 gold, and the globals
    /// after the step read the 110 (vanilla GMSTs: discount 50, turn-in 90).
    #[test]
    fn arrest_globals_follow_the_bounty_and_the_gold() {
        let mut rpg = rpg();
        rpg.state.pc.loadout.add(id(GOLD), 50, sf_rpg::Attrs::new()).unwrap();
        let sheets = bounty(100.0);
        let (_, view) = rpg.open(CLERK, &sheets).unwrap();
        let line = view.entries().rev().find_map(|e| match &e.kind {
            EntryKind::Line(l) => Some(l.text().clone()),
            _ => None,
        });
        assert_eq!(line.as_deref(), Some("Poor"), "the greeting saw PCHasCrimeGold 0");
        assert_eq!(rpg.state.pc.loadout.count(&id(GOLD)), 110);
        assert_eq!(
            MwDialogueGlobals::NAMES.map(|n| rpg.state.globals.get(&id(n)).copied()),
            [Some(1.0), Some(1.0), Some(50.0), Some(90.0), Some(1.0)],
            "after the step: 110 gold covers the bounty, the discount and the turn-in"
        );
    }
}
