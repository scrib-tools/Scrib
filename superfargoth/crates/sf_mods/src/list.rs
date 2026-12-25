//! [`ModList`]: the installed mods as a player sees them, switched on and off and put in order, over one [`Profile`]
//! (mods.md "The mods page"). Nothing is written: [`ModList::apply`] puts the page's state into the profile, the host saves it.
//!
//! The rules are those of Hookshot's builder (`builder/HookshotBuilder/ModList.cs` at 38b90dfe7, GPL-3.0-or-later): the lower of two mods wins a
//! file both have; a mod put into the folder is new and switched on; reading the folder again keeps what was changed on the page.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use sf_vfs::VfsPath;

use crate::repo::is_mod;
use crate::archive::{is_archive, unpack};
use crate::{ContentAdapter, IssueKind, ModId, ModManifest, ModRepository, Profile, Severity, resolve_load_order};

/// One mod of a [`ModList`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "a row of a list: each is a mark of its own")]
pub struct ModRow {
    pub id: ModId,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Its folder; none for one an adapter made of the game's own files.
    pub folder: Option<PathBuf>,
    pub on: bool,
    /// Nobody has decided about it yet.
    pub new: bool,
    /// The profile names it and it is not there.
    pub missing: bool,
    pub files: usize,
    /// Mods it needs that are off or not there.
    pub needs: Vec<ModId>,
    /// Those of them that are not there at all, by the names a player knows ([`ModManifest::names`]).
    pub absent: Vec<String>,
    /// Mods that are on and it refuses to run with.
    pub refuses: Vec<ModId>,
    /// Mods that load after it and win a file it has too.
    pub loses_to: Vec<ModId>,
    /// Why it cannot load, in the report's words.
    pub errors: Vec<String>,
    /// What of it this game does nothing with.
    pub unused: Vec<String>,
    /// So much of it is unused that a page asks before it switches it on ([`IssueKind::NotUsed`]).
    pub asks: bool,
    /// The folder of a download that holds more than this mod.
    pub download: Option<PathBuf>,
    /// Made by an adapter of the game's own files.
    adapter: Option<String>,
}

/// What [`ModList::refresh`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModChanges {
    pub added: Vec<ModId>,
    pub gone: Vec<ModId>,
}

/// Whether a mod nobody has decided about is on; none: it is no folder of the player's. A folder was put there to be used. One that needs
/// another of the same folder is a choice in it, often an alternative to the next: the player makes it, unless it is the only one. So is a part ([`ModManifest::choice`]), and one that asks ([`ModRow::asks`]).
fn new_is_on(repo: &ModRepository, manifest: &ModManifest) -> Option<bool> {
    let root = manifest.root.as_ref()?;
    let leans = |m: &ModManifest| m.dependencies.keys().any(|d| repo.get(d).is_some_and(|other| other.root.as_ref() == Some(root)));
    let rivals = || repo.manifests().iter().filter(|m| m.id != manifest.id && m.root.as_ref() == Some(root) && !m.choice && leans(m)).count();
    let doubt = |id: &ModId| repo.issues.iter().any(|i| i.mod_id.as_ref() == Some(id) && matches!(i.kind, IssueKind::NotUsed { asks: true, .. }));
    // What needs the one in doubt waits with it.
    let waits = doubt(&manifest.id) || manifest.dependencies.keys().any(|d| doubt(d) && repo.get(d).is_some_and(|m| m.root.as_ref() == Some(root)));
    Some(!waits && !manifest.choice && (!leans(manifest) || rivals() == 0))
}

/// Module docs.
#[derive(Clone, Debug, Default)]
pub struct ModList {
    /// First to last as they load, the fixed ones in their places.
    rows: Vec<ModRow>,
    files: BTreeMap<ModId, HashSet<VfsPath>>,
    /// The host's own: not for a page.
    fixed: BTreeSet<ModId>,
    saved: Vec<(ModId, bool)>,
    /// Which mods of a download were on when all of it was switched off, by its folder.
    rested: BTreeMap<PathBuf, Vec<ModId>>,
}

