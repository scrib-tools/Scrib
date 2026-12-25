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

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::{debug, info, warn};
use bevy_time::Time;
use mw_game_core::player::{ButtonEdges, HOST_KEY, InteractButtons, InteractListOpen, PlayerBody, PlayerMode};
use mw_interaction::activation::{Availability, DefaultAction, ROWS, RecordClass, verb};
use mw_player_bevy::{Focus, FocusHit, FocusTarget, PromptExtras, UsePresses};
use sf_interaction::data::Vocabulary;
use sf_interaction::{
    Button, Commit, CommitMode, CommitRules, GestureInput, GestureModes, InteractParams, LIT, ListMode, TagId, UserKey,
    VerbTarget, list_too_long,
};
use sf_interaction_bevy::{
    ActivateCommand, FocusCandidates, FocusState, InteractInput, InteractionClaims, InteractionCommits, InteractionData,
    InteractionDefs, InteractionSettings, InteractionStateTags, InteractionUser, PlayerFocus,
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

/// The adapter's commit rules (interaction-actions.md "What needs a commit"): every verb whose
/// offered row takes the object (Take, and a book's Read until the reader exists: `IN47i`, BG-97)
/// is held on an owned target (vanilla counts it as stealing, `mw_rpg_bevy/src/inventory.rs:57`);
/// a tap runs every other verb. Keyed on the row's action, so a verb stops needing the hold once
/// its row no longer takes.
#[must_use]
pub fn commit_rules() -> CommitRules {
    let mut rules = CommitRules::default();
    for r in ROWS.iter().filter(|r| r.action == DefaultAction::Take && r.available == Availability::Offered) {
        rules.set(TagId::of(r.verb), Commit::IfOwned);
    }
    rules
}

/// Every `CONT` record: taking from an owned one is a theft, so its prompt says it is owned. A door opens with the same
/// verb and is never said to be owned.
#[derive(Resource, Clone, Debug, Default)]
pub struct ContainerRecords(pub Arc<HashSet<RecordId>>);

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
/// see them); while paused, no key and Back. The list pointer's mouse travel and stick tilt (for
/// this frame's time) add up as cursor travel (`InteractParams::focus_point`, `IN47h`).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn latch(
    buttons: Res<InteractButtons>,
    mode: Option<Res<PlayerMode>>,
    (claims, time): (Res<InteractionClaims>, Option<Res<Time>>),
    mut latch: ResMut<InteractLatch>,
) {
    let l = &mut latch.0;
    l.modes = GestureModes {
        list: if buttons.list_toggle { ListMode::Toggle } else { ListMode::Hold },
        commit: if buttons.commit_press { CommitMode::Press } else { CommitMode::Hold },
    };
    if mode.is_some_and(|m| m.paused) {
        l.use_btn = Button::IDLE;
        l.secondary_btn = Button::IDLE;
        l.scroll = 0;
        l.point = 0;
        l.back = true;
        return;
    }
    merge(&mut l.use_btn, buttons.use_btn);
    merge(&mut l.secondary_btn, buttons.secondary);
    l.scroll = l.scroll.saturating_add(buttons.scroll);
    let dt = time.map_or(0.0, |t| t.delta_secs());
    let point = claims.0.params().focus_point(buttons.point_mouse_px, buttons.point_stick, dt);
    l.point = l.point.saturating_add(point);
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

/// [`sf_interaction::InteractableDef::has_uses`] of `target`'s def; without, its record class says what can be done with it (a
/// cup that can break is taken and carried).
fn has_uses(defs: &InteractionDefs, target: PlacementId) -> bool {
    defs.get(target).is_some_and(|d| d.has_uses())
}

/// A focused target with a def prompts its best offered verb (verb only); one offering none (a
/// taken seat) prompts nothing. Def-less targets (or without uses, [`has_uses`]), and a def'd one whose best verb is its record
/// class's own primary use (a census container's "Open", an activator's "Use"), keep
/// `activatable`'s prompt (name + verb), unless that prompt is not one of the verb's
/// [`class_prompts`]: then its verb becomes the first of them (an open swing door's "Close" over
/// `activatable`'s "Open"), and only then is [`Focus`] written. A light verb (snuff, relight) is
/// always verb-only ([`light_prompt`]).
///
/// The primary verb is the focus's primary slot (`IN47d`: an owned candle's tap is Snuff, its
/// Take held on the secondary); a target whose every verb needs a commit keeps its name alone.
/// `owned` is said where a take would be a theft for this player ([`FocusState::owned`]) and there is something to take:
/// the target itself (it offers a verb of [`commit_rules`]) or what a container holds ([`ContainerRecords`]); using an
/// owned door or bed is no theft. Then [`PromptExtras`]: the secondary's word, its ring, the open list's rows, state tags
/// ([`prompt_extras`]). Every word is [`verb_label`]'s: a data label (`sf.interact.verb`, `IN48d`)
/// when the vocabulary defines another than the row's, else the row's prompt.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn prompt(
    mut focus: ResMut<Focus>,
    (defs, tags, commits): (Res<InteractionDefs>, Res<InteractionStateTags>, Res<InteractionCommits>),
    containers: Option<Res<ContainerRecords>>,
    players: Res<PlayerFocus>,
    placements: Res<ScriptPlacements>,
    data: Option<Res<InteractionData>>,
) {
    let Some(hit) = focus.hit else { return };
    let vocab = data.as_deref().map(InteractionData::vocabulary);
    let target = PlacementId(hit.handle.0);
    let state = players.get(PLAYER_USER).filter(|s| s.target() == Some(target));
    if has_uses(&defs, target) {
        primary_prompt(&mut focus, hit, state, &placements, vocab);
    }
    let Some(s) = state else { return };
    let Some(t) = focus.target.as_ref().filter(|t| t.handle == hit.handle) else { return };
    let lit = tags.tags(target).contains(&LIT);
    let takes = |v: TagId| commits.0.required(v, true);
    let takeable = s.verbs().iter().any(|c| takes(c.verb))
        || s.verbs().is_empty() && [&t.verb, &t.extras.secondary].into_iter().flatten().filter_map(|w| prompt_verb(w)).any(takes);
    let holds = || containers.is_some_and(|c| c.0.contains(&RecordId::new(&t.record)));
    let owned = s.owned() && (takeable || holds());
    let mut extras = prompt_extras(s, lit, owned, vocab);
    let mut verb = t.verb.clone();
    if s.verbs().is_empty() {
        def_less_words(s, vocab, t, &mut verb, &mut extras);
    }
    // Written only on a change: the HUD resyncs only then.
    if (&verb, &extras) != (&t.verb, &t.extras)
        && let Some(t) = focus.target.as_mut()
    {
        t.verb = verb;
        t.extras = extras;
    }
}

