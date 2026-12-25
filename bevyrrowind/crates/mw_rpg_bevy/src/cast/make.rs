//! Putting a spell together from words, the game's host (superfargoth magic.md "Making a spell"): `sf_ui_screens::compose_screen`
//! over a [`SpellDraft`]. The grammar judges and prices, the save keeps the sentence (`crate::created`).
//!
//! - **Words**: every one of the content that is not hidden from players. Which of them a player has found is stored nowhere yet.
//!   They stand by kind; one that does not fit now is quiet and says why.
//! - **The spell**: a line per word with what it added to the cost. Open, a word can only go out, with what means nothing without it.
//! - **What it comes to**: the cost as the magic window will say it, the way of casting, a line per effect.
//! - **Making**: the record, then the player learns it and has it ready. The same words under the same name are the same record; who
//!   knows it is told so. It costs nothing, and one can be made anywhere outside a fight (the owner, 2026-12-25): from the magic
//!   window's first row, or a test scene's panel ([`open`]).
//! - **The name** follows the words until the player types one.
//! - Nothing runs while nobody makes a spell ([`at_work`]).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemState};
use bevy_log::{info, warn};
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::{Casting, EffectOp, Grammar, Learn, SPELL_RECORD, SentenceError, SourceDef, SpellData, SpellDraft, Word, WordData};
use sf_effects_bevy::{EffectCommand, EffectIndex, EffectTableRes, Effects, WordLimits, WordsEnabled};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_ui::FluentValue;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ComposeIntent, ComposeOption, ComposeScreen, ComposeScreenEvent, ComposeScreenModel, ComposeTotal, ScreenSystems};

use super::readied::{Learning, Plans, Readied};
use crate::effects::ContentSources;
use crate::fight_gate::FightGate;
use crate::magic_window::{SpellTexts, idle_of, number, say, shown, unmarked};

/// The screen's id.
pub const SPELL_WORDS: &str = "spell_words";

/// Why no spell is made now: a text's key.
pub(crate) const FIGHTING: &str = "spellmaking-refuse-combat"; // tunables: const (a text's key)

/// The spell being put together.
#[derive(Clone, Debug, Default)]
struct Making {
    draft: SpellDraft,
    /// The word whose buttons are shown.
    open: Option<usize>,
    name: String,
    /// The player typed the name: it no longer follows the words.
    typed: bool,
    /// Why the last request came to nothing.
    note: Option<Refusal>,
}

/// The open session, if there is one.
#[derive(Resource, Debug, Default)]
struct SpellDesk(Option<Making>);

/// Why there is no spell yet.
#[derive(Clone, Debug, PartialEq)]
enum Refusal {
    Words(SentenceError),
    NoName,
    /// Nothing would come of casting it: a text's key.
    Idle(&'static str),
    Known,
    /// Somebody fights the player.
    Fighting,
    /// Its record cannot be stored; the log says why.
    Impossible,
}

pub(super) fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.init_resource::<SpellDesk>().add_message::<ComposeScreenEvent>().add_message::<EffectCommand>().add_systems(
        Update,
        (act, follow, refresh).chain().after(ScreenSystems::Input).before(ScreenSystems::Sync).run_if(at_work),
    );
}

/// The screen's stack is there, and the session or its screen: either can end first.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn at_work(desk: Res<SpellDesk>, stack: Option<Res<ScreenStackRes>>, registry: Option<Res<UiRegistryRes>>) -> bool {
    registry.is_some() && stack.is_some_and(|s| desk.0.is_some() || s.0.is_open(SPELL_WORDS))
}

/// Begins a spell, or tells the player why not.
///
/// # Errors
/// Spells of words are switched off, or somebody fights the player.
pub fn open(world: &mut World) -> Result<(), String> {
    let refused = |world: &World, key| Err(say(world.get_resource::<UiLocalizer>().map(|l| &l.0), key, &[]));
    if !world.get_resource::<WordsEnabled>().is_some_and(|w| w.0) || !world.contains_resource::<SpellDesk>() {
        return refused(world, "magic-words-off");
    }
    if SystemState::<FightGate>::new(world).get(world).is_ok_and(|f| f.fighting()) {
        return refused(world, FIGHTING);
    }
    world.resource_mut::<SpellDesk>().0.get_or_insert_default();
    Ok(())
}

