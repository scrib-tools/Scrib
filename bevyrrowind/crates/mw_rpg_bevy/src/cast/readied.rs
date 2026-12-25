//! The player casts from their book (effects-adapter.md "A5b, as decided"): the readied spell, the cast press's
//! refusals, the cast itself at the clip's release, and what the player reads and hears.
//!
//! - **Readied** ([`keep_ready`]): the book's own selected source (saved with it); without one, the first the player
//!   can cast ([`leaves_as`]).
//!   The next-spell key goes round the book in its order; the magic window picks one ([`PickSpell`]). A switch shows at
//!   once and lands in the book on the next fixed tick, also when the world is paused until then. How the spell leaves the hand (its first entry's range, as
//!   `OpenMW`'s `CharacterController::updateWeaponState`) names the cast move: `ReadiedCast`.
//! - **Refused early**: a cast that would be refused now (no magicka, silenced, recharging) withholds the move, and
//!   the press says why. The fixed step still plans it again at the release: this is only what the player sees.
//! - **Cast** ([`cast_on_cue`]): what is readied at the move's start is what leaves the hand at its release, as a
//!   [`CastRequest`]; the touch target is the living character in front, fighting or not ([`touch_target`]).
//! - **A spell made of words** ([`super::words`]) starts at the move's start and keeps its own time from there.
//! - **An item** ([`super::items`]) can stand in the spell's place: chosen, refused, cast and named the same way.
//! - **Heard**: the first effect's cast sound (`MGEF` `CSND`), else its school's (`<school> cast`).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::ActionEvents;
use bevy_log::info;
use bevy_math::Vec3;
use bevy_time::{Real, Time};
use mw_effects::MwEnchantment;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_player_bevy::combat::{NextSpell, ReadiedCast};
use mw_walkers_bevy::physics::Dead;
use sf_action::{ActionClass, TagId};
use sf_action_bevy::{ActionBody, PlayerAction};
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_combat_bevy::{CastCue, CastMoment};
use sf_controller::forward;
use sf_controller_bevy::Mover;
use sf_effects_bevy::sf_effects::{CastFailReason, CastPlan, CastQuery, EffectEntry, EffectEvent, EffectOp, ItemQuery, Range, SourceDef};
use sf_effects_bevy::{Casts, EffectClock, EffectCommand, EffectIndex, EffectMessage, EffectRulesRes, EffectTableRes, Effects, SourceTableRes, WordsEnabled};
use sf_records::RecordId;
use sf_rpg::{ItemStack, PlayerId, StackId};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_stats_bevy::{StatIndex, StatTableRes, StatTick, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui::{FluentArgs, FluentValue};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_ui_screens::HudMarks;

use super::CastRequest;
use super::bolts::BoltSettings;
use super::words::{Press, is_word, offered_as, title};
use super::items::{CastItem, CastItems, ItemCastRequest, PickItem};
use crate::effects::MwEffectsRes;
use crate::stats::MwStats;

/// The HUD mark's id.
pub const SPELL_MARK: &str = "spell";

macro_rules! touch_def {
    ($name:ident, $id:literal, $default:literal, $min:literal..=$max:literal, $unit:ident, $net:ident, $doc:literal) => {
        #[doc = $doc]
        pub const $name: Def<f32> = def!(float $id = $default)
            .range($min, $max)
            .unit(Unit::$unit)
            .help($doc)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::$net)
            .lifetime(Lifetime::Live);
    };
}

touch_def!(TOUCH_REACH_M, "magic.touch.reach_m", 2.2, 0.5..=6.0, Meters, Gameplay, "How far from the caster's feet a touch spell reaches a fighter's feet.");
touch_def!(TOUCH_HALF_ANGLE_DEG, "magic.touch.half_angle_deg", 50.0, 5.0..=180.0, Degrees, Gameplay, "A touch spell lands on a fighter within this angle of the way the caster faces, to each side.");
touch_def!(NAME_SHOWN_S, "magic.hud.name_shown_s", 4.0, 0.0..=60.0, Seconds, Presentation, "How long the HUD names the readied spell after a switch or a cast.");

/// The casting tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&TOUCH_REACH_M, &TOUCH_HALF_ANGLE_DEG, &NAME_SHOWN_S];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CastSettings {
    pub reach_m: f32,
    pub half_angle_deg: f32,
    pub name_shown_s: f32,
}

