//! Parts of the body by the joints that move them: names for whoever wants "the torso" of a model that does not say where it is.

use serde::{Deserialize, Serialize};

use crate::{HumanModel, VertexGroup};

/// The framework's own file is [`Parts::PATH`]; a mod's file of that path takes its place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    /// Groups that count as skin seen from outside; of the first that a model has, every part is a piece. A model with none: of all of it.
    pub skin: Vec<String>,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    /// A vertex belongs to the part when the joint with the most weight on it is one of these.
    pub joints: Vec<String>,
    /// Groups that are left out, where the model has them.
    #[serde(default)]
    pub without: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PartsError {
    #[error("framework/human/parts.ron: {0}")]
    Missing(#[from] std::io::Error),
    #[error("framework/human/parts.ron: {0}")]
    Text(#[from] ron::error::SpannedError),
}

impl Parts {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/parts.ron";

    pub fn parse(text: &str) -> Result<Self, PartsError> {
        Ok(ron::from_str(text)?)
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS.
    pub fn framework() -> Result<Self, PartsError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }

    /// For each vertex of the model whether it is skin seen from outside.
    pub(crate) fn outside(&self, model: &HumanModel) -> Vec<bool> {
        let skin = self.skin.iter().map(|g| model.group(g)).find(|g| !g.is_empty());
        let mut outside = vec![skin.is_none(); model.positions.len()];
        for &v in skin.unwrap_or_default() {
            outside[v as usize] = true;
        }
        outside
    }
}

impl HumanModel {
    /// Gives the model a group for each part it has vertices of. A group the model brought itself stays as it is.
    pub fn add_parts(&mut self, parts: &Parts) {
        let strongest: Vec<Option<&str>> = self
            .skin
            .iter()
            .map(|s| {
                let (&joint, weight) = s.joints.iter().zip(s.weights).max_by(|a, b| a.1.total_cmp(&b.1))?;
                (weight > 0.0).then(|| self.joints.get(usize::from(joint)).map(|j| j.name.as_str())).flatten()
            })
            .collect();
        let outside = parts.outside(self);
        let mut found = Vec::new();
        for part in &parts.parts {
            if self.groups.iter().any(|g| g.name == part.name) || found.iter().any(|g: &VertexGroup| g.name == part.name) {
                continue;
            }
            let mut left = vec![false; self.positions.len()];
            for &v in part.without.iter().flat_map(|g| self.group(g)) {
                left[v as usize] = true;
            }
            let of_part = |v: &usize| outside[*v] && !left[*v] && strongest[*v].is_some_and(|j| part.joints.iter().any(|p| p == j));
            let vertices: Vec<u32> = (0..self.positions.len()).filter(of_part).filter_map(|v| u32::try_from(v).ok()).collect();
            if !vertices.is_empty() {
                found.push(VertexGroup { name: part.name.clone(), vertices });
            }
        }
        self.groups.append(&mut found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fit, sample};

    /// As the real model comes: joints and skin, no torso, arms or legs by name.
    fn nameless() -> HumanModel {
        let mut model = sample::made_up();
        model.groups = vec![VertexGroup { name: "skin_exterior".to_owned(), vertices: (0..u32::try_from(model.positions.len()).unwrap()).filter(|v| *v != 3).collect() }];
        model
    }

    #[test]
    fn parts_come_from_the_joints() {
        let parts = Parts::framework().unwrap();
        let mut model = nameless();
        model.add_parts(&parts);
        model.check().unwrap();
        let torso = sample::made_up().group("torso").to_vec();
        assert_eq!(model.group("torso"), torso.iter().copied().filter(|v| *v != 3).collect::<Vec<_>>(), "without what is no skin");
        assert!(["left", "right"].iter().all(|side| ["arm", "hand", "leg", "foot"].iter().all(|p| !model.group(&format!("{side}_{p}")).is_empty())));
        // A model's own names stand.
        let mut own = sample::made_up();
        own.add_parts(&parts);
        assert_eq!(own.group("torso"), torso);
    }

    #[test]
    fn what_a_part_leaves_out_and_a_joint_no_model_has() {
        let mut model = nameless();
        model.groups.push(VertexGroup { name: "mask".to_owned(), vertices: vec![0, 1] });
        let part = |name: &str, joint: &str| Part { name: name.to_owned(), joints: vec![joint.to_owned()], without: vec!["mask".to_owned()] };
        model.add_parts(&Parts { skin: Vec::new(), parts: vec![part("seat", "hips"), part("tail", "tail_1")] });
        assert_eq!(model.group("seat"), [2, 3]);
        assert!(model.groups.iter().all(|g| g.name != "tail"));
    }

    /// Everything the wardrobe holds can be worn by a model that brought no names.
    #[test]
    fn a_nameless_model_wears_the_whole_wardrobe() {
        let mut model = nameless();
        model.add_parts(&Parts::framework().unwrap());
        let wardrobe = fit::Wardrobe::framework().unwrap();
        for row in &wardrobe.garments {
            let garment = wardrobe.garment(&model, &row.name).unwrap().unwrap();
            fit::bind(&model, &std::sync::Arc::new(garment), &wardrobe.fit).unwrap();
        }
    }
}
