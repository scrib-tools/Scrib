//! Talking: what people say is the engine's dialogue rules (`sf.dialogue.rule` in `records/people.ron`), run by its session and
//! shown in its window. The sample answers what a line may depend on ([`Says`]) and carries out what it does ([`Host::settle`]).
//! What was said, which facts are set and how far each job is (`jobs.rs`) is [`Story`], plain data keyed by stable ids once saved ([`StorySave`]).

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action_bevy::TICK_HZ;
use sf_ai::memory::FactKinds;
use sf_combat_bevy::Combatant;
use sf_death_bevy::DeathSystems;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, InteractionTick, UseApproved};
use sf_records::{RecordDb, RecordId};
use sf_rpg::barks::{BarkBudget, BarkHost, BarkLine, BarkQueue};
use sf_rpg::exchange::{ExchangeLine, ExchangeRunner};
use sf_rpg::loot::{LootAsk, LootTables};
use sf_rpg::options::{OptionEnv, line_set};
use sf_rpg::recall::{self, FactRef, KnowsKey, RecallEnv, RecallIssue, RecallParams};
use sf_rpg::rules::{
    Concept, DialogueEffect, DialogueMemory, DialogueMemorySave, DialogueTick, FactKey, FactSpec, FactValue, Facts, LineRef, MemoryParams, NoResolver, Query as RuleQuery,
    QueryCtx, QuestField, Req, Rule, RuleDb, RuleDbBuilder, RuleDef, RuleIdx, Selection, Test, event, quest_fact, sym,
};
use sf_rpg::talk::{TalkCause, TalkClosed};
use sf_rpg::tracked::PlayerQuests;
use sf_rpg::{
    ActorKey, Attrs, ConversationCtx, DialogueDb, DialogueOutput, DialogueRules, DialogueSession, Holder, PlayerId, PlayerKey, RpgCommand, TopicEntry,
    TopicKind, WorldRpg,
};
use sf_rpg_ui::{DialogueRequest, DialogueView, OptionLabels, option_rows};
use sf_tunables_bevy::{TunableSystems, TunablesAppExt};
use sf_ui::{FluentArgs, Localizer};
use sf_ui_bevy::{UiCommands, UiLocalizer};
use sf_ui_screens::ScreenSystems;
use sf_ui_screens::talk_host::{self, DIALOGUE_SCREEN, MemorySettings, OpenTalk, OptionSettings, TalkEnd, TalkWindow};

use crate::Player;
use crate::chat::Room;
use crate::death::alive;
use crate::fight::{Creature, Placed};
use crate::items::{Belongings, Items};
use crate::jobs::{self, Jobs};
use crate::people::{People, Standing};
use crate::word::Word;

/// The verb that starts a conversation; its key and words are records.
const TALK: &str = "talk"; // content: code (the verb this module runs)
/// The open conversation, with its window.
pub(crate) type Talk = OpenTalk<DialogueSession>;

#[allow(clippy::cast_precision_loss)] // a tick rate
pub(crate) const HZ: f32 = TICK_HZ as f32;

/// Everything people can say. A shown line's `response` is the id of the rule that said it.
#[derive(Resource)]
pub struct Lines {
    rules: RuleDb,
    db: DialogueDb,
    /// Each line's rule, its words and their key.
    by_id: BTreeMap<RecordId, (RuleIdx, String, String)>,
}

/// What the lines may name.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub items: &'a Items,
    pub people: &'a People,
    pub creatures: &'a BTreeMap<RecordId, Creature>,
    pub jobs: &'a Jobs,
    /// What people may know of the player.
    pub deeds: &'a FactKinds,
}

