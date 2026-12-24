//! What a texture is made of, by a word in its name (records [`SurfaceTexture`], kind [`SURFACE_TEXTURE_KIND`]), and the surfaces of a
//! shape that follow from it ([`TriangleSurfaces`]). A bake keeps the names only ([`SurfaceSheet`]), so the words can change while it runs.
//!
//! Every texture's name has one number in the [`SurfaceTable`], held by all shapes that use it. A shape made off the main thread takes
//! its numbers under the table's lock; new words write the same numbers again under it. So a change reaches every shape there is and
//! every one being made, without a list of shapes or a new shape. A cast reads the number, without the lock.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::probe::{SurfaceId, SurfaceNames};
use crate::statics::CollisionMesh;
use crate::surface_sheet::SurfaceSheet;

/// Record kind of a [`SurfaceTexture`]; the record id is the keyword.
// content: code (the id of a record format, not of a record)
pub const SURFACE_TEXTURE_KIND: &str = "sf.surface.texture";

/// The surface of the textures with the record's id in their name ([`crate::texture_stem`]), whatever the case. The longest such id
/// counts, among equals the first in the alphabet. An id of nothing but spaces is in no name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceTexture {
    /// The surface's name, a [`SurfaceNames`] word.
    pub surface: String,
}

/// Registers [`SURFACE_TEXTURE_KIND`] with `db`.
pub fn register_surface_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<SurfaceTexture>(SURFACE_TEXTURE_KIND)
}

/// The surface of each triangle of a shape, shared by whatever is made from it.
#[derive(Clone, Debug)]
pub struct TriangleSurfaces {
    /// Per triangle: its [`SurfaceId`], or with `textures` its place there plus one, 0 for none.
    triangles: Arc<[u16]>,
    textures: Option<Arc<[Arc<AtomicU16>]>>,
}

impl TriangleSurfaces {
    /// Those `mesh` itself says.
    #[must_use]
    pub fn of_mesh(mesh: &CollisionMesh) -> Self {
        Self { triangles: mesh.surfaces.iter().map(|s| s.0).collect(), textures: None }
    }

    /// The surface of `triangle` now.
    #[must_use]
    pub fn at(&self, triangle: u32) -> SurfaceId {
        let Some(&n) = self.triangles.get(triangle as usize) else { return SurfaceId::DEFAULT };
        let Some(textures) = &self.textures else { return SurfaceId(n) };
        let texture = usize::from(n).checked_sub(1).and_then(|i| textures.get(i));
        texture.map_or(SurfaceId::DEFAULT, |t| SurfaceId(t.load(Ordering::Relaxed)))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }
}

/// The surfaces of textures (module docs). A clone is the same table.
#[derive(Clone, Debug, Default)]
pub struct SurfaceTable(Arc<Mutex<Table>>);

#[derive(Debug, Default)]
struct Table {
    /// Keywords in lower case, the one that counts first.
    words: Vec<(RecordId, SurfaceId)>,
    /// By the texture's name in lower case, its [`SurfaceId`].
    textures: HashMap<String, Arc<AtomicU16>>,
}

impl Table {
    fn surface(&self, texture: &str) -> SurfaceId {
        self.words.iter().find(|(word, _)| texture.contains(word.as_str())).map_or(SurfaceId::DEFAULT, |(_, s)| *s)
    }
}

impl SurfaceTable {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The words are those of `db` from now on, for every shape already made too. How many there are.
    pub fn load(&self, db: &RecordDb, names: &mut SurfaceNames) -> usize {
        let mut words: Vec<_> =
            db.iter::<SurfaceTexture>().filter(|(word, _)| !word.as_str().trim().is_empty()).map(|(word, t)| (word.clone(), names.id(t.surface.trim()))).collect();
        words.sort_by(|(a, _), (b, _)| b.as_str().len().cmp(&a.as_str().len()).then_with(|| a.cmp(b)));
        let mut table = self.lock();
        table.words = words;
        // Clones are only made under the lock: one holder is the table alone, no shape uses it any more.
        table.textures.retain(|_, n| Arc::strong_count(n) > 1);
        for (texture, n) in &table.textures {
            n.store(table.surface(texture).0, Ordering::Relaxed);
        }
        table.words.len()
    }

    /// The surfaces of the shape whose textures `sheet` names, now and after each [`Self::load`].
    #[must_use]
    pub fn surfaces(&self, sheet: &SurfaceSheet) -> TriangleSurfaces {
        let mut table = self.lock();
        let number = |name: &String| {
            let name = name.to_ascii_lowercase();
            if let Some(n) = table.textures.get(&name) {
                return n.clone();
            }
            let n = Arc::new(AtomicU16::new(table.surface(&name).0));
            table.textures.insert(name, n.clone());
            n
        };
        let textures = sheet.names.iter().map(number).collect();
        TriangleSurfaces { triangles: sheet.triangles.as_slice().into(), textures: Some(textures) }
    }
}

#[cfg(test)]
#[path = "surface_table_tests.rs"]
mod tests;
