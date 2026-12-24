//! Staged rows, Apply and Revert, and the keep-or-revert question of the options screen
//! (menus.md §5, `apply = Confirm`).
//!
//! A `Confirm` row's change is only staged: shown, its value in the "new" colour, nothing sent.
//! While a row is staged Apply and Revert stand below the rows, and leaving the page or the screen
//! asks. Apply hands the staged values to the settings store
//! ([`sf_ui::SettingsStore::begin_trial`]), so a game gets this for its own settings from their
//! records alone; it hears of an apply and of a revert as `sf_ui_bevy::SettingChanged`. The
//! countdown belongs to the store, not to this screen: a screen closed or opened during a trial
//! changes nothing about it, and shows the question again.

use super::{
    OptionKind, OptionRow, OptionsChange, OptionsFocus, OptionsModel, OptionsScreen, ScreenLabels,
};
use sf_ui::{SettingOption, SettingValue, SettingsStore};

/// The question over the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Reset this page?
    Reset,
    /// Leave without applying the staged rows?
    Leave(Leaving),
    /// Keep the values on trial? (Yes keeps; no, Back and the end of the countdown revert.)
    Keep,
}

/// Where the player was going when the staged rows stopped them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leaving {
    Page(usize),
    Screen,
}

/// The option rows a list given by the app makes.
pub(super) fn provided(list: &[SettingOption]) -> impl Iterator<Item = (String, String)> + '_ {
    list.iter().map(|o| (o.id.clone(), o.label.clone()))
}

impl OptionRow {
    /// The row shows a value that is not in force: it waits for Apply.
    pub fn staged(&self) -> bool {
        self.in_force.as_ref().is_some_and(|v| *v != self.value)
    }

    fn unstage(&mut self) {
        if let Some(value) = &self.in_force {
            self.value = value.clone();
        }
    }
}

impl OptionsModel {
    fn all_rows_mut(&mut self) -> impl Iterator<Item = &mut OptionRow> {
        let shown = self.pages.iter_mut().flat_map(|p| &mut p.rows);
        shown.chain(&mut self.hidden)
    }

    /// The staged rows the player can see and change, on any page.
    pub fn staged(&self) -> impl Iterator<Item = &OptionRow> {
        let rows = self.pages.iter().flat_map(|p| &p.rows);
        rows.filter(|r| r.enabled && r.staged())
    }

    /// Every staged row back to the value in force.
    fn unstage(&mut self) {
        self.all_rows_mut().for_each(OptionRow::unstage);
    }

    /// The rows the store decides about follow it: a `Confirm` row's value in force (an Apply, a
    /// revert, the app's own write), and the options of a choice with `options_from`. A staged
    /// value stays staged while it is still an option. Whether anything changed.
    pub(crate) fn follow(&mut self, store: &SettingsStore) -> bool {
        let mut changed = self.store_traits != *store.traits();
        if changed {
            self.store_traits.clone_from(store.traits());
        }
        let rules = &self.rules;
        let rows = self.pages.iter_mut().flat_map(|p| &mut p.rows);
        for row in rows.chain(&mut self.hidden) {
            let staged = row.staged();
            if let Some(in_force) = &mut row.in_force
                && let Some(now) = store.get(&row.key)
                && now != in_force
            {
                *in_force = now.clone();
                changed = true;
                if !staged {
                    row.value = now.clone();
                }
            }
            let source = rules.get(&row.key).and_then(|r| r.options_from.as_ref());
            if let Some((from, own)) = source
                && let OptionKind::Choice(options) = &mut row.kind
            {
                let list = store.offered(from).unwrap_or_default();
                let same = options.len() == own.len() + list.len()
                    && options[own.len()..]
                        .iter()
                        .zip(list)
                        .all(|((id, label), o)| *id == o.id && *label == o.label);
                if same {
                    continue;
                }
                *options = own.iter().cloned().chain(provided(list)).collect();
                changed = true;
                let offered = |v: &SettingValue| {
                    matches!(v, SettingValue::Text(id) if options.iter().any(|(o, _)| o == id))
                };
                if !offered(&row.value)
                    && let Some(now) = store.get(&row.key)
                {
                    row.value = now.clone();
                }
            }
        }
        changed
    }
}

impl OptionsScreen {
    /// Something is staged: the screen shows Apply and Revert, and leaving asks.
    pub fn can_apply(&self) -> bool {
        self.model.staged().next().is_some()
    }