impl Lines {
    /// # Errors
    /// A rule does not read, or asks for something the sample does not do; the message names it.
    pub fn read(records: &RecordDb, known: &Known, strings: &Localizer) -> Result<Self, String> {
        let (mut builder, mut db, mut words) = (RuleDbBuilder::new(), DialogueDb::new(), BTreeMap::new());
        for (id, def) in records.iter::<RuleDef>() {
            let mut def = def.clone();
            def.id = id.clone();
            if let Some(line) = &mut def.line {
                let key = std::mem::replace(&mut line.response, id.clone());
                words.insert(id.clone(), (strings.text(key.as_str()).unwrap_or_else(|| key.to_string()), key.to_string()));
            }
            if let Concept::Topic(topic) = &def.concept {
                let name = strings.text(&format!("topic-{topic}")).unwrap_or_else(|| topic.to_string());
                db.insert_topic(topic.clone(), TopicEntry { kind: TopicKind::Conversation, name, responses: Vec::new() });
            }
            builder.insert_def(&def, &NoResolver, HZ).map_err(|e| format!("{id}: {e}"))?;
        }
        let rules = builder.build();
        let deeds: Vec<_> = known.deeds.iter().map(|(id, k)| (id.clone(), k.shareable)).collect();
        // A kind nobody speaks of is no fault.
        let unknown = |i: &RecallIssue| matches!(i, RecallIssue::UnknownKind { .. });
        if let Some(issue) = recall::validate(&deeds, &rules, &BTreeSet::new()).into_iter().find(unknown) {
            return Err(format!("{issue:?}"));
        }
        let set: Vec<FactKey> = (0u32..).map(RuleIdx).take(rules.len()).flat_map(|idx| rules.rule(idx).writes.iter().map(|w| w.key)).collect();
        let mut by_id = BTreeMap::new();
        for idx in (0u32..).map(RuleIdx).take(rules.len()) {
            let rule = rules.rule(idx);
            if let Some(why) = refuse(rule, &rules, known, &set) {
                return Err(format!("{}: {why}", rule.id));
            }
            let (words, key) = words.remove(&rule.id).unwrap_or_default();
            by_id.insert(rule.id.clone(), (idx, words, key));
        }
        Ok(Self { rules, db, by_id })
    }

    /// Whether some rule has the named `concept`.
    pub(crate) fn answers(&self, concept: &RecordId) -> bool {
        (0u32..).map(RuleIdx).take(self.rules.len()).any(|idx| matches!(&self.rules.rule(idx).concept, Concept::Named(n) if n == concept))
    }

    /// How long a line is to read.
    pub(crate) fn chars(&self, line: &LineRef) -> u32 {
        self.by_id.get(&line.response).map_or(0, |(_, words, _)| u32::try_from(words.chars().count()).unwrap_or(u32::MAX))
    }
}

/// Whether the sample answers `spec` whoever asks: how far a job is, how many of a creature lie dead, what the player has.
pub(crate) fn state_fact(spec: &FactSpec, known: &Known) -> bool {
    match spec {
        FactSpec::Quest(q) => known.jobs.has(&q.quest) && !matches!(q.field, QuestField::Other(_)),
        FactSpec::World(p) => p.head == sym::DEAD && p.tail.is_none() && p.arg.as_ref().is_some_and(|c| known.creatures.contains_key(c)),
        FactSpec::Player(p) => p.head == sym::ITEM && p.tail.is_none() && p.arg.as_ref().is_some_and(|i| known.items.0.contains_key(i)),
        _ => false,
    }
}

/// Why the sample cannot run `rule`: better said at the start than ignored in play.
/// `set`: every fact some rule writes.
fn refuse(rule: &Rule, rules: &RuleDb, known: &Known, set: &[FactKey]) -> Option<String> {
    let items = &known.items.0;
    let answered = |key: FactKey| match rules.table().spec(key) {
        Some(FactSpec::Event(_)) => true,
        Some(FactSpec::Memory { .. }) => set.contains(&key),
        Some(FactSpec::Speaker(p)) if p.head == sym::KNOWS => KnowsKey::parse(p, rules.table()).is_some_and(|k| known.deeds.get(&k.kind).is_some()),
        Some(FactSpec::Speaker(p)) => p.head == sym::ID && p.arg.is_none(),
        spec => spec.is_some_and(|s| state_fact(s, known)),
    };
    let keys = rule.criteria.iter().chain(&rule.requires).flat_map(|c| [Some(c.key), if let Test::CmpFact(_, other) = c.test { Some(other) } else { None }]);
    if let Some(key) = keys.flatten().find(|k| !answered(*k)) {
        return Some(format!("nothing answers `{}`", rules.table().text(key)));
    }
    let nobody = |id: &RecordId| !known.people.0.contains_key(id) && !known.creatures.contains_key(id);
    if let Some(who) = rule.criteria.iter().find_map(|c| if let Test::Is(id) | Test::IsNot(id) = &c.test { Some(id) } else { None }).filter(|id| nobody(id)) {
        return Some(format!("nobody is `{who}`"));
    }
    if rule.check.is_some() {
        return Some("the sample rolls no checks".to_owned());
    }
    if !rule.effects.is_empty() && matches!(&rule.concept, Concept::Named(n) if n.as_str().starts_with("option.")) {
        return Some("a choice's effects go on its answer".to_owned());
    }
    if let Some(why) = jobs::refuse(rule, rules.table()) {
        return Some(why);
    }
    let done = |e: &DialogueEffect| match e {
        DialogueEffect::Item { item, .. } => items.contains_key(item),
        DialogueEffect::Stage { quest, stage, finish } => known.jobs.has(quest) && (*finish || known.jobs.step(quest, *stage).is_some()),
        _ => false,
    };
    let effect = rule.effects.iter().find(|e| !done(e))?;
    Some(format!("no such effect, item, job or step of a job: {effect:?}"))
}