impl Default for CastSettings {
    fn default() -> Self {
        Self { reach_m: TOUCH_REACH_M.default_value(), half_angle_deg: TOUCH_HALF_ANGLE_DEG.default_value(), name_shown_s: NAME_SHOWN_S.default_value() }
    }
}

/// The player's readied spell or item as this client shows it.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Readied {
    /// The book's source the cast press uses; `None` while an item is readied.
    pub source: Option<RecordId>,
    /// The item the cast press uses instead of a spell.
    pub item: Option<StackId>,
    /// Why a press would do nothing now.
    pub refused: Option<CastFailReason>,
    /// What the cast move under way casts (latched at its start).
    casting: Option<Choice>,
    /// Switched to, and not yet the book's selection: the ops wait for the next fixed tick.
    pending: Option<RecordId>,
    /// An item picked this frame, until the bag has put it on ([`super::items`]).
    pub(super) asked: Option<ItemStack>,
}

impl Readied {
    /// No item is chosen or being cast.
    pub(super) fn forget_item(&mut self) {
        (self.item, self.asked) = (None, None);
        if matches!(self.casting, Some(Choice::Item(_))) {
            self.casting = None;
        }
    }

    /// The switch that waited for the last game's fixed tick went with it (a load drops the commands under way): the
    /// loaded book's own selection counts.
    pub(super) fn forget_switch(&mut self) {
        self.pending = None;
    }

    /// `id` is readied by an op that waits for the next fixed tick, as a switch by the player is.
    pub(super) fn switched_to(&mut self, id: RecordId) {
        self.forget_item();
        self.pending = Some(id);
    }

    /// The pieces of `stack` are in `now` (merged back).
    pub(crate) fn item_moved(&mut self, stack: StackId, now: StackId) {
        if stack == now {
            return;
        }
        if self.item == Some(stack) {
            self.item = Some(now);
        }
        if self.casting == Some(Choice::Item(stack)) {
            self.casting = Some(Choice::Item(now));
        }
    }
}

/// What the player was taught since the last fixed tick (a spell made while the world waits): the book does not have it yet, the
/// windows and the next cast already do. Read anew from the waiting commands each frame, so a load leaves nothing here.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Learning(pub Vec<RecordId>);

fn keep_learning(world: &mut World) {
    let host = StatOwner::Player(HOST_KEY);
    let ops = EffectCommand::waiting(world).into_iter().filter(|c| c.target == host).flat_map(|c| c.ops);
    let taught = ops.filter_map(|op| if let EffectOp::Learn { source } = op { Some(source) } else { None }).collect();
    world.resource_mut::<Learning>().set_if_neq(Learning(taught));
}

/// A command waits, or did last frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn taught_lately(commands: Res<Messages<EffectCommand>>, learning: Res<Learning>) -> bool {
    !commands.is_empty() || !learning.0.is_empty()
}

/// What the cast press can use.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice {
    Spell(RecordId),
    Item(StackId),
}

/// Makes this known source the one the cast press uses (the magic window's pick). One the player cannot cast is left out.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct PickSpell(pub RecordId);

/// Registers the player's casting (on the effects layer: [`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    app.init_resource::<CastSettings>()
        .init_resource::<Readied>()
        .init_resource::<Learning>()
        .add_message::<EffectCommand>()
        .init_resource::<HudMarks>()
        .register_tunables(TUNABLES)
        .add_message::<NextSpell>()
        .add_message::<PickSpell>()
        .add_message::<CastCue>()
        .add_message::<PlaySound>();
    let _ = app.add_tunable(&TOUCH_REACH_M).bind_resource(|s: &mut CastSettings, v| s.reach_m = v);
    let _ = app.add_tunable(&TOUCH_HALF_ANGLE_DEG).bind_resource(|s: &mut CastSettings, v| s.half_angle_deg = v);
    let _ = app.add_tunable(&NAME_SHOWN_S).bind_resource(|s: &mut CastSettings, v| s.name_shown_s = v);
    app.add_systems(Update, ((keep_learning.run_if(taught_lately), keep_ready, cast_on_cue).chain().before(super::apply_cast_requests), (tell_refused, tell_failed, name_mark).after(keep_ready)));
}

/// How a source leaves the hand, as the cast moves' `variant` names it: its first entry's range. `None`: nothing to
/// cast, or target entries alone while no bolts fly (`bolts` off).
#[must_use]
pub fn leaves_as(def: &SourceDef, bolts: bool) -> Option<&'static str> {
    def.is_castable().then(|| leaves_by(&def.effects, bolts)).flatten()
}

