//! Morrowind voice barks on the rule database (DQ-25b; rpg-adapter.md "Voice barks",
//! dialogue-rules.md "Barks"). The RPG host runs `sf_rpg::barks` beside the dialogue, because the
//! picks read the host's own world ([`super::View`]: quests, locals, disposition, the sheets):
//!
//! - **In.** [`BarkCue`] messages from whoever noticed something (the voices' idle chatter and
//!   `SayVoice` in `mw_audio_bevy`; AI combat/flee cues, `AI30`; crime witnesses' `OffenceDef.say`,
//!   `LW9a`), and the walkers' greeting asking for its Hello (`MA4c2`), which becomes a
//!   `bark.greet` cue answered in the same tick. Every cue gets `event.choice = 0`: `OpenMW`'s
//!   `DialogueManager::say` searches with `Filter(actor, 0, ..)` (`dialoguemanagerimp.cpp`
//!   :625-664 at 4e718b50).
//! - **Tick** (`FixedUpdate`, between `GreetSystems::Decide` and `Apply`): the queue's gates,
//!   dedupe, cap and budget ([`BarkQueue::run`]) over the compiled Voice rules (`MwFacts` on the
//!   host's view), `DialogueTick` one per fixed tick, the `barks.*` tunables live.
//! - **Out.** Per line, as `say` does: the subtitle ([`Subtitles`]; the INFO text, macros expanded),
//!   the INFO's result script run as the speaker, then [`BarkLine`] for the presenter, which
//!   plays the voice and reports its end ([`BarkPresenter`]; without one, or for an INFO with no
//!   sound, the line ends at once). Cut lines go out as [`BarkCut`]. A greeting counts as said
//!   when its line has a sound and a presenter plays it (no voice: the greeting passes, as
//!   `OpenMW`'s does when `say` finds nothing).

use std::collections::HashMap;
use std::time::Instant;

use bevy_app::{App, FixedUpdate};
use bevy_camera_controller::free_camera::FreeCameraState;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::debug;
use bevy_time::{Fixed, Time};
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_rpg::{MwFacts, MwRuleDialogue, ResultCall, ResultRunner, ResultState};
use mw_walkers_bevy::greeting::{GreetSystems, Greeting, HelloAsk};
use sf_character_bevy::{Character, CharacterPlacement};
use sf_records::RecordId;
use sf_rpg::barks::{
    self as b, BarkBudget, BarkCue, BarkCut, BarkHost, BarkLine, BarkParams, BarkPresenter, BarkQueue, BarkTick, BarkUrgency,
};
use sf_rpg::exchange::ExchangeRunner;
use sf_rpg::rules::{
    DialogueMemory, DialogueTick, FactValue, MAX_ENTRIES, MemoryParams, PER_SPEAKER, RECENCY_WINDOW_S, event,
    secs_to_ticks,
};
use sf_rpg::{ActorKey, ConversationCtx, PlayerId};
use sf_ui_bevy::Subtitles;

use super::{DEFAULT_TICK_HZ, DialogueSheets, Rpg, View, key};

/// The greeting's concept (rpg-adapter.md "Voice barks": Hello -> `bark.greet`).
pub const GREET: &str = "bark.greet";

/// The `barks.*` tunables, bound live (seconds; ticks at the fixed rate each tick).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BarkSettings {
    pub range_m: f32,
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

/// The dialogue memory tunables (`dialogue.recency_window_s`, `dialogue.memory.*`), bound live;
/// [`run_barks`] hands them to the shared [`DialogueMemory`] at the fixed rate.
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
    pub fn params(&self, tick_hz: f32) -> MemoryParams {
        MemoryParams::new(self.recency_window_s, self.max_entries, self.per_speaker, tick_hz)
    }
}

/// Seconds to ticks rounded up; 0 stays 0 (a gate that is off).
fn ticks(secs: f32, hz: f32) -> u64 {
    if secs > 0.0 { u64::from(secs_to_ticks(secs, hz)) } else { 0 }
}

