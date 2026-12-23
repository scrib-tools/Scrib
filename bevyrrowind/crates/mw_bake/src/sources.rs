//! The user's animation libraries on disk (`docs/specs/animation-sources.md`):
//! the manifest ([`mw_graphs::sources`]) plus the local folder holding the
//! files. Bring your own, like the Morrowind install: nothing is
//! downloaded, and every slot falls back when its library is missing.
//!
//! The bake names library files by virtual path, `animsrc/<source>/<file>`
//! ([`AnimSources::virtual_path`]), so bake keys don't depend on where the
//! folder is; [`crate::VfsInputs::with_anim_sources`] serves those paths
//! from the folder (`<dir>/<file>`, else `<dir>/<source>/<file>`).
//!
//! The folder: `BEVYRROWIND_ANIM_SOURCES` ([`LIBRARY_ENV`]), else
//! `<repo>/animation packs` (gitignored), as the install path is an env
//! override over a default. After it, the bundled folder
//! ([`bundled_dir`]: the CC0 Quaternius packs, tracked with Git LFS), so
//! those resolve with no library at all and a library copy wins.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use mw_graphs::sources::{SourceRef, SourcesManifest};

/// Environment variable naming the library folder.
pub const LIBRARY_ENV: &str = "BEVYRROWIND_ANIM_SOURCES";

/// Prefix of the bake's virtual library paths.
pub const VIRTUAL_ROOT: &str = "animsrc/";

/// The default library folder: `<repo>/animation packs`.
pub fn default_dir() -> PathBuf {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    crate_dir.ancestors().nth(3).unwrap_or(crate_dir).join("animation packs")
}

/// The repo's bundled library files: `<repo>/bevyrrowind/assets/animation/quaternius`
/// (`PROVENANCE.md` there).
pub fn bundled_dir() -> PathBuf {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    crate_dir.ancestors().nth(2).unwrap_or(crate_dir).join("assets").join("animation").join("quaternius")
}

/// Where the folder setting came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirOrigin {
    Env,
    Default,
    Explicit,
}

/// The local library folder: [`LIBRARY_ENV`], else [`default_dir`].
pub fn local_dir() -> (PathBuf, DirOrigin) {
    match std::env::var_os(LIBRARY_ENV) {
        Some(dir) => (PathBuf::from(dir), DirOrigin::Env),
        None => (default_dir(), DirOrigin::Default),
    }
}

/// The manifest and the folder holding the user's library files.
#[derive(Clone, Debug)]
pub struct AnimSources {
    pub manifest: SourcesManifest,
    pub dir: PathBuf,
    pub origin: DirOrigin,
    /// Searched after [`Self::dir`] ([`bundled_dir`] for [`Self::local`]).
    pub bundled: Option<PathBuf>,
}

impl AnimSources {
    /// The shipped manifest over the local folder ([`local_dir`]), then the bundled one (tests, viewers, tools).
    ///
    /// # Panics
    /// The shipped manifest is missing or does not parse ([`SourcesManifest::builtin`]).
    pub fn local() -> Self {
        Self::over_local(SourcesManifest::builtin().clone())
    }

    fn over_local(manifest: SourcesManifest) -> Self {
        let (dir, origin) = local_dir();
        Self { manifest, dir, origin, bundled: Some(bundled_dir()) }
    }

    /// [`Self::local`] with the manifest the content serves at `animation/sources.ron` (MQ21,
    /// [`SourcesManifest::from_vfs`]): the shipped one unless a mod or loose file replaces it. A file
    /// that does not parse is named in one line, and the one below it is used.
    pub fn local_from_vfs(vfs: &sf_vfs::Vfs) -> Result<Self, String> {
        let (sources, refused) = Self::read_vfs(vfs)?;
        for line in refused {
            eprintln!("animation sources: {line}");
        }
        Ok(sources)
    }

    /// [`Self::local_from_vfs`] for someone editing the manifest: a file that does not parse is the error, so a typo
    /// never looks like a reload that worked.
    pub fn edited_from_vfs(vfs: &sf_vfs::Vfs) -> Result<Self, String> {
        let (sources, refused) = Self::read_vfs(vfs)?;
        if refused.is_empty() { Ok(sources) } else { Err(refused.join("; ")) }
    }

