//! The record that says how heads are fitted, and the file of points that may lie beside a head.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{FileError, FileOutcome, RecordDb, RecordError, RecordFormat, SourceId, apply_record_file};

/// The framework's record, by its path in the VFS and in [`sf_base::FRAMEWORK`].
pub const FACE_RECORDS: &str = "framework/records/human_faces.ron";

/// `sf.human.face_fit`. Lengths in metres on the new head.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceRule {
    /// Shapes and mixes that may change, patterns with `*`: independent standard normal numbers among people.
    pub numbers: Vec<String>,
    /// The skin laid on the old head: vertices in all of these groups.
    pub skin: Vec<String>,
    /// At most so many vertices of it are looked at.
    pub samples: u32,
    /// How far a named point may be off (one standard deviation) when its file does not say.
    pub point_sigma: f32,
    /// How far the old surface lies from the face it stands for (one standard deviation).
    pub surface_sigma: f32,
    /// The share of the surface's weight that also holds a pair sideways.
    pub slide: f32,
    /// Two places are a pair when the cosine between their normals is at least this.
    pub agree: f32,
    pub steps: Vec<Step>,
    pub fitted: FittedRule,
    /// Without points: the sizes to start from, times the one that makes both heads equally wide.
    pub sizes: Vec<f32>,
    /// No number goes past this, in standard deviations.
    pub farthest: f32,
    /// When one old corner in twenty lies farther off than this, the head is not one the model can make.
    pub fits: f32,
    pub colours: BTreeMap<String, ColourRule>,
    pub marks: MarksRule,
    pub views: Vec<ViewRule>,
    /// Width and height of a view.
    pub pixels: u32,
}

/// How a [`super::FittedHead`] is followed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FittedRule {
    /// The model's group whose vertices such a head has, in the same order.
    pub group: String,
    /// How far its skin may be off (one standard deviation).
    pub sigma: f32,
    /// All its skin together counts as so many places seen apart from one another.
    pub places: f32,
    /// Rounds of the solve.
    pub times: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// How much stronger than the spread of real people the prior is.
    pub prior: f32,
    /// Pairs farther apart do not count.
    pub reach: f32,
    pub times: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColourRule {
    /// Places, each the middle of its named points.
    pub at: Vec<Vec<String>>,
    pub radius: f32,
    /// Which part of the texels counts, from the darkest (0) to the lightest (1).
    pub share: (f32, f32),
}

/// How painted marks are told from painted light. Lightness is counted in natural logarithms: 0.1 is about a tenth lighter or darker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarksRule {
    /// The old skin must lie this near.
    pub reach: f32,
    /// Lightness that changes over more than this is light and shadow (one standard deviation, metres).
    pub shade: f32,
    /// Weaker marks are noise.
    pub quiet: f32,
    /// The share of a mark that is kept.
    pub strength: f32,
    /// No mark is stronger than this.
    pub most: f32,
    /// Places without marks, each the middle of its named points: none within `radius`, all of it at twice that.
    pub without: Vec<Vec<String>>,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewRule {
    pub name: String,
    /// Degrees the head is turned to its own left.
    pub turn: f32,
}

/// Where on an old head a named point is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Place {
    /// In the old mesh's space.
    At([f32; 3]),
    /// In the head's own picture, top left (0, 0).
    Picture([f32; 2]),
    /// A pixel of one of the drawn views.
    View { view: String, at: [f32; 2] },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// A `sf.human.point`, a joint, or `group#place`: a vertex by its place in a group of the model.
    pub point: String,
    pub place: Place,
    /// Metres on the new head, one standard deviation.
    #[serde(default)]
    pub sigma: Option<f32>,
}

/// The points of one head, a text file beside it. A point may come more than once (seen in several views).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Marks(pub Vec<Mark>);

impl Marks {
    /// # Errors
    /// The text is no list of marks.
    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }
}

/// Registers the kind of [`FACE_RECORDS`].
///
/// # Errors
/// The kind name is taken by another type.
pub fn register_face_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<FaceRule>("sf.human.face_fit")
}

/// Applies the framework's [`FACE_RECORDS`] into `source`; the kind is registered before.
///
/// # Errors
/// The file is missing or does not parse.
pub fn apply_face_records(db: &mut RecordDb, source: SourceId) -> Result<FileOutcome, FileError> {
    let text = sf_base::FRAMEWORK.read(FACE_RECORDS).map_err(|e| FileError { message: e.to_string(), line: 0, column: 0 })?;
    apply_record_file(db, source, &text, RecordFormat::Ron)
}

/// The last record of the kind.
#[must_use]
pub fn rule_of(db: &RecordDb) -> Option<FaceRule> {
    db.iter::<FaceRule>().last().map(|(_, r)| r.clone())
}
