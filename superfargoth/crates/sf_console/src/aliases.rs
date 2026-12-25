//! Other names for commands, from a file: a game's or a mod's own words for what the console
//! already does. The records arrive with the content, after the commands are registered.
//!
//! A command's own [`CommandSpec::alias`](crate::CommandSpec::alias) is for short forms that
//! belong to it everywhere; a name out of one game goes here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Console, did_you_mean, split};

/// Record kind: another name for a command. The id is the name, one word.
pub const ALIAS_KIND: &str = "sf.console.alias";

/// An [`ALIAS_KIND`] record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasRecord {
    /// What runs instead of the name: one command or variable, with arguments if it needs any.
    /// What is typed after the name follows it.
    pub runs: String,
}

/// Lowercase name -> what runs.
pub(crate) type Aliases = BTreeMap<String, String>;

impl<C> Console<C> {
    /// Replaces the names from files with `list` (`(name, runs)`; the variables must be in the
    /// console). A command or variable keeps its name against them, and one of them can't run
    /// another. Returns what was refused and why; the rest works.
    pub fn set_aliases(&mut self, list: impl IntoIterator<Item = (String, String)>) -> Vec<String> {
        self.aliases.clear();
        let mut refused = Vec::new();
        for (name, runs) in list {
            let name = name.to_ascii_lowercase();
            match self.check_alias(&name, &runs) {
                Ok(()) => {
                    self.aliases.insert(name, runs.trim().to_owned());
                }
                Err(why) => refused.push(format!("{ALIAS_KIND} {name}: {why}; ignored")),
            }
        }
        refused
    }

    fn check_alias(&self, name: &str, runs: &str) -> Result<(), String> {
        let words = split(name);
        if words.len() != 1 || words[0].tokens.len() != 1 || words[0].tokens[0].text != name {
            return Err("the name is not one plain word".to_owned());
        }
        if self.target(name).is_some() {
            return Err("already a command or variable".to_owned());
        }
        let commands = split(runs);
        let [command] = commands.as_slice() else {
            return Err("runs more than one command".to_owned());
        };
        let Some(first) = command.tokens.first() else {
            return Err("runs nothing".to_owned());
        };
        if command.tokens.iter().any(|t| t.unterminated) {
            return Err(format!("{runs}: a quote is not closed"));
        }
        if self.target(&first.text.to_ascii_lowercase()).is_none() {
            let close = did_you_mean(&self.suggestions(&first.text));
            return Err(format!("{:?} is no command or variable{close}", first.text));
        }
        Ok(())
    }

    /// The line `line` stands for when the word at `start..end` is a name from a file.
    pub(crate) fn expand(&self, line: &str, start: usize, end: usize) -> Option<(String, usize)> {
        let runs = self
            .aliases
            .get(&line[start..end].trim_matches('"').to_ascii_lowercase())?;
        Some((
            format!("{}{runs}{}", &line[..start], &line[end..]),
            runs.len(),
        ))
    }
}