    /// The best manifest `vfs` has, and a line per file above it that does not parse.
    fn read_vfs(vfs: &sf_vfs::Vfs) -> Result<(Self, Vec<String>), String> {
        let path = sf_vfs::VfsPath::new(mw_graphs::sources::SOURCES_PATH).map_err(|e| e.to_string())?;
        let (manifest, refused) = vfs.read_parsed(&path, SourcesManifest::parse);
        let manifest = manifest.map_or_else(|| SourcesManifest::shipped().cloned(), Ok)?;
        Ok((Self::over_local(manifest), refused))
    }

    /// BG-178: refuses a bake that would silently drop the library clips the last bake used
    /// because the library folder is not there (a worktree checkout without its `animation packs`
    /// junction, a wrong [`LIBRARY_ENV`]). `previous`: the profile's last manifest. With no folder and
    /// no library clip in `previous` (a first bake without libraries) it passes: every slot falls
    /// back, as the spec says. An empty folder at [`Self::dir`] is the way to bake without them on
    /// purpose. Bundled files (served without the folder) never count.
    pub fn check_folder(&self, previous: &sf_bake::Manifest) -> Result<(), String> {
        if self.dir.is_dir() {
            return Ok(());
        }
        let lost: BTreeSet<&str> = previous
            .products
            .keys()
            .filter(|k| k.step == sf_anim::steps::ANIM_RETARGET)
            .filter_map(|k| sf_anim::steps::parse_retarget_subject(&k.subject))
            .filter_map(|(_, anim)| sf_anim::steps::parse_anim_subject(anim).map(|(file, ..)| file))
            .filter(|file| file.starts_with(VIRTUAL_ROOT) && self.real_path(file).is_none())
            .collect();
        if lost.is_empty() {
            return Ok(());
        }
        let example = lost.iter().next().copied().unwrap_or_default();
        Err(format!(
            "animation library folder {} not found ({}), but the last bake used {} library files from it (e.g. {example}):              this bake would drop their clips. Point {LIBRARY_ENV} at the folder (or add the `animation packs` junction to              this checkout), or create an empty folder there to bake without libraries",
            self.dir.display(),
            match self.origin {
                DirOrigin::Env => "from the environment",
                DirOrigin::Default => "the default",
                DirOrigin::Explicit => "explicit",
            },
            lost.len()
        ))
    }

    /// A manifest over an explicit folder (tests, tools), no bundled folder.
    pub fn new(manifest: SourcesManifest, dir: impl Into<PathBuf>) -> Self {
        Self { manifest, dir: dir.into(), origin: DirOrigin::Explicit, bundled: None }
    }

    /// No libraries: every slot takes its fallback.
    pub fn none() -> Self {
        Self::new(SourcesManifest::default(), PathBuf::new())
    }

    /// The bake's path for a source file.
    pub fn virtual_path(source: &str, file: &str) -> String {
        format!("{VIRTUAL_ROOT}{source}/{file}")
    }

    /// The file on disk behind a virtual path, when the manifest lists it
    /// and it exists.
    pub fn real_path(&self, path: &str) -> Option<PathBuf> {
        let (source, file) = path.strip_prefix(VIRTUAL_ROOT)?.split_once('/')?;
        self.manifest.sources.get(source)?.files.iter().find(|f| f.name == file)?;
        [Some(self.dir.join(file)), Some(self.dir.join(source).join(file)), self.bundled.as_ref().map(|b| b.join(file))]
            .into_iter()
            .flatten()
            .find(|p| p.is_file())
    }

    /// Every candidate reference with its virtual file path.
    pub fn references(&self) -> Vec<(String, SourceRef)> {
        self.manifest.references().unwrap_or_default().into_iter().map(|r| (Self::virtual_path(&r.source, &r.file), r)).collect()
    }

