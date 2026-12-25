//! The body of an older game: parts on a skeleton of its own.

use std::sync::Arc;

use glam::Vec3;
use sf_character::HumanoidBone;
use sf_model::SkinVertex;

use crate::faces::Picture;
use crate::{Corner, HumanModel, Joint, JointMap, Surface};

/// Metres, Y up, facing +Z, the person's left at +X, as large as the game shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OldBody {
    /// Parents before children.
    pub joints: Vec<OldJoint>,
    pub parts: Vec<OldPart>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OldJoint {
    pub parent: Option<u16>,
    /// `None`: what hangs on it counts as its parent's.
    pub bone: Option<HumanoidBone>,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OldPart {
    pub positions: Vec<[f32; 3]>,
    /// One for each position, or none.
    pub uvs: Vec<[f32; 2]>,
    /// One for each position, naming [`OldBody::joints`].
    pub skin: Vec<SkinVertex>,
    pub triangles: Vec<[u32; 3]>,
    pub picture: Option<Arc<Picture>>,
    /// Its picture shows something other than skin: it is measured, its colour is not read.
    pub cloth: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OldBodyError {
    #[error("the old body's {0} do not fit together")]
    Broken(&'static str),
    #[error("no joint of the old body is a bone the human has")]
    Strange,
}

impl OldBody {
    /// # Errors
    /// A number names something that is not there.
    pub fn check(&self) -> Result<(), OldBodyError> {
        let broken = |bad: bool, what| if bad { Err(OldBodyError::Broken(what)) } else { Ok(()) };
        let finite = |p: &[f32; 3]| p.iter().all(|n| n.is_finite());
        broken(self.joints.iter().enumerate().any(|(i, j)| j.parent.is_some_and(|p| usize::from(p) >= i) || !finite(&j.position)), "joints")?;
        for p in &self.parts {
            let count = p.positions.len();
            broken(!p.positions.iter().all(finite), "positions")?;
            broken(p.triangles.iter().flatten().any(|&i| i as usize >= count), "triangles")?;
            broken(!p.uvs.is_empty() && (p.uvs.len() != count || !p.uvs.iter().flatten().all(|n| n.is_finite())), "picture places")?;
            broken(p.skin.len() != count || p.skin.iter().any(|s| s.joints.iter().any(|&j| usize::from(j) >= self.joints.len())), "weights")?;
            broken(p.picture.as_ref().is_some_and(|p| !p.whole()), "pictures")?;
        }
        Ok(())
    }

    /// The old body with the human's joints, so that the human's tape can be laid on it: same names, same order, no shapes.
    ///
    /// # Errors
    /// [`Self::check`]; or the two skeletons have nothing in common.
    pub fn dressed(&self, human: &HumanModel, map: &JointMap) -> Result<HumanModel, OldBodyError> {
        self.check()?;
        let to_human = self.to_human(human, map);
        let mut known: Vec<Option<Vec3>> = vec![None; human.joints.len()];
        for (old, joint) in self.joints.iter().zip(&to_human) {
            // Only the bone itself says where the human's joint is, not what hangs on it.
            if let (Some(_), Some(j)) = (old.bone, joint)
                && known[*j].is_none()
            {
                known[*j] = Some(Vec3::from_array(old.position));
            }
        }
        if known.iter().all(Option::is_none) {
            return Err(OldBodyError::Strange);
        }
        let joints = places(human, &known);
        let mut out = HumanModel {
            name: "old body".to_owned(),
            joints: human.joints.iter().zip(joints).map(|(j, at)| Joint { position: at.to_array(), ..j.clone() }).collect(),
            surfaces: vec![Surface { name: "skin".to_owned(), triangles: Vec::new() }],
            ..HumanModel::default()
        };
        for part in &self.parts {
            let first = u32::try_from(out.positions.len()).map_err(|_| OldBodyError::Broken("positions"))?;
            out.positions.extend(&part.positions);
            out.skin.extend(part.skin.iter().map(|s| SkinVertex { joints: s.joints.map(|j| index(to_human[usize::from(j)].unwrap_or(0))), weights: s.weights }));
            out.corners.extend((first..).zip(&part.positions).map(|(vertex, _)| Corner { vertex, uv: [0.0; 2] }));
            out.surfaces[0].triangles.extend(part.triangles.iter().map(|t| t.map(|i| i + first)));
        }
        Ok(out)
    }

    /// For each old joint the human's: its own bone's, or its nearest ancestor's.
    pub(crate) fn to_human(&self, human: &HumanModel, map: &JointMap) -> Vec<Option<usize>> {
        let of_bone = |bone: HumanoidBone| map.bones.iter().find(|(_, b)| *b == bone).and_then(|(name, _)| human.joint(name)).map(usize::from);
        let mut out: Vec<Option<usize>> = Vec::with_capacity(self.joints.len());
        for joint in &self.joints {
            let own = joint.bone.and_then(of_bone);
            out.push(own.or_else(|| joint.parent.and_then(|p| out[usize::from(p)])));
        }
        out
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a joint of a model, which names them so")]
fn index(joint: usize) -> u16 {
    joint as u16
}

/// Every joint of the human on the old body. One the old body lacks lies between the nearest known above and below it, as far along as in
/// the human; at the end of a chain it keeps the human's offset.
fn places(human: &HumanModel, known: &[Option<Vec3>]) -> Vec<Vec3> {
    let rest = |j: usize| Vec3::from_array(human.joints[j].position);
    let parent = |j: usize| human.joints[j].parent.map(usize::from);
    // The nearest known joint below each: the fewest steps down.
    let mut below: Vec<Option<(usize, u32)>> = known.iter().enumerate().map(|(j, k)| k.map(|_| (j, 0))).collect();
    for j in (0..known.len()).rev() {
        if let (Some(p), Some((end, steps))) = (parent(j), below[j])
            && below[p].is_none_or(|(_, s)| steps + 1 < s)
        {
            below[p] = Some((end, steps + 1));
        }
    }
    let mut out: Vec<Vec3> = Vec::with_capacity(known.len());
    for j in 0..known.len() {
        let above = parent(j);
        out.push(match (known[j], above, below[j]) {
            (Some(at), ..) => at,
            (None, Some(p), Some((end, _))) => {
                let (up, down) = (rest(p).distance(rest(j)), rest(j).distance(rest(end)));
                let share = if up + down > 0.0 { up / (up + down) } else { 0.5 };
                out[p].lerp(known[end].unwrap_or(out[p]), share)
            }
            (None, Some(p), None) => out[p] + rest(j) - rest(p),
            (None, None, Some((end, _))) => known[end].unwrap_or(Vec3::ZERO) + rest(j) - rest(end),
            (None, None, None) => rest(j),
        });
    }
    out
}