impl BarkSettings {
    pub fn params(&self, tick_hz: f32) -> BarkParams {
        BarkParams {
            range_m: self.range_m,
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

/// Registers the host (called by `dialogue::add`; needs the [`Rpg`] resource).
pub fn add(app: &mut App) {
    bind_settings(app);
    let hz = app.world().get_resource::<Time<Fixed>>().map_or(DEFAULT_TICK_HZ, fixed_hz);
    let settings = *app.world().resource::<BarkSettings>();
    let memory = *app.world().resource::<MemorySettings>();
    app.insert_resource(BarkQueue::new(settings.params(hz)))
        .insert_resource(DialogueMemory::new(memory.params(hz)))
        .init_resource::<DialogueTick>()
        .add_message::<BarkCue>()
        .add_message::<BarkLine>()
        .add_message::<BarkCut>()
        .add_systems(FixedUpdate, run_barks.after(GreetSystems::Decide).before(GreetSystems::Apply));
}

pub(super) fn fixed_hz(t: &Time<Fixed>) -> f32 {
    1.0 / t.timestep().as_secs_f32().max(1.0e-4)
}

fn bind_settings(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<BarkSettings>();
    let _ = app.add_tunable(&b::RANGE_M).bind_resource(|s: &mut BarkSettings, v| s.range_m = v);
    let _ = app.add_tunable(&b::MAX_CONCURRENT).bind_resource(|s: &mut BarkSettings, v| s.max_concurrent = v);
    let _ = app.add_tunable(&b::SPEAKER_GAP_S).bind_resource(|s: &mut BarkSettings, v| s.speaker_gap_s = v);
    let _ = app.add_tunable(&b::CONCEPT_GAP_S).bind_resource(|s: &mut BarkSettings, v| s.concept_gap_s = v);
    let _ = app.add_tunable(&b::DEDUPE_RADIUS_M).bind_resource(|s: &mut BarkSettings, v| s.dedupe_radius_m = v);
    let _ = app.add_tunable(&b::PREEMPT).bind_resource(|s: &mut BarkSettings, v| s.preempt = v);
    let _ = app.add_tunable(&b::CUE_TTL_S).bind_resource(|s: &mut BarkSettings, v| s.cue_ttl_s = v);
    let _ = app.add_tunable(&b::TICK_BUDGET_MS).bind_resource(|s: &mut BarkSettings, v| s.tick_budget_ms = v);
    let _ = app.add_tunable(&b::MAX_QUERIES_PER_TICK).bind_resource(|s: &mut BarkSettings, v| s.max_queries_per_tick = v);
    app.init_resource::<MemorySettings>();
    let _ = app.add_tunable(&RECENCY_WINDOW_S).bind_resource(|s: &mut MemorySettings, v| s.recency_window_s = v);
    let _ = app.add_tunable(&MAX_ENTRIES).bind_resource(|s: &mut MemorySettings, v| s.max_entries = v);
    let _ = app.add_tunable(&PER_SPEAKER).bind_resource(|s: &mut MemorySettings, v| s.per_speaker = v);
}

/// The world a tick of barks sees: loaded record actors by key, and the player.
pub(super) struct Host {
    pub(super) actors: HashMap<ActorKey, (RecordId, [f32; 3])>,
    pub(super) player: Option<[f32; 3]>,
}

impl BarkHost for Host {
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId> {
        self.actors.get(&speaker).map(|(id, _)| id.clone())
    }

    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]> {
        self.actors.get(&speaker).map(|(_, p)| *p)
    }

    /// The host's player: its body, else the free camera standing in for it. TODO(co-op): one
    /// entry per joined player.
    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        let p = self.player?;
        let d = [p[0] - pos[0], p[1] - pos[1], p[2] - pos[2]];
        Some((PlayerId::HOST, (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()))
    }
}

impl Rpg {
    /// One queue tick over the compiled rules and the host's view.
    fn run_bark_queue(
        &self,
        queue: &mut BarkQueue,
        now: DialogueTick,
        host: &dyn BarkHost,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
        sheets: &dyn mw_rpg::MwSheets,
    ) -> BarkTick {
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let rules = &self.content.dialogue.rules;
        let facts = MwFacts::new(rules, &v);
        queue.run(now, host, &facts, &rules.db, mem, budget)
    }

    /// `say`'s work for a chosen line (`OpenMW` `DialogueManager::say`): the subtitle (macros
    /// expanded for the speaker) and the result script run as the speaker. Returns the subtitle
    /// and whether the INFO has a sound.
    pub(crate) fn bark_said(&mut self, line: &BarkLine, sheets: &dyn mw_rpg::MwSheets) -> Option<(String, bool)> {
        let base = self.content.actors.get(&line.speaker)?.facts.id.clone();
        let Some(info) = self.content.dialogue.info(&line.line.response).cloned() else {
            // A pack line (quick replies, DQ-39c): its text, no voice, no result script.
            return self.content.replies.text(&line.line.response).map(|t| (t.to_owned(), false));
        };
        let ctx = ConversationCtx { player: line.listener, speaker: line.speaker, speaker_base: base, choice: Some(0) };
        let (subtitle, effects) = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let subtitle = MwRuleDialogue::new(&self.content.dialogue, &v).expand(&ctx, &info.text);
            let mut effects = Vec::new();
            if !info.script_text.trim().is_empty() {
                let state = ResultState { world: &self.state.world, player: &self.state.pc, env: &v };
                let call = ResultCall { ctx: &ctx, topic: &line.line.topic, response: &line.line.response, script: &info.script_text };
                match self.results.runner(state).run(call) {
                    Ok(e) => effects = e,
                    Err(e) => bevy_log::warn!("barks: result of {}: {e}", line.line.response),
                }
            }
            (subtitle, effects)
        };
        for report in self.results.drain_reports() {
            debug!("barks: {report}");
        }
        for effect in effects {
            let _ = self.apply(None, &ctx, effect, sheets);
        }
        Some((subtitle, !info.sound_path.trim().is_empty()))
    }
}

/// The queue and its clock.
#[derive(SystemParam)]
pub(super) struct BarkState<'w> {
    queue: ResMut<'w, BarkQueue>,
    mem: ResMut<'w, DialogueMemory>,
    tick: ResMut<'w, DialogueTick>,
    settings: Res<'w, BarkSettings>,
    memory: Res<'w, MemorySettings>,
    fixed: Res<'w, Time<Fixed>>,
    presenter: Option<Res<'w, BarkPresenter>>,
    /// A bark that cuts a held exchange line ends that exchange (`BarkTick::cut_held`).
    exchanges: Option<ResMut<'w, ExchangeRunner>>,
}

