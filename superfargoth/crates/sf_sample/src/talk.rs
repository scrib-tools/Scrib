//! Talking: what people say is the engine's dialogue rules (`sf.dialogue.rule` in `records/people.ron`), run by its session and
//! shown in its window. The sample answers what a line may depend on ([`Says`]) and carries out what it does ([`Host::settle`]).
//! What was said and which facts are set is [`Story`], plain data keyed by stable ids once saved ([`StorySave`]).

use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action_bevy::TICK_HZ;
use sf_death_bevy::DeathSystems;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, InteractionTick, UseApproved};
use sf_records::{RecordDb, RecordId};
use sf_rpg::options::{OptionEnv, line_set};
use sf_rpg::rules::{
    Concept, DialogueEffect, DialogueMemory, DialogueMemorySave, DialogueTick, FactKey, FactSpec, FactValue, Facts, LineRef, MemoryParams, NoResolver, Query as RuleQuery,
    QueryCtx, Rule, RuleDb, RuleDbBuilder, RuleDef, RuleFired, RuleIdx, Selection, Test, sym,
};
use sf_rpg::{
    ActorKey, Attrs, ConversationCtx, DialogueDb, DialogueOutput, DialogueRules, DialogueSession, HeardLine, Holder, PlayerId, PlayerKey, RpgCommand, TopicEntry,
    TopicKind, Topics,
};
use sf_rpg_ui::{DialogueRequest, DialogueView, OddsEdges, OptionLabels, option_row};
use sf_ui::Localizer;
use sf_ui_bevy::{UiCommands, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen, ScreenLabels, ScreenSystems};

use crate::Player;
use crate::death::alive;
use crate::items::{Belongings, Items};
use crate::people::Standing;

/// The verb that starts a conversation; its key and words are records.
const TALK: &str = "talk"; // content: code (the verb this module runs)
/// The conversation's screen record.
const WINDOW: &str = "dialogue"; // content: code (the screen this module fills)

/// Everything people can say. A shown line's `response` is the id of the rule that said it.
#[derive(Resource)]
pub struct Lines {
    rules: RuleDb,
    db: DialogueDb,
    by_id: BTreeMap<RecordId, (RuleIdx, String)>,
}

impl Lines {
    /// # Errors
    /// A rule does not read, or asks for something the sample does not do; the message names it.
    pub fn read(records: &RecordDb, items: &Items, strings: &Localizer) -> Result<Self, String> {
        let (mut builder, mut db, mut words) = (RuleDbBuilder::new(), DialogueDb::new(), BTreeMap::new());
        for (id, def) in records.iter::<RuleDef>() {
            let mut def = def.clone();
            def.id = id.clone();
            if let Some(line) = &mut def.line {
                let key = std::mem::replace(&mut line.response, id.clone());
                words.insert(id.clone(), strings.text(key.as_str()).unwrap_or_else(|| key.to_string()));
            }
            if let Concept::Topic(topic) = &def.concept {
                let name = strings.text(&format!("topic-{topic}")).unwrap_or_else(|| topic.to_string());
                db.insert_topic(topic.clone(), TopicEntry { kind: TopicKind::Conversation, name, responses: Vec::new() });
            }
            #[allow(clippy::cast_precision_loss)] // a tick rate
            builder.insert_def(&def, &NoResolver, TICK_HZ as f32).map_err(|e| format!("{id}: {e}"))?;
        }
        let rules = builder.build();
        let mut by_id = BTreeMap::new();
        for idx in (0u32..).map(RuleIdx).take(rules.len()) {
            let rule = rules.rule(idx);
            if let Some(why) = refuse(rule, &rules, items) {
                return Err(format!("{}: {why}", rule.id));
            }
            by_id.insert(rule.id.clone(), (idx, words.remove(&rule.id).unwrap_or_default()));
        }
        Ok(Self { rules, db, by_id })
    }
}

