//! The player as an interaction user: its focus candidate, the prompt of a target with a def, and
//! its interact keys as `ActivateCommand`s (crate docs, "Player user", "Focus", "Activation").
//!
//! Keys (superfargoth `interaction-actions.md` "Input as commands", `IN47c2`): the controls'
//! per-frame [`InteractButtons`] are latched into [`InteractLatch`] (edges add up until a fixed
//! tick takes them, so a tap inside one frame and a frame with no tick lose nothing; nothing
//! latches while the player is paused, and a pause sends Back: it closes the list). Each fixed tick
//! sends the latch as one `InteractInput` beside the `FocusCandidates` (`held` = Use down), with a
//! def-less target's class verb (from its `activatable` prompt's row), and writes the shell's
//! gesture command; the list's open state goes back to the controls ([`InteractListOpen`]).

use bevy_ecs::prelude::*;
use bevy_log::{debug, info, warn};
use mw_game_core::player::{ButtonEdges, HOST_KEY, InteractButtons, InteractListOpen, PlayerBody, PlayerMode};
use mw_interaction::activation::{Availability, DefaultAction, ROWS, RecordClass, verb};
use mw_player_bevy::{Focus, FocusHit, FocusTarget, PromptExtras, UsePresses};
use sf_interaction::{
    Button, Commit, CommitMode, CommitRules, GestureInput, GestureModes, InteractParams, LIT, ListMode, TagId, UserKey,
    VerbTarget, list_too_long,
};
use sf_interaction_bevy::{
    ActivateCommand, ChangeOwners, FocusCandidates, FocusState, InteractInput, InteractionClaims, InteractionDefs,
    InteractionSettings, InteractionStateTags, InteractionUser, PlayerFocus,
};
use sf_records::RecordId;
use sf_script_bevy::{PLAYER, ScriptPlacements};
use sf_world::PlacementId;
use smallvec::SmallVec;

/// The local player's claim key.
pub const PLAYER_USER: UserKey = UserKey::Player(HOST_KEY);

/// The prompt of furniture verb `verb`: its offered furniture row's (`"Sit"`, `"Lie down"`,
/// `"Lean"`), `None` for a verb no built furniture row has.
#[must_use]
pub fn furniture_prompt(verb: TagId) -> Option<&'static str> {
    ROWS.iter()
        .find(|r| matches!(r.class, RecordClass::Furniture(_)) && r.available == Availability::Offered && TagId::of(r.verb) == verb)
        .map(|r| r.prompt)
}

/// The prompt of light verb `verb` (`snuff`: "Snuff", `relight`: "Relight"; `IN19c`), `None` for any
/// other verb: a light's is verb-only (a fixed flame has no name, `light.cpp:150`).
#[must_use]
pub fn light_prompt(verb: TagId) -> Option<&'static str> {
    ROWS.iter()
        .find(|r| r.class == RecordClass::Light && r.action == DefaultAction::ToggleLit && r.available == Availability::Offered && TagId::of(r.verb) == verb)
        .map(|r| r.prompt)
}

/// The prompts of the offered non-furniture rows with verb `verb`, in row order (`open`: "Open";
/// a swing door's `close`: "Close").
fn class_prompts(verb: TagId) -> impl Iterator<Item = &'static str> {
    ROWS.iter()
        .filter(move |r| !matches!(r.class, RecordClass::Furniture(_)) && r.available == Availability::Offered && TagId::of(r.verb) == verb)
        .map(|r| r.prompt)
}

/// Whether `verb` is a record class's own primary use (it has [`class_prompts`]: `open`, `close`,
/// `use`, ...), the slotless verb the bake keeps on a def'd container or activator
/// (`mw_interaction::class_verb`) and a swing door's def offers (`mw_interaction::door_def`).
fn class_verb(verb: TagId) -> bool {
    class_prompts(verb).next().is_some()
}

/// The verb of a def-less target's `activatable` prompt `prompt` ("Take", "Open", "Talk"): the
/// first offered non-furniture row with that prompt; `None` for a prompt no row has.
fn prompt_verb(prompt: &str) -> Option<TagId> {
    ROWS.iter()
        .find(|r| !matches!(r.class, RecordClass::Furniture(_)) && r.available == Availability::Offered && r.prompt == prompt)
        .map(|r| TagId::of(r.verb))
}

