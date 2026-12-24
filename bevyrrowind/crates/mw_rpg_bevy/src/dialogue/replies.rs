//! Quick replies, Morrowind host (quick-replies.md, DQ-39c): the player answers an NPC who greets
//! them without opening the dialogue window.
//!
//! - **Rules.** The pack's `data/dialogue/replies.ron` compiles beside the INFOs ([`Rpg::new_at`]):
//!   `replies.bark.greet` attachers name a set (`guard`, `common`), `reply.<set>` rules are its
//!   options, their `then` concepts the speaker's answer (said as barks; their text from the
//!   pack, [`super::barks`]).
//! - **Host tick** (`FixedUpdate`, after the bark queue, same [`DialogueTick`]): every
//!   [`BarkLine`] for a player may open an offer ([`ReplyOffers::offer`] with [`MwFacts`] on the
//!   host's view); [`ReplyCommand`]s pick (memory, the pack's disposition effect as
//!   `ModDisposition`, the outcome cue on the bark queue, or `talk.open`); a cut line cancels the
//!   speaker's offer; before that, [`ReplyOffers::tick`] ends offers that ran out, were walked away from, lost
//!   their speaker or met an open dialogue window, and those of someone who now fights the player (BG-377: a key on
//!   that tick answers nothing). Every end is a [`ReplyResolved`] message (AI50).
//! - **`talk.open`** becomes an [`OpenTalk`] message the `Update` schedule turns into the dialogue
//!   window, as activating the NPC would.
//! - **Input.** The keymap actions `quick_replies/reply_1..4` (keyboard `1`-`4`, pad D-pad left,
//!   up, right, down; rebindable) live in their own context, active only while the host player
//!   has an offer, above on-foot and below the UI, consuming their inputs (so toggle-view and
//!   use-secondary on the D-pad pause meanwhile).
//!
//! Not yet: interrupts (a crime, somebody else's fight) cancel through `sf_rpg::interrupt` once a game trigger
//! calls it (DQ-31c); the Classic preset (no offers) once a rules preset exists. The HUD panel
//! is fed by `reply_panel.rs` (DQ-39d).

use bevy_app::{App, FixedUpdate, PreUpdate, Startup, Update};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_log::{debug, warn};
use bevy_time::{Fixed, Time};
use mw_rpg::MwFacts;
use sf_ai_bevy::AiHostilities;
use sf_records::RecordId;
use sf_rpg::barks::{BarkCut, BarkLine, BarkQueue};
use sf_rpg::replies::{self as r, PickRejected, ReplyCommand, ReplyEnd, ReplyHost, ReplyOffers, ReplyParams, ReplyResolved, ReplyStep};
use sf_rpg::rules::{DialogueMemory, DialogueTick, LineRef};
use mw_rpg::MwSheets;
use sf_rpg::talk::TalkCause;
use sf_rpg::{ActorKey, ConversationCtx, PlayerId};
use sf_ui::{ActionDef, ActionRef, Keymap};
use sf_ui_bevy::{ScreenStackRes, UiKeymap, UiRegistryRes, keymap_bindings};

use super::barks::{BarkWorld, Host, fixed_hz, run_barks};
use super::in_combat::fights_player;
use super::walk_away::LeaveRange;
use super::{ActiveTalk, DialogueSheets, Rpg, View, menu_open, open_dialogue};

/// The keymap context (and profile table) of the reply keys.
pub const CONTEXT: &str = "quick_replies";

/// Evaluation priority of the reply context: above on-foot (default 0), below the UI's, so an
/// open menu takes the digits and the D-pad first.
// tunables: const (an evaluation order relative to the UI contexts, not a feel or cost value)
pub const CONTEXT_PRIORITY: usize = sf_ui_bevy::UI_CONTEXT_PRIORITY - 1;

/// The `dialogue.replies.*` tunables, bound live.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ReplySettings {
    pub max: u32,
    pub window_s: f32,
    pub gap_s: f32,
    pub leave_m: f32,
    /// `ui.replies.confirm_s`: the panel's pick highlight and ignore fade (`reply_panel.rs`).
    pub confirm_s: f32,
}

impl Default for ReplySettings {
    fn default() -> Self {
        Self {
            max: r::MAX.default_value(),
            window_s: r::WINDOW_S.default_value(),
            gap_s: r::GAP_S.default_value(),
            leave_m: r::LEAVE_M.default_value(),
            confirm_s: sf_rpg_ui::CONFIRM_S.default_value(),
        }
    }
}