/// As [`leaves_as`], for a source's entries.
#[must_use]
pub(crate) fn leaves_by(effects: &[EffectEntry], bolts: bool) -> Option<&'static str> {
    if !bolts && effects.iter().all(|e| e.range == Range::Target) {
        return None;
    }
    Some(match effects.first()?.range {
        Range::OnSelf => "self",
        Range::Touch => "touch",
        Range::Target => "target",
    })
}

/// The next castable source after `current` in the book's order, round to the first; `None`: none to offer.
#[must_use]
pub fn next_source<'a>(known: &'a [RecordId], current: Option<&RecordId>, offered: impl Fn(&RecordId) -> bool) -> Option<&'a RecordId> {
    let from = current.and_then(|c| known.iter().position(|k| k == c)).map_or(0, |i| i + 1);
    known[from..].iter().chain(&known[..from]).find(|id| offered(id))
}

/// The character a touch spell lands on: the nearest within `reach` metres of `feet` and `half_angle_deg` of `yaw`'s
/// forward, height counted in the distance.
#[must_use]
pub fn touch_target<T>(feet: Vec3, yaw: f32, settings: &CastSettings, bodies: impl IntoIterator<Item = (T, Vec3)>) -> Option<T> {
    let (ahead, cos) = (forward(yaw), settings.half_angle_deg.to_radians().cos());
    bodies
        .into_iter()
        .filter_map(|(who, at)| {
            let to = at - feet;
            let flat = Vec3::new(to.x, 0.0, to.z).normalize_or(ahead);
            (to.length() <= settings.reach_m && flat.dot(ahead) >= cos).then_some((who, to.length()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(who, _)| who)
}

/// What a cast is planned from.
#[derive(SystemParam)]
pub(crate) struct Plans<'w, 's> {
    sources: Option<Res<'w, SourceTableRes>>,
    defs: Option<Res<'w, EffectTableRes>>,
    rules: Option<Res<'w, EffectRulesRes>>,
    table: Option<Res<'w, StatTableRes>>,
    index: Option<Res<'w, StatIndex>>,
    clock: Option<Res<'w, EffectClock>>,
    tick: Option<Res<'w, StatTick>>,
    sheets: Query<'w, 's, &'static Stats>,
}

impl Plans<'_, '_> {
    /// What casting `def` now would come to (the step's own order: recharge, then the cast model's plan); `None`: no
    /// rules, no table or no sheet.
    pub(crate) fn plan(&self, fx: &Effects, def: &SourceDef) -> Option<CastPlan> {
        let (defs, rules, table) = (self.defs.as_ref()?, self.rules.as_ref()?, self.table.as_ref()?);
        let stats = self.sheets.get(self.index.as_ref()?.get(fx.owner)?).ok()?;
        if self.clock.as_ref().is_some_and(|c| fx.book.recharging(&def.id, def.recharge, c.0)) {
            return Some(CastPlan::Refused(CastFailReason::Recharging));
        }
        let query = CastQuery {
            defs: &defs.0,
            source: &def.id,
            class: def.class,
            entries: &def.effects,
            cost: def.cost,
            pool: def.cost_of.as_ref().and_then(|k| table.0.idx(k)),
            always_succeeds: def.flags.always_succeeds,
            cooldown: def.cooldown,
            ready_at: fx.book.ready_at(&def.id),
            tick: self.tick.as_ref().map_or(0, |t| t.0),
            caster: stats.sheet.view(&table.0),
            skill: def.skill.as_ref().and_then(|k| table.0.find(k.as_str())),
        };
        Some(rules.0.cast.plan(&query))
    }

    /// The charge one use of `magic` by `user` takes; `None`: no rules.
    pub(super) fn charge_cost(&self, user: StatOwner, magic: &MwEnchantment) -> Option<f32> {
        let (defs, rules) = (self.defs.as_ref()?, self.rules.as_ref()?);
        let sheet = self.index.as_ref().and_then(|i| self.sheets.get(i.get(user)?).ok()).zip(self.table.as_ref());
        let source = &magic.source;
        let query = ItemQuery {
            defs: &defs.0,
            source: &source.id,
            entries: &source.effects,
            cost: source.cost,
            capacity: Some(magic.max_charge),
            user: sheet.map(|(s, table)| s.sheet.view(&table.0)),
            skill: None,
        };
        Some(rules.0.items.charge_cost(&query))
    }

    /// Why `item`'s magic would not go off now (the step weighs it the same way at the release).
    pub(crate) fn item_refused(&self, fx: &Effects, item: &CastItem) -> Option<CastFailReason> {
        (item.charge()? < self.charge_cost(fx.owner, item.magic)?).then_some(CastFailReason::NoCharge)
    }
}

/// The book → [`Readied`] and the body's `ReadiedCast`; the next-spell key and a pick move the book's selection (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn keep_ready(
    mut commands: Commands,
    plans: Plans,
    (bolts, words, learning): (Res<BoltSettings>, Res<WordsEnabled>, Res<Learning>),
    index: Option<Res<EffectIndex>>,
    books: Query<(&Effects, Option<&Casts>)>,
    bodies: Query<(Entity, Option<&ReadiedCast>), With<PlayerBody>>,
    mut next: MessageReader<NextSpell>,
    mut picks: MessageReader<PickSpell>,
    items: CastItems,
    mut pick_item: MessageWriter<PickItem>,
    mut readied: ResMut<Readied>,
    mut ops: MessageWriter<EffectCommand>,
) {
    let mut presses = next.read().count();
    let picked = picks.read().last().map(|p| p.0.clone());
    let owner = StatOwner::Player(HOST_KEY);
    let Some((fx, casts)) = index.and_then(|i| i.get(owner)).and_then(|e| books.get(e).ok()) else { return };
    let Some(sources) = &plans.sources else { return };
    let offered = |id: &RecordId| sources.0.get(id).is_some_and(|d| offered_as(d, bolts.enabled, words.0).is_some());
    let can = |id: &RecordId| (fx.book.knows(id) || learning.0.contains(id)) && offered(id);
    let picked = picked.filter(can);
    let mut cycled = None;
    // The selection lands on the next fixed tick; until then the last switch stands in for it.
    let waiting = readied.pending.clone().filter(|id| fx.book.selected() != Some(id) && can(id));
    let from = picked.as_ref().or(waiting.as_ref()).or(fx.book.selected());
    let mut pick = from.filter(|id| offered(id)).or_else(|| next_source(fx.book.known(), None, offered));
    // With items at hand the key goes on from the last spell to them, in bag order, and round.
    if presses > 0 && items.iter().any(|i| i.at_hand) {
        let current = readied.item.map(Choice::Item).or_else(|| pick.cloned().map(Choice::Spell));
        let ring = ring(fx.book.known().iter().filter(|id| offered(id)), &items, bolts.enabled);
        match step(&ring, current.as_ref(), presses) {
            Some(Choice::Item(stack)) => {
                pick_item.write(PickItem(*stack));
            }
            Some(Choice::Spell(id)) => cycled = Some(id.clone()),
            None => {}
        }
        presses = 0;
        pick = cycled.as_ref().or(pick);
    }
    let switched = picked.is_some() || cycled.is_some();
    if switched && readied.item.is_some() {
        readied.item = None;
    }
    for _ in 0..presses {
        pick = next_source(fx.book.known(), pick, offered);
    }
    let mut pending = waiting.clone();
    // A switch back to the book's own selection is written too while an earlier one waits: the last op wins.
    if (presses > 0 || switched) && (pick != fx.book.selected() || waiting.is_some()) {
        ops.write(EffectCommand::new(owner, vec![EffectOp::Select { source: pick.cloned() }]));
        pending = pick.cloned();
    }
    if readied.pending != pending {
        readied.pending = pending;
    }
    let (source, refused, leaves) = if let Some(item) = readied.item.and_then(|s| items.get(s)) {
        (None, plans.item_refused(fx, &item), leaves_by(&item.magic.source.effects, bolts.enabled))
    } else {
        let def = pick.and_then(|id| sources.0.get(id));
        let refused = def.and_then(|d| plans.plan(fx, d)).and_then(|p| match p {
            CastPlan::Refused(reason) => Some(reason),
            CastPlan::Ready { .. } => None,
        });
        (pick, refused, def.and_then(|d| leaves_as(d, bolts.enabled)))
    };
    if readied.source.as_ref() != source || readied.refused != refused {
        readied.source = source.cloned();
        readied.refused = refused;
    }
    // One cast at a time: a press during one does nothing.
    let busy = casts.is_some_and(|c| c.clock.is_some());
    let ready = ReadiedCast { variant: leaves.filter(|_| refused.is_none() && !busy).map(TagId::of) };
    for (body, had) in &bodies {
        if had != Some(&ready) {
            commands.entity(body).insert(ready);
        }
    }
}

/// Everything the next-spell key goes round: the spells, then the items at hand.
fn ring<'a>(spells: impl Iterator<Item = &'a RecordId>, items: &CastItems, bolts: bool) -> Vec<Choice> {
    let castable = |i: &CastItem| i.at_hand && leaves_by(&i.magic.source.effects, bolts).is_some();
    spells.cloned().map(Choice::Spell).chain(items.iter().filter(castable).map(|i| Choice::Item(i.stack.id))).collect()
}

/// `presses` on from `current`, round; from nothing, the first.
fn step<'a>(ring: &'a [Choice], current: Option<&Choice>, presses: usize) -> Option<&'a Choice> {
    let from = current.and_then(|c| ring.iter().position(|r| r == c)).map_or(presses.checked_sub(1)?, |i| i + presses);
    ring.get(from.checked_rem(ring.len())?)
}