impl ModList {
    /// The mods of `repo` as `profile` has them. `fixed`: the host's own, which stay in the profile where they are and which
    /// [`Self::rows`] leaves out.
    #[must_use]
    pub fn new(repo: &ModRepository, profile: &Profile, fixed: impl IntoIterator<Item = ModId>) -> Self {
        let mut list = Self { fixed: fixed.into_iter().collect(), ..Self::default() };
        let mut order = profile.enabled.clone();
        let known: BTreeSet<&ModId> = profile.known.iter().chain(&profile.enabled).collect();
        merge(&mut order, &profile.known);
        list.fill(repo, &order, |id, fresh| {
            // The game's own files that no profile names are off on purpose.
            let new = fresh.is_some() && !known.contains(id);
            (profile.enabled.contains(id) || (new && fresh == Some(true)), new)
        });
        list.saved = list.state();
        // A new one is on, and nobody has kept that yet.
        for (id, on) in &mut list.saved {
            *on &= profile.enabled.contains(id);
        }
        list
    }

    /// Rows for `order`, then those of `repo` it does not name. `state` says of an id, with its [`new_is_on`], whether it is on and new.
    fn fill(&mut self, repo: &ModRepository, order: &[ModId], state: impl Fn(&ModId, Option<bool>) -> (bool, bool)) {
        self.rows.clear();
        self.files.clear();
        for id in order {
            let (on, new) = state(id, repo.get(id).and_then(|m| new_is_on(repo, m)));
            if repo.get(id).is_some() || on {
                let row = self.row(repo, id, on, new);
                self.rows.push(row);
            }
        }
        for manifest in repo.manifests() {
            if self.rows.iter().any(|r| r.id == manifest.id) {
                continue;
            }
            let (on, new) = state(&manifest.id, new_is_on(repo, manifest));
            let row = self.row(repo, &manifest.id, on, new);
            // One more of an adapter's comes behind its others, or before the first folder; a folder last.
            let beside = |r: &ModRow| !self.fixed.contains(&r.id) && r.adapter.is_some() && r.adapter == row.adapter;
            let folder = |r: &ModRow| row.adapter.is_some() && r.adapter.is_none();
            let behind = self.rows.iter().rposition(beside).map(|i| i + 1);
            let at = behind.or_else(|| self.rows.iter().position(folder)).unwrap_or(self.rows.len());
            self.rows.insert(at, row);
        }
        self.look(repo);
    }

    fn row(&mut self, repo: &ModRepository, id: &ModId, on: bool, new: bool) -> ModRow {
        let manifest = repo.get(id);
        let mut files = HashSet::new();
        for root in repo.roots(id) {
            root.visit_files(&mut |path| _ = files.insert(path));
        }
        let errors = repo.issues.iter().filter(|i| i.mod_id.as_ref() == Some(id) && i.severity() == Severity::Error);
        let unused = repo.issues.iter().filter(|i| i.mod_id.as_ref() == Some(id) && matches!(i.kind, IssueKind::NotUsed { .. }));
        let row = ModRow {
            id: id.clone(),
            name: manifest.map_or_else(|| id.to_string(), |m| m.name.clone()),
            version: manifest.map(|m| m.version.to_string()).unwrap_or_default(),
            description: manifest.map(|m| m.description.trim().to_owned()).unwrap_or_default(),
            folder: manifest.and_then(|m| m.root.clone()),
            on,
            new,
            missing: manifest.is_none(),
            files: files.len(),
            needs: Vec::new(),
            absent: Vec::new(),
            refuses: Vec::new(),
            loses_to: Vec::new(),
            errors: errors.map(|i| i.kind.to_string()).collect(),
            asks: unused.clone().any(|i| matches!(i.kind, IssueKind::NotUsed { asks: true, .. })),
            unused: unused.map(|i| i.kind.to_string()).collect(),
            download: repo.download(id).map(Path::to_path_buf),
            adapter: manifest.filter(|m| m.root.is_none()).and_then(|m| m.adapter.clone()),
        };
        self.files.insert(id.clone(), files);
        row
    }

