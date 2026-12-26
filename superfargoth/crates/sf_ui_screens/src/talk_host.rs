//! What a game needs around [`DialogueScreen`] to hold a conversation: its window's life and its settings. What a line says,
//! asks and does is the game's: it keeps its conversation in [`OpenTalk`] and fills two closures.
//!
//! - **Opening.** [`OpenTalk::show`] and a push of [`DIALOGUE_SCREEN`]. One conversation at a time: ask for no [`OpenTalk`] first.
//! - **While it is open.** [`TalkWindow::answer`]: what this window asked, and the window closes with its view.
//! - **Its end.** [`TalkEnd::settle`], once, whoever closed the window and whenever; it writes [`TalkClosed`] where that message is known.
//! - **Settings.** [`OptionSettings`] ([`bind_options`]), [`MemorySettings`] ([`bind_memory`]) and, for people who talk among themselves,
//!   [`ExchangeSettings`] ([`bind_exchanges`]); for those who shout, [`BarkSettings`] ([`bind_barks`]): the engine's `dialogue.*`,
//!   `exchanges.*` and `barks.*` tunables, live.
//!
//! Run the systems with these two while there is an [`OpenTalk`] (`resource_exists`), the end after the answers.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_rpg::DialogueSession;
use sf_rpg::barks::{self as b, BarkParams};
use sf_rpg::exchange::{self as x, ExchangeParams};
use sf_rpg::options::{self, OptionEnv};
use sf_rpg::rules::{MAX_ENTRIES, MemoryParams, PER_SPEAKER, RECENCY_WINDOW_S, secs_to_ticks};
use sf_rpg::talk::{TalkCause, TalkClosed};
use sf_rpg_ui::{DialogueRequest, DialogueView, LIKELY_FROM, OddsEdges, UNLIKELY_BELOW};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::{ScreenStackRes, UiScreenRoot};

use crate::{DialogueRequestEvent, DialogueScreen};

/// The conversation's screen record.
pub const DIALOGUE_SCREEN: &str = "dialogue"; // content: code (the screen this module opens and closes)

/// What a game keeps of a conversation: at least its session.
pub trait Conversation: Send + Sync + 'static {
    fn session(&self) -> &DialogueSession;
}

impl Conversation for DialogueSession {
    fn session(&self) -> &DialogueSession {
        self
    }
}

/// The open conversation, its screen and why it was opened (sent back in [`TalkClosed`]).
#[derive(Resource)]
pub struct OpenTalk<T: Conversation> {
    pub talk: T,
    pub screen: Entity,
    pub cause: TalkCause,
}

impl<T: Conversation> OpenTalk<T> {
    /// Spawns the window's root over `view`. The caller pushes [`DIALOGUE_SCREEN`]: a conversation whose window is not on the
    /// stack ends on the next [`TalkEnd::settle`], so a game may push after it, or push first and show nothing on an error.
    pub fn show(commands: &mut Commands, talk: T, view: DialogueView, cause: TalkCause) {
        let screen = commands.spawn((UiScreenRoot(DIALOGUE_SCREEN.into()), DialogueScreen::new(view))).id();
        commands.insert_resource(Self { talk, screen, cause });
    }
}

/// The open conversation with its window and what the player asked in it.
#[derive(SystemParam)]
pub struct TalkWindow<'w, 's, T: Conversation> {
    asked: MessageReader<'w, 's, DialogueRequestEvent>,
    open: Option<ResMut<'w, OpenTalk<T>>>,
    windows: Query<'w, 's, &'static mut DialogueScreen>,
    stack: ResMut<'w, ScreenStackRes>,
}

