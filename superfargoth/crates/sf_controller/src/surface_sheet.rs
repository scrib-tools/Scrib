//! What a collision mesh is textured with, triangle by triangle: names, never surfaces, so that what a texture is made of can
//! change without a bake. A product of its own (`collision.surface`) beside the mesh's, whose bytes know nothing of it.

use serde::{Deserialize, Serialize};

use crate::FormatError;
use crate::probe::{SurfaceId, SurfaceNames};
use crate::statics::CollisionMesh;

/// Version of the `collision.surface` product format.
pub const SHEET_FORMAT: u32 = 1;
const MAGIC: [u8; 4] = *b"SFCN";

/// The textures of one [`CollisionMesh`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceSheet {
    /// Where the shape comes from, in the adapter's words: for reports.
    pub origin: String,
    /// The textures' names ([`texture_stem`]), each once.
    pub names: Vec<String>,
    /// Per triangle of the mesh, in its order: 0 for no texture, else the place in `names` plus one.
    pub triangles: Vec<u16>,
}

impl SurfaceSheet {
    /// The sheet of `mesh`, whose triangles were given the ids `names` gave their textures; its surfaces are the default's after.
    pub fn take(origin: &str, names: &SurfaceNames, mesh: &mut CollisionMesh) -> Self {
        let triangles = mesh.surfaces.iter().map(|s| s.0).collect();
        mesh.surfaces.fill(SurfaceId::DEFAULT);
        Self { origin: origin.to_owned(), names: names.iter().map(str::to_owned).collect(), triangles }
    }

    /// Whether this can be the sheet of `mesh`: as many triangles. A mesh a mod ships in place of the cooked one has others.
    #[must_use]
    pub fn fits(&self, mesh: &CollisionMesh) -> bool {
        self.triangles.len() == mesh.triangles.len()
    }

    /// Triangles without a texture.
    #[must_use]
    pub fn unnamed(&self) -> usize {
        self.triangles.iter().filter(|t| **t == 0).count()
    }

    /// The texture of `triangle`.
    #[must_use]
    pub fn name(&self, triangle: usize) -> Option<&str> {
        let place = usize::from(*self.triangles.get(triangle)?).checked_sub(1)?;
        self.names.get(place).map(String::as_str)
    }

    /// What the product holds in memory, about.
    #[must_use]
    pub fn held_bytes(&self) -> usize {
        size_of::<Self>() + self.triangles.len() * 2 + self.names.iter().map(|n| n.len() + size_of::<String>()).sum::<usize>()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&SHEET_FORMAT.to_le_bytes());
        out.extend(postcard::to_stdvec(self).expect("in-memory serialization"));
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 8 || bytes[..4] != MAGIC {
            return Err(FormatError::Magic);
        }
        let found = u32::from_le_bytes(bytes[4..8].try_into().expect("4 bytes"));
        if found != SHEET_FORMAT {
            return Err(FormatError::Version { found, expected: SHEET_FORMAT });
        }
        let sheet: Self = postcard::from_bytes(&bytes[8..]).map_err(|e| FormatError::Decode(e.to_string()))?;
        if sheet.triangles.iter().any(|t| usize::from(*t) > sheet.names.len()) {
            return Err(FormatError::Decode("inconsistent surface sheet".into()));
        }
        Ok(sheet)
    }
}

/// The name a texture goes by here: its file's, without folder and extension, as a replacement in another format keeps it.
#[must_use]
pub fn texture_stem(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

#[cfg(test)]
mod tests {
    use glam::Affine3A;

    use super::*;
    use crate::CollisionBuilder;

    /// A 1 m square at `x` as two triangles, its corners a hair off where the next one's are.
    fn square(x: f32) -> ([[f32; 3]; 4], [u32; 6]) {
        ([[x + 1e-5, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x + 1.0, 0.0, 1.0], [x + 1e-5, 0.0, 1.0]], [0, 1, 2, 0, 2, 3])
    }

    #[test]
    fn names_stay_with_their_triangles_through_weld_and_dedupe() {
        let mut names = SurfaceNames::default();
        let mut builder = CollisionBuilder::new(1e-3);
        let mut add = |x: f32, texture: &str| {
            let (positions, indices) = square(x);
            builder.add(&positions, &indices, Affine3A::IDENTITY, names.id(texture_stem(texture)));
        };
        add(0.0, "textures/TX_Zorp.dds");
        // The same square again under another texture goes, and what follows must not move.
        add(0.0, "textures/tx_twice.dds");
        add(1.0, "textures\\sub\\tx_goo.tga");
        add(2.0, "");
        let mut mesh = builder.finish();
        let sheet = SurfaceSheet::take("made up", &names, &mut mesh);
        assert_eq!((mesh.positions.len(), mesh.triangles.len()), (8, 6), "welded, the double gone");
        let of = |t: usize| sheet.name(t);
        assert_eq!([0, 1, 2, 3, 4, 5].map(of), [Some("tx_zorp"), Some("tx_zorp"), Some("tx_goo"), Some("tx_goo"), None, None]);
        assert!(sheet.fits(&mesh) && sheet.unnamed() == 2);
        assert!(mesh.surfaces.iter().all(|s| *s == SurfaceId::DEFAULT), "the mesh itself knows no name");
        assert_eq!(SurfaceSheet::from_bytes(&sheet.to_bytes()).unwrap(), sheet);
        mesh.triangles.pop();
        assert!(!sheet.fits(&mesh), "another mesh");
    }

    #[test]
    fn damaged_and_foreign_sheets_are_refused() {
        let sheet = SurfaceSheet { origin: "made up".into(), names: vec!["tx_goo".into()], triangles: vec![1, 0, 1] };
        let good = sheet.to_bytes();
        for cut in 0..good.len() {
            assert!(SurfaceSheet::from_bytes(&good[..cut]).is_err(), "cut at {cut}");
        }
        assert!(matches!(SurfaceSheet::from_bytes(&CollisionMesh::default().to_bytes()), Err(FormatError::Magic)));
        // Any one byte changed: an error or a sheet whose names can be asked for, never a panic.
        for at in 0..good.len() {
            for with in [0, 1, 0x7f, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[at] = with;
                if let Ok(sheet) = SurfaceSheet::from_bytes(&bad) {
                    let _ = (0..=sheet.triangles.len()).filter_map(|t| sheet.name(t)).count();
                }
            }
        }
        // A list said to be as long as a number goes: no room is made for it before it is there.
        let mut huge = good[..8].to_vec();
        huge.extend([0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]);
        assert!(SurfaceSheet::from_bytes(&huge).is_err());
        let place = SurfaceSheet { triangles: vec![2], ..sheet };
        assert!(SurfaceSheet::from_bytes(&place.to_bytes()).is_err(), "a name that is not there");
    }

    #[test]
    fn a_texture_goes_by_its_files_name() {
        assert_eq!(["a/b.c/tx_goo.dds", "tx_goo", "x\\tx_goo.tga", ""].map(texture_stem), ["tx_goo", "tx_goo", "tx_goo", ""]);
    }
}