/// Whoever a touch may land on: its stats, and where it stands (a walker's mover or a fighter's action body).
type Bystander = (&'static Stats, Option<&'static Mover>, Option<&'static ActionBody>);

/// The cast move's cues: latch at the start, cast at the release, forget when it is cut short.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn cast_on_cue(
    mut cues: MessageReader<CastCue>,
    settings: Res<CastSettings>,
    players: Query<&ActionBody, With<PlayerBody>>,
    others: Query<Bystander, (Without<PlayerBody>, Without<Dead>)>,
    sources: Option<Res<SourceTableRes>>,
    fx: Option<Res<MwEffectsRes>>,
    items: CastItems,
    mut readied: ResMut<Readied>,
    mut casts: MessageWriter<CastRequest>,
    mut item_casts: MessageWriter<ItemCastRequest>,
    mut sounds: MessageWriter<PlaySound>,
    mut press: Press,
) {
    let word = |choice: &Option<Choice>| match choice {
        Some(Choice::Spell(id)) if sources.as_ref().and_then(|s| s.0.get(id)).is_some_and(is_word) => Some(id.clone()),
        _ => None,
    };
    let touched = |body: &ActionBody| {
        let feet = body.loco.position;
        // Anyone alive with stats: a walker minding its own business has a mover, a fighter an action body.
        let near = others.iter().filter_map(|(s, mover, fighter)| {
            let at = fighter.map(|b| b.loco.position).or_else(|| mover.map(|m| m.loco.position))?;
            Some((s.owner, feet.delta_f32(at)))
        });
        touch_target(Vec3::ZERO, body.loco.motion.yaw, &settings, near)
    };
    for cue in cues.read() {
        let Ok(body) = players.get(cue.who) else { continue };
        match cue.at {
            CastMoment::Start => {
                readied.casting = readied.item.map(Choice::Item).or_else(|| readied.source.clone().map(Choice::Spell));
                info!("cast: {:?} begins", readied.casting);
                if let Some(source) = word(&readied.casting) {
                    press.press(source, touched(body));
                }
            }
            CastMoment::Cancelled => {
                info!("cast: {:?} cut short", readied.casting);
                if word(&readied.casting).is_some() {
                    press.staggered();
                }
                readied.casting = None;
            }
            // It left, or will, on its own clock.
            CastMoment::Release if word(&readied.casting).is_some() => readied.casting = None,
            CastMoment::Release => {
                let Some(source) = readied.casting.take() else { continue };
                let target = touched(body);
                info!("cast: {source:?} leaves the hand, touch target {target:?}");
                let entries = match source {
                    Choice::Spell(source) => {
                        casts.write(CastRequest { player: PlayerId::HOST, source: source.clone(), target });
                        sources.as_ref().and_then(|s| s.0.get(&source)).map(|d| d.effects.as_slice())
                    }
                    Choice::Item(stack) => {
                        // Thrown away or taken off while the move ran: there is nothing to cast.
                        let Some(item) = items.get(stack).filter(|i| i.at_hand) else { continue };
                        item_casts.write(ItemCastRequest { player: PlayerId::HOST, stack, target });
                        Some(item.magic.source.effects.as_slice())
                    }
                };
                if let Some(cue) = entries.zip(fx.as_ref()).and_then(|(e, fx)| cast_sound(e, fx)) {
                    sounds.write(PlaySound { cue, at: SoundAt::Listener });
                }
            }
        }
    }
}

