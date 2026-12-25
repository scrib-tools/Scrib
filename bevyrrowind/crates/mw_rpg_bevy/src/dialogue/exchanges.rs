//! Exchanges between two NPCs, Morrowind host (DQ-45c; dialogue-exchanges.md "The runner",
//! "Overhearing", "Presentation"). The RPG host runs `sf_rpg::exchange` beside the barks, on the
//! same [`BarkQueue`] (each line holds its speaker there), [`DialogueMemory`] and
//! [`DialogueTick`]:
//!
//! - **In.** [`ChatCue`] messages (AI chatter and gossip later, AI42/AI42b) and the talk lab's
//!   cue key ([`LabCommand::Chat`]: Fargoth and Hrisskar, the two [`LAB_CHATS`] in turn).
//! - **Tick** (`FixedUpdate`, after the barks): [`ExchangeRunner::run`] over the compiled rules
//!   (`chat.*` from `data/dialogue/chat.ron`) and the host's view, the `exchanges.*` tunables
//!   live. The host ([`ExchangeWorld`]) answers hearing: the host player's distance, and a ray
//!   at ear height ([`EAR_HEIGHT_M`]) on the physics probe (statics, terrain, props; characters
//!   never block it) for line of sight. Lines are paced from their text length: Morrowind gives
//!   no voice length to the host, and the showcase lines are text only.
//! - **Out.** Per line, [`ExchangeLine`]; for the host player in `heard`, the speaker's name and
//!   the line (macros expanded) as a subtitle, the way barks show. `Learn` effects of a first
//!   hearing run as `AddTopic` for that player. A bark that cuts a held line cancels its exchange
//!   (`run_barks`, `BarkTick::cut_held`).

use std::time::Instant;

use bevy_app::{App, FixedUpdate, Update};
use bevy_camera_controller::free_camera::FreeCameraState;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_time::{Fixed, Time};
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerBody;
use mw_rpg::{MwFacts, MwRuleDialogue};
use sf_character_bevy::{Character, CharacterPlacement};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_physics_bevy::Physics;
use sf_records::RecordId;
use sf_rpg::barks::{BarkBudget, BarkHost, BarkQueue};
use sf_rpg::exchange::{self as x, ChatCue, ExchangeHost, ExchangeLine, ExchangeParams, ExchangeRunner, ExchangeTick, LineTiming};
use sf_rpg::rules::{DialogueEffect, DialogueMemory, DialogueTick, LineRef, secs_to_ticks};
use sf_rpg::{ActorKey, ConversationCtx, PlayerId};
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui_bevy::Subtitles;
use sf_world_bevy::WorldPosOf;
use smallvec::SmallVec;

use super::barks::{BarkWorld, Host, fixed_hz, run_barks};
use super::checks::LabCommand;
use super::{ActiveTalk, DialogueSheets, Rpg, View, key};

/// The talk lab's chatting pair (`levels/talk-lab.ron`, owner check DJ-16), by record id.
pub const LAB_CHAT_PAIR: [&str; 2] = ["fargoth", "hrisskar flat-foot"];

/// The chains the lab's cue key starts, in turn (`data/dialogue/chat.ron`).
pub const LAB_CHATS: [&str; 2] = ["chat.lab.weather", "chat.lab.rumour"];

pub const EAR_HEIGHT_M: Def<f32> = def!(float "mw.exchanges.ear_height_m" = 1.5)
    .range(0.5, 2.5)
    .unit(Unit::Meters)
    .help("Height above an actor's feet the hearing ray starts and ends (exchanges' line of sight)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The `exchanges.*` tunables, bound live (seconds; ticks at the fixed rate each tick).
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
    pub ear_height_m: f32,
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
            ear_height_m: EAR_HEIGHT_M.default_value(),
        }
    }
}

/// Seconds to ticks rounded up; 0 stays 0.
fn ticks(secs: f32, hz: f32) -> u64 {
    if secs > 0.0 { u64::from(secs_to_ticks(secs, hz)) } else { 0 }
}