/// Why the sample cannot run `rule`: better said at the start than ignored in play.
fn refuse(rule: &Rule, rules: &RuleDb, items: &Items) -> Option<String> {
    let known = |key: FactKey| match rules.table().spec(key) {
        Some(FactSpec::Event(_) | FactSpec::Memory { .. }) => true,
        Some(FactSpec::Speaker(p)) => p.head == sym::ID && p.arg.is_none(),
        Some(FactSpec::Player(p)) => p.head == sym::ITEM && p.tail.is_none() && p.arg.as_ref().is_some_and(|i| items.0.contains_key(i)),
        _ => false,
    };
    let keys = rule.criteria.iter().chain(&rule.requires).flat_map(|c| [Some(c.key), if let Test::CmpFact(_, other) = c.test { Some(other) } else { None }]);
    if let Some(key) = keys.flatten().find(|k| !known(*k)) {
        return Some(format!("nothing answers `{}`", rules.table().text(key)));
    }
    if rule.check.is_some() {
        return Some("the sample rolls no checks".to_owned());
    }
    if !rule.effects.is_empty() && matches!(&rule.concept, Concept::Named(n) if n.as_str().starts_with("option.")) {
        return Some("a choice's effects go on its answer".to_owned());
    }
    let effect = rule.effects.iter().find(|e| !matches!(e, DialogueEffect::Item { item, .. } if items.0.contains_key(item)))?;
    Some(format!("no such effect or item: {effect:?}"))
}

/// What was said, and the facts the lines set.
#[derive(Resource)]
pub struct Story {
    /// The lines heard under each topic.
    pub topics: Topics,
    pub memory: DialogueMemory,
}

/// [`Story`] as a save holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StorySave {
    pub topics: Topics,
    pub memory: DialogueMemorySave,
}

impl Default for Story {
    fn default() -> Self {
        Self::load(StorySave { topics: Topics::default(), memory: DialogueMemorySave::default() }, DialogueTick(0))
    }
}

impl Story {
    #[must_use]
    pub fn save(&self, now: DialogueTick) -> StorySave {
        StorySave { topics: self.topics.clone(), memory: self.memory.to_save(now) }
    }

    #[must_use]
    pub fn load(save: StorySave, now: DialogueTick) -> Self {
        #[allow(clippy::cast_precision_loss)] // a tick rate
        let mut memory = DialogueMemory::restore(&save.memory, now, MemoryParams::defaults(TICK_HZ as f32));
        memory.bind_player(PlayerId::HOST, PlayerKey(1));
        Self { topics: save.topics, memory }
    }
}

/// The game as the lines see it.
struct Says<'a> {
    lines: &'a Lines,
    has: &'a Belongings,
    memory: &'a DialogueMemory,
    now: DialogueTick,
}

impl Says<'_> {
    fn pick(&self, ctx: &ConversationCtx, concept: Concept) -> Option<LineRef> {
        match self.lines.rules.select(&RuleQuery::new(concept, QueryCtx::from(ctx), self.now), self, self.memory) {
            Selection::Picked(picks) => picks.into_iter().next()?.response.line,
            Selection::None { .. } => None,
        }
    }

    fn env(&self) -> OptionEnv<'_> {
        OptionEnv::new(&self.lines.rules, self, self.memory, self.now)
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
            _ => FactValue::Missing,
        }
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
        self.pick(ctx, Concept::Greeting).map(|l| (l.topic, l.response))
    }

    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        self.lines.by_id.get(response).map(|(_, words)| words.clone()).unwrap_or_default()
    }

    fn option_set(&self, ctx: &ConversationCtx, _: &RecordId, response: &RecordId) -> Option<RecordId> {
        let idx = self.lines.by_id.get(response)?.0;
        line_set(&self.lines.rules, Some(idx), &self.lines.rules.rule(idx).concept, QueryCtx::from(ctx), self, self.memory, self.now)
    }
}

/// On the window: the conversation it shows.
#[derive(Component)]
struct Talk(DialogueSession);

#[derive(SystemParam)]
struct Host<'w> {
    lines: Res<'w, Lines>,
    items: Res<'w, Items>,
    strings: Res<'w, UiLocalizer>,
    tick: Res<'w, InteractionTick>,
    has: ResMut<'w, Belongings>,
    story: ResMut<'w, Story>,
}