/// A def-less target's words on their keys: its class verb (the `activatable` prompt's, or last
/// frame's secondary when the ray did not rewrite the target) on the primary, or on the secondary
/// when held to commit (an owned item's Take); its second class verb (Carry, [`FocusState::class_second`])
/// on the key the first leaves (IN-CARRY-KEYS).
fn def_less_words(s: &FocusState, vocab: Option<&Vocabulary>, t: &FocusTarget, verb: &mut Option<Cow<'static, str>>, extras: &mut PromptExtras) {
    // Without a label (no data loaded) the verb id itself: the HUD localizes it (`hud-use-carry`).
    let second = s.class_second().map(|c| verb_label(vocab, c).unwrap_or(Cow::Borrowed(verb::CARRY)));
    let class = [&t.verb, &t.extras.secondary].into_iter().flatten().find(|w| Some(*w) != second.as_ref()).cloned();
    match (s.slots().primary, s.slots().secondary) {
        (Some(1), Some(_)) => (*verb, extras.secondary) = (second, class),
        (Some(_), _) => (*verb, extras.secondary) = (class, second),
        (None, Some(_)) => (*verb, extras.secondary) = (None, class),
        (None, None) => {}
    }
}

/// The prompt of an offered verb: its furniture, light or class row's (`"Sit"`, `"Snuff"`,
/// `"Take"`), `None` for a verb no row has.
#[must_use]
pub fn verb_prompt(verb: TagId) -> Option<&'static str> {
    furniture_prompt(verb).or_else(|| light_prompt(verb)).or_else(|| class_prompts(verb).next())
}

/// The word of `verb` on the prompt (interaction-data.md, adapter "Defs from data"): `vocab`'s label
/// when it is not the row's prompt (a mod's relabel or a data verb: owned), else the row's prompt
/// ([`verb_prompt`]: borrowed), else `None`.
#[must_use]
pub fn verb_label(vocab: Option<&Vocabulary>, verb: TagId) -> Option<Cow<'static, str>> {
    let row = verb_prompt(verb);
    match vocab.and_then(|v| v.label(verb)).filter(|l| !l.is_empty()) {
        Some(label) if row != Some(label) => Some(Cow::Owned(label.to_owned())),
        _ => row.map(Cow::Borrowed),
    }
}