/// Everything a draft is read against.
#[derive(SystemParam)]
struct Tools<'w, 's> {
    content: Option<Res<'w, ContentSources>>,
    effects: Option<Res<'w, EffectTableRes>>,
    limits: Option<Res<'w, WordLimits>>,
    texts: SpellTexts<'w>,
    plans: Plans<'w, 's>,
    index: Option<Res<'w, EffectIndex>>,
    books: Query<'w, 's, &'static Effects>,
    localizer: Option<Res<'w, UiLocalizer>>,
    fight: FightGate<'w, 's>,
}

/// The order of the kinds in the list, and each one's heading.
fn group(word: &Word) -> (u8, &'static str) {
    match word {
        Word::Travels { .. } => (0, "spellwords-group-travels"),
        Word::Casts { .. } => (1, "spellwords-group-casts"),
        Word::Does { .. } => (2, "spellwords-group-does"),
        Word::Changes { .. } => (3, "spellwords-group-changes"),
        Word::Then { .. } => (4, "spellwords-group-then"),
    }
}

impl Tools<'_, '_> {
    fn say(&self, key: &str, args: &[(&str, FluentValue<'static>)]) -> String {
        say(self.localizer.as_deref().map(|l| &l.0), key, args)
    }

    fn grammar(&self) -> Option<Grammar<'_>> {
        Some(Grammar { words: self.content.as_ref()?.words()?, effects: &self.effects.as_ref()?.0, limits: &self.limits.as_ref()?.0 })
    }

    fn book(&self) -> Option<&Effects> {
        self.books.get(self.index.as_ref()?.get(StatOwner::Player(HOST_KEY))?).ok()
    }

    /// What the player calls a word.
    fn word(&self, id: &RecordId, word: &WordData) -> String {
        let has = self.localizer.as_ref().is_some_and(|l| l.0.has(&word.title));
        if has { self.say(&word.title, &[]) } else { id.to_string() }
    }

    fn word_of(&self, g: Grammar, id: &RecordId) -> String {
        g.words.get(id).map_or_else(|| id.to_string(), |w| self.word(id, w))
    }

    /// The words the player can use, with the screen's number for each: its place among the content's. By kind, then by name.
    fn offered<'g>(&self, g: Grammar<'g>) -> Vec<(u64, &'g RecordId, &'g WordData, String)> {
        let mut words: Vec<_> = (0..).zip(g.words.iter()).filter(|(_, (_, w))| w.learn != Learn::Hidden).map(|(key, (id, w))| (key, id, w, self.word(id, w))).collect();
        words.sort_by(|a, b| (group(&a.2.word).0, &a.3).cmp(&(group(&b.2.word).0, &b.3)));
        words
    }

    /// The first thing it does and how it gets there; empty while one is missing.
    fn suggested(&self, draft: &SpellDraft, g: Grammar) -> String {
        let first = |kind: fn(&Word) -> bool| draft.words().iter().find(|id| g.words.get(id).is_some_and(|w| kind(&w.word))).map(|id| self.word_of(g, id));
        let parts = first(|w| matches!(w, Word::Does { .. })).zip(first(|w| matches!(w, Word::Travels { .. })));
        parts.map(|(does, travels)| unmarked(self.say("spellwords-name-suggested", &[("does", does.into()), ("travels", travels.into())]))).unwrap_or_default()
    }

