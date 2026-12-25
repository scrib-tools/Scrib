//! Having a spell made, the game's host (`docs/specs/crafting-adapter.md` "Spellmaking"): the service of a spellmaker opens
//! a session, the player puts effects they know in a draft, and buying makes the spell's record, takes the gold and teaches
//! it. The rules are `mw_crafting::spellmaking`, the made records `crate::created`.
//!
//! - **Request in, event out:** [`SpellmakingRequest`] changes the session ([`Rpg::making`]) or buys; the answer is a
//!   [`SpellmakingEvent`]. [`model`] is what the screen shows, [`asks`] what its intents mean (`super::spellmaking_screen`).
//! - **The session** is a part of [`Rpg`], as the open lists are, so it ends with them: goodbye, walking away, a load, a new
//!   game, another list. A fight with the player ends it too, and none opens during one. The draft holds numbers only.
//! - **Buying**, in this order: the refusals, the record, known already, the gold, learning. A record that can't be made
//!   costs nothing. The session ends with it, so a second press in the same frame finds none. The spell is learned as any
//!   bought one (`services::teach_spells`).
//! - **An equal spell** made before is the same record: who knows it, or has it on its way, is told so and pays nothing.
//! - **A spell nothing would come of** (its effects are not built) is refused, as a seller's list refuses it.
//! - **Cost and chance** are what the magic window will say of it (`magic_window::shown`).
//! - **The name** starts as the first effect's and follows the draft until the player types one.
//! - **Off** (`spellmaking.enabled`) until the owner has seen it: no such button.
//!
//! Behaviour from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/mwgui/spellcreationdialog.cpp`
//! (`onBuyButtonClicked` 625-672); the words from `files/data/mygui/openmw_spellcreation_dialog.layout` and
//! `openmw_edit_effect.layout`.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemState};
use bevy_log::{info, warn};
use mw_crafting::alchemy::{EffectArg, EffectUse};
use mw_crafting::brewing::{Brewing, SPELL as SPELL_SOUND};
use mw_crafting::spellmaking::{self as rules, AddRefusal, Change};
use mw_effects::{MwEffectInfo, MwEffects, effect_label, flag, map_spell};
use mw_game_core::player::HOST_KEY;
use mw_rpg::{BarterTerms, MwService, MwSheets, MwTradeHost, barter_offer};
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_effects_bevy::sf_effects::SourceDef;
use sf_effects_bevy::{EffectIndex, Effects};
use sf_records::RecordId;
use sf_rpg::service::ServiceEventKind;
use sf_rpg::{ActorKey, PlayerId};
use sf_stats_bevy::StatTick;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer};
use sf_ui_screens::{ComposeIntent, ComposeOption, ComposeQuestion, ComposeRow, ComposeScreenEvent, ComposeScreenModel, ComposeTotal, ComposeValue, ScreenSystems};
use tes3::esp::{Effect, EffectRange, Spell};

use super::spellmaking_screen::SPELLMAKING;
use super::services::{PaidSpell, ServiceEventMessage, send_service_events, teach_spells};
use super::{ActiveTalk, DialogueSheets, Rpg, View, end_closed_talk, gmst_text, host_dialogue, id};
use crate::cast::readied::Plans;
use crate::character_sheet::{stat_name, text};
use crate::effects::{MwEffectGmstRes, MwEffectsRes};
use crate::inventory::GOLD;
use crate::magic_window::{SpellTexts, idle_of, say, shown, unmarked};
use crate::window_work::{WindowWork, came};

/// `spellmaking.enabled`: spellmakers offer their service.
pub const ENABLED: Def<bool> = def!(bool "spellmaking.enabled" = false)
    .help("Spellmakers offer to make spells; off: their dialogue has no such button")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The spellmaking tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The tunables' live values.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpellmakingSettings {
    pub enabled: bool,
}

/// The rows of the open entry ([`ComposeRow::key`]).
pub mod row {
    pub const RANGE: u64 = 0; // tunables: const (a row's key)
    pub const LOWEST: u64 = 1; // tunables: const (a row's key)
    pub const HIGHEST: u64 = 2; // tunables: const (a row's key)
    pub const DURATION: u64 = 3; // tunables: const (a row's key)
    pub const AREA: u64 = 4; // tunables: const (a row's key)
}