    /// What the switches and the order mean for each other. Call it after a change ([`Self::set`], [`Self::shift`]).
    pub fn look(&mut self, repo: &ModRepository) {
        let on: Vec<ModId> = self.rows.iter().filter(|r| r.on && !r.missing).map(|r| r.id.clone()).collect();
        // What a mod declares about its place comes before the player's order; without a valid order theirs is all there is.
        let order = resolve_load_order(repo.manifests(), &on).map_or_else(|_| on.clone(), |o| o.iter().map(|m| m.id.clone()).collect());
        for row in &mut self.rows {
            let Some(manifest) = repo.get(&row.id) else { continue };
            let fits = |id: &ModId, wants: &semver::VersionReq| on.contains(id) && repo.get(id).is_some_and(|m| wants.matches(&m.version));
            row.needs = manifest.dependencies.iter().filter(|(id, wants)| !fits(id, wants)).map(|(id, _)| id.clone()).collect();
            let absent = row.needs.iter().filter(|id| repo.get(id).is_none());
            row.absent = absent.map(|id| manifest.names.get(id).cloned().unwrap_or_else(|| id.to_string())).collect();
            row.refuses = manifest.conflicts.iter().filter(|(id, wants)| fits(id, wants)).map(|(id, _)| id.clone()).collect();
            let later = order.iter().skip_while(|id| **id != row.id).skip(1);
            let own = &self.files[&row.id];
            row.loses_to = later.filter(|id| !own.is_disjoint(&self.files[*id])).cloned().collect();
        }
    }

    fn state(&self) -> Vec<(ModId, bool)> {
        self.rows.iter().map(|r| (r.id.clone(), r.on)).collect()
    }

    /// The player's mods, first to load first: the lower one wins.
    pub fn rows(&self) -> impl Iterator<Item = &ModRow> {
        self.rows.iter().filter(|r| !self.fixed.contains(&r.id))
    }