impl<T: Conversation> TalkWindow<'_, '_, T> {
    /// One frame of the open conversation: `step` gets this window's requests, in order, and feeds the view. A view that is
    /// closed then (a goodbye) takes its window off the stack. Without a conversation nothing runs, and what was asked is dropped.
    pub fn answer(&mut self, step: impl FnOnce(Mut<OpenTalk<T>>, Mut<DialogueScreen>, &mut dyn Iterator<Item = &DialogueRequest>)) {
        let Some(open) = &mut self.open else {
            self.asked.clear();
            return;
        };
        let screen = open.screen;
        let Ok(mut window) = self.windows.get_mut(screen) else { return };
        let mut requests = self.asked.read().filter(|e| e.screen == screen).map(|e| &e.request);
        step(open.reborrow(), window.reborrow(), &mut requests);
        if window.view.is_closed() {
            self.stack.0.close(DIALOGUE_SCREEN);
        }
    }
}

/// The end of a conversation.
#[derive(SystemParam)]
pub struct TalkEnd<'w, 's, T: Conversation> {
    commands: Commands<'w, 's>,
    stack: Res<'w, ScreenStackRes>,
    open: Option<ResMut<'w, OpenTalk<T>>>,
    closed: Option<ResMut<'w, Messages<TalkClosed>>>,
}

impl<T: Conversation> TalkEnd<'_, '_, T> {
    /// The conversation ends with its window: once [`DIALOGUE_SCREEN`] is off the stack, whenever in the frame it was closed
    /// (a close after this system is settled on the next frame's pass). Keyed on the stack, not on the window's root, which
    /// the router despawns in `PostUpdate`; [`OpenTalk`] goes, so it settles once. Tells whoever opened it ([`TalkClosed`]
    /// with its cause, when the app registers the message).
    pub fn settle(&mut self, settle: impl FnOnce(&mut OpenTalk<T>)) {
        let Some(open) = &mut self.open else { return };
        if self.stack.0.is_open(DIALOGUE_SCREEN) {
            return;
        }
        settle(open);
        if let Some(closed) = &mut self.closed {
            let ctx = open.talk.session().ctx();
            closed.write(TalkClosed { speaker: ctx.speaker, player: ctx.player, cause: open.cause, opened: true });
        }
        self.commands.remove_resource::<OpenTalk<T>>();
    }
}

/// How many options and interjections a line shows, and where the words for odds change. Kept live by [`bind_options`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct OptionSettings {
    pub max: u32,
    pub passive_max: u32,
    pub edges: OddsEdges,
}

impl Default for OptionSettings {
    fn default() -> Self {
        Self { max: options::MAX.default_value(), passive_max: options::PASSIVE_MAX.default_value(), edges: OddsEdges::default() }
    }
}

impl OptionSettings {
    /// `env` with these counts.
    #[must_use]
    pub fn limit<'a>(&self, mut env: OptionEnv<'a>) -> OptionEnv<'a> {
        env.max = options::max_options(self.max);
        env.passive_max = options::passive_count(self.passive_max);
        env
    }
}

/// Registers the option tunables and keeps [`OptionSettings`] at their values.
pub fn bind_options(app: &mut App) {
    app.init_resource::<OptionSettings>();
    let _ = app.add_tunable(&options::MAX).bind_resource(|s: &mut OptionSettings, v| s.max = v);
    let _ = app.add_tunable(&options::PASSIVE_MAX).bind_resource(|s: &mut OptionSettings, v| s.passive_max = v);
    let _ = app.add_tunable(&UNLIKELY_BELOW).bind_resource(|s: &mut OptionSettings, v| s.edges.unlikely_below = v);
    let _ = app.add_tunable(&LIKELY_FROM).bind_resource(|s: &mut OptionSettings, v| s.edges.likely_from = v);
}

/// The dialogue memory tunables (`dialogue.recency_window_s`, `dialogue.memory.*`), kept live by [`bind_memory`]; the host
/// hands [`MemorySettings::params`] to its `DialogueMemory`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MemorySettings {
    pub recency_window_s: f32,
    pub max_entries: u32,
    pub per_speaker: u32,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            recency_window_s: RECENCY_WINDOW_S.default_value(),
            max_entries: MAX_ENTRIES.default_value(),
            per_speaker: PER_SPEAKER.default_value(),
        }
    }
}

