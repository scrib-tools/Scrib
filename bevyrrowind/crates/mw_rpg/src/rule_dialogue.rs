//! Morrowind dialogue on the rule database (DQ-24b, rpg-adapter.md "Rule compilation (DQ-24)"):
//! the session's picks, the topic list, link learning, Info Refusal and Service Refusal are rule
//! queries over the INFOs [`crate::MwRules`] compiled (DQ-24a). Text (macros) and the per-INFO
//! test [`DialogueRules::accepts`] stay on [`MwDialogueRules`], which is also the test oracle:
//! the picks equal its first-accepted scan plus `fallback` (`tests_rules.rs`, DQ-3 trace).

use sf_records::RecordId;
use sf_rpg::rules::{Concept, DialogueTick, NoMemory, QueryCtx};
use sf_rpg::{ConversationCtx, DialogueDb, DialogueRules, TopicKind, options};
use tes3::esp::FilterFunction;

use crate::db::MwDialogue;
use crate::filter::{MwDialogueRules, MwView};
use crate::rules::{MwFacts, voice_concept};

/// [`DialogueRules`] for Morrowind whose picks are rule-database queries. Built per step over
/// the host's [`MwView`], like [`MwDialogueRules`].
pub struct MwRuleDialogue<'a> {
    dialogue: &'a MwDialogue,
    facts: MwFacts<'a>,
    text: MwDialogueRules<'a>,
}

impl<'a> MwRuleDialogue<'a> {
    pub fn new(dialogue: &'a MwDialogue, view: &'a dyn MwView) -> Self {
        Self { dialogue, facts: MwFacts::new(&dialogue.rules, view), text: MwDialogueRules::new(dialogue, view) }
    }

    /// Filter functions read as a neutral 0 so far, by the rule queries or `accepts` (the host's log).
    pub fn neutral_functions(&self) -> Vec<FilterFunction> {
        let mut out = self.facts.neutral_functions();
        for f in self.text.neutral_functions() {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }

    /// Whether `ctx`'s speaker answers `topic` (its own line or Info Refusal): `OpenMW` learns
    /// a linked topic only then (`DialogueManager::addTopicsFromText`).
    pub fn speaker_answers(&self, ctx: &ConversationCtx, topic: &RecordId) -> bool {
        self.select(&self.dialogue.db, ctx, topic).is_some() || self.fallback(ctx, topic).is_some()
    }

    /// The rule concept a shown line answered (`None`: a pack line, whose concept only its
    /// query knows): the options and passives attach to it (dialogue-checks.md "Gates").
    pub fn line_concept(&self, topic: &RecordId) -> Option<Concept> {
        Some(match self.dialogue.db.topic(topic)?.kind {
            TopicKind::Greeting => Concept::Greeting,
            TopicKind::Conversation | TopicKind::Service => Concept::Topic(topic.clone()),
            TopicKind::Bark => Concept::Named(voice_concept(topic.as_str())),
        })
    }

    /// The facts the rule queries read.
    pub fn facts(&self) -> &MwFacts<'a> {
        &self.facts
    }

    /// Macro expansion for `ctx` (responses and journal entries).
    pub fn expand(&self, ctx: &ConversationCtx, text: &str) -> String {
        self.text.expand(ctx, text)
    }

    /// Macro expansion of a text nobody says (a script's message, a book), for `ctx`'s player.
    pub fn expand_unspoken(&self, ctx: &ConversationCtx, text: &str) -> String {
        self.text.expand_unspoken(ctx, text)
    }

    /// `DialogueManager::checkServiceRefused`'s INFO for `ctx` (`ctx.choice`: the service type,
    /// `None` for the general check): the `mw.service_refusal` query (inverted disposition, no
    /// Info Refusal). Returns the response id.
    pub fn service_refusal(&self, ctx: &ConversationCtx) -> Option<RecordId> {
        self.dialogue.rules.service_refusal(ctx, &self.facts)
    }
}

impl DialogueRules for MwRuleDialogue<'_> {
    /// The single-INFO test ([`MwDialogueRules`]); picks never scan with it.
    fn accepts(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> bool {
        self.text.accepts(ctx, topic, response)
    }

    fn select(&self, db: &DialogueDb, ctx: &ConversationCtx, topic: &RecordId) -> Option<RecordId> {
        let rules = &self.dialogue.rules;
        match db.topic(topic)?.kind {
            TopicKind::Conversation | TopicKind::Service => rules.topic_pick(ctx, topic, &self.facts).ok().map(|(_, r)| r),
            TopicKind::Bark => rules.voice(ctx, topic.as_str(), &self.facts).map(|(_, r)| r),
            // Greetings are one concept across `greeting 0..9`: a single greeting topic is
            // asked only by tools, through the scan.
            TopicKind::Greeting => self.text.select(db, ctx, topic),
        }
    }

    fn select_greeting(&self, _db: &DialogueDb, ctx: &ConversationCtx) -> Option<(RecordId, RecordId)> {
        self.dialogue.rules.greeting(ctx, &self.facts)
    }

    /// An INFO's text, else a pack line's (an option's answer), macros expanded.
    fn render(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> String {
        match (self.dialogue.info(response), self.dialogue.pack_text(response)) {
            (None, Some(text)) => self.text.expand(ctx, text),
            _ => self.text.render(ctx, topic, response),
        }
    }

    /// The line's option set (DQ-42b): a pack line's own rule names it, else the attach query
    /// `options.<concept>` over the line's concept. Attach rules are pure lookups (no memory).
    fn option_set(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> Option<RecordId> {
        let rules = &self.dialogue.rules;
        let picked = rules.line_options(response);
        let concept = self.line_concept(topic).unwrap_or_else(|| Concept::Named(topic.clone()));
        options::line_set(&rules.db, picked, &concept, QueryCtx::from(ctx), &self.facts, &NoMemory, DialogueTick(0))
    }

    /// Info Refusal after a near miss on a Conversation topic.
    fn fallback(&self, ctx: &ConversationCtx, topic: &RecordId) -> Option<(RecordId, RecordId)> {
        let rules = &self.dialogue.rules;
        match rules.topic_pick(ctx, topic, &self.facts) {
            Ok(_) => None,
            Err(near_miss) => rules.info_refusal(ctx, topic, near_miss, &self.facts),
        }
    }
}