impl ReplySettings {
    /// `talk_m`: how far apart a conversation ends ([`super::walk_away::LeaveRange`]).
    pub fn params(&self, talk_m: f32, tick_hz: f32) -> ReplyParams {
        ReplyParams::new(self.max, self.window_s, self.gap_s, self.leave_m, talk_m, tick_hz)
    }
}

/// A picked reply asked for the dialogue window with `speaker` (`talk.open`).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenTalk {
    pub speaker: ActorKey,
}

/// Registers the host and the reply keys (called by `dialogue::add`).
pub(crate) fn add(app: &mut App) {
    add_host(app);
    add_input(app);
    super::reply_panel::add(app);
    app.add_systems(Update, open_requested_talk);
}

/// The host alone (headless tests): settings, offers, messages and the fixed-tick system.
pub(crate) fn add_host(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<ReplySettings>().init_resource::<LeaveRange>();
    let _ = app.add_tunable(&r::MAX).bind_resource(|s: &mut ReplySettings, v| s.max = v);
    let _ = app.add_tunable(&r::WINDOW_S).bind_resource(|s: &mut ReplySettings, v| s.window_s = v);
    let _ = app.add_tunable(&r::GAP_S).bind_resource(|s: &mut ReplySettings, v| s.gap_s = v);
    let _ = app.add_tunable(&r::LEAVE_M).bind_resource(|s: &mut ReplySettings, v| s.leave_m = v);
    let _ = app.add_tunable(&sf_rpg_ui::CONFIRM_S).bind_resource(|s: &mut ReplySettings, v| s.confirm_s = v);
    let hz = app.world().get_resource::<Time<Fixed>>().map_or(super::DEFAULT_TICK_HZ, fixed_hz);
    let settings = *app.world().resource::<ReplySettings>();
    app.insert_resource(ReplyOffers::new(settings.params(app.world().resource::<LeaveRange>().0, hz)))
        .add_message::<ReplyCommand>()
        .add_message::<ReplyResolved>()
        .add_message::<OpenTalk>()
        .add_systems(FixedUpdate, run_replies.after(run_barks));
}

/// The world an offer sees: the bark host's actors and player, and whether a window is open.
struct Replies<'a> {
    host: &'a Host,
    session: bool,
    hostilities: Option<&'a AiHostilities>,
}