impl MemorySettings {
    #[must_use]
    pub fn params(&self, tick_hz: f32) -> MemoryParams {
        MemoryParams::new(self.recency_window_s, self.max_entries, self.per_speaker, tick_hz)
    }
}

/// Registers the memory tunables and keeps [`MemorySettings`] at their values.
pub fn bind_memory(app: &mut App) {
    app.init_resource::<MemorySettings>();
    let _ = app.add_tunable(&RECENCY_WINDOW_S).bind_resource(|s: &mut MemorySettings, v| s.recency_window_s = v);
    let _ = app.add_tunable(&MAX_ENTRIES).bind_resource(|s: &mut MemorySettings, v| s.max_entries = v);
    let _ = app.add_tunable(&PER_SPEAKER).bind_resource(|s: &mut MemorySettings, v| s.per_speaker = v);
}

/// The `exchanges.*` tunables, kept live by [`bind_exchanges`]; the host hands [`ExchangeSettings::params`] to its `ExchangeRunner`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ExchangeSettings {
    pub max_concurrent: u32,
    pub run_range_m: f32,
    pub hear_m: f32,
    pub occluded_mul: f32,
    pub apart_m: f32,
    pub cue_ttl_s: f32,
    pub wait_s: f32,
    pub line_gap_s: f32,
    pub max_lines: u32,
    pub read_cps: f32,
    pub read_base_s: f32,
    pub min_line_s: f32,
    pub max_line_s: f32,
    pub max_queries_per_tick: u32,
    pub tick_budget_ms: f32,
}

impl Default for ExchangeSettings {
    fn default() -> Self {
        Self {
            max_concurrent: x::MAX_CONCURRENT.default_value(),
            run_range_m: x::RUN_RANGE_M.default_value(),
            hear_m: x::HEAR_M.default_value(),
            occluded_mul: x::OCCLUDED_MUL.default_value(),
            apart_m: x::APART_M.default_value(),
            cue_ttl_s: x::CUE_TTL_S.default_value(),
            wait_s: x::WAIT_S.default_value(),
            line_gap_s: x::LINE_GAP_S.default_value(),
            max_lines: x::MAX_LINES.default_value(),
            read_cps: x::READ_CPS.default_value(),
            read_base_s: x::READ_BASE_S.default_value(),
            min_line_s: x::MIN_LINE_S.default_value(),
            max_line_s: x::MAX_LINE_S.default_value(),
            max_queries_per_tick: x::MAX_QUERIES_PER_TICK.default_value(),
            tick_budget_ms: x::TICK_BUDGET_MS.default_value(),
        }
    }
}

/// Seconds to ticks rounded up; 0 stays 0.
fn ticks(secs: f32, hz: f32) -> u64 {
    if secs > 0.0 { u64::from(secs_to_ticks(secs, hz)) } else { 0 }
}

impl ExchangeSettings {
    #[must_use]
    pub fn params(&self, tick_hz: f32) -> ExchangeParams {
        ExchangeParams {
            max_concurrent: self.max_concurrent,
            run_range_m: self.run_range_m,
            hear_m: self.hear_m,
            occluded_mul: self.occluded_mul,
            apart_m: self.apart_m,
            cue_ttl_ticks: ticks(self.cue_ttl_s, tick_hz),
            wait_ticks: ticks(self.wait_s, tick_hz),
            line_gap_ticks: ticks(self.line_gap_s, tick_hz),
            max_lines: self.max_lines,
            read_cps: self.read_cps,
            read_base_s: self.read_base_s,
            min_line_s: self.min_line_s,
            max_line_s: self.max_line_s,
            max_queries_per_tick: self.max_queries_per_tick,
            tick_budget_ms: self.tick_budget_ms,
            tick_hz,
        }
    }
}