    /// The spell's sources, or why it is none yet.
    fn sources(&self, m: &Making, g: Grammar) -> Result<Vec<SourceDef>, Refusal> {
        let sources = m.draft.sources(&RecordId::new("draft"), g).map_err(Refusal::Words)?;
        if let Some(key) = sources.first().and_then(|s| idle_of(&self.texts, s)) {
            return Err(Refusal::Idle(key));
        }
        match () {
            () if m.name.trim().is_empty() => Err(Refusal::NoName),
            () if self.fight.fighting() => Err(Refusal::Fighting),
            () => Ok(sources),
        }
    }

    fn refused(&self, refusal: &Refusal, g: Grammar) -> String {
        match refusal {
            Refusal::Words(e) => self.wrong(e, g),
            Refusal::NoName => self.say("spellwords-missing-name", &[]),
            Refusal::Idle(key) => self.say(key, &[]),
            Refusal::Known => self.say("spellwords-known", &[]),
            Refusal::Fighting => self.say(FIGHTING, &[]),
            Refusal::Impossible => self.say("spellwords-impossible", &[]),
        }
    }

    /// What is wrong with a sentence, for a player.
    fn wrong(&self, e: &SentenceError, g: Grammar) -> String {
        use SentenceError as E;
        let count = |n: usize| FluentValue::from(n);
        match e {
            E::Empty | E::NotFirst(_) => self.say("spellwords-need-travels", &[]),
            E::DoesNothing(_) => self.say("spellwords-need-does", &[]),
            E::ReleasesNothing(_) => self.say("spellwords-need-released", &[]),
            E::TooLong { max, .. } => self.say("spellwords-too-long", &[("max", count(*max))]),
            E::TooOften { max, .. } => self.say("spellwords-too-often", &[("max", count(usize::from(*max)))]),
            E::TooDeep { .. } => self.say("spellwords-too-deep", &[]),
            E::TravelsLate(_) => self.say("spellwords-travels-late", &[]),
            E::CastsLate(_) | E::CastsTwice(_) => self.say("spellwords-casts-late", &[]),
            E::Unfit { on, .. } => self.say("spellwords-unfit", &[("word", self.word_of(g, &RecordId::new(on)).into())]),
            E::NoWait(_) => self.say("spellwords-no-wait", &[]),
            E::Endless(_) => self.say("spellwords-endless", &[]),
            E::Unknown(_) | E::When { .. } | E::NoEffect { .. } => self.say("spellwords-broken", &[]),
        }
    }

    /// Why `word` does not go in now; empty: it does.
    fn unfit(&self, m: &Making, id: &RecordId, word: &WordData, g: Grammar) -> String {
        match m.draft.offer(id, g) {
            Ok(()) => String::new(),
            Err(SentenceError::DoesNothing(_)) if matches!(word.word, Word::Changes { .. }) => self.say("spellwords-need-does-first", &[]),
            Err(e) => self.wrong(&e, g),
        }
    }

    /// What the spell comes to: cost, way of casting, a line per effect of it and of what it releases.
    fn totals(&self, sources: &[SourceDef]) -> Vec<ComposeTotal> {
        let Some(main) = sources.first() else { return Vec::new() };
        let (cost, _) = shown(main, self.book().and_then(|b| self.plans.plan(b, main)));
        let seconds = |key, s: f32| self.say(key, &[("seconds", number(s))]);
        let casting = match main.casting.unwrap_or_default() {
            Casting::Instant => self.say("spellwords-cast-instant", &[]),
            Casting::WindUp { seconds: s, .. } => seconds("spellwords-cast-wind-up", s),
            Casting::Held { longest_s, .. } => seconds("spellwords-cast-held", longest_s),
        };
        let line = |key, value| ComposeTotal { label: self.say(key, &[]), value };
        let page = self.texts.page();
        let effects = sources.iter().flat_map(|s| &s.effects).filter_map(|e| Some(ComposeTotal { label: page.as_ref()?.effect(e, false, false), value: String::new() }));
        [line("spellwords-cost", cost.round().to_string()), line("spellwords-cast", casting)].into_iter().chain(effects).collect()
    }

