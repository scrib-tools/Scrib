//! The `collision.cook` bake step (locomotion.md "Ground probes"), on the
//! conventions of `sf_model::steps` and `sf_anim::steps`.
//!
//! Subject: a model path (the same subject as `mesh.cook`). Output: a
//! [`CollisionMesh`] (`SFCL`). The geometry is the model's authored
//! collision when the adapter has it ([`CollisionRules::authored`], e.g. a
//! legacy format's collision nodes), else a render LOD of the `mesh.cook`
//! product (LOD1 by default: collision needn't follow every bevel). Models
//! `mesh.cook` skipped (animated, skinned) get an empty mesh: no static
//! collision in M3. Mods can ship `collision/<model path>.sfcol`, which
//! wins (authored beats derived).
//!
//! `collision.surface`, same subject: the [`SurfaceSheet`] of that mesh, its textures' names by triangle. A product of its own,
//! so that the mesh's bytes, which nav tiles and mods' files go by, stay what they are. A mod's `.sfcol` gets names from a
//! `collision/<model path>.sfsheet` of its own.
//!
//! Adapter data that isn't a file enters the key as parameters: the rules'
//! version and the cook settings.

use std::sync::Arc;

use glam::Affine3A;
use serde::{Deserialize, Serialize};
use sf_bake::{BakeError, Baker, PlanCx, ProductKey, RunCx, Step};
use sf_model::steps::MeshCookStep;
use sf_model::{Cooked, Material};

use crate::probe::{SurfaceId, SurfaceNames};
use crate::statics::{COLLISION_FORMAT, CollisionBuilder, CollisionMesh};
use crate::surface_sheet::{SHEET_FORMAT, SurfaceSheet, texture_stem};

pub const COLLISION_COOK: &str = "collision.cook";
pub const COLLISION_SURFACE: &str = "collision.surface";
/// [`SurfaceSheet::origin`] of a shape derived from the render mesh.
pub const RENDER_ORIGIN: &str = "render mesh";

/// How render geometry becomes collision.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollisionSettings {
    /// Render LOD used when there is no authored collision (clamped to the
    /// chain's length).
    pub lod: u8,
    /// Vertex weld grid, meters.
    pub weld: f32,
}

impl Default for CollisionSettings {
    fn default() -> Self {
        Self { lod: 1, weld: 1e-3 }
    }
}

/// Adapter hooks of `collision.cook`. Must be deterministic.
pub trait CollisionRules: Send + Sync {
    /// Static inputs of [`Self::authored`] (e.g. the model file). The
    /// `mesh.cook` product is always planned.
    fn plan(&self, _subject: &str, _cx: &mut PlanCx) {}
    /// Authored collision geometry for the model, read through `cx`; `None`
    /// derives it from the render LOD.
    fn authored(&self, _subject: &str, _cx: &mut RunCx<'_>) -> Result<Option<CollisionMesh>, BakeError> {
        Ok(None)
    }
    /// The sheet of [`Self::authored`]'s mesh, for the models that gives one: its triangles in the same order.
    /// `None` takes the textures of the render LOD.
    fn sheet(&self, _subject: &str, _cx: &mut RunCx<'_>) -> Result<Option<SurfaceSheet>, BakeError> {
        Ok(None)
    }
    /// The surface of render triangles with this material.
    fn surface(&self, _material: &Material) -> SurfaceId {
        SurfaceId::DEFAULT
    }
    /// Bump when the rules' output changes (part of the key).
    fn version(&self) -> u32 {
        0
    }
}

/// Framework defaults: no authored collision, one surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultCollisionRules;

impl CollisionRules for DefaultCollisionRules {}

/// `collision.cook`: a model's static collision mesh.
pub struct CollisionCookStep {
    pub rules: Arc<dyn CollisionRules>,
    pub settings: CollisionSettings,
}

impl CollisionCookStep {
    /// Registers `collision.cook` and `collision.surface`.
    pub fn register(rules: Arc<dyn CollisionRules>, settings: CollisionSettings, baker: &mut Baker) {
        baker.register(Self { rules: rules.clone(), settings });
        baker.register(CollisionSurfaceStep { rules, settings });
    }
}