    /// Whether [`Self::apply`] would change the profile.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.state() != self.saved
    }

    /// Switches a mod on or off. Returns whether that changed it.
    pub fn set(&mut self, id: &ModId, on: bool, repo: &ModRepository) -> bool {
        if self.fixed.contains(id) {
            return false;
        }
        let Some(row) = self.rows.iter_mut().find(|r| r.id == *id && r.on != on) else { return false };
        row.on = on;
        self.look(repo);
        true
    }

    /// The places in the list of what a page shows, in blocks: the mods of one download that stand together, or one mod.
    fn blocks(&self) -> Vec<Vec<usize>> {
        let mut blocks: Vec<Vec<usize>> = Vec::new();
        for (i, row) in self.rows.iter().enumerate().filter(|(_, r)| !self.fixed.contains(&r.id)) {
            match blocks.last_mut() {
                Some(block) if row.download.is_some() && self.rows[block[0]].download == row.download => block.push(i),
                _ => blocks.push(vec![i]),
            }
        }
        blocks
    }

    /// The player's mods in blocks: those of one download that stand together, else one alone.
    #[must_use]
    pub fn downloads(&self) -> Vec<Vec<&ModRow>> {
        self.blocks().into_iter().map(|block| block.into_iter().map(|i| &self.rows[i]).collect()).collect()
    }

    /// Switches the whole download off that the mod `id` stands in, or on again: what was on before, else what is on in a new one, else the
    /// first. Returns whether that changed something.
    pub fn set_download(&mut self, id: &ModId, on: bool, repo: &ModRepository) -> bool {
        let Some(block) = self.blocks().into_iter().find(|b| b.iter().any(|&i| self.rows[i].id == *id)) else { return false };
        let Some(folder) = self.rows[block[0]].download.clone() else { return self.set(id, on, repo) };
        let mut wanted: Vec<ModId> = Vec::new();
        if on {
            let here = |ids: &[ModId]| block.iter().map(|&i| &self.rows[i].id).filter(|id| ids.contains(id)).cloned().collect::<Vec<_>>();
            wanted = self.rested.get(&folder).map(|ids| here(ids)).unwrap_or_default();
            if wanted.is_empty() {
                // One that asks was asked about: it counts as one that does not.
                wanted = block.iter().map(|&i| &self.rows[i].id).filter(|id| repo.get(id).is_some_and(|m| !m.choice)).cloned().collect();
                let leans = |id: &ModId| repo.get(id).is_some_and(|m| m.dependencies.keys().any(|d| wanted.contains(d)));
                let leaning: Vec<ModId> = wanted.iter().filter(|id| leans(id)).cloned().collect();
                if leaning.len() > 1 {
                    // Several on the same ground are a choice, as in a new download.
                    wanted.retain(|id| !leaning.contains(id));
                }
            }
            if wanted.is_empty() {
                wanted.push(self.rows[block[0]].id.clone());
            }
        } else {
            let rest = block.iter().filter(|&&i| self.rows[i].on).map(|&i| self.rows[i].id.clone()).collect();
            self.rested.insert(folder, rest);
        }
        let mut changed = false;
        for i in block {
            let to = wanted.contains(&self.rows[i].id);
            // Switched on, what the player has on already stays.
            if self.rows[i].on != to && (!on || to) {
                self.rows[i].on = to;
                changed = true;
            }
        }
        self.look(repo);
        changed
    }

    /// Changes places with the next mod a page shows, `down` or up; the host's own between them stay. One of a download stays in it, and
    /// one beside a download goes past all of it. Returns whether it moved.
    pub fn shift(&mut self, id: &ModId, down: bool, repo: &ModRepository) -> bool {
        let blocks = self.blocks();
        let Some(block) = blocks.iter().find(|b| b.iter().any(|&i| self.rows[i].id == *id)) else { return false };
        if block.len() == 1 {
            return self.shift_download(id, down, repo);
        }
        let Some(at) = block.iter().position(|&i| self.rows[i].id == *id) else { return false };
        let Some(&other) = block.get(if down { at + 1 } else { at.wrapping_sub(1) }) else { return false };
        self.rows.swap(block[at], other);
        self.look(repo);
        true
    }

    /// [`Self::shift`] of the whole download the mod `id` stands in.
    pub fn shift_download(&mut self, id: &ModId, down: bool, repo: &ModRepository) -> bool {
        let mut blocks = self.blocks();
        let places = blocks.concat();
        let Some(at) = blocks.iter().position(|b| b.iter().any(|&i| self.rows[i].id == *id)) else { return false };
        let other = if down { at + 1 } else { at.wrapping_sub(1) };
        if other >= blocks.len() {
            return false;
        }
        blocks.swap(at, other);
        let rows: Vec<ModRow> = blocks.concat().into_iter().map(|i| self.rows[i].clone()).collect();
        for (place, row) in places.into_iter().zip(rows) {
            self.rows[place] = row;
        }
        self.look(repo);
        true
    }

    /// The mods folder read again: what was changed here stays, a new mod comes in switched on, one that is gone leaves.
    pub fn refresh(&mut self, repo: &ModRepository) -> ModChanges {
        let before = std::mem::take(&mut self.rows);
        let order: Vec<ModId> = before.iter().filter(|r| r.missing || repo.get(&r.id).is_some()).map(|r| r.id.clone()).collect();
        self.fill(repo, &order, |id, fresh| {
            before.iter().find(|r| r.id == *id).map_or((fresh == Some(true), fresh.is_some()), |r| (r.on, r.new))
        });
        let ids = |rows: &[ModRow], other: &[ModRow]| {
            rows.iter().filter(|r| !other.iter().any(|o| o.id == r.id)).map(|r| r.id.clone()).collect::<Vec<_>>()
        };
        ModChanges { added: ids(&self.rows, &before), gone: ids(&before, &self.rows) }
    }

    /// Takes over what the player changed in `old` and did not save: its switches, and its order of the mods both lists show. For a list made
    /// anew because the host's own files are others; the same files read again are for [`Self::refresh`].
    pub fn carry_over(&mut self, old: &Self, repo: &ModRepository) {
        if !old.changed() {
            return;
        }
        for was in old.rows() {
            // A new one is not saved as it is shown.
            let switched = was.new || !old.saved.contains(&(was.id.clone(), was.on));
            if let Some(row) = self.rows.iter_mut().find(|r| switched && r.id == was.id) {
                row.on = was.on;
            }
        }
        let place = |id: &ModId| old.rows().position(|o| o.id == *id);
        let shared: Vec<usize> = (0..self.rows.len()).filter(|&i| !self.fixed.contains(&self.rows[i].id) && place(&self.rows[i].id).is_some()).collect();
        let mut rows: Vec<ModRow> = shared.iter().map(|&i| self.rows[i].clone()).collect();
        rows.sort_by_key(|r| place(&r.id));
        for (i, row) in shared.into_iter().zip(rows) {
            self.rows[i] = row;
        }
        self.look(repo);
    }

    /// Puts the switches and the order into `profile`; the rest of it stays. Every mod shown is known from now on.
    pub fn apply(&mut self, profile: &mut Profile) {
        self.rows.retain(|r| r.on || !r.missing);
        self.rows.iter_mut().for_each(|r| r.new = false);
        profile.enabled = self.rows.iter().filter(|r| r.on).map(|r| r.id.clone()).collect();
        profile.known = self.rows.iter().map(|r| r.id.clone()).collect();
        self.saved = self.state();
    }
}