    /// A line per word: its name, and what it added to the cost.
    fn entries(&self, m: &Making, g: Grammar) -> Vec<String> {
        let line = |(id, price): (&RecordId, f32)| {
            let (name, tenths) = (self.word_of(g, id), (price * 10.0).round() / 10.0);
            if tenths == 0.0 { name } else { self.say("spellwords-entry", &[("word", name.into()), ("cost", format!("{tenths:+}").into())]) }
        };
        m.draft.words().iter().zip(m.draft.prices(g)).map(line).collect()
    }

    /// The button that takes the open word out says how many go with it.
    fn remove_label(&self, m: &Making, g: Grammar) -> String {
        let Some(at) = m.open else { return String::new() };
        let mut less = m.draft.clone();
        less.remove(at, g.words);
        match (m.draft.words().len() - less.words().len()).saturating_sub(1) {
            0 => self.say("spellwords-remove", &[]),
            more => self.say("spellwords-remove-more", &[("more", FluentValue::from(more))]),
        }
    }
}

/// What the screen shows of `m`; `None`: the game runs without magic.
fn model(tools: &Tools, m: &Making) -> Option<ComposeScreenModel> {
    let g = tools.grammar()?;
    let ours = |key: &str| tools.say(key, &[]);
    let option = |(key, id, word, name): (u64, &RecordId, &WordData, String)| ComposeOption {
        key,
        name,
        marked: m.draft.words().contains(id),
        group: ours(group(&word.word).1),
        refused: tools.unfit(m, id, word, g),
    };
    let refusal = tools.sources(m, g).err();
    let whole = m.draft.sources(&RecordId::new("draft"), g).unwrap_or_default();
    Some(ComposeScreenModel {
        heading: ours("spellwords-title"),
        options_title: ours("spellwords-words"),
        options: tools.offered(g).into_iter().map(option).collect(),
        no_options: ours("spellwords-no-words"),
        entries_title: ours("spellwords-spell"),
        entries: tools.entries(m, g),
        no_entries: ours("spellwords-empty"),
        open: m.open,
        remove_label: tools.remove_label(m, g),
        done_label: ours("spellwords-done"),
        totals: tools.totals(&whole),
        name_label: ours("spellwords-name"),
        name: m.name.clone(),
        note: m.note.as_ref().or(refusal.as_ref()).map(|r| tools.refused(r, g)).unwrap_or_default(),
        make_label: ours("spellwords-make"),
        close_label: ours("spellwords-close"),
        ready: refusal.is_none(),
        ..ComposeScreenModel::default()
    })
}