    /// Which files are present and which slot resolves to what, from the
    /// folder alone (the bake also checks that each file holds the clip:
    /// [`crate::anim::AnimBakeReport::slots`]).
    pub fn check(&self) -> SourcesCheck {
        let mut files = Vec::new();
        for (id, source) in &self.manifest.sources {
            for f in &source.files {
                let real = self.real_path(&Self::virtual_path(id, &f.name));
                let size = real.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len());
                files.push(FileCheck { source: id.clone(), name: f.name.clone(), license: source.license.tag(), path: real, size });
            }
        }
        let mut slots = Vec::new();
        for (name, slot) in &self.manifest.slots {
            let present = |c: &mw_graphs::sources::Candidate| {
                let file = c.file.clone().or_else(|| self.manifest.sources.get(&c.source)?.files.first().map(|f| f.name.clone()));
                file.is_some_and(|f| self.real_path(&Self::virtual_path(&c.source, &f)).is_some())
            };
            let from = slot.candidates.iter().find(|c| present(c)).map(mw_graphs::sources::Candidate::reference);
            slots.push(SlotCheck { slot: name.clone(), graph: slot.graph.clone(), from, fallback: format!("{:?}", slot.fallback) });
        }
        SourcesCheck { dir: self.dir.clone(), origin: self.origin, bundled: self.bundled.clone(), files, slots }
    }
}

/// One expected library file.
#[derive(Clone, Debug)]
pub struct FileCheck {
    pub source: String,
    pub name: String,
    pub license: &'static str,
    pub path: Option<PathBuf>,
    pub size: Option<u64>,
}

/// One slot: the first candidate whose file is present, else the fallback.
#[derive(Clone, Debug)]
pub struct SlotCheck {
    pub slot: String,
    pub graph: String,
    pub from: Option<String>,
    pub fallback: String,
}

/// [`AnimSources::check`]: `bevyrrowind anim-sources`.
#[derive(Clone, Debug)]
pub struct SourcesCheck {
    pub dir: PathBuf,
    pub origin: DirOrigin,
    pub bundled: Option<PathBuf>,
    pub files: Vec<FileCheck>,
    pub slots: Vec<SlotCheck>,
}