/// The sound a source's cast makes: its first effect's own, else its school's (`<school> cast`).
fn cast_sound(entries: &[EffectEntry], fx: &MwEffectsRes) -> Option<RecordId> {
    let info = fx.0.info_by_key(&entries.first()?.effect)?;
    let own = &info.presentation.cast_sound;
    Some(if own.is_empty() { RecordId::new(&format!("{} cast", info.school.as_str())) } else { RecordId::new(own) })
}

pub(super) fn say(l: Option<&UiLocalizer>, key: &str, name: Option<&str>) -> String {
    let mut args = FluentArgs::new();
    if let Some(name) = name {
        args.set("name", FluentValue::from(name.to_owned()));
    }
    l.map_or_else(|| key.to_owned(), |l| l.0.format(key, Some(&args)).into_owned())
}

/// The Fluent key of a refused or failed cast.
pub(crate) const fn reason_key(reason: CastFailReason) -> &'static str {
    match reason {
        CastFailReason::NoMana => "spell-no-magicka",
        CastFailReason::Silenced => "spell-silenced",
        CastFailReason::Recharging => "spell-recharging",
        CastFailReason::Fizzle => "spell-failed",
        CastFailReason::NoCharge => "item-no-charge",
        CastFailReason::NotKnown | CastFailReason::UnknownSource | CastFailReason::NotCastable => "spell-none",
    }
}