impl Host<'_> {
    fn says(&self) -> Says<'_> {
        Says { lines: &self.lines, has: &self.has, memory: &self.story.memory, now: DialogueTick(self.tick.0.0) }
    }

    fn words(&self, key: &str) -> String {
        self.strings.0.text(key).unwrap_or_else(|| key.to_owned())
    }

    fn open(&mut self, who: &Standing) -> (DialogueSession, DialogueView) {
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(who.placement.0), speaker_base: who.id.clone(), choice: None };
        let (session, out) = DialogueSession::open(&self.lines.db, &self.says(), ctx);
        let mut view = DialogueView::new(self.words(&who.person.name));
        self.settle(&session, &mut view, &out, None);
        (session, view)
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
            match o {
                DialogueOutput::Line { topic, response, text } => {
                    if self.lines.db.topic(topic).is_some() {
                        let line = HeardLine { source: response.clone(), speaker: view.speaker().to_owned(), text: text.clone() };
                        self.story.topics.hear(topic.clone(), line);
                    }
                    if let Some((idx, _)) = self.lines.by_id.get(response).filter(|_| !chosen) {
                        fired.push(*idx);
                        effects.extend(self.lines.rules.rule(*idx).effects.iter().cloned());
                    }
                }
                DialogueOutput::Effect(e) => effects.push(e.clone()),
                _ => {}
            }
        }
        for rule in fired {
            let fired = RuleFired { rule, ctx: QueryCtx::from(session.ctx()), tick: DialogueTick(self.tick.0.0), fact: None };
            self.story.memory.fire(&self.lines.rules, &fired);
        }
        for effect in effects {
            let DialogueEffect::Item { item, count } = effect else { continue };
            let (holder, pieces) = (Holder::Player(PlayerId::HOST), u32::try_from(count.unsigned_abs()).unwrap_or(u32::MAX));
            let change = if count < 0 { RpgCommand::RemoveItem { holder, item, count: pieces } } else { RpgCommand::AddItem { holder, item, count: pieces, attrs: Attrs::new() } };
            if let Err(e) = self.has.0.apply(change) {
                warn!("dialogue: {e}");
            }
        }
        let says = self.says();
        let topics: Vec<RecordId> = self.lines.db.topics().map(|(id, _)| id).filter(|t| says.select(&self.lines.db, session.ctx(), t).is_some()).cloned().collect();
        view.refresh(&self.lines.db, session.state(), &topics, &self.story.topics);
        let labels = OptionLabels::localized(&self.strings.0);
        let needs = |key: FactKey| match self.lines.rules.table().spec(key) {
            Some(FactSpec::Player(p)) => p.arg.as_ref().and_then(|i| self.items.0.get(i)).map(|i| self.words(&i.name)),
            _ => None,
        };
        let row = |o: &sf_rpg::options::OptionRow| {
            let label = o.label.as_ref().map(|l| says.render(session.ctx(), &l.topic, &l.response)).unwrap_or_default();
            option_row(o, &label, None, &|r| needs(r.key).unwrap_or_else(|| self.lines.rules.table().text(r.key).to_owned()), &labels, OddsEdges::default())
        };
        view.set_options(session.options(&says.env()).iter().filter_map(row).collect());
    }
}

pub(crate) fn add_window(app: &mut App) {
    app.add_systems(Startup, |strings: Res<UiLocalizer>, mut labels: ResMut<ScreenLabels>| {
        if let Some(words) = strings.0.text("dialogue-goodbye") {
            labels.goodbye = words;
        }
    })
    .add_systems(Update, (open.run_if(alive), answer).chain().after(DeathSystems).after(ActivationSystems::Default).before(ScreenSystems::Spawn));
}

/// A used person turns to the player, and the window opens.
fn open(
    mut commands: Commands,
    mut uses: MessageReader<UseApproved>,
    mut people: Query<(&Standing, &mut Transform), Without<Player>>,
    players: Query<&Transform, With<Player>>,
    talking: Query<(), With<Talk>>,
    mut host: Host,
    mut screens: UiCommands,
) {
    let Some(last) = uses.read().filter(|u| u.verb == Some(TagId::of(TALK))).last() else { return };
    let Some((who, mut at)) = people.iter_mut().find(|(p, _)| p.placement.0 == last.activation.target.0).filter(|_| talking.is_empty()) else { return };
    if let Ok(player) = players.single() {
        let to = player.translation - at.translation;
        at.rotation = Quat::from_rotation_y(to.x.atan2(to.z));
    }
    match screens.push(WINDOW) {
        Ok(_) => {
            let (session, view) = host.open(who);
            commands.spawn((UiScreenRoot(WINDOW.into()), DialogueScreen::new(view), Talk(session)));
        }
        Err(e) => error!("no dialogue window: {e}"),
    }
}

fn answer(mut requests: MessageReader<DialogueRequestEvent>, mut windows: Query<(&mut DialogueScreen, &mut Talk)>, mut host: Host, mut screens: UiCommands) {
    for asked in requests.read() {
        let Ok((mut window, mut talk)) = windows.get_mut(asked.screen) else { continue };
        host.step(&mut talk.0, &mut window.view, &asked.request);
        if window.view.is_closed() {
            screens.close(WINDOW);
        }
    }
}