/// What one step changes a number by.
const STEP: u32 = 1; // tunables: const (the values are whole numbers; the screen repeats or drags)

/// The spell being made ([`Rpg::making`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    pub player: PlayerId,
    pub provider: ActorKey,
    pub draft: Vec<Effect>,
    /// The entry whose values are shown.
    pub open: Option<usize>,
    /// The effect that waits for its skill or attribute.
    pub asking: Option<usize>,
    pub name: String,
    /// The player typed the name: it no longer follows the draft.
    typed: bool,
    /// Why the last request came to nothing.
    pub note: Option<Refusal>,
}

/// What the player asks of the open session; `usize` alone is a place in the draft.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum SpellmakingRequest {
    /// The effect (an MGEF index) at the end of the draft; one that works on a skill or an attribute is asked about first.
    Add(usize),
    /// That skill or attribute.
    Answer(EffectArg),
    Dismiss,
    Open(usize),
    Done,
    Remove(usize),
    Change(usize, Change),
    /// That [`row`] of the entry so many steps on; the range goes round among those the effect allows.
    Step(usize, u64, i32),
    Name(String),
    Buy,
    Close,
}

/// Why nothing was made or added; nothing is paid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Rule(rules::Refusal),
    Add(AddRefusal),
    /// Nothing would come of casting it: a text's key.
    Idle(&'static str),
    Known,
    /// It cannot be made here (its record cannot be stored); the log says why.
    Impossible,
}

/// What came of a request.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum SpellmakingEvent {
    Refused(Refusal),
    Made { spell: RecordId, price: i32 },
}

/// What the draft comes to now.
struct Quote {
    spell: Spell,
    price: i32,
    gold: u64,
    /// To cast, as the magic window will say it.
    cost: f32,
    percent: Option<f32>,
    refusal: Option<Refusal>,
}

/// From `dialogue::add`.
pub fn add(app: &mut App) {
    app.init_resource::<SpellmakingSettings>()
        .register_tunables(TUNABLES)
        .add_message::<SpellmakingRequest>()
        .add_message::<SpellmakingEvent>()
        .add_message::<PlaySound>()
        .add_message::<ComposeScreenEvent>()
        .configure_sets(Update, (WindowWork::SpellRequests.run_if(asked), WindowWork::Spellmaking.run_if(at_work)))
        .add_systems(
            Update,
            (
                offer.before(host_dialogue),
                (end_in_a_fight, apply_requests)
                    .chain()
                    .after(ScreenSystems::Input)
                    .after(end_closed_talk)
                    .before(teach_spells)
                    .in_set(WindowWork::SpellRequests),
                open.after(send_service_events).in_set(WindowWork::Spellmaking),
            ),
        );
    super::spellmaking_screen::add(app);
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut SpellmakingSettings, v| s.enabled = v);
}

/// Whether a spell is being made, or the player asked something of it ([`crate::window_work`]). A request without a session is
/// read all the same: it means nothing to the next one.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn asked(rpg: Res<Rpg>, mut events: MessageReader<ComposeScreenEvent>, mut requests: MessageReader<SpellmakingRequest>) -> bool {
    (came(&mut events) | came(&mut requests)) || rpg.making().is_some()
}

/// Whether a session or its screen is there, or the host said something of a service. Once more after that: the screen's
/// `follow` remembers the session it showed, and has to see that one gone before the next.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn at_work(rpg: Res<Rpg>, stack: Option<Res<ScreenStackRes>>, mut events: MessageReader<ServiceEventMessage>, mut last: Local<bool>) -> bool {
    let now = came(&mut events) || rpg.making().is_some() || stack.is_some_and(|s| s.0.is_open(SPELLMAKING));
    std::mem::replace(&mut *last, now) || now
}

impl Rpg {
    /// The spell being made, if one is.
    #[must_use]
    pub fn making(&self) -> Option<&Making> {
        self.making.as_ref()
    }