impl ExchangeSettings {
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

/// Which lab chain the cue key starts next.
#[derive(Resource, Default)]
struct LabChat(usize);

/// Registers the host (called by `dialogue::add`, after `barks::add`).
pub(crate) fn add(app: &mut App) {
    bind_settings(app);
    let hz = app.world().get_resource::<Time<Fixed>>().map_or(super::DEFAULT_TICK_HZ, fixed_hz);
    let settings = *app.world().resource::<ExchangeSettings>();
    app.insert_resource(ExchangeRunner::new(settings.params(hz)))
        .init_resource::<LabChat>()
        .add_message::<ChatCue>()
        .add_message::<ExchangeLine>()
        .add_message::<LabCommand>()
        .add_systems(FixedUpdate, run_exchanges.after(run_barks))
        .add_systems(Update, lab_chat);
}

fn bind_settings(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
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
    let _ = app.add_tunable(&EAR_HEIGHT_M).bind_resource(|s: &mut ExchangeSettings, v| s.ear_height_m = v);
}

/// The world a tick of exchanges sees: the barks' (actors, the player), who is in a
/// conversation, the line texts' lengths and the hearing ray.
pub(super) struct ExchangeWorld<'a> {
    pub(super) bark: Host,
    /// The open conversation's speaker (claimed: no exchange).
    pub(super) talking: Option<ActorKey>,
    pub(super) rpg: &'a Rpg,
    pub(super) ears: Ears<'a>,
}

/// The hearing ray, at ear height on the physics probe.
#[derive(Clone, Copy)]
pub(super) struct Ears<'a> {
    /// The player's render position and world position: a render point `p` is at
    /// `world + (p - render)` (both are this frame's, so their difference is exact).
    pub(super) anchor: Option<([f32; 3], WorldPos)>,
    pub(super) probe: Option<&'a Physics>,
    pub(super) height_m: f32,
}

impl Ears<'_> {
    /// Nothing solid from `from` to `to`; clear without physics or a world anchor.
    pub(super) fn clear(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let (Some(probe), Some((render, world))) = (self.probe, self.anchor) else { return true };
        let at = |p: [f32; 3]| world.offset([p[0] - render[0], p[1] - render[1] + self.height_m, p[2] - render[2]].into());
        let (a, b) = (at(from), at(to));
        let d = a.delta_f32(b);
        let len = d.length();
        len <= f32::EPSILON || probe.probe_one(ProbeQuery::ray(a, d / len, len)).is_none()
    }
}

impl BarkHost for ExchangeWorld<'_> {
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId> {
        self.bark.speaker_base(speaker)
    }

    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]> {
        self.bark.position(speaker)
    }

    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        self.bark.nearest_player(pos)
    }
}

impl ExchangeHost for ExchangeWorld<'_> {
    /// The host's player only. TODO(co-op): one entry per joined player.
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]> {
        self.bark.nearest_player(pos).filter(|(_, d)| *d <= range_m).into_iter().collect()
    }

    fn player_position(&self, player: PlayerId) -> Option<[f32; 3]> {
        if player == PlayerId::HOST { self.bark.player } else { None }
    }

    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.ears.clear(from, to)
    }

    fn line_timing(&self, line: &LineRef) -> LineTiming {
        let chars = self.rpg.line_text(line).map_or(0, |t| u32::try_from(t.chars().count()).unwrap_or(u32::MAX));
        LineTiming { voice_s: None, chars }
    }

    fn busy(&self, actor: ActorKey) -> bool {
        self.talking == Some(actor)
    }
}

impl Rpg {
    /// A line's text before macros: a pack line's label, else its INFO's text.
    pub(crate) fn line_text(&self, line: &LineRef) -> Option<&str> {
        let d = &self.content.dialogue;
        d.pack_text(&line.response).or_else(|| d.info(&line.response).map(|i| i.text.as_str()))
    }