/// What was said, the facts the lines set, and the jobs.
#[derive(Resource)]
pub struct Story {
    /// The lines heard under each topic, how far each job is, and what was written about it.
    pub world: WorldRpg,
    pub memory: DialogueMemory,
    /// The job the player is told about.
    pub followed: PlayerQuests,
}

/// [`Story`] as a save holds it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StorySave {
    pub world: WorldRpg,
    pub memory: DialogueMemorySave,
    pub followed: PlayerQuests,
}

impl Default for Story {
    fn default() -> Self {
        Self::load(StorySave::default(), DialogueTick(0))
    }
}

impl Story {
    #[must_use]
    pub fn save(&self, now: DialogueTick) -> StorySave {
        StorySave { world: self.world.clone(), memory: self.memory.to_save(now), followed: self.followed.clone() }
    }

    #[must_use]
    pub fn load(save: StorySave, now: DialogueTick) -> Self {
        Self::load_with(save, now, MemorySettings::default().params(HZ))
    }

    /// [`Self::load`], remembering no more and no longer than `params` say.
    pub(crate) fn load_with(save: StorySave, now: DialogueTick, params: MemoryParams) -> Self {
        let mut memory = DialogueMemory::restore(&save.memory, now, params);
        memory.bind_player(PlayerId::HOST, PlayerKey(1));
        Self { world: save.world, memory, followed: save.followed }
    }
}

/// The game as the lines see it.
struct Says<'a> {
    lines: &'a Lines,
    has: &'a Belongings,
    story: &'a Story,
    /// How many of each creature lie dead.
    dead: BTreeMap<&'a RecordId, i64>,
    now: DialogueTick,
    options: OptionSettings,
    word: &'a Word<'a, 'a>,
    /// What the speaker brings up instead of a greeting: the line, and its words.
    brought_up: Option<(LineRef, String)>,
}

impl Says<'_> {
    fn pick(&self, ctx: &ConversationCtx, concept: Concept) -> Option<LineRef> {
        match self.lines.rules.select(&RuleQuery::new(concept, QueryCtx::from(ctx), self.now), self, &self.story.memory) {
            Selection::Picked(picks) => picks.into_iter().next()?.response.line,
            Selection::None { .. } => None,
        }
    }

    fn env(&self) -> OptionEnv<'_> {
        self.options.limit(OptionEnv::new(&self.lines.rules, self, &self.story.memory, self.now))
    }
}

impl Facts for Says<'_> {
    fn get(&self, ctx: &QueryCtx, _: FactKey, spec: &FactSpec) -> FactValue {
        match spec {
            FactSpec::Speaker(p) if p.head == sym::ID => ctx.speaker_base.clone().map_or(FactValue::Missing, FactValue::Id),
            FactSpec::Player(p) if p.head == sym::ITEM => {
                let count = p.arg.as_ref().map_or(0, |i| self.has.0.loadout.inventory().count(i));
                FactValue::Int(i64::try_from(count).unwrap_or(i64::MAX))
            }
            FactSpec::World(p) if p.head == sym::DEAD => FactValue::Int(p.arg.as_ref().and_then(|c| self.dead.get(c)).copied().unwrap_or(0)),
            FactSpec::Quest(q) => quest_fact(&self.story.world.quests, q),
            _ => FactValue::Missing,
        }
    }

    fn knows(&self, ctx: &QueryCtx, key: &KnowsKey, fact: Option<FactRef>) -> FactValue {
        let (Some(recall), Some(who)) = (self.word.recall(), ctx.speaker) else { return FactValue::Missing };
        recall::knows_fact(&recall, who, self.story.memory.player_key(ctx.player), key, fact, &|a| self.word.who(a).map(|p| p.id.clone()))
    }
}

