//! One person built, off the frame: evaluated, cut into parts, and turned into meshes.

use std::sync::Arc;
use std::time::Instant;

use bevy_asset::RenderAssetUsages;
use bevy_ecs::entity::Entity;
use bevy_math::Vec3;
use bevy_mesh::Mesh;
use bevy_mesh::skinning::SkinnedMeshInverseBindposes;
use sf_anim::{Proportions, Skeleton, TwistShare};
use sf_character::RigMap;
use sf_character_bevy::{assembled_mesh_to_mesh, outfit_inverse_bindposes};
use sf_human::fit::wear;
use sf_human::races::{RaceMember, SkinTones, tint};
use sf_human::{HumanModel, HumanShape, SurfaceLook, evaluate, figure_rigged, figure_wearing, rig};

use crate::HumanLibrary;
use crate::library::ReadyModel;

/// What a figure is made of, and so when it must be made again. Expressions are not in it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wish {
    pub model: String,
    pub shape: HumanShape,
    pub worn: Vec<String>,
    pub member: Option<RaceMember>,
    pub head: Option<String>,
    /// None: it stands.
    pub on: Option<Bones>,
    /// Of the library.
    pub version: u32,
}

/// The skeleton a person is moved by. The same one while nothing of it was replaced.
#[derive(Clone, Debug)]
pub(crate) struct Bones {
    pub skeleton: Arc<Skeleton>,
    pub map: Arc<RigMap>,
    /// Bones that were spawned anew are other bones.
    pub first: Option<Entity>,
}

impl PartialEq for Bones {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.skeleton, &other.skeleton) && Arc::ptr_eq(&self.map, &other.map) && self.first == other.first
    }
}

/// How a person hangs on a skeleton ([`sf_human::HumanRig`]).
pub(crate) struct Hung {
    pub scale: f32,
    pub proportions: Arc<Proportions>,
    /// What moves each joint of the meshes: a joint of the skeleton, or one of `twists`.
    pub palette: Vec<String>,
    pub twists: Vec<(String, TwistShare)>,
}

/// A person, not yet in the scene.
pub(crate) struct Made {
    pub wish: Wish,
    pub model: Arc<HumanModel>,
    /// None: it stands on its own joints, wished so or because it does not fit the skeleton.
    pub hung: Option<Hung>,
    /// Each joint's place from its parent's.
    pub joints: Vec<Vec3>,
    pub bindposes: SkinnedMeshInverseBindposes,
    pub parts: Vec<MadePart>,
    /// What the host should know once.
    pub told: Vec<String>,
    pub ms: f32,
}

pub(crate) struct MadePart {
    pub mesh: Mesh,
    pub surface: String,
    pub look: SurfaceLook,
    /// It has a picture: the number of its paint, and what the host makes a material of.
    pub painted: Option<(usize, sf_model::Material)>,
    /// Its colour is this person's, not the file's.
    pub own: bool,
    /// The live expressions it carries, in the order of the mesh's morph targets.
    pub live: Vec<String>,
}