/// What the player did on the screen.
fn act(
    world: &mut World,
    events: &mut SystemState<(MessageReader<'static, 'static, ComposeScreenEvent>, Query<'static, 'static, &'static UiScreenRoot>)>,
    tools: &mut SystemState<Tools<'static, 'static>>,
) {
    let Ok((mut events, screens)) = events.get_mut(world) else { return };
    let ours = |e: &&ComposeScreenEvent| screens.get(e.screen).is_ok_and(|root| root.0.as_str() == SPELL_WORDS);
    let intents: Vec<_> = events.read().filter(ours).map(|e| e.intent.clone()).collect();
    for intent in intents {
        let Some(mut m) = world.resource_mut::<SpellDesk>().0.take() else { return };
        match intent {
            ComposeIntent::Close => return,
            ComposeIntent::Make => match make(world, tools, &m) {
                Ok(()) => return,
                Err(refusal) => m.note = Some(refusal),
            },
            intent => {
                if let Ok(tools) = tools.get(world) {
                    edit(&tools, &mut m, intent);
                }
            }
        }
        world.resource_mut::<SpellDesk>().0 = Some(m);
    }
}

/// An intent that changes the words or the name.
fn edit(tools: &Tools, m: &mut Making, intent: ComposeIntent) {
    let Some(g) = tools.grammar() else { return };
    m.note = None;
    let before = m.draft.clone();
    match intent {
        ComposeIntent::Add(key) => {
            let Some((_, id, ..)) = tools.offered(g).into_iter().find(|(k, ..)| *k == key) else { return };
            m.note = m.draft.add(id, g).err().map(Refusal::Words);
            m.open = None;
        }
        ComposeIntent::Remove(at) => {
            m.draft.remove(at, g.words);
            m.open = None;
        }
        ComposeIntent::Open(at) => m.open = (at < m.draft.words().len()).then_some(at),
        ComposeIntent::Done => m.open = None,
        ComposeIntent::Name(name) => (m.typed, m.name) = (!name.trim().is_empty(), name),
        // No word has values or asks anything.
        _ => {}
    }
    // Other words: another suggestion. An emptied name stays empty until then, so it can be typed anew.
    if !m.typed && m.draft != before {
        m.name = tools.suggested(&m.draft, g);
    }
}

/// The record, then the player's book: learned and ready.
fn make(world: &mut World, tools: &mut SystemState<Tools<'static, 'static>>, m: &Making) -> Result<(), Refusal> {
    let spell: SpellData = {
        let tools = tools.get(world).map_err(|_| Refusal::Impossible)?;
        tools.sources(m, tools.grammar().ok_or(Refusal::Impossible)?)?;
        m.draft.spell(m.name.trim())
    };
    let made = crate::created::get_or_create(world, SPELL_RECORD, "spell", &spell).map_err(|e| {
        warn!("a spell from words: {e}");
        Refusal::Impossible
    })?;
    let tools = tools.get(world).map_err(|_| Refusal::Impossible)?;
    let known = tools.book().ok_or(Refusal::Impossible)?.book.knows(&made);
    let said = tools.say("spellwords-made", &[("name", spell.title.clone().into())]);
    // The book has it on the next fixed tick, which a paused world does not reach.
    let learn = EffectOp::Learn { source: made.clone() };
    if known || EffectCommand::waiting(world).iter().any(|c| c.target == StatOwner::Player(HOST_KEY) && c.ops.contains(&learn)) {
        return Err(Refusal::Known);
    }
    let ops = vec![learn, EffectOp::Select { source: Some(made.clone()) }];
    if let Some(mut readied) = world.get_resource_mut::<Readied>() {
        readied.switched_to(made.clone());
    }
    // Now, not with the next frame's look at the commands: who keeps the readied spell drops one that nobody is taught.
    if let Some(mut learning) = world.get_resource_mut::<Learning>() {
        learning.0.push(made.clone());
    }
    world.write_message(EffectCommand::new(StatOwner::Player(HOST_KEY), ops));
    if let Some(mut toasts) = world.get_resource_mut::<Toasts>() {
        toasts.push(said);
    }
    info!("a spell from words: {made}: {:?}", spell.words);
    Ok(())
}

/// The screen and the session open and end together: a closed screen drops the draft. `shown`: this session's screen was opened.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(mut commands: Commands, mut desk: ResMut<SpellDesk>, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>, mut shown: Local<bool>) {
    match (desk.0.is_some(), stack.0.is_open(SPELL_WORDS)) {
        (true, false) if !*shown => match stack.0.push(&registry.0, SPELL_WORDS) {
            Ok(_) => _ = commands.spawn((UiScreenRoot(SPELL_WORDS.into()), ComposeScreen::default())),
            Err(e) => {
                warn!("the window for a spell from words: {e:?}");
                desk.0 = None;
            }
        },
        (true, false) => desk.0 = None,
        (false, true) => _ = stack.0.close(SPELL_WORDS),
        _ => {}
    }
    *shown = desk.0.is_some();
}

/// The open screen follows the draft and the sheet.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(tools: Tools, desk: Res<SpellDesk>, mut screens: Query<(&UiScreenRoot, &mut ComposeScreen)>) {
    let Some(m) = &desk.0 else { return };
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == SPELL_WORDS) {
        if let Some(model) = model(&tools, m)
            && screen.model != model
        {
            screen.model = model;
        }
    }
}

#[cfg(test)]
#[path = "make_tests.rs"]
mod tests;