impl DialogueRules for Says<'_> {
    fn accepts(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> bool {
        self.pick(ctx, Concept::Topic(topic.clone())).is_some_and(|l| l.response == *response)
    }

    fn select(&self, _: &DialogueDb, ctx: &ConversationCtx, topic: &RecordId) -> Option<RecordId> {
        self.pick(ctx, Concept::Topic(topic.clone())).map(|l| l.response)
    }

    fn select_greeting(&self, _: &DialogueDb, ctx: &ConversationCtx) -> Option<(RecordId, RecordId)> {
        self.brought_up.as_ref().map(|(l, _)| l.clone()).or_else(|| self.pick(ctx, Concept::Greeting)).map(|l| (l.topic, l.response))
    }

    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        if let Some((_, words)) = self.brought_up.as_ref().filter(|(l, _)| l.response == *response) {
            return words.clone();
        }
        self.lines.by_id.get(response).map(|(_, words, _)| words.clone()).unwrap_or_default()
    }

    fn option_set(&self, ctx: &ConversationCtx, _: &RecordId, response: &RecordId) -> Option<RecordId> {
        let idx = self.lines.by_id.get(response)?.0;
        line_set(&self.lines.rules, Some(idx), &self.lines.rules.rule(idx).concept, QueryCtx::from(ctx), self, &self.story.memory, self.now)
    }
}

/// What the lines ask, and what they change.
#[derive(SystemParam)]
pub(crate) struct Host<'w, 's> {
    lines: Res<'w, Lines>,
    items: Res<'w, Items>,
    strings: Res<'w, UiLocalizer>,
    tick: Res<'w, InteractionTick>,
    jobs: Res<'w, Jobs>,
    options: Res<'w, OptionSettings>,
    creatures: Query<'w, 's, (&'static Placed, &'static Combatant)>,
    has: ResMut<'w, Belongings>,
    story: ResMut<'w, Story>,
    pub(crate) word: Word<'w, 's>,
    recall: Res<'w, RecallSettings>,
}

