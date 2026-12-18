//! The foam texture (water-river-flow.md RF-4, FO-1): any grey picture becomes a pattern that an amount of foam cuts.
//!
//! The levels are equalised: the share of texels above `1 - a` is `a`, whatever the picture. So an amount of foam is the share of
//! the surface it covers, for every texture a mod brings, and far water can show that share itself. [`cut`] and [`share`] are the
//! twins of `water_foam.wesl`. The cut is Crest's (`Foam.hlsl` `WhiteFoamTexture`, MIT, through bevy-aqua 98d755f
//! `bevy-aqua-foam/src/shade.wgsl:137-173`), centred as in ocean-renderer-godot-csharp bea668b `foam_composite.gdshaderinc:70-74`
//! (MIT); [`generated`] is after the latter's `FoamDetail.cs` `Generate` (MIT), reduced to the clouds.

/// A slope (pattern per tile) the packed texture can hold.
pub const FOAM_SLOPE_RANGE: f32 = 64.0; // tunables: const (format: the slope range the texture stores)

/// The packed texture: every mip after the other, RGBA8: pattern, its slope along u and v (0.5 = none), 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoamPattern {
    pub px: u32,
    pub mips: u32,
    pub data: Vec<u8>,
}

/// The share of the surface an `amount` of foam covers once its edges are `soft` (half the edge, in levels): twin of the shader.
#[must_use]
pub fn cut(pattern: f32, amount: f32, soft: f32) -> f32 {
    let t = 1.0 + soft - (1.0 + 2.0 * soft) * amount.clamp(0.0, 1.0);
    let x = ((pattern - t + soft) / (2.0 * soft)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How thick the foam stands where it covers (0 at the edge of its holes, 1 at the picture's brightest): twin of the shader's
/// `foam_thick`. The levels are equalised, so over the covered surface it is even from 0 to 1, a half on average.
#[must_use]
pub fn thickness(pattern: f32, amount: f32) -> f32 {
    ((pattern - 1.0 + amount) / amount.max(1e-3)).clamp(0.0, 1.0)
}

/// The amount one of two overlaid copies gets at blend weight `w`: `1 - (1 - a)^w`. The weights sum to 1, so two independent
/// copies cover `a` together at every moment of the blend: the foam never pulses.
#[must_use]
pub fn share(amount: f32, w: f32) -> f32 {
    1.0 - (1.0 - amount.clamp(0.0, 1.0)).powf(w)
}

/// The pattern of a square, tiling grey picture of `px` (a power of two) texels a side; `None` for another shape.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn foam_pattern(grey: &[u8], px: u32) -> Option<FoamPattern> {
    let n = px as usize;
    if n < 2 || !px.is_power_of_two() || grey.len() != n * n {
        return None;
    }
    let mut count = [0u32; 256];
    for g in grey {
        count[usize::from(*g)] += 1;
    }
    let mut below = 0u32;
    let level = count.map(|c| {
        let middle = below as f32 + 0.5 * c as f32;
        below += c;
        middle / grey.len() as f32
    });
    let mut h: Vec<f32> = grey.iter().map(|g| level[usize::from(*g)]).collect();
    let (mut size, mut mips, mut data) = (n, 0, Vec::with_capacity(n * n * 16 / 3 + 4));
    loop {
        for y in 0..size {
            for x in 0..size {
                let at = |x: usize, y: usize| h[(y % size) * size + x % size];
                let per_tile = 0.5 * size as f32 / FOAM_SLOPE_RANGE;
                let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                let slope = |a: f32, b: f32| byte(0.5 + 0.5 * per_tile * (a - b));
                data.extend([byte(at(x, y)), slope(at(x + 1, y), at(x + size - 1, y)), slope(at(x, y + 1), at(x, y + size - 1)), 255]);
            }
        }
        mips += 1;
        if size == 1 {
            return Some(FoamPattern { px, mips, data });
        }
        let half = size / 2;
        h = (0..half * half).map(|i| (i % half * 2, i / half * 2)).map(|(x, y)| 0.25 * (h[y * size + x] + h[y * size + x + 1] + h[(y + 1) * size + x] + h[(y + 1) * size + x + 1])).collect();
        size = half;
    }
}

/// A tiling grey picture for a game that ships none: domain-warped clouds.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
pub fn generated(px: u32) -> Vec<u8> {
    let hash = |x: u32, y: u32, seed: u32| {
        let h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_add(seed.wrapping_mul(2_147_483_647));
        let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xFF_FFFF) as f32 / 16_777_216.0
    };
    let noise = |u: f32, v: f32, cells: u32, seed: u32| {
        let (x, y) = (u.rem_euclid(1.0) * cells as f32, v.rem_euclid(1.0) * cells as f32);
        let (i, j) = (x as u32, y as u32);
        let s = |f: f32| f * f * (3.0 - 2.0 * f);
        let (a, b) = (s(x.fract()), s(y.fract()));
        let g = |dx: u32, dy: u32| hash((i + dx) % cells, (j + dy) % cells, seed);
        let row = |dy: u32| g(0, dy) + (g(1, dy) - g(0, dy)) * a;
        row(0) + (row(1) - row(0)) * b
    };
    let clouds = |u: f32, v: f32, cells: u32, seed: u32| (0..5).map(|o| noise(u, v, cells << o, seed + o) * 0.55f32.powi(o.cast_signed())).sum::<f32>() * 0.474;
    (0..px * px)
        .map(|i| ((i % px) as f32 / px as f32, (i / px) as f32 / px as f32))
        .map(|(u, v)| clouds(u + 0.18 * (clouds(u, v, 3, 11) - 0.5), v + 0.18 * (clouds(u, v, 3, 23) - 0.5), 4, 37))
        .map(|c| (c * 255.0) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The amount is the share of the surface covered, for a picture of any levels, less the soft edge where foam is thin or
    /// nearly closed; none covers nothing, full covers all.
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn an_amount_covers_its_share() {
        let dark: Vec<u8> = generated(128).iter().map(|g| (f32::from(*g) / 255.0).powi(3).mul_add(120.0, 0.0) as u8).collect();
        for grey in [generated(128), dark] {
            let p = foam_pattern(&grey, 128).expect("square");
            let cover = |a: f32, w: f32| p.data[..128 * 128 * 4].as_chunks::<4>().0.iter().map(|t| cut(f32::from(t[0]) / 255.0, share(a, w), 0.06)).sum::<f32>() / (128.0 * 128.0);
            assert!(cover(0.0, 1.0) < 1e-6 && cover(1.0, 1.0) > 0.999);
            for a in [0.1, 0.3, 0.5, 0.8] {
                assert!((cover(a, 1.0) - a).abs() < 0.06, "{a}: {}", cover(a, 1.0));
                // Two overlaid copies at any blend cover as much as one.
                let both = 1.0 - (1.0 - cover(a, 0.3)) * (1.0 - cover(a, 0.7));
                assert!((both - a).abs() < 0.08, "{a}: both {both}");
            }
        }
    }

    #[test]
    fn mips_reach_one_texel_and_odd_shapes_are_refused() {
        let p = foam_pattern(&generated(64), 64).expect("square");
        assert_eq!((p.mips, p.data.len()), (7, 4 * (4096 + 1024 + 256 + 64 + 16 + 4 + 1)));
        assert!(foam_pattern(&[0; 12], 3).is_none() && foam_pattern(&[0; 12], 4).is_none());
    }
}