/// The adapter's commit rules (interaction-actions.md "What needs a commit"): Take is held on an
/// owned target (vanilla counts it as stealing, `mw_rpg_bevy/src/inventory.rs:57`); a tap runs
/// every other verb.
#[must_use]
pub fn commit_rules() -> CommitRules {
    let mut rules = CommitRules::default();
    rules.set(TagId::of(verb::TAKE), Commit::IfOwned);
    rules
}

/// The baked defs whose verb list is longer than `interact.focus.list_warn_rows` (a list that
/// long is a content smell, logged once per def at load), by id.
#[must_use]
pub fn long_lists<'a>(defs: &'a crate::FurnitureDefs, params: &InteractParams) -> Vec<&'a RecordId> {
    defs.0.iter().filter(|(_, d)| list_too_long(d, params)).map(|(id, _)| id).collect()
}

/// Logs each baked def with too long a verb list, once at startup.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn lint_lists(defs: Res<crate::FurnitureDefs>, claims: Res<InteractionClaims>) {
    let params = claims.0.params();
    for id in long_lists(&defs, params) {
        warn!("interact: {id} lists more than {} verbs on hold (interact.focus.list_warn_rows)", params.focus_list_warn_rows);
    }
}

/// The interact keys since the last fixed tick (module docs): edges add up, `down` is the latest.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractLatch(pub GestureInput);

fn merge(into: &mut Button, edges: ButtonEdges) {
    into.down = edges.down;
    into.pressed |= edges.pressed;
    into.released |= edges.released;
}

/// This frame's [`InteractButtons`] into the latch (before the fixed loop, so this frame's ticks
/// see them); while paused, no key and Back.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn latch(buttons: Res<InteractButtons>, mode: Option<Res<PlayerMode>>, mut latch: ResMut<InteractLatch>) {
    let l = &mut latch.0;
    l.modes = GestureModes {
        list: if buttons.list_toggle { ListMode::Toggle } else { ListMode::Hold },
        commit: if buttons.commit_press { CommitMode::Press } else { CommitMode::Hold },
    };
    if mode.is_some_and(|m| m.paused) {
        l.use_btn = Button::IDLE;
        l.secondary_btn = Button::IDLE;
        l.scroll = 0;
        l.back = true;
        return;
    }
    merge(&mut l.use_btn, buttons.use_btn);
    merge(&mut l.secondary_btn, buttons.secondary);
    l.scroll = l.scroll.saturating_add(buttons.scroll);
    l.back |= buttons.back;
}

/// The controls' list keys are live while the player's list is open.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn list_open(players: Res<PlayerFocus>, mut open: ResMut<InteractListOpen>) {
    open.set_if_neq(InteractListOpen(players.get(PLAYER_USER).is_some_and(FocusState::list_open)));
}

/// A focus candidate's score from its distance: nearer is higher (one candidate today; the
/// stabilizer compares scores only between candidates).
fn score(distance: f32) -> f32 {
    1.0 / (1.0 + distance.max(0.0))
}

/// The player body is an [`InteractionUser`] (the seat default seats it), at the live player
/// claim priority.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn player_user(
    mut commands: Commands,
    settings: Res<InteractionSettings>,
    fresh: Query<Entity, (With<PlayerBody>, Without<InteractionUser>)>,
    mut users: Query<&mut InteractionUser, With<PlayerBody>>,
) {
    let priority = settings.0.priority_player;
    for body in &fresh {
        commands.entity(body).insert(InteractionUser { user: PLAYER_USER, actor: PLAYER, priority, tags: SmallVec::new() });
    }
    if settings.is_changed() {
        for mut u in users.iter_mut().filter(|u| u.priority != priority) {
            u.priority = priority;
        }
    }
}