/// Where the actors and the player stand.
#[derive(SystemParam)]
pub(super) struct BarkWorld<'w, 's> {
    /// Everyone but the player: their avatar is a character too, and never speaks (BG-134).
    #[allow(clippy::type_complexity)]
    actors: Query<
        'w,
        's,
        (Entity, &'static Character, Option<&'static CharacterPlacement>, &'static GlobalTransform),
        Without<PlayerAvatar>,
    >,
    bodies: Query<'w, 's, &'static GlobalTransform, With<PlayerBody>>,
    cameras: Query<'w, 's, &'static GlobalTransform, With<FreeCameraState>>,
}

impl BarkWorld<'_, '_> {
    pub(super) fn host(&self) -> Host {
        let actors = self
            .actors
            .iter()
            .filter_map(|(e, c, placement, g)| match c {
                Character::Record { id, .. } => Some((key(e, placement), (id.clone(), g.translation().to_array()))),
                Character::Recipe(_) => None,
            })
            .collect();
        let player = self.bodies.iter().next().or_else(|| self.cameras.iter().next()).map(|g| g.translation().to_array());
        Host { actors, player }
    }
}

/// The host tick (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub(super) fn run_barks(
    mut rpg: ResMut<Rpg>,
    mut state: BarkState,
    world: BarkWorld,
    mut cues: MessageReader<BarkCue>,
    mut greetings: Query<(Entity, &mut Greeting, Option<&CharacterPlacement>)>,
    sheets: DialogueSheets,
    mut out: MessageWriter<BarkLine>,
    mut cut: MessageWriter<BarkCut>,
    mut subtitles: Option<ResMut<Subtitles>>,
) {
    state.tick.0 += 1;
    let now = *state.tick;
    let hz = fixed_hz(&state.fixed);
    let params = state.settings.params(hz);
    if state.queue.params() != params {
        state.queue.set_params(params);
    }
    let mem_params = state.memory.params(hz);
    if state.mem.params() != mem_params {
        state.mem.set_params(mem_params);
    }
    let choice = (event::CHOICE, FactValue::Int(i64::from(mw_rpg::SAY_CHOICE)));
    let mut asked = Vec::new();
    for (e, greeting, placement) in &greetings {
        if greeting.hello == HelloAsk::Asked {
            let speaker = key(e, placement);
            state.queue.push(BarkCue::new(speaker, GREET, BarkUrgency::Greet, now).with(choice.0, choice.1.clone()));
            asked.push((e, speaker));
        }
    }
    for cue in cues.read() {
        let mut cue = cue.clone();
        if !cue.context.iter().any(|(k, _)| *k == event::CHOICE) {
            cue = cue.with(choice.0, choice.1.clone());
        }
        state.queue.push(cue);
    }
    if state.queue.is_idle() {
        return;
    }
    let host = world.host();
    let budget = BarkBudget::from_params(&params, Instant::now());
    let BarkState { queue, mem, presenter, exchanges, .. } = &mut state;
    let tick = rpg.run_bark_queue(queue, now, &host, mem, budget, &sheets);
    let mut voiced = Vec::new();
    for line in tick.lines {
        let (subtitle, sound) = rpg.bark_said(&line, &sheets).unwrap_or_default();
        if !subtitle.is_empty()
            && let Some(subtitles) = subtitles.as_deref_mut()
        {
            subtitles.push(subtitle);
        }
        if sound && presenter.is_some() {
            voiced.push(line.speaker);
        } else {
            queue.finished(line.speaker);
        }
        out.write(line);
    }
    for (e, speaker) in asked {
        if let Ok((_, mut greeting, _)) = greetings.get_mut(e) {
            greeting.answer_hello(voiced.contains(&speaker));
        }
    }
    for speaker in tick.cut {
        cut.write(BarkCut { speaker });
    }
    if let Some(runner) = exchanges.as_deref_mut() {
        for speaker in tick.cut_held {
            runner.cancel(speaker);
        }
    }
}

#[cfg(test)]
#[path = "barks_tests.rs"]
mod tests;