/// A cast press that does nothing says why.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_refused(
    presses: Query<(&PlayerAction, &ActionEvents)>,
    readied: Res<Readied>,
    localizer: Option<Res<UiLocalizer>>,
    toasts: Option<ResMut<Toasts>>,
) {
    if !presses.iter().any(|(a, e)| *a == PlayerAction::Button(ActionClass::Cast) && e.contains(ActionEvents::START)) {
        return;
    }
    let key = match (readied.source.is_some() || readied.item.is_some(), readied.refused) {
        (false, _) => "spell-none",
        (true, Some(reason)) => reason_key(reason),
        _ => return,
    };
    if let Some(mut toasts) = toasts {
        toasts.push(say(localizer.as_deref(), key, None));
    }
}

/// A cast that failed at its release says why.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_failed(mut events: MessageReader<EffectMessage>, localizer: Option<Res<UiLocalizer>>, mut toasts: Option<ResMut<Toasts>>) {
    for EffectMessage(event) in events.read() {
        if let EffectEvent::CastFailed { caster, reason, .. } = event
            && *caster == StatOwner::Player(HOST_KEY)
            && let Some(toasts) = toasts.as_mut()
        {
            toasts.push(say(localizer.as_deref(), reason_key(*reason), None));
        }
    }
}

/// The readied spell's name on the HUD for a few seconds after a switch or a cast.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn name_mark(
    readied: Res<Readied>,
    settings: Res<CastSettings>,
    time: Option<Res<Time<Real>>>,
    stats: Option<Res<MwStats>>,
    items: CastItems,
    localizer: Option<Res<UiLocalizer>>,
    mut switched: MessageReader<NextSpell>,
    mut picked: (MessageReader<PickSpell>, MessageReader<PickItem>),
    mut cues: MessageReader<CastCue>,
    mut marks: ResMut<HudMarks>,
    mut left: Local<f32>,
) {
    if switched.read().count() + picked.0.read().count() + picked.1.read().count() + cues.read().filter(|c| c.at == CastMoment::Start).count() > 0 {
        *left = settings.name_shown_s;
    }
    *left -= time.map_or(0.0, |t| t.delta_secs());
    let name = if *left <= 0.0 {
        None
    } else if let Some(item) = readied.item.and_then(|s| items.get(s)) {
        Some(items.name(&item.stack.item))
    } else {
        let content = |id: &RecordId| stats.as_ref().and_then(|s| s.db.get::<tes3::esp::Spell>(id)).map(|s| s.name.clone());
        let made_of_words = |id: &RecordId| stats.as_ref().and_then(|s| title(&s.db, localizer.as_deref().map(|l| &l.0), id));
        let name = |id: &RecordId| items.spell_name(id).or_else(|| content(id)).or_else(|| made_of_words(id)).unwrap_or_else(|| id.to_string());
        readied.source.as_ref().map(name)
    };
    let text = name.map(|name| say(localizer.as_deref(), "spell-readied", Some(&name)));
    if marks.0.get(SPELL_MARK) != text.as_ref() {
        match text {
            Some(text) => marks.0.insert(SPELL_MARK.to_owned(), text),
            None => marks.0.remove(SPELL_MARK),
        };
    }
}

#[cfg(test)]
#[path = "readied_tests.rs"]
mod tests;