/// A focused target with a def prompts its best offered verb (verb only); one offering none (a
/// taken seat) prompts nothing. Def-less targets, and a def'd one whose best verb is its record
/// class's own primary use (a census container's "Open", an activator's "Use"), keep
/// `activatable`'s prompt (name + verb), unless that prompt is not one of the verb's
/// [`class_prompts`]: then its verb becomes the first of them (an open swing door's "Close" over
/// `activatable`'s "Open"), and only then is [`Focus`] written. A light verb (snuff, relight) is
/// always verb-only ([`light_prompt`]).
///
/// The primary verb is the focus's primary slot (`IN47d`: an owned candle's tap is Snuff, its
/// Take held on the secondary); a target whose every verb needs a commit keeps its name alone.
/// Then [`PromptExtras`]: the secondary's word, its ring, the open list's rows, state tags
/// ([`prompt_extras`]).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn prompt(
    mut focus: ResMut<Focus>,
    (defs, tags, owners): (Res<InteractionDefs>, Res<InteractionStateTags>, Option<Res<ChangeOwners>>),
    players: Res<PlayerFocus>,
    placements: Res<ScriptPlacements>,
) {
    let Some(hit) = focus.hit else { return };
    let target = PlacementId(hit.handle.0);
    let state = players.get(PLAYER_USER).filter(|s| s.target() == Some(target));
    if defs.get(target).is_some() {
        primary_prompt(&mut focus, hit, state, &placements);
    }
    let Some(s) = state else { return };
    let Some(t) = focus.target.as_ref().filter(|t| t.handle == hit.handle) else { return };
    let lit = tags.tags(target).contains(&LIT);
    let owned = owners.is_some_and(|o| o.get(target).owner.is_some());
    let mut extras = prompt_extras(s, lit, owned);
    let mut verb = t.verb;
    // A def-less target's one class verb, held to commit (an owned item's Take): on the secondary
    // (already there when the ray did not rewrite the target this frame).
    if s.verbs().is_empty() && s.slots().primary.is_none() && s.slots().secondary.is_some() {
        extras.secondary = verb.take().or(t.extras.secondary);
    }
    // Written only on a change: the HUD resyncs only then.
    if (verb, &extras) != (t.verb, &t.extras)
        && let Some(t) = focus.target.as_mut()
    {
        t.verb = verb;
        t.extras = extras;
    }
}

/// The prompt of an offered verb: its furniture, light or class row's (`"Sit"`, `"Snuff"`,
/// `"Take"`), `None` for a verb no row has.
#[must_use]
pub fn verb_prompt(verb: TagId) -> Option<&'static str> {
    furniture_prompt(verb).or_else(|| light_prompt(verb)).or_else(|| class_prompts(verb).next())
}

/// The prompt beyond the primary verb from the player's focus `s` (interaction-actions.md "The
/// model"): the secondary slot's word and ring, the list's rows (every offered verb in order,
/// while open; a verb without a row shows `?`), the highlight, and the `lit` / `owned` tags.
#[must_use]
pub fn prompt_extras(s: &FocusState, lit: bool, owned: bool) -> PromptExtras {
    let slots = s.slots();
    let word = |i: Option<usize>| i.and_then(|i| s.verbs().get(i)).and_then(|c| verb_prompt(c.verb));
    let rows = if s.list_open() { s.verbs().iter().map(|c| verb_prompt(c.verb).unwrap_or("?")).collect() } else { Vec::new() };
    let state = [("lit", lit), ("owned", owned)].into_iter().filter(|(_, on)| *on).map(|(t, _)| t).collect();
    PromptExtras {
        secondary: word(slots.secondary),
        commit: slots.secondary_commit,
        commit_progress: s.commit_progress(),
        rows,
        highlight: s.highlight(),
        state,
    }
}