    /// An empty session of `player` with `provider`, in the place of an open one.
    pub fn make_a_spell(&mut self, player: PlayerId, provider: ActorKey) {
        self.making = Some(Making { player, provider, draft: Vec::new(), open: None, asking: None, name: String::new(), typed: false, note: None });
    }

    fn making_price(&self, m: &Making, cost: f32, sheets: &dyn MwSheets) -> i32 {
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        barter_offer(&BarterTerms::or_base(v.barter_terms(m.player, m.provider)), rules::price_base(&self.content.gmst, cost), true)
    }
}

/// The button follows the switch; off ends what is open.
fn offer(settings: Res<SpellmakingSettings>, mut rpg: ResMut<Rpg>) {
    if rpg.offers_spellmaking != settings.enabled {
        rpg.offers_spellmaking = settings.enabled;
        rpg.making = None;
    }
}

fn end_in_a_fight(mut rpg: ResMut<Rpg>) {
    if rpg.making.is_some() && rpg.hunted() {
        rpg.making = None;
    }
}

/// The service opened (`services.rs`): an empty session.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn open(
    mut events: MessageReader<ServiceEventMessage>,
    mut rpg: ResMut<Rpg>,
    active: Option<Res<ActiveTalk>>,
    localizer: Option<Res<UiLocalizer>>,
    mut toasts: Option<ResMut<Toasts>>,
) {
    for ServiceEventMessage(event) in events.read() {
        let ServiceEventKind::ServiceOpened { kind, .. } = &event.kind else { continue };
        let theirs = active.as_ref().is_some_and(|a| a.talk.speaker == event.provider);
        if MwService::from_kind(kind) != Some(MwService::Spellmaking) || event.player != PlayerId::HOST || !theirs {
            continue;
        }
        if rpg.hunted() {
            if let Some(toasts) = toasts.as_mut() {
                toasts.push(say(localizer.as_deref().map(|l| &l.0), "spellmaking-refuse-combat", &[]));
            }
            continue;
        }
        let (player, provider) = (event.player, event.provider);
        rpg.make_a_spell(player, provider);
    }
}

/// Everything a draft is read against.
#[derive(SystemParam)]
pub struct Maker<'w, 's> {
    rpg: Res<'w, Rpg>,
    sheets: DialogueSheets<'w, 's>,
    texts: SpellTexts<'w>,
    plans: Plans<'w, 's>,
    magic: Option<Res<'w, MwEffectsRes>>,
    costs: Option<Res<'w, MwEffectGmstRes>>,
    index: Option<Res<'w, EffectIndex>>,
    books: Query<'w, 's, &'static Effects>,
    localizer: Option<Res<'w, UiLocalizer>>,
}

impl Maker<'_, '_> {
    fn fx(&self) -> Option<&MwEffects> {
        self.magic.as_ref().map(|m| &*m.0)
    }

