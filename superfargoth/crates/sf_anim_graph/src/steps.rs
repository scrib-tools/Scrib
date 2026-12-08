//! The `animgraph.compile` bake step (animation.md "Bake steps"), on the
//! conventions of `sf_anim::steps`.
//!
//! Subject: [`graph_subject`] — `<graph file>|<skeleton>`, where the
//! skeleton is a `skeleton.cook` subject. Planned inputs: the graph file
//! and the skeleton product. Clip products (and subgraph files) are read
//! during the run, so they are recorded as dynamic inputs: re-cooking a
//! clip recompiles the graphs that play it. Before loading a clip, the step
//! checks its source files ([`GraphRules::clip_files`]); the check is a
//! dynamic input even when a file is missing, so adding a bring-your-own
//! source later recompiles a graph that fell back or dropped (animation.md
//! "Optional clips").
//!
//! Adapter data (rig bone names, mirror pairs) is not a file, so it enters
//! the bake key as a parameter: the postcard bytes of [`GraphRules::rig`].
//! So do the adapter's data clips ([`GraphRules::data_clips`]): clips and
//! slot clips the adapter declares in its own content (a clip-slot manifest),
//! merged into the graph before it compiles, so a new slot needs no edit of
//! the graph file and changing one recompiles only the graphs it names. The names the host sends for a parameter's
//! values ([`DataClips::names`]) come the same way.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_anim::Clip;
use sf_anim::steps::{ANIM_COOK, RIG_PROFILE, SKELETON_COOK, anim_subject};
use sf_bake::{BakeError, Baker, PlanCx, ProductKey, RunCx, Step};

use crate::asset::{ClipRef, GraphAsset, ParamKind, parse_graph};
use crate::compile::{CompileSource, compile};
use crate::compiled::{GRAPH_FORMAT, Provenance};

pub const ANIMGRAPH_COMPILE: &str = "animgraph.compile";

/// The `animgraph.compile` subject for `graph` on the skeleton from `skeleton`.
pub fn graph_subject(graph: &str, skeleton: &str) -> String {
    format!("{graph}|{skeleton}")
}

/// `(graph, skeleton)` of an `animgraph.compile` subject.
pub fn parse_graph_subject(subject: &str) -> Option<(&str, &str)> {
    subject.split_once('|')
}

/// Rig data a graph compiles against: rig bone → joint names (for
/// `JointRef::Rig`), and left/right pairs for `Mirror` nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphRig {
    pub joints: Vec<(String, String)>,
    pub mirror: Vec<(String, String)>,
}

/// Clips an adapter adds to a graph from its own data ([`GraphRules::data_clips`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DataClips {
    /// Local clip name → reference; replaces a clip of the same name in the graph file.
    pub clips: Vec<(String, ClipRef)>,
    /// Names gameplay may play in slots (appended to the graph's `slot_clips` when absent).
    pub slot_clips: Vec<String>,
    /// Per [`ParamKind::Names`] parameter the host sets, the names it sends, in the order it numbers them.
    pub names: Vec<(String, Vec<String>)>,
}

impl DataClips {
    /// Merges into `asset`: the data's clips replace the file's of the same name (the data is the
    /// newer truth for its own names), its slot clips join the file's, and a parameter's names take the host's numbers,
    /// the file's own after them: the order a graph lists its names in, and one it adds, change nothing the host sends.
    pub fn apply(&self, asset: &mut GraphAsset) {
        for (name, clip) in &self.clips {
            asset.clips.insert(name.clone(), clip.clone());
        }
        for name in &self.slot_clips {
            if !asset.slot_clips.contains(name) {
                asset.slot_clips.push(name.clone());
            }
        }
        for p in &mut asset.params {
            if let (ParamKind::Names(file), Some((_, host))) = (&mut p.kind, self.names.iter().find(|(n, _)| *n == p.name)) {
                let own = file.drain(..).filter(|n| !host.contains(n));
                *file = host.iter().cloned().chain(own.collect::<Vec<_>>()).collect();
            }
        }
    }
}

/// The default clip-reference form: `<file>#<clip>` → the `anim.cook`
/// product of that clip on `skeleton`.
pub fn default_clip_product(skeleton: &str, reference: &str) -> Option<ProductKey> {
    let (file, clip) = reference.split_once('#')?;
    Some(ProductKey::new(ANIM_COOK, anim_subject(skeleton, file, clip)))
}

/// Adapter hooks of `animgraph.compile`. Must be deterministic.
pub trait GraphRules: Send + Sync {
    /// The product a clip reference names (e.g. an `anim.retarget` product
    /// when the clip comes from another skeleton).
    fn clip_product(&self, _graph: &str, skeleton: &str, reference: &str) -> Option<ProductKey> {
        default_clip_product(skeleton, reference)
    }
    /// The source files a clip reference needs: `animgraph.compile` checks
    /// them (recorded as dependencies, so a file added later recompiles
    /// the graph) before loading the clip, and a missing optional clip
    /// takes its fallback. Default: the `<file>` of `<file>#<clip>`.
    fn clip_files(&self, _graph: &str, _skeleton: &str, reference: &str) -> Vec<String> {
        reference.split_once('#').map(|(file, _)| vec![file.to_owned()]).unwrap_or_default()
    }
    /// Where a resolved clip came from (source library, license, whether
    /// derivatives may be shared), carried into the compiled graph for
    /// export checks. Default: the project's own, shareable content.
    fn provenance(&self, _graph: &str, _reference: &str, _product: &ProductKey) -> Provenance {
        Provenance::default()
    }
    fn rig(&self, _skeleton: &str) -> GraphRig {
        GraphRig::default()
    }
    /// Clips and slot clips the adapter declares for `graph` in its own content (a clip-slot
    /// manifest), merged into the graph file before it compiles ([`DataClips::apply`]). Part of
    /// the bake key. Default: none.
    fn data_clips(&self, _graph: &str) -> DataClips {
        DataClips::default()
    }
    /// Bump when [`Self::clip_product`], [`Self::clip_files`] or
    /// [`Self::provenance`] change their answers (part of the key).
    fn version(&self) -> u32 {
        0
    }
}