impl Host<'_, '_> {
    fn says(&self) -> Says<'_> {
        let mut dead = BTreeMap::new();
        for (Placed(_, creature), _) in self.creatures.iter().filter(|(_, c)| c.fighter.dead()) {
            *dead.entry(creature).or_default() += 1;
        }
        Says { lines: &self.lines, has: &self.has, story: &self.story, dead, now: DialogueTick(self.tick.0.0), options: *self.options, word: &self.word, brought_up: None }
    }

    /// Whether anything but time and deaths may have changed what the lines answer, since the asking system ran last.
    pub(crate) fn changed(&self) -> bool {
        self.story.is_changed() || self.has.is_changed()
    }

    /// Runs the rules that wait for something ([`jobs::NEXT`]) until none has anything left to do.
    pub(crate) fn go_on(&mut self) {
        // Rules that send a job in a circle stop here.
        for _ in 0..self.lines.rules.len() {
            let ctx = QueryCtx { player: PlayerId::HOST, speaker: None, speaker_base: None, listener: None };
            let says = self.says();
            let query = RuleQuery::new(Concept::Named(RecordId::new(jobs::NEXT)), ctx.clone(), says.now);
            let picked = self.lines.rules.select(&query, &says, &self.story.memory);
            let Selection::Picked(picks) = picked else { return };
            let Some(rule) = picks.first().map(|p| p.rule) else { return };
            let effects = self.lines.rules.rule(rule).effects.clone();
            self.remember(&[rule], &ctx);
            self.carry_out(effects);
        }
    }

    /// One tick of what is shouted (`shouts.rs`): the words of each new line, whose were cut short, and who broke off a talk for one.
    pub(crate) fn shout(&mut self, queue: &mut BarkQueue, scene: &dyn BarkHost, budget: BarkBudget) -> (Vec<(ActorKey, String)>, Vec<ActorKey>, Vec<ActorKey>) {
        // A copy: the story has changed only when a line was said.
        let mut memory = self.story.memory.clone();
        let says = self.says();
        let tick = queue.run(says.now, scene, &says, &self.lines.rules, &mut memory, budget);
        if !tick.fired.is_empty() {
            let effects = tick.fired.iter().flat_map(|f| self.lines.rules.rule(f.rule).effects.iter().cloned()).collect();
            self.story.memory = memory;
            self.carry_out(effects);
        }
        let words = |line: &BarkLine| Some((line.speaker, self.lines.by_id.get(&line.line.response)?.1.clone()));
        (tick.lines.iter().filter_map(words).collect(), tick.cut, tick.cut_held)
    }

    fn remember(&mut self, fired: &[RuleIdx], ctx: &QueryCtx) {
        self.story.memory.fire_all(&self.lines.rules, fired, ctx, DialogueTick(self.tick.0.0));
    }

    fn carry_out(&mut self, effects: Vec<DialogueEffect>) {
        for effect in effects {
            let done = match effect {
                DialogueEffect::Item { item, count } => {
                    let (holder, pieces) = (Holder::Player(PlayerId::HOST), u32::try_from(count.unsigned_abs()).unwrap_or(u32::MAX));
                    self.has.0.apply(if count < 0 {
                        RpgCommand::RemoveItem { holder, item, count: pieces }
                    } else {
                        RpgCommand::AddItem { holder, item, count: pieces, attrs: Attrs::new() }
                    })
                }
                DialogueEffect::Stage { quest, stage, finish } => {
                    let words = self.jobs.step(&quest, stage).map(|key| self.words(key));
                    let change = jobs::stage(&self.story.world.journal, quest, stage, finish, words);
                    self.story.world.apply(change)
                }
                // Refused at the start.
                _ => continue,
            };
            if let Err(e) = done {
                warn!("dialogue: {e}");
            }
        }
    }

    /// The player gets what `list` gives; the line that says so. Nobody here has a level, so an entry's `level` is never reached.
    pub(crate) fn find(&mut self, tables: &LootTables, list: &RecordId, seed: u64) -> String {
        let says = self.says();
        let ctx = QueryCtx { player: PlayerId::HOST, speaker: None, speaker_base: None, listener: None };
        let mut facts = |key| tables.facts().spec(key).map_or(FactValue::Missing, |spec| says.get(&ctx, key, spec));
        let found = tables.draw(list, &mut LootAsk { level: 0, facts: &mut facts, seed });
        let name = |id: &RecordId| self.items.0.get(id).map_or_else(|| id.to_string(), |i| self.words(&i.name));
        let names: Vec<_> = found.iter().map(|(id, n)| if *n == 1 { name(id) } else { format!("{} ({n})", name(id)) }).collect();
        let told = if names.is_empty() { self.words("search-nothing") } else { format!("{} {}", self.words("search-found"), names.join(", ")) };
        self.carry_out(found.into_iter().map(|(item, count)| DialogueEffect::Item { item, count: count.into() }).collect());
        told
    }

    fn words(&self, key: &str) -> String {
        self.strings.0.text(key).unwrap_or_else(|| key.to_owned())
    }

    fn open(&mut self, who: &Standing) -> (DialogueSession, DialogueView) {
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(who.placement.0), speaker_base: who.id.clone(), choice: None };
        let brought_up = self.bring_up(&ctx);
        let (session, out) = DialogueSession::open(&self.lines.db, &Says { brought_up: brought_up.clone(), ..self.says() }, ctx);
        let mut view = DialogueView::new(self.words(&who.person.name));
        self.settle(&session, &mut view, &out, None);
        (session, view)
    }

    /// One tick of the people who talk among themselves (`chat.rs`): what the player hears of it, as text.
    pub(crate) fn chat(&mut self, runner: &mut ExchangeRunner, barks: &mut BarkQueue, room: Room, budget: BarkBudget, now: DialogueTick) -> Vec<String> {
        // The lines ask the story while they are written into its memory.
        let params = self.story.memory.params();
        let mut memory = std::mem::replace(&mut self.story.bypass_change_detection().memory, DialogueMemory::new(params));
        self.story.bypass_change_detection().memory.bind_player(PlayerId::HOST, PlayerKey(1));
        let mut room = room;
        room.lines = Some(&self.lines);
        let tick = runner.run(now, &room, barks, &self.says(), &self.lines.rules, &mut memory, budget);
        self.story.bypass_change_detection().memory = memory;
        if !tick.fired.is_empty() {
            self.story.set_changed();
        }
        tick.lines.iter().filter(|l| l.heard.contains(&PlayerId::HOST)).filter_map(|l| self.said(l)).collect()
    }

    /// A line somebody says to another, with the speaker's name.
    fn said(&self, line: &ExchangeLine) -> Option<String> {
        let name = |key: ActorKey| self.word.who(key).map(|p| self.words(&p.person.name)).unwrap_or_default();
        let about = line.context.iter().find(|(k, _)| *k == event::FACT).and_then(|(_, v)| FactRef::from_value(v));
        let mut told = FluentArgs::new();
        told.set("teller", about.and_then(|fact| self.word.teller(line.speaker, fact)).map(name).unwrap_or_default());
        told.set("listener", name(line.listener));
        let words = &self.lines.by_id.get(&line.line.response)?.2;
        let mut subtitle = FluentArgs::new();
        subtitle.set("name", name(line.speaker));
        subtitle.set("words", self.strings.0.format(words, Some(&told)).into_owned());
        Some(self.strings.0.format("chat-line", Some(&subtitle)).into_owned())
    }

    /// The deed of the player this person speaks of first, unless they have something of their own story to say.
    fn bring_up(&self, ctx: &ConversationCtx) -> Option<(LineRef, String)> {
        let (says, source) = (self.says(), self.word.recall()?);
        let query = QueryCtx::from(ctx);
        let greeting = self.lines.rules.select(&RuleQuery::new(Concept::Greeting, query.clone(), says.now), &says, &self.story.memory);
        if let Selection::Picked(picks) = &greeting
            && picks.first().is_some_and(|p| !self.lines.rules.yields_to_recall(p.rule))
        {
            return None;
        }
        // `settle` writes down what was said, so this only looks.
        let env = RecallEnv { source: &source, params: self.recall.0, db: &self.lines.rules, facts: &says };
        let mut look = DialogueMemory::restore(&self.story.memory.to_save(says.now), says.now, self.story.memory.params());
        look.bind_player(PlayerId::HOST, PlayerKey(1));
        let pick = recall::pick(recall::TALK_RECALL, &query, says.now, &[], &env, &mut look, &mut || true).pick?;
        let line = pick.pick.response.line?;
        let mut told = FluentArgs::new();
        let teller = pick.known.teller.and_then(|t| self.word.who(t)).map(|p| self.words(&p.person.name));
        told.set("teller", teller.unwrap_or_default());
        told.set("value", pick.known.value);
        let words = &self.lines.by_id.get(&line.response)?.2;
        Some((line, self.strings.0.format(words, Some(&told)).into_owned()))
    }

    fn step(&mut self, session: &mut DialogueSession, view: &mut DialogueView, request: &DialogueRequest) {
        let says = self.says();
        let done = match request {
            DialogueRequest::PickOption(value) => session.pick_option(&self.lines.db, &says, &says.env(), *value).map(|p| (p.out, Some(p.fired.to_vec()))),
            other => other.apply(session, &self.lines.db, &says).map(|out| (out, None)),
        };
        match done {
            Ok((out, fired)) => self.settle(session, view, &out, fired),
            Err(e) => warn!("dialogue: {request:?}: {e}"),
        }
    }

    /// Shows a step, remembers it, does what its lines do, and offers what can be said next. `fired`: the rules a choice
    /// reports, its effects being in `out`; a greeting or a topic reports neither, so they are its line's.
    fn settle(&mut self, session: &DialogueSession, view: &mut DialogueView, out: &[DialogueOutput], fired: Option<Vec<RuleIdx>>) {
        view.apply_outputs(&self.lines.db, out);
        let chosen = fired.is_some();
        let (mut fired, mut effects) = (fired.unwrap_or_default(), Vec::new());
        for o in out {
            if let Some(heard) = o.heard(&self.lines.db, view.speaker())
                && let Err(e) = self.story.world.apply(heard)
            {
                warn!("dialogue: {e}");
            }
            match o {
                DialogueOutput::Line { response, .. } => {
                    if let Some((idx, ..)) = self.lines.by_id.get(response).filter(|_| !chosen) {
                        fired.push(*idx);
                        effects.extend(self.lines.rules.rule(*idx).effects.iter().cloned());
                    }
                }
                DialogueOutput::Effect(e) => effects.push(e.clone()),
                _ => {}
            }
        }
        self.remember(&fired, &QueryCtx::from(session.ctx()));
        self.carry_out(effects);
        let says = self.says();
        let topics: Vec<RecordId> = self.lines.db.topics().map(|(id, _)| id).filter(|t| says.select(&self.lines.db, session.ctx(), t).is_some()).cloned().collect();
        view.refresh(&self.lines.db, session.state(), &topics, &self.story.world.topics);
        let labels = OptionLabels::localized(&self.strings.0);
        let needs = |key: FactKey| match self.lines.rules.table().spec(key) {
            Some(FactSpec::Player(p)) => p.arg.as_ref().and_then(|i| self.items.0.get(i)).map(|i| self.words(&i.name)),
            _ => None,
        };
        let name = |r: &Req| needs(r.key).unwrap_or_else(|| self.lines.rules.table().text(r.key).to_owned());
        view.set_options(option_rows(session, &says.env(), &says, &|_| None, &name, &labels, self.options.edges));
    }
}