/// Registers the exchange tunables and keeps [`ExchangeSettings`] at their values.
pub fn bind_exchanges(app: &mut App) {
    app.init_resource::<ExchangeSettings>();
    let _ = app.add_tunable(&x::MAX_CONCURRENT).bind_resource(|s: &mut ExchangeSettings, v| s.max_concurrent = v);
    let _ = app.add_tunable(&x::RUN_RANGE_M).bind_resource(|s: &mut ExchangeSettings, v| s.run_range_m = v);
    let _ = app.add_tunable(&x::HEAR_M).bind_resource(|s: &mut ExchangeSettings, v| s.hear_m = v);
    let _ = app.add_tunable(&x::OCCLUDED_MUL).bind_resource(|s: &mut ExchangeSettings, v| s.occluded_mul = v);
    let _ = app.add_tunable(&x::APART_M).bind_resource(|s: &mut ExchangeSettings, v| s.apart_m = v);
    let _ = app.add_tunable(&x::CUE_TTL_S).bind_resource(|s: &mut ExchangeSettings, v| s.cue_ttl_s = v);
    let _ = app.add_tunable(&x::WAIT_S).bind_resource(|s: &mut ExchangeSettings, v| s.wait_s = v);
    let _ = app.add_tunable(&x::LINE_GAP_S).bind_resource(|s: &mut ExchangeSettings, v| s.line_gap_s = v);
    let _ = app.add_tunable(&x::MAX_LINES).bind_resource(|s: &mut ExchangeSettings, v| s.max_lines = v);
    let _ = app.add_tunable(&x::READ_CPS).bind_resource(|s: &mut ExchangeSettings, v| s.read_cps = v);
    let _ = app.add_tunable(&x::READ_BASE_S).bind_resource(|s: &mut ExchangeSettings, v| s.read_base_s = v);
    let _ = app.add_tunable(&x::MIN_LINE_S).bind_resource(|s: &mut ExchangeSettings, v| s.min_line_s = v);
    let _ = app.add_tunable(&x::MAX_LINE_S).bind_resource(|s: &mut ExchangeSettings, v| s.max_line_s = v);
    let _ = app.add_tunable(&x::MAX_QUERIES_PER_TICK).bind_resource(|s: &mut ExchangeSettings, v| s.max_queries_per_tick = v);
    let _ = app.add_tunable(&x::TICK_BUDGET_MS).bind_resource(|s: &mut ExchangeSettings, v| s.tick_budget_ms = v);
}

/// The `barks.*` tunables, bound live (seconds; ticks at the fixed rate each tick).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BarkSettings {
    pub range_m: f32,
    pub occluded_mul: f32,
    pub max_concurrent: u32,
    pub speaker_gap_s: f32,
    pub concept_gap_s: f32,
    pub dedupe_radius_m: f32,
    pub preempt: bool,
    pub cue_ttl_s: f32,
    pub tick_budget_ms: f32,
    pub max_queries_per_tick: u32,
}

impl Default for BarkSettings {
    fn default() -> Self {
        Self {
            range_m: b::RANGE_M.default_value(),
            occluded_mul: b::OCCLUDED_MUL.default_value(),
            max_concurrent: b::MAX_CONCURRENT.default_value(),
            speaker_gap_s: b::SPEAKER_GAP_S.default_value(),
            concept_gap_s: b::CONCEPT_GAP_S.default_value(),
            dedupe_radius_m: b::DEDUPE_RADIUS_M.default_value(),
            preempt: b::PREEMPT.default_value(),
            cue_ttl_s: b::CUE_TTL_S.default_value(),
            tick_budget_ms: b::TICK_BUDGET_MS.default_value(),
            max_queries_per_tick: b::MAX_QUERIES_PER_TICK.default_value(),
        }
    }
}