/// Framework defaults: `file#clip` references, no rig data.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultGraphRules;

impl GraphRules for DefaultGraphRules {}

/// `animgraph.compile`: a graph asset compiled for one skeleton.
pub struct AnimGraphCompileStep(pub Arc<dyn GraphRules>);

impl AnimGraphCompileStep {
    pub fn register(rules: Arc<dyn GraphRules>, baker: &mut Baker) {
        baker.register(Self(rules));
    }

    fn parse(subject: &str) -> Result<(&str, &str), BakeError> {
        parse_graph_subject(subject).ok_or_else(|| BakeError::step(&ProductKey::new(ANIMGRAPH_COMPILE, subject), "bad subject"))
    }
}

struct StepSource<'a, 'b> {
    cx: &'a mut RunCx<'b>,
    rules: &'a dyn GraphRules,
    graph: &'a str,
    skeleton: &'a str,
    rig: GraphRig,
}

fn read_text(cx: &mut RunCx<'_>, path: &str) -> Result<GraphAsset, String> {
    let bytes = cx.read_file(path).map_err(|e| e.to_string())?;
    let text = std::str::from_utf8(&bytes).map_err(|e| format!("{path}: {e}"))?;
    parse_graph(text).map_err(|e| format!("{path}: {e}"))
}

impl CompileSource for StepSource<'_, '_> {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        let key =
            self.rules.clip_product(self.graph, self.skeleton, reference).ok_or_else(|| format!("unresolvable clip reference {reference:?}"))?;
        let bytes = self.cx.product(&key.step, &key.subject).map_err(|e| e.to_string())?;
        let clip = Clip::from_bytes(&bytes).map_err(|e| e.to_string())?;
        Ok((key, clip))
    }
    /// Present when the adapter maps the reference, every source file
    /// exists and its product builds (a clip the cook rejects, such as a foot
    /// lock's verdict, is missing: the slot falls back). Each check is a
    /// dynamic input, missing files and failed products included.
    fn available(&mut self, reference: &str) -> Result<bool, String> {
        let Some(key) = self.rules.clip_product(self.graph, self.skeleton, reference) else {
            return Ok(false);
        };
        for file in self.rules.clip_files(self.graph, self.skeleton, reference) {
            if !self.cx.file_exists(&file).map_err(|e| e.to_string())? {
                return Ok(false);
            }
        }
        self.cx.product_builds(&key.step, &key.subject).map_err(|e| e.to_string())
    }
    fn provenance(&mut self, reference: &str, product: &ProductKey) -> Provenance {
        self.rules.provenance(self.graph, reference, product)
    }
    fn subgraph(&mut self, path: &str) -> Result<GraphAsset, String> {
        read_text(self.cx, path)
    }
    fn rig_joint(&self, rig: &str) -> Option<String> {
        self.rig.joints.iter().find(|(r, _)| r == rig).map(|(_, j)| j.clone())
    }
    fn mirror_pairs(&self) -> Vec<(String, String)> {
        self.rig.mirror.clone()
    }
    /// The `rig.profile` product of the graph's skeleton (a dynamic input:
    /// only graphs that use `profile_limbs` depend on it).
    fn profile(&mut self) -> Result<Option<sf_anim::RigProfile>, String> {
        let bytes = self.cx.product(RIG_PROFILE, self.skeleton).map_err(|e| e.to_string())?;
        sf_anim::RigProfile::from_bytes(&bytes).map(Some).map_err(|e| e.to_string())
    }
}

impl Step for AnimGraphCompileStep {
    fn id(&self) -> &'static str {
        ANIMGRAPH_COMPILE
    }
    fn version(&self) -> u32 {
        // 4: HandIk takes the target's rotation (B2c palm on the wall).
        // 5: an optional clip whose product fails to build is missing (its fallback plays).
        5
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        let (graph, skeleton) = Self::parse(subject)?;
        cx.file(graph).product(SKELETON_COOK, skeleton);
        cx.param("rig", postcard::to_stdvec(&self.0.rig(skeleton)).expect("in-memory serialization"));
        cx.param("rules", self.0.version().to_le_bytes().to_vec());
        cx.param("data_clips", postcard::to_stdvec(&self.0.data_clips(graph)).expect("in-memory serialization"));
        cx.param("format", GRAPH_FORMAT.to_le_bytes().to_vec());
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let key = ProductKey::new(ANIMGRAPH_COMPILE, subject);
        let (graph, skeleton_path) = Self::parse(subject)?;
        let mut asset = read_text(cx, graph).map_err(|e| BakeError::step(&key, e))?;
        self.0.data_clips(graph).apply(&mut asset);
        let skel_bytes = cx.product(SKELETON_COOK, skeleton_path)?;
        let skeleton = sf_anim::Skeleton::from_bytes(&skel_bytes).map_err(|e| BakeError::step(&key, format!("skeleton {skeleton_path:?}: {e}")))?;
        let mut source = StepSource { cx, rules: self.0.as_ref(), graph, skeleton: skeleton_path, rig: self.0.rig(skeleton_path) };
        let compiled = compile(graph, &asset, &skeleton, &mut source).map_err(|e| BakeError::step(&key, e))?;
        Ok(compiled.to_bytes())
    }
}