/// How people bring up what they know. How often: a line's own `once` and `cooldown` say.
#[derive(Resource)]
pub(crate) struct RecallSettings(RecallParams);

impl Default for RecallSettings {
    fn default() -> Self {
        Self(RecallParams::defaults(HZ))
    }
}

/// The engine's `dialogue.*` tunables, as far as the sample reads them.
pub(crate) fn add_settings(app: &mut App) {
    talk_host::bind_options(app);
    talk_host::bind_memory(app);
    app.init_resource::<RecallSettings>();
    let _ = app.add_tunable(&recall::ON).bind_resource(|s: &mut RecallSettings, v| s.0.on = v);
    let _ = app.add_tunable(&recall::MAX_CANDIDATES).bind_resource(|s: &mut RecallSettings, v| s.0.max_candidates = v);
    // A loaded story starts with the defaults.
    let due = resource_changed::<MemorySettings>.or_else(resource_changed::<Story>);
    app.add_systems(PreUpdate, limit_memory.run_if(due).after(TunableSystems::Bind));
}

fn limit_memory(settings: Res<MemorySettings>, mut story: ResMut<Story>) {
    let params = settings.params(HZ);
    if story.memory.params() != params {
        story.memory.set_params(params);
    }
}

/// Whoever wants to know when a conversation is over reads [`TalkClosed`].
pub(crate) fn add_window(app: &mut App) {
    app.add_message::<TalkClosed>();
    app.add_systems(Update, (open.run_if(alive), (answer, end).chain().run_if(resource_exists::<Talk>)).chain().after(DeathSystems).after(ActivationSystems::Default).before(ScreenSystems::Spawn));
}

