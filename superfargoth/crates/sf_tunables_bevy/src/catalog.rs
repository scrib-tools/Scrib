//! Every tunable a game can have, known without starting it ([`Catalog`]): a command without a window (an index, a bake,
//! the check of a `--set` before a long run) reads names, defaults and ranges from here. The game hands in the lists its
//! crates declare; a run reports what it registers and no list holds ([`Catalog::uncatalogued`]).
//!
//! [`run_overrides`] is what a run was given, weakest first: the user's file, `--tunables` files, `--set`.

use std::path::{Path, PathBuf};

use sf_tunables::{AnyDef, SetBy};

use crate::overrides::{Override, OverrideSet, apply_overrides, parse_file, parse_set};

/// A crate's name and the `TUNABLES` list it declares.
pub type TunableList = (&'static str, &'static [&'static dyn AnyDef]);

/// The tunables of a game, each with the crate that declares it. One listed twice counts once, the first one.
#[derive(Clone, Default)]
pub struct Catalog(Vec<(&'static str, &'static dyn AnyDef)>);

impl Catalog {
    pub fn new(lists: &[TunableList]) -> Self {
        Self(lists.iter().flat_map(|(krate, defs)| defs.iter().map(move |d| (*krate, *d))).collect())
    }

    /// More of them, for defs that are in no `TUNABLES` list (one per row of a table).
    #[must_use]
    pub fn with(mut self, krate: &'static str, defs: impl IntoIterator<Item = &'static dyn AnyDef>) -> Self {
        self.0.extend(defs.into_iter().map(|d| (krate, d)));
        self
    }

    /// Each with the crate that declares it, in order; one listed twice comes twice.
    pub fn defs(&self) -> impl Iterator<Item = (&'static str, &'static dyn AnyDef)> + '_ {
        self.0.iter().copied()
    }

    /// All of them in a fresh store, at their defaults.
    pub fn store(&self) -> Result<sf_tunables::Tunables, String> {
        let mut store = sf_tunables::Tunables::default();
        for (krate, def) in &self.0 {
            if store.id(def.name()).is_none() {
                store.register_any(*def).map_err(|e| format!("{krate}: {}: {e}", def.name()))?;
            }
        }
        Ok(store)
    }

    /// The store of a command without a window: the defaults, then `sets`. An unknown name or a bad value is an error, as
    /// in a run.
    pub fn store_with(&self, sets: &[OverrideSet]) -> Result<sf_tunables::Tunables, String> {
        let mut store = self.store()?;
        for s in sets {
            let refused = apply_overrides(&mut store, &s.overrides, SetBy::CommandLine, Some(&s.origin));
            if let Some(r) = refused.first() {
                return Err(format!("{}: tunable override refused: {r}", s.origin));
            }
        }
        Ok(store)
    }

    /// Checks a `--set` before a long run starts: its shape, `name=value`, and the value itself ([`Self::check_value`]).
    pub fn check_set(&self, arg: &str) -> Result<(), String> {
        let set = parse_set(arg).map_err(|e| e.to_string())?;
        self.check_value(&set.name, &set.value).map_err(|e| format!("--set {arg}: {e}"))
    }

    /// Refuses a value text that tunable `name` does not take. A name not in here (a feature switch) is left to the run.
    pub fn check_value(&self, name: &str, value: &str) -> Result<(), String> {
        let mut store = self.store()?;
        let Some(id) = store.id(name) else { return Ok(()) };
        store.set_text_by(id, value, SetBy::CommandLine).map(|_| ())
    }

    /// Registered tunables declared with `def!` (they carry a source location) that no list holds. Console variables (no
    /// location) are not defs.
    pub fn uncatalogued(&self, tunables: &sf_tunables::Tunables) -> Vec<String> {
        tunables
            .iter()
            .filter(|(_, t)| t.meta().location.is_some())
            .filter(|(_, t)| !self.0.iter().any(|(_, d)| d.name() == t.name()))
            .map(|(_, t)| t.name().to_owned())
            .collect()
    }
}

/// A run's override sets, weakest first: the user dev file (interactive runs only: `bench` false,
/// and only if it exists), each `--tunables` file in order, then `--set` (on the same layer a
/// later set wins). A bad `--set`, an unreadable or malformed file is an error.
pub fn run_overrides(set: &[String], files: &[PathBuf], bench: bool, user_file: Option<&Path>) -> Result<Vec<OverrideSet>, String> {
    let mut sets = Vec::new();
    let read = |path: &Path| -> Result<Vec<Override>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("--tunables {}: {e}", path.display()))?;
        parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))
    };
    if let Some(path) = user_file.filter(|p| !bench && p.is_file()) {
        sets.push(OverrideSet { origin: format!("user file {}", path.display()), overrides: read(path)? });
    }
    for path in files {
        sets.push(OverrideSet { origin: format!("file {}", path.display()), overrides: read(path)? });
    }
    if !set.is_empty() {
        let overrides = set.iter().map(|a| parse_set(a).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        sets.push(OverrideSet { origin: "--set".to_owned(), overrides });
    }
    Ok(sets)
}

/// `name=value (layer: note)` for every tunable not at its default, sorted; `none` when all are.
pub fn non_default_label(tunables: &sf_tunables::Tunables) -> String {
    let parts: Vec<String> = tunables
        .rows()
        .into_iter()
        .filter(|r| r.set_by != SetBy::Default.describe())
        .map(|r| match r.note {
            Some(n) => format!("{}={} ({}: {n})", r.name, r.value, r.set_by),
            None => format!("{}={} ({})", r.name, r.value, r.set_by),
        })
        .collect();
    if parts.is_empty() { "none".to_owned() } else { parts.join("; ") }
}