    /// One runner tick over the compiled rules and the host's view.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_exchange_runner(
        &self,
        runner: &mut ExchangeRunner,
        now: DialogueTick,
        host: &dyn ExchangeHost,
        barks: &mut BarkQueue,
        mem: &mut DialogueMemory,
        budget: BarkBudget,
        sheets: &dyn mw_rpg::MwSheets,
    ) -> ExchangeTick {
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let rules = &self.content.dialogue.rules;
        let facts = MwFacts::new(rules, &v);
        runner.run(now, host, barks, &facts, &rules.db, mem, budget)
    }

    /// The subtitle of an exchange line: the speaker's name and the line, macros expanded for
    /// the speaker toward `player`.
    pub(crate) fn exchange_subtitle(&self, line: &ExchangeLine, player: PlayerId, sheets: &dyn mw_rpg::MwSheets) -> Option<String> {
        let actor = self.content.actors.get(&line.speaker)?;
        let text = self.line_text(&line.line)?;
        let ctx = ConversationCtx { player, speaker: line.speaker, speaker_base: actor.facts.id.clone(), choice: None };
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let text = MwRuleDialogue::new(&self.content.dialogue, &v).expand(&ctx, text);
        Some(sf_rpg_ui::fill(&self.words.subtitle, &[("name", &actor.facts.name), ("text", &text)]))
    }

    /// `text` with the macros expanded for `player` alone, nobody speaking (a book's page, a script's message): `%Name`,
    /// `%Class` and `%Race` are the player's, factions and ranks empty (`mw_rpg` `Macro::unspoken`).
    pub(crate) fn text_for(&self, player: PlayerId, text: &str, sheets: &dyn mw_rpg::MwSheets) -> String {
        let ctx = ConversationCtx { player, speaker: ActorKey(0), speaker_base: RecordId::new(""), choice: None };
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        MwRuleDialogue::new(&self.content.dialogue, &v).expand_unspoken(&ctx, text)
    }

    /// Applies a first hearing's `Learn` for `player` (Morrowind: `AddTopic`), said by `speaker`.
    pub(crate) fn exchange_learned(&mut self, player: PlayerId, speaker: ActorKey, effect: &DialogueEffect, sheets: &dyn mw_rpg::MwSheets) {
        let Some(base) = self.content.actors.get(&speaker).map(|a| a.facts.id.clone()) else { return };
        let ctx = ConversationCtx { player, speaker, speaker_base: base, choice: None };
        let _ = self.apply_dialogue_effects(&ctx, std::slice::from_ref(effect), sheets);
    }
}

/// The runner and its settings.
#[derive(SystemParam)]
pub(super) struct ExchangeState<'w> {
    runner: ResMut<'w, ExchangeRunner>,
    barks: ResMut<'w, BarkQueue>,
    mem: ResMut<'w, DialogueMemory>,
    tick: Res<'w, DialogueTick>,
    settings: Res<'w, ExchangeSettings>,
    fixed: Res<'w, Time<Fixed>>,
}

