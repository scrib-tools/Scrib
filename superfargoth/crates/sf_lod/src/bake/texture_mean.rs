//! `lod.texture`: what a proxy's vertex colors take from a texture, one small product per texture and kind of mean, so
//! a texture that many models share is decoded once.

use std::sync::Arc;

use glam::Vec4;
use sf_bake::{BakeError, PlanCx, ProductKey, RunCx, Step};

use super::{TEXTURE_STEP, step_err};
use crate::texture::{MeanTexels, TextureDecoder};

/// Which mean a material takes of its texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeanKind {
    /// Alpha-weighted ([`MeanTexels::average_blended`]).
    Blended,
    /// Over the texels whose alpha byte is at least this ([`MeanTexels::average`]); 256: none passes.
    From(u16),
}

impl MeanKind {
    /// The mean over the texels that pass `cutoff`. Cutoffs that let the same bytes pass are the same kind.
    pub fn passing(cutoff: f32) -> Self {
        // `average`'s own test, which rises with the byte.
        Self::From((0..=u8::MAX).find(|&a| !fails(a, cutoff)).map_or(256, u16::from))
    }

    /// The product holding this mean of the texture a material names `path`.
    pub fn key(self, path: &str) -> ProductKey {
        let subject = match self {
            Self::Blended => format!("blend/{path}"),
            Self::From(a) => format!("a{a}/{path}"),
        };
        ProductKey::new(TEXTURE_STEP, subject)
    }

    fn parse(subject: &str) -> Option<(Self, &str)> {
        let (kind, path) = subject.split_once('/')?;
        let kind = match kind.strip_prefix('a') {
            Some(a) => Self::From(a.parse().ok().filter(|a| *a <= 256)?),
            None if kind == "blend" => Self::Blended,
            None => return None,
        };
        Some((kind, path))
    }

    fn of(self, texels: &MeanTexels) -> Vec4 {
        match self {
            Self::Blended => texels.average_blended(),
            // Above 1 when nothing passes.
            Self::From(a) => texels.average(f32::from(a) / 255.0),
        }
    }
}

/// Whether [`MeanTexels::average`] leaves out a texel of alpha `a`.
fn fails(a: u8, cutoff: f32) -> bool {
    f32::from(a) / 255.0 < cutoff
}

/// Decodes a `lod.texture` product.
pub(super) fn read(key: &ProductKey, bytes: &[u8]) -> Result<Option<Vec4>, BakeError> {
    let mean: Option<[f32; 4]> = postcard::from_bytes(bytes).map_err(|e| BakeError::step(key, e))?;
    Ok(mean.map(Vec4::from_array))
}

/// The averages of one texture. The files it could be are looked for here, so one that appears later makes this small
/// product again, and the policies only when the averages are others.
pub struct TextureStep(pub Option<Arc<dyn TextureDecoder>>);

impl Step for TextureStep {
    fn id(&self) -> &'static str {
        TEXTURE_STEP
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.param("textures", self.0.as_ref().map_or(0, |t| t.version() + 1).to_le_bytes());
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (kind, path) = MeanKind::parse(subject).ok_or_else(|| step_err(TEXTURE_STEP, subject, "malformed subject"))?;
        let mut mean = None;
        if let Some(decoder) = &self.0 {
            for candidate in decoder.candidates(path) {
                if cx.file_exists(&candidate)? {
                    let bytes = cx.read_file(&candidate)?;
                    mean = decoder.mean_texels(&candidate, &bytes).map(|t| kind.of(&t).to_array());
                    break;
                }
            }
        }
        postcard::to_stdvec(&mean).map_err(|e| step_err(TEXTURE_STEP, subject, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutoffs_share_a_kind_only_when_the_same_bytes_pass() {
        let near = |c: f32| [c.next_down(), c, c.next_up()];
        let cutoffs = (0..=u8::MAX).flat_map(|a| near(f32::from(a) / 255.0)).chain([0.0, 0.01, 0.5, 1.5, -1.0, f32::NAN, f32::INFINITY]);
        for cutoff in cutoffs {
            let kind = MeanKind::passing(cutoff);
            let MeanKind::From(first) = kind else { panic!("{kind:?}") };
            for a in 0..=u8::MAX {
                assert_eq!(!fails(a, cutoff), u16::from(a) >= first, "alpha {a} at cutoff {cutoff}");
                assert_eq!(fails(a, cutoff), fails(a, f32::from(first) / 255.0), "alpha {a} at cutoff {cutoff}, taken again");
            }
            let key = kind.key("a/b.tex");
            assert_eq!(MeanKind::parse(&key.subject), Some((kind, "a/b.tex")));
        }
        assert_eq!(MeanKind::parse(&MeanKind::Blended.key("a1/b.tex").subject), Some((MeanKind::Blended, "a1/b.tex")));
        assert_eq!((MeanKind::parse("a999/x"), MeanKind::parse("x"), MeanKind::parse("b/x")), (None, None, None));
    }
}