/// The prompt beyond the primary verb from the player's focus `s` (interaction-actions.md "The
/// model"): the secondary slot's word and ring, the list's rows (every offered verb in order,
/// while open; a verb with no label shows `?`), the highlight, and the `lit` / `owned` tags. Words
/// are [`verb_label`]'s over `vocab`.
#[must_use]
pub fn prompt_extras(s: &FocusState, lit: bool, owned: bool, vocab: Option<&Vocabulary>) -> PromptExtras {
    let slots = s.slots();
    let word = |i: Option<usize>| i.and_then(|i| s.verbs().get(i)).and_then(|c| verb_label(vocab, c.verb));
    let rows = if s.list_open() {
        s.verbs().iter().map(|c| verb_label(vocab, c.verb).unwrap_or(Cow::Borrowed("?"))).collect()
    } else {
        Vec::new()
    };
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
fn primary_prompt(
    focus: &mut ResMut<Focus>,
    hit: FocusHit,
    focused: Option<&FocusState>,
    placements: &ScriptPlacements,
    vocab: Option<&Vocabulary>,
) {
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
    // A class verb on a target `activatable` named keeps that prompt; one nothing named (a static a
    // data layer gave a class verb) prompts the verb alone, as below.
    let named = focus.target.as_ref().is_some_and(|t| t.handle == hit.handle);
    if let Some(c) = best.filter(|c| named && !light && matches!(c.target, VerbTarget::Slotless { .. }) && class_verb(c.verb)) {
        let stale = focus
            .target
            .as_ref()
            .is_some_and(|t| t.handle == hit.handle && !t.verb.as_deref().is_some_and(|v| class_prompts(c.verb).any(|p| p == v)));
        if stale
            && let Some(first) = class_prompts(c.verb).next()
            && let Some(t) = focus.target.as_mut()
        {
            t.verb = Some(Cow::Borrowed(first));
        }
        return;
    }
    let verb = best.map(|c| c.verb);
    // `activatable`'s name for the thing ("Small Chest"); a static has none.
    let name = focus.target.as_ref().filter(|_| named).map(|t| t.name.clone()).unwrap_or_default();
    let record = focus.target.as_ref().map(|t| t.record.clone()).or_else(|| placements.loaded.get(&hit.handle).map(|p| p.record.clone()));
    focus.target = verb.and_then(|v| verb_label(vocab, v)).zip(record).map(|(prompt, record)| FocusTarget {
        handle: hit.handle,
        record,
        name,
        verb: Some(prompt),
        distance: hit.distance,
        extras: PromptExtras::default(),
    });
}

/// The player's focus candidate this fixed tick: a pending automatic press's target (so the
/// command names what was pressed on), else the ray's raw hit, else none; and its keys, the
/// latch's edges taken (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn candidates(
    focus: Res<Focus>,
    presses: Res<UsePresses>,
    settings: Res<InteractionSettings>,
    defs: Res<InteractionDefs>,
    users: Query<&InteractionUser, With<PlayerBody>>,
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
        .filter(|h| !has_uses(&defs, PlacementId(h.handle.0)))
        .and_then(|h| focus.target.as_ref().filter(|t| t.handle == h.handle))
        // An owned item's Take sits on the secondary ([`prompt`] moved it there last frame, Carry
        // on the primary: no row has its word).
        .and_then(|t| [t.verb.as_deref(), t.extras.secondary.as_deref()].into_iter().flatten().find_map(prompt_verb));
    let input = latch.0;
    let class_second = crate::carry::class_second(class_verb);
    keys.write(InteractInput { player: PLAYER_USER, input, class_verb, class_second });
    out.write(FocusCandidates {
        player: PLAYER_USER,
        candidates,
        held: input.use_btn.down,
        priority: settings.0.priority_player,
        tags: users.iter().next().map(|u| u.tags.clone()).unwrap_or_default(),
    });
    let held = |b: Button| Button { down: b.down, ..Button::IDLE };
    latch.0 = GestureInput { use_btn: held(input.use_btn), secondary_btn: held(input.secondary_btn), scroll: 0, point: 0, back: false, ..input };
}

/// This tick's gesture becomes one [`ActivateCommand`] ([`FocusState::gesture_command`]: the
/// primary's, the secondary's or the listed row's verb), or a grab for Carry
/// ([`crate::carry::grab`]). Each automatic press (`--activate`)
/// becomes one on the focused target (best verb and slot; a def-less target's primary use),
/// consumed whatever the outcome; a press whose target is no longer the focus is dropped.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn commands(
    mut presses: ResMut<UsePresses>,
    players: Res<PlayerFocus>,
    mode: Option<Res<PlayerMode>>,
    mut out: MessageWriter<ActivateCommand>,
    mut carry: MessageWriter<sf_physics_bevy::CarryInput>,
    aimed: crate::carry::Aimed,
) {
    let state = players.get(PLAYER_USER);
    if let Some(s) = state
        && let Some(cmd) = s.gesture_command(PLAYER_USER, PLAYER)
    {
        info!("interact: {:?} on {:032x} (verb {:?})", s.gesture(), cmd.target.0, cmd.verb);
        if !crate::carry::grab(cmd.verb, cmd.target, mode.as_deref(), &aimed, &mut carry) {
            out.write(cmd);
        }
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
