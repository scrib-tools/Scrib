//! Conditions: criteria combined with all, any and not (dialogue-rules.md "Facts"; the one condition language of every
//! `when` outside dialogue rules too, `docs/roadmaps/life.md` section 3 rule 6).
//!
//! The text form wraps the criterion form ([`Criterion::parse`]): `a and b`, `a or b`, `not a`, and parentheses;
//! `not` binds tighter than `and`, `and` than `or`. `"world.hour >= 20 and (place.kind is tavern or not world.raining = 1)"`.
//! A list of texts is all of them. `and`, `or`, `not` and parentheses are words of the form, never part of a criterion
//! (`<key> is not <id>` stays a criterion: `not` is a word of the form only where a criterion would start).

use super::facts::{FactKey, FactResolver, FactTable, FactValue};
use super::rule::{Criterion, RuleError, Test};

/// Criteria combined with all, any and not.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    /// Every one holds (none: always).
    All(Vec<Condition>),
    /// At least one holds (none: never).
    Any(Vec<Condition>),
    Not(Box<Condition>),
    One(Criterion),
}

impl Default for Condition {
    fn default() -> Self {
        Self::always()
    }
}

impl Condition {
    /// Holds whatever the facts.
    #[must_use]
    pub const fn always() -> Self {
        Self::All(Vec::new())
    }

    /// Whether it holds whatever the facts (no criterion at all).
    #[must_use]
    pub fn is_always(&self) -> bool {
        matches!(self, Self::All(all) if all.is_empty())
    }

    /// Parses one text (module docs), interning its keys.
    ///
    /// # Errors
    /// A malformed condition or criterion, or a key the table refuses.
    pub fn parse(text: &str, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Self, RuleError> {
        let words = words(text);
        let mut parser = Parser { words: &words, at: 0, text };
        let condition = parser.any(table, resolver)?;
        if parser.at != words.len() {
            return Err(RuleError::BadCondition(text.to_owned()));
        }
        Ok(condition)
    }

    /// All of `texts`; the error says which one.
    ///
    /// # Errors
    /// The index of the first text [`Self::parse`] refuses, and why.
    pub fn parse_all<S: AsRef<str>>(
        texts: &[S],
        table: &mut FactTable,
        resolver: &dyn FactResolver,
    ) -> Result<Self, (usize, RuleError)> {
        let all = texts.iter().enumerate().map(|(i, t)| Self::parse(t.as_ref(), table, resolver).map_err(|e| (i, e)));
        let mut all = all.collect::<Result<Vec<_>, _>>()?;
        Ok(if all.len() == 1 { all.remove(0) } else { Self::All(all) })
    }

    /// Whether `text` is well formed, whatever its namespaces (a file's syntax, checked as it is read).
    ///
    /// # Errors
    /// What [`Self::parse`] refuses, but a namespace.
    pub fn check(text: &str) -> Result<(), RuleError> {
        Self::parse(text, &mut FactTable::default(), &AnyNamespace).map(|_| ())
    }

    /// Whether it holds, `read` giving each fact's value.
    pub fn holds(&self, read: &mut dyn FnMut(FactKey) -> FactValue) -> bool {
        match self {
            Self::All(all) => all.iter().all(|c| c.holds(read)),
            Self::Any(any) => any.iter().any(|c| c.holds(read)),
            Self::Not(c) => !c.holds(read),
            Self::One(c) => {
                let value = read(c.key);
                let other = match c.test {
                    Test::CmpFact(_, other) => Some(read(other)),
                    _ => None,
                };
                c.holds(&value, other.as_ref())
            }
        }
    }

    /// Every key it reads, in text order (an `@other` key after its criterion's).
    pub fn keys(&self, out: &mut Vec<FactKey>) {
        match self {
            Self::All(cs) | Self::Any(cs) => cs.iter().for_each(|c| c.keys(out)),
            Self::Not(c) => c.keys(out),
            Self::One(c) => {
                out.push(c.key);
                if let Test::CmpFact(_, other) = c.test {
                    out.push(other);
                }
            }
        }
    }
}

impl Criterion {
    /// Whether it holds for `value` (and, for [`Test::CmpFact`], the other fact's value).
    #[must_use]
    pub fn holds(&self, value: &FactValue, other: Option<&FactValue>) -> bool {
        super::holds(self, value, other)
    }
}

/// Accepts every namespace ([`Condition::check`]).
struct AnyNamespace;

impl FactResolver for AnyNamespace {
    fn resolve(&self, _text: &str) -> Option<u32> {
        Some(0)
    }
}

/// The words of a text: parentheses apart, the rest split on white space.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let mut rest = word;
        while !rest.is_empty() {
            let cut = rest.find(['(', ')']).unwrap_or(rest.len());
            if cut == 0 {
                out.push(&rest[..1]);
                rest = &rest[1..];
            } else {
                out.push(&rest[..cut]);
                rest = &rest[cut..];
            }
        }
    }
    out
}

struct Parser<'a> {
    words: &'a [&'a str],
    at: usize,
    text: &'a str,
}

impl Parser<'_> {
    fn bad(&self) -> RuleError {
        RuleError::BadCondition(self.text.to_owned())
    }

    fn peek(&self) -> Option<&str> {
        self.words.get(self.at).copied()
    }

    fn any(&mut self, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Condition, RuleError> {
        let mut any = vec![self.all(table, resolver)?];
        while self.peek() == Some("or") {
            self.at += 1;
            any.push(self.all(table, resolver)?);
        }
        Ok(if any.len() == 1 { any.remove(0) } else { Condition::Any(any) })
    }

    fn all(&mut self, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Condition, RuleError> {
        let mut all = vec![self.unary(table, resolver)?];
        while self.peek() == Some("and") {
            self.at += 1;
            all.push(self.unary(table, resolver)?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Condition::All(all) })
    }

    fn unary(&mut self, table: &mut FactTable, resolver: &dyn FactResolver) -> Result<Condition, RuleError> {
        match self.peek() {
            Some("not") => {
                self.at += 1;
                Ok(Condition::Not(Box::new(self.unary(table, resolver)?)))
            }
            Some("(") => {
                self.at += 1;
                let inner = self.any(table, resolver)?;
                if self.peek() != Some(")") {
                    return Err(self.bad());
                }
                self.at += 1;
                Ok(inner)
            }
            _ => {
                let start = self.at;
                while self.peek().is_some_and(|w| !matches!(w, "and" | "or" | "(" | ")")) {
                    self.at += 1;
                }
                if self.at == start {
                    return Err(self.bad());
                }
                Ok(Condition::One(Criterion::parse(&self.words[start..self.at].join(" "), table, resolver)?))
            }
        }
    }
}