/// [`prompt`]'s primary verb for a target with a def (its docs).
fn primary_prompt(focus: &mut ResMut<Focus>, hit: FocusHit, focused: Option<&FocusState>, placements: &ScriptPlacements) {
    let best = focused.and_then(|s| s.slots().primary.and_then(|i| s.verbs().get(i)));
    if best.is_none() && focused.is_some_and(|s| s.slots().secondary.is_some()) {
        if focus.target.as_ref().is_some_and(|t| t.verb.is_some())
            && let Some(t) = focus.target.as_mut()
        {
            t.verb = None;
        }
        return;
    }
    let light = best.is_some_and(|c| light_prompt(c.verb).is_some());
    if let Some(c) = best.filter(|c| !light && matches!(c.target, VerbTarget::Slotless { .. }) && class_verb(c.verb)) {
        let stale = focus.target.as_ref().is_some_and(|t| t.handle == hit.handle && !t.verb.is_some_and(|v| class_prompts(c.verb).any(|p| p == v)));
        if stale
            && let Some(first) = class_prompts(c.verb).next()
            && let Some(t) = focus.target.as_mut()
        {
            t.verb = Some(first);
        }
        return;
    }
    let verb = best.map(|c| c.verb);
    let record = focus.target.as_ref().map(|t| t.record.clone()).or_else(|| placements.loaded.get(&hit.handle).map(|p| p.record.clone()));
    focus.target = verb.and_then(|v| furniture_prompt(v).or_else(|| light_prompt(v))).zip(record).map(|(prompt, record)| FocusTarget {
        handle: hit.handle,
        record,
        name: String::new(),
        verb: Some(prompt),
        distance: hit.distance,
        extras: PromptExtras::default(),
    });
}

/// The player's focus candidate this fixed tick: a pending automatic press's target (so the
/// command names what was pressed on), else the ray's raw hit, else none; and its keys, the
/// latch's edges taken (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn candidates(
    focus: Res<Focus>,
    presses: Res<UsePresses>,
    settings: Res<InteractionSettings>,
    defs: Res<InteractionDefs>,
    mut latch: ResMut<InteractLatch>,
    mut out: MessageWriter<FocusCandidates>,
    mut keys: MessageWriter<InteractInput>,
) {
    let hit = focus.hit;
    let candidates = match presses.0.front() {
        Some(latched) => {
            let s = hit.filter(|h| h.handle == *latched).map_or(score(0.0), |h| score(h.distance));
            vec![(PlacementId(latched.0), s)]
        }
        None => hit.map(|h| vec![(PlacementId(h.handle.0), score(h.distance))]).unwrap_or_default(),
    };
    let class_verb = hit
        .filter(|h| defs.get(PlacementId(h.handle.0)).is_none())
        .and_then(|h| focus.target.as_ref().filter(|t| t.handle == h.handle))
        // An owned item's Take sits on the secondary ([`prompt`] moved it there last frame).
        .and_then(|t| t.verb.or(t.extras.secondary))
        .and_then(prompt_verb);
    let input = latch.0;
    keys.write(InteractInput { player: PLAYER_USER, input, class_verb });
    out.write(FocusCandidates {
        player: PLAYER_USER,
        candidates,
        held: input.use_btn.down,
        priority: settings.0.priority_player,
        tags: SmallVec::new(),
    });
    let held = |b: Button| Button { down: b.down, ..Button::IDLE };
    latch.0 = GestureInput { use_btn: held(input.use_btn), secondary_btn: held(input.secondary_btn), scroll: 0, back: false, ..input };
}

/// This tick's gesture becomes one [`ActivateCommand`] ([`FocusState::gesture_command`]: the
/// primary's, the secondary's or the listed row's verb). Each automatic press (`--activate`)
/// becomes one on the focused target (best verb and slot; a def-less target's primary use),
/// consumed whatever the outcome; a press whose target is no longer the focus is dropped.
pub(crate) fn commands(mut presses: ResMut<UsePresses>, players: Res<PlayerFocus>, mut out: MessageWriter<ActivateCommand>) {
    let state = players.get(PLAYER_USER);
    if let Some(s) = state
        && let Some(cmd) = s.gesture_command(PLAYER_USER, PLAYER)
    {
        info!("interact: {:?} on {:032x} (verb {:?})", s.gesture(), cmd.target.0, cmd.verb);
        out.write(cmd);
    }
    if presses.0.is_empty() {
        return;
    }
    for latched in presses.0.drain(..) {
        match state.and_then(|s| s.command(PLAYER_USER, PLAYER, None)) {
            Some(cmd) if cmd.target == PlacementId(latched.0) => {
                out.write(cmd);
            }
            other => debug!("interact: press on {:032x} dropped (focus command {other:?})", latched.0),
        }
    }
}