/// Collision from a cooked render model: one LOD, welded, surfaces by material.
pub fn from_cooked(cooked: &Cooked, settings: &CollisionSettings, rules: &dyn CollisionRules) -> Result<CollisionMesh, String> {
    welded(cooked, *settings, |m| rules.surface(m))
}

fn welded(cooked: &Cooked, settings: CollisionSettings, mut surface_of: impl FnMut(&Material) -> SurfaceId) -> Result<CollisionMesh, String> {
    let Cooked::Static(model) = cooked else {
        return Ok(CollisionMesh::default());
    };
    let mut builder = CollisionBuilder::new(settings.weld);
    let Some(lod) = model.lods.get(usize::from(settings.lod).min(model.lods.len().saturating_sub(1))) else {
        return Ok(CollisionMesh::default());
    };
    for sub in &lod.submeshes {
        let (vertices, indices) = sub.decode().map_err(|e| e.to_string())?;
        let positions: Vec<[f32; 3]> = vertices.iter().map(|v| v.position).collect();
        let surface = model.materials.get(sub.material as usize).map_or(SurfaceId::DEFAULT, &mut surface_of);
        builder.add(&positions, &indices, Affine3A::IDENTITY, surface);
    }
    Ok(builder.finish())
}

impl Step for CollisionCookStep {
    fn id(&self) -> &'static str {
        COLLISION_COOK
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.product(MeshCookStep::ID, subject);
        self.rules.plan(subject, cx);
        cx.param("settings", postcard::to_stdvec(&self.settings).expect("in-memory serialization"));
        cx.param("rules", self.rules.version().to_le_bytes().to_vec());
        cx.param("format", COLLISION_FORMAT.to_le_bytes().to_vec());
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let key = ProductKey::new(COLLISION_COOK, subject);
        if let Some(mesh) = self.rules.authored(subject, cx)? {
            return Ok(mesh.to_bytes());
        }
        let bytes = cx.product(MeshCookStep::ID, subject)?;
        let cooked = Cooked::from_bytes(&bytes).map_err(|e| BakeError::step(&key, e))?;
        let mesh = from_cooked(&cooked, &self.settings, self.rules.as_ref()).map_err(|e| BakeError::step(&key, e))?;
        Ok(mesh.to_bytes())
    }
    fn override_path(&self, subject: &str) -> Option<String> {
        Some(format!("collision/{subject}.sfcol"))
    }
}

/// `collision.surface`: what a model's `collision.cook` mesh is textured with.
pub struct CollisionSurfaceStep {
    pub rules: Arc<dyn CollisionRules>,
    pub settings: CollisionSettings,
}

impl Step for CollisionSurfaceStep {
    fn id(&self) -> &'static str {
        COLLISION_SURFACE
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        // The mesh first: rules that read a model for it can keep the sheet for this step.
        cx.product(COLLISION_COOK, subject);
        self.rules.plan(subject, cx);
        cx.param("settings", postcard::to_stdvec(&self.settings).expect("in-memory serialization"));
        cx.param("rules", self.rules.version().to_le_bytes().to_vec());
        cx.param("format", SHEET_FORMAT.to_le_bytes().to_vec());
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        if let Some(sheet) = self.rules.sheet(subject, cx)? {
            return Ok(sheet.to_bytes());
        }
        let fail = |e: String| BakeError::step(&ProductKey::new(COLLISION_SURFACE, subject), e);
        let cooked = Cooked::from_bytes(&cx.product(MeshCookStep::ID, subject)?).map_err(|e| fail(e.to_string()))?;
        let mut names = SurfaceNames::default();
        let texture = |m: &Material| names.id(m.base_color_texture.as_deref().map_or("", texture_stem));
        let mut mesh = welded(&cooked, self.settings, texture).map_err(fail)?;
        Ok(SurfaceSheet::take(RENDER_ORIGIN, &names, &mut mesh).to_bytes())
    }
    fn override_path(&self, subject: &str) -> Option<String> {
        Some(format!("collision/{subject}.sfsheet"))
    }
}
