//! The mods of the start page (`start_page.rs`): what its rows show and which buttons they have. Plain rows of its own and not those of
//! `sf_mods`: other mods are told by name here, and a host may have its mods from elsewhere.

use crate::start_labels::StartLabels;
use crate::start_page::StartAct;

/// One mod. What names another mod is that one's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "a view's model: each is a mark of its own")]
pub struct StartMod {
    pub id: String,
    pub name: String,
    pub version: String,
    pub about: String,
    pub files: usize,
    pub on: bool,
    /// Come since the last save.
    pub new: bool,
    /// It is chosen and no longer in the folder.
    pub missing: bool,
    /// Mods it needs that are off.
    pub needs: Vec<String>,
    /// Mods it needs that are not there.
    pub absent: Vec<String>,
    /// Mods that are on and that it does not run with.
    pub refuses: Vec<String>,
    /// Mods that win a file of it.
    pub loses_to: Vec<String>,
    /// Why it cannot be loaded.
    pub errors: Vec<String>,
    /// What of it the game does nothing with.
    pub unused: Vec<String>,
    /// The page asks before it switches this one on: much of it is unused.
    pub asks: bool,
    /// The mods of a download with several, as they load: this row stands for all of them and opens. Its id is no mod's.
    pub parts: Vec<StartMod>,
}

/// The mods page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartMods {
    /// As they load: the lower one wins.
    pub rows: Vec<StartMod>,
    /// Something is not saved.
    pub changed: bool,
    /// The game has to be prepared for the mods as they are here.
    pub prepare: bool,
    /// The list is not read yet, or could not be: nothing in it can be changed.
    pub locked: bool,
}

impl StartMods {
    pub(crate) fn acts(row: &StartMod) -> Vec<StartAct> {
        let last = if row.parts.is_empty() { StartAct::About } else { StartAct::Parts };
        [StartAct::Switch, StartAct::Up, StartAct::Down, last].map(|act| act(row.id.clone())).into()
    }

    pub(crate) fn get(&self, id: &str) -> Option<&StartMod> {
        self.rows.iter().flat_map(|r| std::iter::once(r).chain(&r.parts)).find(|r| r.id == id)
    }

    /// Nothing is over or under it, in its download or in the list.
    pub(crate) fn at_end(&self, id: &str, down: bool) -> bool {
        let rows = self.rows.iter().map(|r| &r.parts).find(|parts| parts.iter().any(|p| p.id == id)).unwrap_or(&self.rows);
        (if down { rows.last() } else { rows.first() }).is_none_or(|r| r.id == id)
    }
}

/// A list of names in `text`; nothing when there are none.
fn named(text: &str, names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| text.replace("{mods}", &names.join(", ")))
}

impl StartLabels {
    pub(crate) fn mark(&self, row: &StartMod) -> String {
        if row.missing {
            self.mod_missing.clone()
        } else if row.new {
            self.mod_new.clone()
        } else {
            String::new()
        }
    }

    /// What keeps `row` or some of it from running, a line each. One that is off harms nothing, but one that asks says why it is off.
    /// `asking`: it waits for the second press. `open`: its parts are shown and tell theirs themselves.
    pub(crate) fn mod_problems(&self, row: &StartMod, asking: bool, open: bool) -> String {
        let ask = asking.then(|| self.mod_ask.clone());
        if !row.parts.is_empty() {
            let mut lines: Vec<String> = Vec::new();
            for part in row.parts.iter().filter(|p| !open && (p.on || !row.on && p.asks) || asking && p.asks) {
                let told = self.mod_problems(part, false, false);
                lines.extend(told.lines().filter(|l| !lines.iter().any(|have| have == l)).map(str::to_owned).collect::<Vec<_>>());
            }
            return lines.into_iter().chain(ask).collect::<Vec<_>>().join("\n");
        }
        if !row.on {
            return row.unused.iter().filter(|_| row.asks).cloned().chain(ask).collect::<Vec<_>>().join("\n");
        }
        let named = [named(&self.mod_absent, &row.absent), named(&self.mod_needs, &row.needs), named(&self.mod_refuses, &row.refuses)];
        named.into_iter().flatten().chain(row.errors.iter().chain(&row.unused).cloned()).collect::<Vec<_>>().join("\n")
    }

    /// How many of its parts are on.
    pub(crate) fn mod_parts(&self, row: &StartMod) -> String {
        let on = row.parts.iter().filter(|p| p.on).count();
        self.mod_parts_on.replace("{on}", &on.to_string()).replace("{n}", &row.parts.len().to_string())
    }

    pub(crate) fn mod_details(&self, row: &StartMod) -> String {
        let version = (!row.version.is_empty()).then(|| self.mod_version.replace("{version}", &row.version));
        let about = Some(row.about.clone()).filter(|a| !a.is_empty());
        let files = Some(self.mod_files.replace("{n}", &row.files.to_string()));
        // Of one that is on, or asks, it stands among its problems.
        let unused = (!row.on && !row.asks && !row.unused.is_empty()).then(|| row.unused.join("\n"));
        [version, about, files, named(&self.mod_loses, &row.loses_to), unused].into_iter().flatten().collect::<Vec<_>>().join("\n")
    }
}