    fn say(&self, key: &str, args: &[(&str, sf_ui::FluentValue<'static>)]) -> String {
        say(self.localizer.as_deref().map(|l| &l.0), key, args)
    }

    /// The game's own text `gmst`, else ours.
    fn word(&self, gmst: &str, key: &str) -> String {
        gmst_text(self.rpg.records(), gmst, &self.say(key, &[]))
    }

    /// The effects the player can use, by name.
    fn offered(&self, m: &Making) -> Vec<(usize, String)> {
        let Some(fx) = self.fx() else { return Vec::new() };
        let (db, l) = (self.rpg.records(), self.localizer.as_deref().map(|l| &l.0));
        let name = |i: usize| effect_label(i).map(|label| text(db, l, label, &[])).unwrap_or_default();
        let known = self.sheets.player_book(m.player).unwrap_or_default().iter().filter_map(|s| db.get::<Spell>(s));
        rules::known_effects(fx, known, name).into_iter().map(|i| (i, name(i))).collect()
    }

    fn source(&self, spell: &Spell) -> Option<SourceDef> {
        let (fx, costs) = (self.fx()?, self.costs.as_ref()?);
        Some(map_spell(fx, &costs.0, spell).0.source_def(fx))
    }

    /// An entry as the magic window says it: all of it, or the name alone.
    fn line(&self, entry: &Effect, whole: bool) -> String {
        let alone = Spell { effects: vec![entry.clone()], ..Spell::default() };
        let (Some(page), Some(def)) = (self.texts.page(), self.source(&alone)) else { return String::new() };
        def.effects.first().map(|e| if whole { page.effect(e, false, false) } else { page.effect_name(e) }).unwrap_or_default()
    }

    /// The first effect's name.
    fn suggested(&self, draft: &[Effect]) -> String {
        unmarked(draft.first().map(|e| self.line(e, false)).unwrap_or_default())
    }

    fn quote(&self, m: &Making) -> Option<Quote> {
        let cost = rules::spell_cost(self.fx()?, &self.costs.as_ref()?.0, &m.draft);
        let price = if m.draft.is_empty() { 0 } else { self.rpg.making_price(m, cost, &self.sheets) };
        let gold = self.rpg.state.pc.loadout.count(&id(GOLD));
        let spell = rules::spell_record(&m.name, &m.draft, cost);
        let def = self.source(&spell)?;
        let book = self.index.as_ref().and_then(|i| i.get(StatOwner::Player(HOST_KEY))).and_then(|e| self.books.get(e).ok());
        let (to_cast, percent) = shown(&def, book.and_then(|b| self.plans.plan(b, &def)));
        let refusal = rules::refusal(&m.draft, &m.name, cost, price, i32::try_from(gold).unwrap_or(i32::MAX)).map(Refusal::Rule);
        let refusal = refusal.or_else(|| idle_of(&self.texts, &def).map(Refusal::Idle));
        Some(Quote { spell, price, gold, cost: to_cast, percent, refusal })
    }

    fn refused(&self, refusal: Refusal) -> String {
        let (gmst, key) = match refusal {
            Refusal::Rule(rules::Refusal::NoEffects) => ("sNotifyMessage30", "spellmaking-missing-effect"),
            Refusal::Rule(rules::Refusal::NoName) => ("sNotifyMessage10", "spellmaking-missing-name"),
            Refusal::Rule(rules::Refusal::NoCost) => ("sEnchantmentMenu8", "spellmaking-no-cost"),
            Refusal::Rule(rules::Refusal::TooLittleGold) => ("sNotifyMessage18", "spellmaking-no-gold"),
            Refusal::Add(AddRefusal::Full) => ("sNotifyMessage28", "spellmaking-full"),
            Refusal::Add(AddRefusal::Twice) => ("sOnetypeEffectMessage", "spellmaking-twice"),
            Refusal::Add(AddRefusal::NotOffered) => return self.say("spellmaking-not-offered", &[]),
            Refusal::Idle(key) => return self.say(key, &[]),
            Refusal::Known => return self.say("spellmaking-known", &[]),
            Refusal::Impossible => return self.say("spellmaking-impossible", &[]),
        };
        self.word(gmst, key)
    }

    /// The skills or attributes `effect` can work on.
    fn question(&self, effect: usize) -> Option<ComposeQuestion> {
        let (info, stats) = (self.fx()?.info(effect)?, self.sheets.stats.as_deref()?);
        let (table, idx) = (&stats.table.table, &stats.table.idx);
        let skill = info.has(flag::TARGET_SKILL);
        let which = if skill { &idx.skills[..] } else { &idx.attributes[..] };
        let l = self.localizer.as_deref().map(|l| &l.0);
        let options = (0..).zip(which).map(|(key, i)| ComposeOption { key, name: stat_name(self.rpg.records(), l, table.def(*i)), marked: false, ..ComposeOption::default() });
        Some(ComposeQuestion {
            title: self.say(if skill { "spellmaking-which-skill" } else { "spellmaking-which-attribute" }, &[]),
            options: options.collect(),
            cancel_label: self.say("spellmaking-cancel", &[]),
        })
    }

    /// The values of `entry` that mean something.
    fn rows(&self, entry: &Effect) -> Vec<ComposeRow> {
        let Some(info) = usize::try_from(entry.magic_effect as i16).ok().and_then(|i| self.fx()?.info(i)) else { return Vec::new() };
        let asked = rules::asked(info, entry.range);
        let range = match entry.range {
            EffectRange::OnSelf => self.word("sRangeSelf", "spellmaking-range-self"),
            EffectRange::OnTouch => self.word("sRangeTouch", "spellmaking-range-touch"),
            EffectRange::OnTarget => self.word("sRangeTarget", "spellmaking-range-target"),
        };
        let live = rules::next_range(info, entry.range, 1) != entry.range;
        let mut rows = vec![ComposeRow { key: row::RANGE, label: self.word("sRange", "spellmaking-range"), text: range, value: ComposeValue::Choice { live } }];
        let mut number = |applies: bool, key: u64, label: String, text: String, value: u32, limits: &std::ops::RangeInclusive<u32>| {
            if applies {
                rows.push(ComposeRow { key, label, text, value: ComposeValue::Number { value, min: *limits.start(), max: *limits.end(), step: STEP } });
            }
        };
        let (low, high) = (entry.min_magnitude, entry.max_magnitude);
        number(asked.magnitude, row::LOWEST, self.say("spellmaking-lowest", &[]), low.to_string(), low, &rules::MAGNITUDE);
        number(asked.magnitude, row::HIGHEST, self.say("spellmaking-highest", &[]), high.to_string(), high, &(low..=*rules::MAGNITUDE.end()));
        let seconds = self.say("spellmaking-duration-value", &[("seconds", entry.duration.into())]);
        number(asked.duration, row::DURATION, self.word("sDuration", "spellmaking-duration"), seconds, entry.duration, &rules::DURATION);
        let feet = self.say("spellmaking-area-value", &[("feet", entry.area.into())]);
        number(asked.area, row::AREA, self.word("sArea", "spellmaking-area"), feet, entry.area, &rules::AREA);
        rows
    }

    fn known(&self, m: &Making, spell: &RecordId) -> bool {
        self.sheets.player_book(m.player).is_some_and(|b| b.contains(spell)) || self.rpg.paid_spells.iter().any(|p| p.player == m.player && p.spell == *spell)
    }
}

/// What a screen shows of the open session; `None`: none is, or the game runs without magic.
#[must_use]
pub fn model(maker: &Maker) -> Option<ComposeScreenModel> {
    let m = maker.rpg.making()?;
    let quote = maker.quote(m)?;
    let ours = |key: &str| maker.say(key, &[]);
    let uses = |effect: usize| m.draft.iter().any(|e| usize::try_from(e.magic_effect as i16) == Ok(effect));
    let total = |label: String, value: String| ComposeTotal { label, value };
    let mut totals = vec![
        total(maker.word("sEnchantmentMenu4", "spellmaking-cost"), quote.cost.round().to_string()),
        total(maker.word("sBarterDialog7", "spellmaking-price"), quote.price.to_string()),
    ];
    if let Some(percent) = quote.percent {
        totals.push(total(maker.word("sSpellmakingMenu1", "spellmaking-chance"), maker.say("spellmaking-chance-value", &[("chance", percent.into())])));
    }
    totals.push(total(maker.word("sGold", "spellmaking-gold"), quote.gold.to_string()));
    Some(ComposeScreenModel {
        heading: maker.word("sSpellmakingMenuTitle", "spellmaking-title"),
        options_title: maker.word("sMagicEffects", "spellmaking-effects"),
        options: maker.offered(m).into_iter().map(|(i, name)| ComposeOption { key: i as u64, name, marked: uses(i), ..ComposeOption::default() }).collect(),
        no_options: ours("spellmaking-no-effects"),
        question: m.asking.and_then(|effect| maker.question(effect)),
        entries_title: maker.word("sEffects", "spellmaking-spell"),
        entries: m.draft.iter().map(|e| maker.line(e, true)).collect(),
        no_entries: ours("spellmaking-empty"),
        open: m.open,
        rows: m.open.and_then(|at| m.draft.get(at)).map(|e| maker.rows(e)).unwrap_or_default(),
        remove_label: maker.word("sDelete", "spellmaking-remove"),
        done_label: ours("spellmaking-done"),
        totals,
        name_label: maker.word("sName", "spellmaking-name"),
        name: m.name.clone(),
        note: m.note.or(quote.refusal).map(|r| maker.refused(r)).unwrap_or_default(),
        make_label: maker.word("sBuy", "spellmaking-buy"),
        close_label: ours("spellmaking-close"),
        ready: quote.refusal.is_none(),
    })
}

/// What a screen's `intent` asks of `making`; `None`: nothing (no such row, no entry open).
#[must_use]
pub fn asks(making: &Making, fx: &MwEffects, intent: &ComposeIntent) -> Option<SpellmakingRequest> {
    use SpellmakingRequest as Ask;
    let entry = making.open;
    Some(match intent {
        ComposeIntent::Add(key) => Ask::Add(usize::try_from(*key).ok()?),
        ComposeIntent::Answer(key) => {
            let n = i8::try_from(*key).ok()?;
            Ask::Answer(if fx.info(making.asking?)?.has(flag::TARGET_SKILL) { EffectArg::Skill(n) } else { EffectArg::Attribute(n) })
        }
        ComposeIntent::Cancel => Ask::Dismiss,
        ComposeIntent::Open(at) => Ask::Open(*at),
        ComposeIntent::Done => Ask::Done,
        ComposeIntent::Remove(at) => Ask::Remove(*at),
        ComposeIntent::Step { row, by } => Ask::Step(entry?, *row, *by),
        ComposeIntent::Set { row, value } => Ask::Change(entry?, set(*row, *value)?),
        ComposeIntent::Name(name) => Ask::Name(name.clone()),
        ComposeIntent::Make => Ask::Buy,
        ComposeIntent::Close => Ask::Close,
    })
}

/// `row` of `entry` moved `by` steps from what it is now.
fn stepped(info: &MwEffectInfo, entry: &Effect, row: u64, by: i32) -> Option<Change> {
    let now = match row {
        row::RANGE => return Some(Change::Range(rules::next_range(info, entry.range, isize::try_from(by).ok()?))),
        row::LOWEST => entry.min_magnitude,
        row::HIGHEST => entry.max_magnitude,
        row::DURATION => entry.duration,
        row::AREA => entry.area,
        _ => return None,
    };
    set(row, now.saturating_add_signed(by.saturating_mul(STEP.cast_signed())))
}

fn set(row: u64, value: u32) -> Option<Change> {
    match row {
        row::LOWEST => Some(Change::Lowest(value)),
        row::HIGHEST => Some(Change::Highest(value)),
        row::DURATION => Some(Change::Duration(value)),
        row::AREA => Some(Change::Area(value)),
        _ => None,
    }
}

/// Host side of [`SpellmakingRequest`] (module docs). Requests without a session do nothing.
pub fn apply_requests(
    world: &mut World,
    reader: &mut SystemState<MessageReader<'static, 'static, SpellmakingRequest>>,
    makers: &mut SystemState<Maker<'static, 'static>>,
) {
    let requests: Vec<_> = reader.get_mut(world).map(|mut r| r.read().cloned().collect()).unwrap_or_default();
    for request in requests {
        let Some(mut m) = world.resource::<Rpg>().making.clone() else { continue };
        if request == SpellmakingRequest::Close {
            world.resource_mut::<Rpg>().making = None;
            continue;
        }
        let event = if request == SpellmakingRequest::Buy {
            Some(buy(world, makers, &m).map_or_else(SpellmakingEvent::Refused, |(spell, price)| SpellmakingEvent::Made { spell, price }))
        } else {
            let Ok(maker) = makers.get(world) else { continue };
            edit(&maker, &mut m, request).err().map(|r| SpellmakingEvent::Refused(Refusal::Add(r)))
        };
        m.note = match &event {
            Some(SpellmakingEvent::Refused(refusal)) => Some(*refusal),
            _ => None,
        };
        let done = matches!(event, Some(SpellmakingEvent::Made { .. }));
        world.resource_mut::<Rpg>().making = (!done).then_some(m);
        if let Some(event) = event {
            world.write_message(event);
        }
    }
}

/// A request that changes the draft or the name.
fn edit(maker: &Maker, m: &mut Making, request: SpellmakingRequest) -> Result<(), AddRefusal> {
    let Some(fx) = maker.fx() else { return Ok(()) };
    let info = |e: &Effect| usize::try_from(e.magic_effect as i16).ok().and_then(|i| fx.info(i));
    // Another draft: another suggested name. An emptied name stays empty until then, so it can be typed anew.
    let mut renames = false;
    match request {
        SpellmakingRequest::Add(effect) => {
            m.asking = None;
            // What the player does not know is not offered, whatever a client asks for.
            let info = fx.info(effect).filter(|_| maker.offered(m).iter().any(|(i, _)| *i == effect)).ok_or(AddRefusal::NotOffered)?;
            if m.draft.len() < rules::MAX_EFFECTS && (info.has(flag::TARGET_SKILL) || info.has(flag::TARGET_ATTRIBUTE)) {
                m.asking = Some(effect);
            } else {
                m.open = Some(rules::add_effect(fx, &mut m.draft, EffectUse { effect, arg: EffectArg::None })?);
                renames = true;
            }
        }
        SpellmakingRequest::Answer(arg) => {
            if let Some(effect) = m.asking.take() {
                m.open = Some(rules::add_effect(fx, &mut m.draft, EffectUse { effect, arg })?);
                renames = true;
            }
        }
        SpellmakingRequest::Dismiss => m.asking = None,
        SpellmakingRequest::Open(at) => m.open = (at < m.draft.len()).then_some(at),
        SpellmakingRequest::Done => m.open = None,
        SpellmakingRequest::Remove(at) if at < m.draft.len() => {
            m.draft.remove(at);
            m.open = None;
            renames = true;
        }
        SpellmakingRequest::Change(at, change) => {
            if let Some((info, e)) = m.draft.get_mut(at).and_then(|e| Some((info(e)?, e))) {
                rules::change(info, e, change);
            }
        }
        SpellmakingRequest::Step(at, row, by) => {
            if let Some((info, e)) = m.draft.get_mut(at).and_then(|e| Some((info(e)?, e)))
                && let Some(change) = stepped(info, e, row, by)
            {
                rules::change(info, e, change);
            }
        }
        SpellmakingRequest::Name(name) => (m.typed, m.name) = (!name.trim().is_empty(), name),
        SpellmakingRequest::Remove(_) | SpellmakingRequest::Buy | SpellmakingRequest::Close => {}
    }
    if renames && !m.typed {
        m.name = maker.suggested(&m.draft);
    }
    Ok(())
}

/// The spell and what it cost (module docs, "Buying").
fn buy(world: &mut World, makers: &mut SystemState<Maker<'static, 'static>>, m: &Making) -> Result<(RecordId, i32), Refusal> {
    let maker = makers.get(world).map_err(|_| Refusal::Impossible)?;
    let Quote { spell, price, refusal, .. } = maker.quote(m).ok_or(Refusal::Impossible)?;
    if let Some(refusal) = refusal {
        return Err(refusal);
    }
    let made = crate::created::get_or_create(world, crate::created::SPELL, "spell", &spell).map_err(|e| {
        warn!("spellmaking: {e}");
        Refusal::Impossible
    })?;
    if makers.get(world).is_ok_and(|maker| maker.known(m, &made)) {
        return Err(Refusal::Known);
    }
    let tick = world.get_resource::<StatTick>().map_or(0, |t| u64::from(t.0));
    let paid = world.get_resource::<ActiveTalk>().and_then(|a| world.resource::<Rpg>().service_ctx(&a.talk, tick)).filter(|c| c.provider == m.provider);
    let mut rpg = world.resource_mut::<Rpg>();
    if !paid.is_some_and(|ctx| rpg.pay(&ctx, i64::from(price))) {
        return Err(Refusal::Impossible);
    }
    rpg.paid_spells.push(PaidSpell { player: m.player, spell: made.clone(), sent: None });
    if let Some(cue) = rpg.records().get::<Brewing>(&id(SPELL_SOUND)).and_then(|b| b.made.clone()) {
        world.write_message(PlaySound { cue, at: SoundAt::Listener });
    }
    info!("spellmaking: {made} for {price}");
    Ok((made, price))
}