pub(crate) fn make(library: &HumanLibrary, wish: Wish) -> Result<Made, String> {
    let ReadyModel { model, sliders, told } = library.model(&wish.model);
    let start = Instant::now();
    let mut told: Vec<String> = told.into_iter().collect();
    let races = library.races();
    let of = wish.member.as_ref().and_then(|m| {
        let race = races.all.get(&m.race);
        if race.is_none() {
            told.push(format!("there is no people {:?}: its persons are as the model is", m.race));
        }
        Some((race?, m.person))
    });
    let found = wish.head.as_ref().and_then(|head| library.face(head).map_err(|why| told.push(format!("the face {head:?}: {why}"))).ok());
    let mut shape = wish.shape.clone();
    // What the person asks for itself wins over the found face.
    let face = found.as_ref().map(|f| f.shown().0).unwrap_or_default();
    shape.0.extend(face.into_iter().filter(|(n, _)| !wish.shape.0.iter().any(|(own, _)| own == n)));
    // The person's own weights come on top: one of 0 leaves them as they are.
    for (name, weight) in of.map(|(race, person)| race.drawn(person).0).unwrap_or_default() {
        match shape.0.iter_mut().rfind(|(n, _)| *n == name) {
            Some((_, own)) => *own += weight,
            None => shape.0.push((name, weight)),
        }
    }
    // Sliders far out all at once are no person any more.
    let mut person = match &sliders {
        Some(sliders) => evaluate(&model, &sliders.limit(&shape)),
        None => evaluate(&model, &shape),
    };
    // The colour is the head's own, how hands and body differ from it the people's.
    let tones = of.and_then(|(race, n)| Some(race.skin.as_ref()?.of(n)));
    let tones = match found.as_ref().and_then(|f| f.colours.get("skin")) {
        Some(&tone) => Some(SkinTones { tone, ..tones.unwrap_or_default() }),
        None => tones,
    };
    let mut skin = tones.map(|t| tint(&model, &t, &races.rule));
    if let (Some(skin), Some(marks)) = (&mut skin, found.as_ref().and_then(|f| f.marks.as_ref())) {
        match marks.on(skin, model.positions.len()) {
            Some(marked) => *skin = marked,
            None => told.push(format!("the painted marks of the face {:?} are for another model than {:?}", wish.head, model.name)),
        }
    }
    let skin = skin.map(|t| {
        person.colors = t.shares;
        t.color
    });
    let mut bound = Vec::new();
    for name in &wish.worn {
        // One that cannot be worn is left out: better a person without a hat than none.
        match library.garment(&model, name) {
            Ok(garment) => bound.push(garment),
            Err(why) => told.push(why),
        }
    }
    let worn = wear(&model, &person, &bound, &library.wardrobe().fit).map_err(|e| e.to_string())?;
    let fitted = wish.on.as_ref().and_then(|on| match rig(&model, &person, library.joints(), &on.skeleton, &on.map) {
        Ok(rig) => Some(rig),
        Err(e) => {
            told.push(format!("human model {:?} stands, it cannot be moved: {e}", model.name));
            None
        }
    });
    let figure = match &fitted {
        Some(rig) => figure_rigged(&model, &person, library.look(), &worn, rig),
        None => figure_wearing(&model, &person, library.look(), &worn),
    }
    .map_err(|e| e.to_string())?;
    let hung = fitted.map(|rig| Hung {
        scale: rig.scale,
        proportions: Arc::new(rig.proportions),
        palette: figure.outfit.joints.iter().map(|j| j.name.clone()).collect(),
        twists: if model.twists.is_some() { rig.twisted.map(|t| t.joints).unwrap_or_default() } else { Vec::new() },
    });
    let bindposes = outfit_inverse_bindposes(&figure.outfit).map_err(|e| e.to_string())?;
    let parts = figure
        .outfit
        .meshes()
        .map(|m| {
            let garment = bound.iter().map(|b| &b.garment).find(|g| g.name == m.material.name);
            let paint = garment.and_then(|g| g.paints.iter().position(|p| Some(&p.picture) == m.material.base_color_texture.as_ref() && p.alpha == m.material.alpha && p.double_sided == m.material.double_sided));
            let mut look = garment.map_or_else(|| library.look().surface(&m.material.name), |g| g.look.clone());
            let own = skin.filter(|_| look.toned);
            look.color = own.unwrap_or(look.color);
            Ok(MadePart {
                own: own.is_some(),
                look,
                mesh: assembled_mesh_to_mesh(m, figure.outfit.has_colors, RenderAssetUsages::RENDER_WORLD, true).map_err(|e| e.to_string())?,
                surface: m.material.name.clone(),
                painted: paint.map(|p| (p, m.material.clone())),
                live: m.morph_targets.iter().map(|t| t.name.clone()).collect(),
            })
        })
        // Made all the same, off the frame: the figure is cut before its look is known.
        .filter(|p| !matches!(p, Ok(p) if p.look.hidden))
        .collect::<Result<_, String>>()?;
    told.extend(person.ignored.iter().map(|n| format!("human model {:?} has no shape {n:?}, or its weight is no number", model.name)));
    told.extend(figure.ignored.iter().map(|n| format!("human model {:?} has no expression {n:?} that could stay live", model.name)));
    let joints = person.local_joints(&model).into_iter().map(Vec3::from).collect();
    Ok(Made { wish, hung, joints, bindposes, parts, told, ms: start.elapsed().as_secs_f32() * 1e3, model })
}