/// Puts what `order` lacks of `known` behind the one it follows there.
fn merge(order: &mut Vec<ModId>, known: &[ModId]) {
    let mut at = 0;
    for id in known {
        let there = order.iter().position(|o| o == id);
        if there.is_none() {
            order.insert(at, id.clone());
        }
        at = there.unwrap_or(at) + 1;
    }
}

/// What [`add_mods`] did, by folder name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddedMods {
    pub added: Vec<String>,
    /// A folder of that name was there already and stays as it is.
    pub there: Vec<String>,
}

/// Copies `from` into `mods`: a folder that is a mod ([`is_mod`]), else each mod directly in it; an archive is unpacked into a folder of its name.
/// A mod arrives whole or not at all.
///
/// # Errors
/// Something could not be read or written, or the archive holds no mod; the mods copied before it stay.
pub fn add_mods(from: &Path, mods: &Path, adapters: &[&dyn ContentAdapter]) -> std::io::Result<AddedMods> {
    let from = from.canonicalize()?;
    std::fs::create_dir_all(mods)?;
    let mods = mods.canonicalize()?;
    let mut sources = if from.is_file() || (is_mod(&from, adapters) && !holds_mods(&from, adapters)) {
        vec![from]
    } else {
        std::fs::read_dir(&from)?.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir() && is_mod(p, adapters)).collect()
    };
    sources.sort();
    // Beside the mods folder, where no scan looks; what a copy that broke off left there goes first.
    let part = mods.with_extension("part");
    let mut done = AddedMods::default();
    for source in sources {
        let archive = source.is_file();
        let Some(name) = (if archive { source.file_stem() } else { source.file_name() }) else { continue };
        let target = mods.join(name);
        let shown = name.to_string_lossy().into_owned();
        if target.exists() {
            done.there.push(shown);
            continue;
        }
        if mods.starts_with(&source) {
            return Err(std::io::Error::other(format!("{shown} holds the mods folder itself")));
        }
        if part.exists() {
            std::fs::remove_dir_all(&part)?;
        }
        let copied = if archive { unpack(&source, &part).and_then(|()| check(&part, adapters)) } else { copy_tree(&source, &part) };
        if let Err(e) = copied {
            // The first failure is the one to tell; what stays goes before the next copy.
            let _ = std::fs::remove_dir_all(&part);
            return Err(e);
        }
        std::fs::rename(&part, &target)?;
        done.added.push(shown);
    }
    Ok(done)
}

/// Adds the archives that lie in the mods folder itself, each once: one with a folder of its name beside it is done. Returns what could not be
/// added, in words.
pub fn add_archives(mods: &Path, adapters: &[&dyn ContentAdapter]) -> Vec<String> {
    let files = std::fs::read_dir(mods).into_iter().flatten().filter_map(Result::ok).map(|e| e.path());
    let mut archives: Vec<PathBuf> = files.filter(|p| p.is_file() && is_archive(p) && !p.with_extension("").is_dir()).collect();
    archives.sort();
    let told = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    archives.iter().filter_map(|p| add_mods(p, mods, adapters).err().map(|e| format!("{}: {e}", told(p)))).collect()
}

/// Whether the unpacked `folder` is a mod; else what is known of the reason.
fn check(folder: &Path, adapters: &[&dyn ContentAdapter]) -> std::io::Result<()> {
    if is_mod(folder, adapters) {
        return Ok(());
    }
    let unused = crate::repo::folder_issues(folder, adapters);
    let words = if unused.is_empty() { "no mod was found in it".to_owned() } else { unused.iter().map(|i| i.kind.to_string()).collect::<Vec<_>>().join("; ") };
    Err(std::io::Error::new(std::io::ErrorKind::InvalidData, words))
}

/// Whether `folder` is where downloads lie, and not one download with parts: more than one folder in it is a mod, and none is numbered.
fn holds_mods(folder: &Path, adapters: &[&dyn ContentAdapter]) -> bool {
    let folders = || std::fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir());
    !folder.join(crate::MANIFEST_FILE).is_file()
        && !folders().any(|p| p.file_name().is_some_and(|n| is_numbered(&n.to_string_lossy())))
        && folders().filter(|p| is_mod(p, adapters)).count() > 1
        && crate::repo::is_split(folder, adapters)
}

/// Whether a folder is named as a part of a download is: `00 Core`.
#[must_use]
pub fn is_numbered(name: &str) -> bool {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    name.len() - rest.len() >= 2 && rest.starts_with([' ', '_', '-', '.'])
}

/// Links are left out: they could lead back into the tree.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