impl ReplyHost for Replies<'_> {
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId> {
        self.host.actors.get(&speaker).map(|(id, _)| id.clone())
    }

    /// TODO(co-op): per player; the host's player only today.
    fn distance(&self, speaker: ActorKey, _player: PlayerId) -> Option<f32> {
        let (_, s) = self.host.actors.get(&speaker)?;
        let p = self.host.player?;
        let d = [p[0] - s[0], p[1] - s[1], p[2] - s[2]];
        Some((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
    }

    fn session_open(&self, _player: PlayerId) -> bool {
        self.session
    }

    /// TODO(co-op): per player; the host's player only today.
    fn hostile(&self, speaker: ActorKey, _player: PlayerId) -> bool {
        fights_player(self.hostilities, speaker)
    }
}

impl Rpg {
    /// A pack line's text (a reply's label, an outcome line).
    pub fn reply_text(&self, line: &LineRef) -> Option<&str> {
        self.content.replies.text(&line.response)
    }

    /// The effects of a picked reply rule (its `effects`, as an option answer's: DQ-42b), on its
    /// speaker and player.
    fn apply_reply(&mut self, resolved: &ReplyResolved, sheets: &dyn MwSheets) {
        let (ReplyEnd::Picked(_), Some(rule)) = (&resolved.end, &resolved.rule) else { return };
        let rules = &self.content.dialogue.rules;
        let Some(idx) = rules.pack_rule(rule) else { return };
        let effects = rules.db.rule(idx).effects.clone();
        let Some(base) = self.content.actors.get(&resolved.speaker).map(|a| a.facts.id.clone()) else { return };
        let ctx = ConversationCtx { player: resolved.player, speaker: resolved.speaker, speaker_base: base, choice: None };
        let _ = self.apply_dialogue_effects(&ctx, &effects, sheets);
    }
}

/// One end: the pack effect, the outcome cue, the window request, the message.
fn settle(
    step: ReplyStep,
    rpg: &mut Rpg,
    sheets: &dyn MwSheets,
    queue: &mut BarkQueue,
    open: &mut MessageWriter<OpenTalk>,
    out: &mut MessageWriter<ReplyResolved>,
) {
    rpg.apply_reply(&step.resolved, sheets);
    if let Some(cue) = step.cue {
        queue.push_later(cue);
    }
    if step.open_talk {
        open.write(OpenTalk { speaker: step.resolved.speaker });
    }
    debug!("quick replies: {:?} {} by {:032x}", step.resolved.end, step.resolved.set, step.resolved.speaker.0);
    out.write(step.resolved);
}

/// The host tick (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn run_replies(
    mut rpg: ResMut<Rpg>,
    mut offers: ResMut<ReplyOffers>,
    mut mem: ResMut<DialogueMemory>,
    mut queue: ResMut<BarkQueue>,
    (settings, talk_range, fixed, tick): (Res<ReplySettings>, Res<LeaveRange>, Res<Time<Fixed>>, Res<DialogueTick>),
    world: BarkWorld,
    active: Option<Res<ActiveTalk>>,
    hostilities: Option<Res<AiHostilities>>,
    sheets: DialogueSheets,
    (mut lines, mut cuts, mut picks): (MessageReader<BarkLine>, MessageReader<BarkCut>, MessageReader<ReplyCommand>),
    (mut out, mut open): (MessageWriter<ReplyResolved>, MessageWriter<OpenTalk>),
) {
    let now = *tick;
    let params = settings.params(talk_range.0, fixed_hz(&fixed));
    if offers.params() != params {
        offers.set_params(params);
    }
    for cut in cuts.read() {
        for resolved in offers.cancel_speaker(cut.speaker, now) {
            out.write(resolved);
        }
    }
    let lines: Vec<BarkLine> = lines.read().cloned().collect();
    let picks: Vec<ReplyCommand> = picks.read().cloned().collect();
    if lines.is_empty() && picks.is_empty() && offers.is_empty() {
        return;
    }
    let host = world.host();
    let replies = Replies { host: &host, session: active.is_some(), hostilities: hostilities.as_deref() };
    let mut steps = Vec::new();
    {
        let rpg = &*rpg;
        let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets: &sheets };
        let rules = &rpg.content.dialogue.rules;
        let facts = MwFacts::new(rules, &v);
        // First: an offer that ends on this tick takes no answer on it.
        steps.extend(offers.tick(now, &replies, &rules.db, &facts));
        for line in &lines {
            match offers.offer(line, &replies, &rules.db, &facts, &mem, now) {
                Ok(opened) => {
                    if let Some(replaced) = opened.replaced {
                        out.write(replaced);
                    }
                }
                Err(why) => debug!("quick replies: no offer under {}: {why:?}", line.concept),
            }
        }
        for cmd in &picks {
            match offers.pick(cmd, &replies, &rules.db, &mut mem, now) {
                Ok(step) => steps.push(step),
                // The offer is still there when the player comes nearer.
                Err(PickRejected::TooFar) => debug!("quick replies: too far away to talk"),
                Err(why) => warn!("quick replies: pick refused: {why:?}"),
            }
        }
    }
    for step in steps {
        settle(step, &mut rpg, &sheets, &mut queue, &mut open, &mut out);
    }
}

/// Opens the window a `talk.open` reply asked for, unless one is already open.
#[allow(clippy::needless_pass_by_value)]
fn open_requested_talk(
    mut commands: Commands,
    mut requests: MessageReader<OpenTalk>,
    mut rpg: ResMut<Rpg>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    active: Option<Res<ActiveTalk>>,
    sheets: DialogueSheets,
) {
    let Some(req) = requests.read().last().copied() else { return };
    if active.is_some() || menu_open(&stack) || !rpg.knows_actor(req.speaker) {
        return;
    }
    open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, req.speaker, &sheets, TalkCause::Activate);
}

// ---- Input ----

/// The reply keys' context: active only while the host player has an offer.
#[derive(Component, Debug, Default)]
pub struct QuickReplyControls;

/// One reply key.
#[derive(InputAction)]
#[action_output(bool)]
pub struct ReplyAction;

/// Which row a reply action picks (0 = `reply_1`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplyKey(pub usize);