/// What hearing reads beside the barks' world: the conversation, the probe, world positions.
#[derive(SystemParam)]
pub(super) struct HearingWorld<'w, 's> {
    talk: Option<Res<'w, ActiveTalk>>,
    physics: Option<Res<'w, Physics>>,
    bodies: Query<'w, 's, (Entity, &'static GlobalTransform), With<PlayerBody>>,
    cameras: Query<'w, 's, (Entity, &'static GlobalTransform), With<FreeCameraState>>,
    positions: WorldPosOf<'w, 's>,
}

impl HearingWorld<'_, '_> {
    pub(super) fn ears(&self, height_m: f32) -> Ears<'_> {
        Ears { anchor: self.anchor(), probe: self.physics.as_deref(), height_m }
    }

    /// The player's render and world positions (its body, else the free camera).
    fn anchor(&self) -> Option<([f32; 3], WorldPos)> {
        let (e, g) = self.bodies.iter().next().or_else(|| self.cameras.iter().next())?;
        Some((g.translation().to_array(), self.positions.get(e)?))
    }
}

/// The host tick (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub(super) fn run_exchanges(
    mut rpg: ResMut<Rpg>,
    mut state: ExchangeState,
    world: BarkWorld,
    hearing: HearingWorld,
    mut cues: MessageReader<ChatCue>,
    sheets: DialogueSheets,
    mut out: MessageWriter<ExchangeLine>,
    mut subtitles: Option<ResMut<Subtitles>>,
) {
    let now = *state.tick;
    let params = state.settings.params(fixed_hz(&state.fixed));
    if state.runner.params() != params {
        state.runner.set_params(params);
    }
    for cue in cues.read() {
        state.runner.push(cue.clone());
    }
    if state.runner.is_idle() {
        return;
    }
    let tick = {
        let host = ExchangeWorld {
            bark: world.host(),
            talking: hearing.talk.as_deref().map(|t| t.talk.speaker),
            rpg: &rpg,
            ears: hearing.ears(state.settings.ear_height_m),
        };
        let budget = params.budget(Instant::now());
        let ExchangeState { runner, barks, mem, .. } = &mut state;
        rpg.run_exchange_runner(runner, now, &host, barks, mem, budget, &sheets)
    };
    for (player, effect) in &tick.learned {
        // The line that taught it this tick (a heard line of a rule carrying the effect).
        let speaker = tick.lines.iter().find(|l| l.heard.contains(player) && rpg.rule_teaches(&l.rule, effect)).map(|l| l.speaker);
        if let Some(speaker) = speaker {
            rpg.exchange_learned(*player, speaker, effect, &sheets);
            info!("exchanges: player {} overheard {effect:?}", player.index());
        }
    }
    for line in tick.lines {
        if line.heard.contains(&PlayerId::HOST)
            && let Some(subtitle) = rpg.exchange_subtitle(&line, PlayerId::HOST, &sheets)
            && let Some(subtitles) = subtitles.as_deref_mut()
        {
            subtitles.push(subtitle);
        }
        out.write(line);
    }
}

impl Rpg {
    /// Whether the pack rule `rule` carries `effect` (a `Learn` of an exchange line).
    fn rule_teaches(&self, rule: &RecordId, effect: &DialogueEffect) -> bool {
        let rules = &self.content.dialogue.rules;
        rules.pack_rule(rule).is_some_and(|i| rules.db.rule(i).effects.contains(effect))
    }
}

/// The lab's cue key: the next [`LAB_CHATS`] chain between the [`LAB_CHAT_PAIR`].
#[allow(clippy::needless_pass_by_value)]
fn lab_chat(
    mut commands: MessageReader<LabCommand>,
    actors: Query<(Entity, &Character, Option<&CharacterPlacement>)>,
    mut runner: Option<ResMut<ExchangeRunner>>,
    tick: Option<Res<DialogueTick>>,
    mut next: ResMut<LabChat>,
) {
    for cmd in commands.read() {
        if *cmd != LabCommand::Chat {
            continue;
        }
        let find = |want: &str| {
            actors.iter().find_map(|(e, c, p)| match c {
                Character::Record { id, .. } if id.as_str().eq_ignore_ascii_case(want) => Some(key(e, p)),
                _ => None,
            })
        };
        let (Some(a), Some(b), Some(runner)) = (find(LAB_CHAT_PAIR[0]), find(LAB_CHAT_PAIR[1]), runner.as_deref_mut()) else {
            warn!("talk lab: {} and {} are not both here", LAB_CHAT_PAIR[0], LAB_CHAT_PAIR[1]);
            continue;
        };
        let concept = LAB_CHATS[next.0 % LAB_CHATS.len()];
        next.0 = next.0.wrapping_add(1);
        let now = tick.as_deref().copied().unwrap_or_default();
        runner.push(ChatCue::new(a, b, concept, now));
        info!("talk lab: {concept} cued");
    }
}

#[cfg(test)]
#[path = "exchanges_tests.rs"]
mod tests;