    /// The question "keep these settings?" is up.
    pub fn asking_keep(&self) -> bool {
        self.asking == Some(Ask::Keep)
    }

    /// The question "leave without applying?" is up.
    pub fn asking_leave(&self) -> bool {
        matches!(self.asking, Some(Ask::Leave(_)))
    }

    /// Puts the staged values in force, on trial when their records say so: the question comes
    /// up with Revert focused, so a stray confirm never keeps a mode the player can't see.
    pub(super) fn apply(&mut self, store: Option<&mut SettingsStore>) {
        let staged = |r: &OptionRow| (r.key.clone(), r.value.clone());
        let values: Vec<_> = self.model.staged().map(staged).collect();
        let Some((first, _)) = values.first().cloned() else {
            return;
        };
        let trial = store.map(|s| s.begin_trial(values));
        if trial.is_none_or(|t| t.is_err()) {
            // No store, or a value it no longer takes: the rows show what is in force.
            self.model.unstage();
        }
        // The question comes with the store's countdown (`follow_trial`). By its key, the focus stays on its row.
        if !matches!(self.focus, OptionsFocus::Row(_)) {
            self.focus = OptionsFocus::Row(first);
        }
    }

    /// Revert: the staged rows show the values in force again.
    pub(super) fn revert(&mut self) {
        let first = self.model.staged().next().map(|r| r.key.clone());
        if let Some(first) = first {
            self.model.unstage();
            self.focus = OptionsFocus::Row(first);
        }
    }

    /// Leaves for `to`, asking first (No focused) while something is staged. The change to
    /// send: [`OptionsChange::Back`] when the screen closes now.
    pub(super) fn leave(&mut self, to: Leaving) -> Option<OptionsChange> {
        if self.can_apply() {
            self.asking = Some(Ask::Leave(to));
            self.focus = OptionsFocus::Confirm(1);
            return None;
        }
        match to {
            Leaving::Page(page) => {
                self.set_page(page);
                None
            }
            Leaving::Screen => Some(OptionsChange::Back),
        }
    }

    /// The player's answer to the question that is up; the change to send.
    pub(super) fn answered(
        &mut self,
        yes: bool,
        store: Option<&mut SettingsStore>,
    ) -> Option<OptionsChange> {
        match self.asking? {
            Ask::Reset => {
                let change = if yes { self.reset_page() } else { None };
                self.close_reset();
                change
            }
            Ask::Leave(to) => {
                self.asking = None;
                if yes {
                    self.model.unstage();
                    return self.leave(to);
                }
                self.focus = OptionsFocus::Apply;
                None
            }
            Ask::Keep => {
                if let Some(store) = store {
                    if yes {
                        store.keep();
                    } else {
                        store.revert();
                    }
                }
                None
            }
        }
    }

    /// The questions follow what they ask about: "keep?" is up exactly while the store has
    /// values on trial (`left`: the seconds), "leave?" goes with the last staged row, "reset?"
    /// with the last thing to reset.
    pub(super) fn follow_trial(&mut self, left: Option<f64>) -> bool {
        let (asking, focus) = (self.asking, self.focus.clone());
        match (self.asking, left) {
            (Some(Ask::Keep), None) => {
                self.asking = None;
                self.focus = self.before_trial.take().unwrap_or_default();
            }
            (Some(Ask::Keep), Some(_)) => {}
            (_, Some(_)) => {
                let answering = matches!(self.focus, OptionsFocus::Confirm(_));
                self.before_trial = (!answering).then(|| self.focus.clone());
                self.asking = Some(Ask::Keep);
                self.focus = OptionsFocus::Confirm(1);
            }
            (Some(Ask::Leave(_)), None) if !self.can_apply() => self.asking = None,
            (Some(Ask::Reset), None) if !self.can_reset() => self.close_reset(),
            _ => {}
        }
        self.asking != asking || self.focus != focus
    }

    /// The text of the two-answer question (reset, leave), then of the keep question; empty:
    /// not up.
    pub(super) fn questions(&self, left: Option<f64>, labels: &ScreenLabels) -> [String; 2] {
        match self.asking {
            None => Default::default(),
            Some(Ask::Reset) => [labels.confirm_reset_page.clone(), String::new()],
            Some(Ask::Leave(_)) => [labels.confirm_leave.clone(), String::new()],
            Some(Ask::Keep) => {
                let seconds = format!("{:.0}", left.unwrap_or_default().ceil());
                let text = labels.confirm_keep.replace("{seconds}", &seconds);
                [String::new(), text]
            }
        }
    }
}