/// A used person turns to the player, and the window opens.
fn open(
    mut commands: Commands,
    mut uses: MessageReader<UseApproved>,
    mut people: Query<(&Standing, &mut Transform), Without<Player>>,
    players: Query<&Transform, With<Player>>,
    talk: Option<Res<Talk>>,
    mut host: Host,
    mut screens: UiCommands,
) {
    let Some(last) = uses.read().filter(|u| u.verb == Some(TagId::of(TALK))).last() else { return };
    let Some((who, mut at)) = people.iter_mut().find(|(p, _)| p.placement.0 == last.activation.target.0).filter(|_| talk.is_none()) else { return };
    if let Ok(player) = players.single() {
        let to = player.translation - at.translation;
        at.rotation = Quat::from_rotation_y(to.x.atan2(to.z));
    }
    match screens.push(DIALOGUE_SCREEN) {
        Ok(_) => {
            let (session, view) = host.open(who);
            Talk::show(&mut commands, session, view, TalkCause::Activate);
        }
        Err(e) => error!("no dialogue window: {e}"),
    }
}

fn answer(mut window: TalkWindow<DialogueSession>, mut host: Host) {
    window.answer(|mut open, mut window, requests| {
        for request in requests {
            host.step(&mut open.talk, &mut window.view, request);
        }
    });
}

/// Nothing is left to settle: what a line does is done when it is said.
fn end(mut ending: TalkEnd<DialogueSession>) {
    ending.settle(|_| {});
}
