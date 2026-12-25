//! Hot-reload routing (mods.md "Hot reload"): what a batch of winning VFS
//! changes means for a loaded profile.

use sf_vfs::{VfsChange, VfsPath};

use crate::adapter::record_folder;
use crate::native::is_tunables_file;
use crate::{LoadedProfile, ModId};

/// Script file extensions (`scripts/<mod>/...`).
const SCRIPT_EXTENSIONS: [&str; 2] = ["luau", "lua"];

/// A batch of winning changes ([`sf_vfs::Vfs::rebuild`]) sorted by consumer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HotReloadPlan {
    /// Script files under `scripts/`: the script runtime reloads every context
    /// that runs them or `require`s them as a dependency library.
    pub scripts: Vec<VfsPath>,
    /// Record files of loaded mods: the record step re-runs
    /// ([`LoadedProfile::reload_records`]).
    pub records: Vec<(ModId, VfsPath)>,
    /// Stylesheets (`ui.styles`): the UI composer re-imports them.
    pub styles: Vec<(ModId, VfsPath)>,
    /// Everything else: assets loaded by path (the asset server reloads
    /// them from its source events) and bake inputs (the host decides).
    pub assets: Vec<VfsChange>,
}

impl HotReloadPlan {
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty() && self.records.is_empty() && self.styles.is_empty() && self.assets.is_empty()
    }
}

impl LoadedProfile {
    /// Routes winning changes to their consumers. A file in a mod's record folder is a record file
    /// even if it was not there when the profile loaded. Several mods may have the same folder: the
    /// change belongs to the one that had the file, else (a new file) to the last of them; the
    /// record step re-runs for every mod either way.
    pub fn route(&self, changes: &[VfsChange]) -> HotReloadPlan {
        let declared = |pick: fn(&crate::ModManifest) -> &Vec<String>, path: &VfsPath| {
            self.mods.iter().find_map(|m| {
                pick(&m.manifest).iter().any(|p| VfsPath::new(p).is_ok_and(|p| p == *path)).then(|| m.id().clone())
            })
        };
        let mut plan = HotReloadPlan::default();
        for change in changes {
            let path = &change.path;
            if let Some(owner) = declared(|m| &m.content.records, path).or_else(|| self.record_folder_owner(path)) {
                plan.records.push((owner, path.clone()));
            } else if let Some(owner) = declared(|m| &m.ui.styles, path) {
                plan.styles.push((owner, path.clone()));
            } else if path.as_str().starts_with("scripts/")
                && path.extension().is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e))
            {
                plan.scripts.push(path.clone());
            } else {
                plan.assets.push(change.clone());
            }
        }
        plan
    }

    /// The mod a file in a record folder, or a tunables file (every mod may have those), belongs to
    /// ([`Self::route`]).
    fn record_folder_owner(&self, path: &VfsPath) -> Option<ModId> {
        let in_folder = |entry: &String| record_folder(entry).is_some_and(|folder| path.as_str().starts_with(&folder));
        let tunables = is_tunables_file(path);
        let owners: Vec<_> = self.mods.iter().filter(|m| tunables || m.manifest.content.records.iter().any(in_folder)).collect();
        let had = |m: &&&crate::LoadedMod| self.vfs.providers(path).iter().any(|s| m.layers.contains(&s.0));
        owners.iter().rev().find(had).or(owners.last()).map(|m| m.id().clone())
    }
}