impl fmt::Display for SourcesCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origin = match self.origin {
            DirOrigin::Env => format!("from {LIBRARY_ENV}"),
            DirOrigin::Default => format!("default; set {LIBRARY_ENV} to change"),
            DirOrigin::Explicit => "explicit".to_owned(),
        };
        writeln!(f, "library folder: {} ({origin})", self.dir.display())?;
        if let Some(b) = &self.bundled {
            writeln!(f, "bundled folder: {}", b.display())?;
        }
        for file in &self.files {
            match (&file.path, file.size) {
                (Some(p), size) => writeln!(f, "  present  {} {} ({}, {} bytes) {}", file.source, file.name, file.license, size.unwrap_or(0), p.display())?,
                (None, _) => writeln!(f, "  missing  {} {} ({})", file.source, file.name, file.license)?,
            }
        }
        for slot in &self.slots {
            match &slot.from {
                Some(r) => writeln!(f, "  slot {} ({}): {r}", slot.slot, slot.graph)?,
                None => writeln!(f, "  slot {} ({}): fallback {}", slot.slot, slot.graph, slot.fallback)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BG-178: a missing library folder fails the bake when the last bake used files from it, and
    /// only then (a first bake, bundled files, or an empty folder pass).
    #[test]
    fn a_missing_library_folder_refuses_to_drop_the_last_bakes_clips() {
        use sf_anim::steps::{ANIM_RETARGET, anim_subject, retarget_subject};
        use sf_bake::{Digest, Manifest, ProductKey};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("animation packs");
        let mut sources = AnimSources::new(SourcesManifest::builtin().clone(), &dir);
        sources.bundled = Some(root.path().join("bundled"));
        let product = |source: &str, file: &str, reference: &str| {
            let file = AnimSources::virtual_path(source, file);
            ProductKey::new(ANIM_RETARGET, retarget_subject("meshes/base_anim.nif", &anim_subject(&file, &file, reference)))
        };
        let mut previous = Manifest::default();
        assert!(sources.check_folder(&previous).is_ok(), "a first bake without libraries");
        let generated = "loco1/loco.walk.cycle.1/act/loco.walk.cycle.1.act.ground0.05.bvh";
        previous.products.insert(product("generated", generated, "generated:x"), Digest::of(b"x"));
        let e = sources.check_folder(&previous).unwrap_err();
        assert!(e.contains("not found") && e.contains(LIBRARY_ENV), "{e}");
        // A bundled file serves without the folder.
        std::fs::create_dir_all(root.path().join("bundled")).unwrap();
        let mut only_bundled = Manifest::default();
        only_bundled.products.insert(product("quaternius_ual1", "UAL1_RM.glb", "quaternius_ual1:Idle_Loop"), Digest::of(b"y"));
        std::fs::write(root.path().join("bundled").join("UAL1_RM.glb"), b"x").unwrap();
        assert!(sources.check_folder(&only_bundled).is_ok());
        // An empty folder: libraries off on purpose.
        std::fs::create_dir_all(&dir).unwrap();
        assert!(sources.check_folder(&previous).is_ok());
    }

    #[test]
    fn virtual_paths_map_into_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let sources = AnimSources::new(SourcesManifest::builtin().clone(), dir.path());
        let v = AnimSources::virtual_path("quaternius_ual1", "UAL1_RM.glb");
        assert_eq!(v, "animsrc/quaternius_ual1/UAL1_RM.glb");
        assert!(sources.real_path(&v).is_none());
        assert!(sources.check().slots.iter().all(|s| s.from.is_none()));

        std::fs::create_dir(dir.path().join("quaternius_ual1")).unwrap();
        std::fs::write(dir.path().join("quaternius_ual1/UAL1_RM.glb"), b"x").unwrap();
        assert!(sources.real_path(&v).is_some(), "a per-source subfolder works too");
        assert!(sources.real_path("animsrc/quaternius_ual1/other.glb").is_none(), "only manifest files");
        assert!(sources.real_path("animsrc/nope/UAL1_RM.glb").is_none());
        let check = sources.check();
        let climb = check.slots.iter().find(|s| s.slot == "traverse.climb.up").unwrap();
        assert_eq!(climb.from.as_deref(), Some("quaternius_ual1:ClimbLedge"));
        assert!(check.slots.iter().find(|s| s.slot == "traverse.mantle.waist").unwrap().from.is_none(), "UAL1 serves no mantle");
        assert!(default_dir().ends_with("animation packs") && default_dir().parent().unwrap().join("bevyrrowind").is_dir());
        assert!(check.to_string().contains("present  quaternius_ual1"));

        // The bundled folder comes after the library: a library copy wins.
        let bundled = tempfile::tempdir().unwrap();
        std::fs::write(bundled.path().join("UAL1_RM.glb"), b"y").unwrap();
        let both = AnimSources { bundled: Some(bundled.path().to_owned()), ..sources.clone() };
        assert_eq!(both.real_path(&v), sources.real_path(&v));
        let only = AnimSources { bundled: Some(bundled.path().to_owned()), ..AnimSources::new(sources.manifest.clone(), "") };
        assert_eq!(only.real_path(&v), Some(bundled.path().join("UAL1_RM.glb")));
        assert!(only.real_path(&AnimSources::virtual_path("quaternius_ual2", "UAL2_RM.glb")).is_none());
        assert!(bundled_dir().ends_with("bevyrrowind/assets/animation/quaternius"));
        assert_eq!(AnimSources::local().bundled, Some(bundled_dir()));
    }

    /// A mod's broken manifest leaves the bake the one below it.
    #[test]
    fn a_broken_manifest_falls_back_to_the_one_below() {
        let path = mw_graphs::sources::SOURCES_PATH;
        let mut below = SourcesManifest::builtin().clone();
        let gone = below.slots.keys().next().unwrap().clone();
        below.slots.remove(&gone);
        let good = sf_vfs::MemSource::new("zz good").with(path, below.to_ron());
        let vfs = sf_vfs::Vfs::builder().mount(good).mount(sf_vfs::MemSource::new("zz bad").with(path, "(slots: {")).build();
        assert_eq!(AnimSources::local_from_vfs(&vfs).unwrap().manifest, below);
        assert!(AnimSources::edited_from_vfs(&vfs).is_err(), "the hot re-bake says so instead");
        let only_bad = sf_vfs::Vfs::builder().mount(sf_vfs::MemSource::new("zz bad").with(path, "(")).build();
        assert_eq!(&AnimSources::local_from_vfs(&only_bad).unwrap().manifest, SourcesManifest::builtin());
    }
}
