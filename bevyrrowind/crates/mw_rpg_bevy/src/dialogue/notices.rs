//! What a quest did, told to the player.
//!
//! `mw.quest.notices`, off until the owner has looked: without it none of this, and a message is always a toast.
//!
//! - **In a conversation** its own log says it, where the player is looking: a journal entry, the items and gold its
//!   result gave or took ([`Rpg::item_notices`]), a script's message without buttons.
//! - **Outside one** a journal entry and a message are toasts; items stay unsaid, as the script that moves them says so
//!   itself.
//!
//! A save's journal and the new game's hand-off were not written just now: neither queues anything
//! ([`Rpg::take_journal_added`]). The words are the game's strings (`GMST`), the UI's own where it has none.
//!
//! Behaviour from `OpenMW` (GPL-3.0) `5ce1fd46`: `apps/openmw/mwdialogue/journalimp.cpp` (`addEntry`),
//! `mwscript/containerextensions.cpp` (`OpAddItem`, `OpRemoveItem`: only in a conversation, the count really taken),
//! `mwgui/windowmanagerimp.cpp` (`messageBox`: into the open conversation). Not taken over: a known entry that only raises
//! the quest's stage is no news.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_ui::message::{MessageArg, format_message};
use sf_records::RecordId;
use sf_rpg::{Holder, PlayerId, RpgEvent};
use sf_rpg_ui::{DialogueView, fill};
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, def};
use sf_ui_bevy::{ScreenOverPlay, ScreenStackRes, Subtitles, Toasts};
use sf_ui_screens::{DialogueScreen, ScreenLabels};

use super::{ActiveTalk, Rpg, gmst_text};
use crate::inventory_ui::item_info;

/// `mw.quest.notices`: [`Rpg::show_quest_notices`].
pub const NOTICES: Def<bool> = def!(bool "mw.quest.notices" = false)
    .help("Says what a quest did: a journal entry written outside a conversation, items and gold given or taken in one, a script's message in the open conversation")
    .source(Source::Reference("OpenMW 5ce1fd46 journalimp.cpp, containerextensions.cpp show them always; off until the owner's look"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

impl Rpg {
    /// The journal entries written outside a conversation since the last call.
    pub(super) fn take_journal_added(&mut self) -> Vec<RpgEvent> {
        std::mem::take(&mut self.journal_added)
    }

    /// A step's events in the conversation's log: its journal entries, then its items.
    pub(super) fn tell(&self, view: &mut DialogueView, player: PlayerId, events: &[RpgEvent]) {
        view.apply_events(events);
        for text in self.item_notices(player, events) {
            view.notice(text);
        }
    }

    /// What `player` got and lost in `events`, one line each. An item without a name is not told.
    fn item_notices(&self, player: PlayerId, events: &[RpgEvent]) -> Vec<String> {
        if !self.show_quest_notices {
            return Vec::new();
        }
        let told = events.iter().filter_map(|e| match e {
            RpgEvent::ItemsChanged { holder: Holder::Player(p), item, delta } if *p == player && *delta != 0 => {
                self.item_notice(item, *delta)
            }
            _ => None,
        });
        told.collect()
    }

    fn item_notice(&self, item: &RecordId, delta: i64) -> Option<String> {
        let db = &self.content.records;
        let name = item_info(db, item).name;
        if name == item.as_str() {
            return None;
        }
        let words = &self.words.items;
        let (setting, template) = match delta {
            1 => ("sNotifyMessage60", &words.added),
            -1 => ("sNotifyMessage62", &words.removed),
            2.. => ("sNotifyMessage61", &words.added_many),
            _ => ("sNotifyMessage63", &words.removed_many),
        };
        let count = delta.unsigned_abs();
        let format = gmst_text(db, setting, "");
        if format.is_empty() {
            return Some(fill(template, &[("count", &count.to_string()), ("item", &name)]));
        }
        #[allow(clippy::cast_precision_loss)] // a stack's count
        let number = (count > 1).then_some(MessageArg::Num(count as f64));
        let args: Vec<MessageArg> = number.into_iter().chain([MessageArg::Str(name)]).collect();
        Some(format_message(&format, &args).0)
    }
}

/// Where a notice shows: the open conversation's log while its window is in front, else a toast.
#[derive(SystemParam)]
pub(super) struct Notices<'w, 's> {
    pub(super) toasts: ResMut<'w, Toasts>,
    subtitles: Option<ResMut<'w, Subtitles>>,
    over: Option<Res<'w, ScreenOverPlay>>,
    talk: Option<Res<'w, ActiveTalk>>,
    stack: Option<Res<'w, ScreenStackRes>>,
    screens: Query<'w, 's, &'static mut DialogueScreen>,
    labels: Option<Res<'w, ScreenLabels>>,
}

impl Notices<'_, '_> {
    /// What a script has somebody say. No subtitle shows over a full screen, and this line belongs to the story: it is a
    /// notice there.
    pub(super) fn spoken(&mut self, line: String) {
        match self.subtitles.as_deref_mut() {
            Some(subtitles) if !self.over.as_ref().is_some_and(|over| over.0) => subtitles.push(line),
            _ => self.toasts.push(line),
        };
    }

    fn log(&mut self, rpg: &Rpg) -> Option<Mut<'_, DialogueScreen>> {
        if !rpg.show_quest_notices {
            return None;
        }
        let stack = &self.stack.as_ref()?.0;
        if !stack.is_open("dialogue") || stack.is_covered("dialogue") {
            return None;
        }
        self.screens.get_mut(self.talk.as_ref()?.screen).ok()
    }

    /// A script's message without buttons.
    pub(super) fn say(&mut self, rpg: &Rpg, text: String) {
        match self.log(rpg) {
            Some(mut screen) => screen.view.notice(text),
            None => {
                self.toasts.push(text);
            }
        }
    }

    /// Entries a script wrote: one notice for all of them.
    pub(super) fn journal(&mut self, rpg: &Rpg, added: &[RpgEvent]) {
        if added.is_empty() || !rpg.show_quest_notices {
            return;
        }
        if let Some(mut screen) = self.log(rpg) {
            screen.view.apply_events(added);
            return;
        }
        let words = self.labels.as_ref().map_or_else(|| ScreenLabels::default().journal_updated, |l| l.journal_updated.clone());
        self.toasts.push(gmst_text(&rpg.content.records, "sJournalEntry", &words));
    }
}