/// The actions' defaults (quick-replies.md "Presentation": digits on the keyboard, the D-pad on
/// a pad, since every face button is taken on foot).
pub fn defs() -> [ActionDef; sf_rpg::replies::MAX_OPTIONS] {
    const DEFAULTS: [[&str; 2]; sf_rpg::replies::MAX_OPTIONS] =
        [["key:Digit1", "pad:DPadLeft"], ["key:Digit2", "pad:DPadUp"], ["key:Digit3", "pad:DPadRight"], ["key:Digit4", "pad:DPadDown"]];
    std::array::from_fn(|i| ActionDef::button(CONTEXT, sf_rpg_ui::REPLY_ACTIONS[i], DEFAULTS[i]))
}

/// Registers the reply actions in `keymap` (a profile's rebinds load over them).
pub fn register(keymap: &mut Keymap) {
    for def in defs() {
        if keymap.def(&def.id).is_none() {
            keymap.register(def).expect("quick-reply defaults are valid");
        }
    }
}

fn add_input(app: &mut App) {
    app.init_resource::<UiKeymap>();
    register(&mut app.world_mut().resource_mut::<UiKeymap>().0);
    app.add_input_context::<QuickReplyControls>()
        .add_systems(Startup, |mut commands: Commands, keymap: Res<UiKeymap>| spawn_controls(&mut commands, &keymap.0))
        // Before `Prepare`, which reads what a closed list still holds down: later, play hears that button for one frame.
        .add_systems(PreUpdate, sync_context.before(EnhancedInputSystems::Prepare))
        .add_systems(PreUpdate, press_replies.after(EnhancedInputSystems::Update))
        .add_systems(Update, rebind);
}

fn spawn_controls(commands: &mut Commands, keymap: &Keymap) {
    let context = commands
        .spawn((
            Name::new("quick reply controls"),
            QuickReplyControls,
            ContextPriority::<QuickReplyControls>::new(CONTEXT_PRIORITY),
            ContextActivity::<QuickReplyControls>::INACTIVE,
        ))
        .id();
    let settings = ActionSettings { require_reset: true, consume_input: true, ..Default::default() };
    for (i, name) in sf_rpg_ui::REPLY_ACTIONS.into_iter().enumerate() {
        let action = commands
            .spawn((ActionOf::<QuickReplyControls>::new(context), Action::<ReplyAction>::new(), ReplyKey(i), settings))
            .id();
        for binding in keymap_bindings(keymap, &ActionRef::new(CONTEXT, name)) {
            commands.spawn((BindingOf(action), binding));
        }
    }
}

/// The context is active exactly while the host player has an offer.
#[allow(clippy::needless_pass_by_value)]
fn sync_context(
    mut commands: Commands,
    offers: Option<Res<ReplyOffers>>,
    contexts: Query<(Entity, &ContextActivity<QuickReplyControls>)>,
) {
    let open = offers.is_some_and(|o| o.current(PlayerId::HOST).is_some());
    for (entity, active) in &contexts {
        if **active != open {
            commands.entity(entity).insert(ContextActivity::<QuickReplyControls>::new(open));
        }
    }
}

/// A reply key pressed: the pick command for the host player's open offer.
#[allow(clippy::needless_pass_by_value)]
fn press_replies(
    keys: Query<(&ReplyKey, &ActionEvents)>,
    offers: Option<Res<ReplyOffers>>,
    mut picks: MessageWriter<ReplyCommand>,
) {
    let Some(offer) = offers.as_deref().and_then(|o| o.current(PlayerId::HOST)) else { return };
    let pressed = keys.iter().filter(|(_, e)| e.contains(ActionEvents::START)).map(|(k, _)| k.0).min();
    let Some(option) = pressed.and_then(|i| offer.options.get(i)) else { return };
    picks.write(ReplyCommand::Pick { player: PlayerId::HOST, offer: offer.id, value: option.value });
}

/// A keymap change respawns the context with the new bindings.
fn rebind(
    mut commands: Commands,
    keymap: Res<UiKeymap>,
    mut seen: Local<Option<u64>>,
    contexts: Query<Entity, With<QuickReplyControls>>,
) {
    let version = keymap.0.version();
    if seen.replace(version).is_none_or(|v| v == version) {
        return;
    }
    for context in &contexts {
        commands.entity(context).despawn();
    }
    spawn_controls(&mut commands, &keymap.0);
}

#[cfg(test)]
#[path = "replies_tests.rs"]
mod tests;