impl BarkSettings {
    #[must_use]
    pub fn params(&self, tick_hz: f32) -> BarkParams {
        BarkParams {
            range_m: self.range_m,
            occluded_mul: self.occluded_mul,
            max_concurrent: self.max_concurrent,
            speaker_gap_ticks: ticks(self.speaker_gap_s, tick_hz),
            concept_gap_ticks: ticks(self.concept_gap_s, tick_hz),
            dedupe_radius_m: self.dedupe_radius_m,
            preempt: self.preempt,
            cue_ttl_ticks: ticks(self.cue_ttl_s, tick_hz),
            tick_budget_ms: self.tick_budget_ms,
            max_queries_per_tick: self.max_queries_per_tick,
        }
    }
}

/// Registers the bark tunables and keeps [`BarkSettings`] at their values.
pub fn bind_barks(app: &mut App) {
    app.init_resource::<BarkSettings>();
    let _ = app.add_tunable(&b::RANGE_M).bind_resource(|s: &mut BarkSettings, v| s.range_m = v);
    let _ = app.add_tunable(&b::OCCLUDED_MUL).bind_resource(|s: &mut BarkSettings, v| s.occluded_mul = v);
    let _ = app.add_tunable(&b::MAX_CONCURRENT).bind_resource(|s: &mut BarkSettings, v| s.max_concurrent = v);
    let _ = app.add_tunable(&b::SPEAKER_GAP_S).bind_resource(|s: &mut BarkSettings, v| s.speaker_gap_s = v);
    let _ = app.add_tunable(&b::CONCEPT_GAP_S).bind_resource(|s: &mut BarkSettings, v| s.concept_gap_s = v);
    let _ = app.add_tunable(&b::DEDUPE_RADIUS_M).bind_resource(|s: &mut BarkSettings, v| s.dedupe_radius_m = v);
    let _ = app.add_tunable(&b::PREEMPT).bind_resource(|s: &mut BarkSettings, v| s.preempt = v);
    let _ = app.add_tunable(&b::CUE_TTL_S).bind_resource(|s: &mut BarkSettings, v| s.cue_ttl_s = v);
    let _ = app.add_tunable(&b::TICK_BUDGET_MS).bind_resource(|s: &mut BarkSettings, v| s.tick_budget_ms = v);
    let _ = app.add_tunable(&b::MAX_QUERIES_PER_TICK).bind_resource(|s: &mut BarkSettings, v| s.max_queries_per_tick = v);
}

#[cfg(test)]
mod tests {
    use bevy_app::Update;
    use sf_rpg::rules::Facts;
    use sf_rpg::{ActorKey, ConversationCtx, DialogueDb, DialogueRules, PlayerId, RecordId};
    use sf_ui::Layer;

    use super::*;

    const SPEAKER: ActorKey = ActorKey(7);

    /// Nobody here has anything to say.
    struct Silent;

    impl DialogueRules for Silent {
        fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
            false
        }
        fn render(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> String {
            String::new()
        }
    }

    /// What the two closures were given.
    #[derive(Resource, Default)]
    struct Told {
        asked: Vec<DialogueRequest>,
        settled: u32,
    }

    fn answer(mut window: TalkWindow<DialogueSession>, mut told: ResMut<Told>) {
        window.answer(|mut open, mut window, requests| {
            for request in requests {
                told.asked.push(request.clone());
                let db = DialogueDb::new();
                request.apply(&mut open.talk, &db, &Silent).expect("a goodbye is always allowed");
                window.view.refresh(&db, open.talk.state(), &[], &sf_rpg::Topics::default());
            }
        });
    }

    fn end(mut ending: TalkEnd<DialogueSession>, mut told: ResMut<Told>) {
        ending.settle(|_| told.settled += 1);
    }

    /// With a conversation open, its window on the stack if `pushed`.
    fn app(pushed: bool) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<ScreenStackRes>().init_resource::<Told>().add_message::<DialogueRequestEvent>().add_message::<TalkClosed>();
        app.add_systems(Update, (answer, end).chain());
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: SPEAKER, speaker_base: RecordId::new("test/bo"), choice: None };
        let (session, _) = DialogueSession::open(&DialogueDb::new(), &Silent, ctx);
        OpenTalk::show(&mut app.world_mut().commands(), session, DialogueView::new("Bo"), TalkCause::Script);
        app.world_mut().flush();
        if pushed {
            let screens = crate::demo::registry();
            app.world_mut().resource_mut::<ScreenStackRes>().0.push(&screens, DIALOGUE_SCREEN).expect("the screen is known");
        }
        let screen = app.world().resource::<OpenTalk<DialogueSession>>().screen;
        (app, screen)
    }

    fn closed(app: &App) -> Vec<TalkClosed> {
        let messages = app.world().resource::<Messages<TalkClosed>>();
        messages.get_cursor().read(messages).copied().collect()
    }

    const ENDED: TalkClosed = TalkClosed { speaker: SPEAKER, player: PlayerId::HOST, cause: TalkCause::Script, opened: true };

    #[test]
    fn a_goodbye_in_its_own_window_ends_the_conversation_once() {
        let (mut app, screen) = app(true);
        app.world_mut().write_message(DialogueRequestEvent { screen: Entity::PLACEHOLDER, request: DialogueRequest::Goodbye });
        app.update();
        assert_eq!((app.world().resource::<Told>().asked.len(), closed(&app)), (0, vec![]), "another window's");
        app.world_mut().write_message(DialogueRequestEvent { screen, request: DialogueRequest::Goodbye });
        app.update();
        assert!(!app.world().resource::<ScreenStackRes>().0.is_open(DIALOGUE_SCREEN));
        assert_eq!((app.world().resource::<Told>().settled, closed(&app)), (1, vec![ENDED]));
        app.update();
        assert_eq!(app.world().resource::<Told>().settled, 1, "once");
    }

    #[test]
    fn whoever_closes_the_window_ends_it_and_so_does_a_window_that_never_opened() {
        for pushed in [true, false] {
            let (mut app, _) = app(pushed);
            if pushed {
                app.update();
                assert!(app.world().contains_resource::<OpenTalk<DialogueSession>>(), "it goes on");
                app.world_mut().resource_mut::<ScreenStackRes>().0.clear(Layer::Menu);
            }
            app.update();
            assert!(!app.world().contains_resource::<OpenTalk<DialogueSession>>());
            assert_eq!((app.world().resource::<Told>().settled, closed(&app)), (1, vec![ENDED]), "pushed: {pushed}");
        }
    }

    #[test]
    fn a_set_tunable_reaches_the_settings() {
        struct Nothing;
        impl Facts for Nothing {
            fn get(&self, _: &sf_rpg::rules::QueryCtx, _: sf_rpg::rules::FactKey, _: &sf_rpg::rules::FactSpec) -> sf_rpg::rules::FactValue {
                sf_rpg::rules::FactValue::Missing
            }
        }
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin);
        bind_options(&mut app);
        bind_memory(&mut app);
        bind_exchanges(&mut app);
        for (name, value) in [("exchanges.max_lines", "3"), ("dialogue.options.max", "2"), ("dialogue.passive.max", "0"), ("dialogue.memory.per_speaker", "3")] {
            app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
        }
        app.update();
        app.update();
        let (rules, memory) = (sf_rpg::rules::RuleDbBuilder::new().build(), sf_rpg::rules::DialogueMemory::new(MemoryParams::defaults(1.0)));
        let env = app.world().resource::<OptionSettings>().limit(OptionEnv::new(&rules, &Nothing, &memory, sf_rpg::rules::DialogueTick(0)));
        assert_eq!((env.max, env.passive_max), (2, 0));
        assert_eq!(app.world().resource::<MemorySettings>().params(1.0).per_speaker, 3);
        assert_eq!(app.world().resource::<ExchangeSettings>().params(1.0).max_lines, 3);
    }
}
