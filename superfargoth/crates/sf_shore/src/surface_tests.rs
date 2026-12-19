//! S3c/B1: the coarse `surface` and `flow` mips' readback, its decode (surface, flow, carried frame) and sampling
//! for the CPU water query.

use glam::{DVec2, Vec2, Vec3};
use sf_tunables::{SetBy, Tunables};

use crate::ShoreFrame;
use crate::surface::{
    READBACK_FRAME_BYTES, SURFACE_MIPS, ShoreSurface, decode_readback_frame, encode_readback_frame, f16_to_f32, readback_bytes, readback_mip,
    readback_row_bytes, readback_side, readback_total_bytes,
};
use crate::tunables::{READBACK_TEXELS, ShoreSettings};

fn plain_frame() -> ShoreFrame {
    ShoreFrame::new(Vec2::new(10.0, -4.0), 8.0, Vec2::new(-1.0, 0.0))
}

/// An empty readback buffer for a `side` mip: `surface` map, `flow` map, then the frame trailer.
fn level_bytes(frame: &ShoreFrame, side: u32) -> Vec<u8> {
    let map = readback_bytes(side) as usize;
    let mut bytes = vec![0u8; usize::try_from(readback_total_bytes(side)).expect("fits in memory")];
    bytes[2 * map..2 * map + READBACK_FRAME_BYTES].copy_from_slice(&encode_readback_frame(frame));
    bytes
}

/// Writes one texel into the `surface` map (offset 0) or the `flow` map (offset 1) of a readback buffer.
fn put_surface(bytes: &mut [u8], side: u32, i: usize, j: usize, level: f32, depth: f32) {
    let row = readback_row_bytes(side) as usize;
    let off = j * row + i * 8;
    bytes[off..off + 4].copy_from_slice(&level.to_le_bytes());
    bytes[off + 4..off + 8].copy_from_slice(&depth.to_le_bytes());
}

fn put_flow(bytes: &mut [u8], side: u32, i: usize, j: usize, fx: f32, fz: f32) {
    let map = readback_bytes(side) as usize;
    let row = readback_row_bytes(side) as usize;
    let off = map + j * row + i * 8;
    let f = crate::solids::f16_bits;
    bytes[off..off + 2].copy_from_slice(&f(fx).to_le_bytes());
    bytes[off + 2..off + 4].copy_from_slice(&f(fz).to_le_bytes());
    bytes[off + 4..off + 6].copy_from_slice(&f(0.0).to_le_bytes());
    bytes[off + 6..off + 8].copy_from_slice(&f(0.0).to_le_bytes());
}

#[test]
fn readback_mip_and_row_bytes_follow_the_texel_budget() {
    // The default 128 texels: 1536 cells -> mip 4 (96), 1024 -> mip 3 (128), 64 cells -> mip 0.
    assert_eq!(readback_mip(1536, 128), 4);
    assert_eq!(readback_side(1536, 4), 96);
    assert_eq!(readback_mip(1024, 128), 3);
    assert_eq!(readback_side(1024, 3), 128);
    assert_eq!(readback_mip(64, 128), 0);
    assert_eq!(readback_mip(2048, 128), 4);
    assert_eq!(readback_side(2048, 4), 128);
    // Coarser and finer budgets; the last mip is a floor (48 > 32 still reads mip 5).
    assert_eq!(readback_mip(1536, 64), 5);
    assert_eq!(readback_side(1536, 5), 48);
    assert_eq!(readback_mip(1536, 32), SURFACE_MIPS - 1);
    assert_eq!(readback_mip(1536, 256), 3);
    assert_eq!(readback_side(1536, 3), 192);
    // Rows are padded to wgpu's 256-byte copy alignment, 8 bytes a texel.
    assert_eq!(readback_row_bytes(96), 768);
    assert_eq!(readback_row_bytes(48), 512);
    assert_eq!(readback_row_bytes(128), 1024);
    assert_eq!(readback_bytes(48), 512 * 48);
    // B1: the buffer is `surface` map + `flow` map + the 32 B frame trailer.
    assert_eq!(readback_total_bytes(48), 2 * 512 * 48 + READBACK_FRAME_BYTES as u64);
}

#[test]
fn the_readback_decodes_padded_rows_and_guards_non_finite() {
    // 384 cells, 64 texels: mip 3, side 48, 384-byte rows padded to 512.
    let mip = readback_mip(384, 64);
    assert_eq!((mip, readback_side(384, mip)), (3, 48));
    let frame = plain_frame();
    let row = readback_row_bytes(48) as usize;
    assert_eq!(row, 512);
    let mut bytes = level_bytes(&frame, 48);
    put_surface(&mut bytes, 48, 0, 0, 0.5, 1.0);
    put_surface(&mut bytes, 48, 47, 0, 0.25, 2.5);
    put_surface(&mut bytes, 48, 0, 47, 0.75, 0.0);
    put_surface(&mut bytes, 48, 47, 47, 0.125, 3.0);
    put_surface(&mut bytes, 48, 5, 5, f32::NAN, f32::INFINITY);
    // The padding past a row's 384 bytes stays untouched by the decode.
    for b in &mut bytes[48 * 8..row] {
        *b = 0xFF;
    }
    let s = ShoreSurface::from_readback(2.0, mip, 384, &bytes).expect("decodes");
    assert_eq!((s.mip, s.side, s.texels.len(), s.flow.len()), (3, 48, 48 * 48, 48 * 48));
    assert_eq!(s.frame, frame, "the frame comes from the buffer's trailer");
    assert_eq!(s.texels[0], [0.5, 1.0]);
    assert_eq!(s.texels[47], [0.25, 2.5]);
    assert_eq!(s.texels[47 * 48], [0.75, 0.0]);
    assert_eq!(s.texels[47 * 48 + 47], [0.125, 3.0]);
    assert_eq!(s.texels[5 * 48 + 5], [0.0, 0.0], "non-finite reads as 0");
    assert!(ShoreSurface::from_readback(2.0, mip, 384, &bytes[..bytes.len() - 1]).is_none(), "short buffer");
}

#[test]
fn the_flow_map_decodes_half_floats_and_turns_them_to_world() {
    // An `rgba16float` flow map beside the surface map, decoded to f32; non-finite half-words read as 0.
    let frame = plain_frame();
    let mut bytes = level_bytes(&frame, 4);
    put_flow(&mut bytes, 4, 0, 0, 0.5, 0.0);
    put_flow(&mut bytes, 4, 3, 3, -0.25, 0.75);
    put_flow(&mut bytes, 4, 1, 1, f32::NAN, f32::INFINITY);
    let s = ShoreSurface::from_readback(0.0, 0, 4, &bytes).expect("decodes");
    assert_eq!(s.flow[0], [0.5, 0.0]);
    assert!((s.flow[15][0] + 0.25).abs() < 2e-3 && (s.flow[15][1] - 0.75).abs() < 2e-3, "{:?}", s.flow[15]);
    assert_eq!(s.flow[5], [0.0, 0.0], "non-finite flow reads as 0");
    assert!((f16_to_f32(crate::solids::f16_bits(0.5)) - 0.5).abs() < 1e-6);
    assert!((f16_to_f32(crate::solids::f16_bits(-3.25)) + 3.25).abs() < 1e-3);
    assert_eq!(f16_to_f32(0x0000), 0.0);
    assert!(f16_to_f32(0x7e00).is_nan() && f16_to_f32(0x7c00).is_infinite());
}

#[test]
fn a_uniform_current_reads_back_within_two_centimetres_a_second() {
    // A uniform 0.5 m/s current along local +x in every texel: the decoded surface reports it in world XZ. The
    // frame is turned: seaward world +Z, so local +x is world (ez.y, -ez.x) with ez = -Z.
    let frame = ShoreFrame::new(Vec2::new(-20.0, 35.0), 72.0, Vec2::new(0.0, 1.0));
    assert!((frame.ez - Vec2::new(0.0, -1.0)).length() < 1e-6);
    assert!((frame.ex - Vec2::new(-1.0, 0.0)).length() < 1e-6, "{:?}", frame.ex);
    let side = 16u32;
    let mut bytes = level_bytes(&frame, side);
    for j in 0..side as usize {
        for i in 0..side as usize {
            put_surface(&mut bytes, side, i, j, 0.0, 2.0);
            put_flow(&mut bytes, side, i, j, 0.5, 0.0);
        }
    }
    let s = ShoreSurface::from_readback(0.0, 0, side, &bytes).expect("decodes");
    let world = frame.to_world(Vec2::new(10.0, -7.0));
    let sample = s.at(DVec2::new(f64::from(world.x), f64::from(world.y))).expect("inside");
    let want = Vec3::new(-0.5, 0.0, 0.0);
    assert!((sample.velocity - want).length() < 0.02, "velocity {:?} vs {want:?}", sample.velocity);
}

#[test]
fn a_readback_samples_in_its_own_frame_across_a_move() {
    // The same world field (level = 0.1 * world x) as seen by a square before and after a 4 m grid move along its
    // local +x: each readback carries its own frame, so both decode and sample the same world height at one point.
    let a = ShoreFrame::new(Vec2::new(10.0, -4.0), 8.0, Vec2::new(-1.0, 0.0));
    let moved_local = 4.0_f32;
    let b = ShoreFrame { at: a.at + a.ex * moved_local, ..a };
    assert!((b.at - Vec2::new(10.0, -8.0)).length() < 1e-6, "{:?}", b.at);
    let side = 4u32;
    let of = |frame: &ShoreFrame| {
        let mut bytes = level_bytes(frame, side);
        for j in 0..side {
            for i in 0..side {
                let half = frame.size * 0.5;
                let local = Vec2::new(-half + (i as f32 + 0.5) * frame.size / side as f32, -half + (j as f32 + 0.5) * frame.size / side as f32);
                let world = frame.to_world(local);
                put_surface(&mut bytes, side, i as usize, j as usize, 0.1 * world.x, 1.5);
            }
        }
        bytes
    };
    let sa = ShoreSurface::from_readback(0.0, 0, side, &of(&a)).expect("decodes a");
    let sb = ShoreSurface::from_readback(0.0, 0, side, &of(&b)).expect("decodes b");
    assert_eq!(sa.frame, a);
    assert_eq!(sb.frame, b, "each readback carries the frame it was copied in");
    assert_ne!(sa.frame, sb.frame);
    // The world point is inside both squares; the field is linear, so bilinear sampling reproduces it exactly.
    let p = DVec2::new(10.5, -6.0);
    let ha = sa.at(p).expect("inside a").height;
    let hb = sb.at(p).expect("inside b").height;
    let want = 0.1 * p.x;
    assert!((ha - want).abs() < 1e-3, "a {ha} vs {want}");
    assert!((hb - want).abs() < 1e-3, "b {hb} vs {want}");
    // A readback whose trailer is damaged (non-finite or zero-size frame) is refused.
    let mut bad = of(&a);
    let tail = bad.len() - READBACK_FRAME_BYTES;
    bad[tail + 8..tail + 12].copy_from_slice(&0.0f32.to_le_bytes());
    assert!(ShoreSurface::from_readback(0.0, 0, side, &bad).is_none(), "zero-size frame refused");
    assert!(decode_readback_frame(&[0xFF; READBACK_FRAME_BYTES]).is_none());
}

#[test]
fn the_surface_samples_bilinearly_and_clamps_at_the_rim() {
    // A 8 m square with 4 texels a side (2 m texels, centres at -3, -1, 1, 3).
    let frame = plain_frame();
    let mut texels = Vec::new();
    for j in 0..4u32 {
        for i in 0..4u32 {
            texels.push([0.5 * i as f32 + 0.25 * j as f32 + 1.0, 2.0]);
        }
    }
    // One dry corner: depth clamps at 0.
    texels[0] = [1.0, -1.0];
    let s = ShoreSurface { frame, sea_level: 2.5, fade: 1.0, mip: 0, side: 4, texels, flow: vec![[0.0, 0.0]; 16] };
    let world = |lx: f32, lz: f32| {
        let w = frame.to_world(Vec2::new(lx, lz));
        DVec2::new(f64::from(w.x), f64::from(w.y))
    };
    // At a wet texel centre (local -1, -1): the texel's own level, plus the sea level.
    let a = s.at(world(-1.0, -1.0)).expect("inside");
    assert!((a.height - (2.5 + 1.75)).abs() < 1e-5, "{a:?}");
    assert!((a.depth - 2.0).abs() < 1e-6);
    assert_eq!(a.velocity, Vec3::ZERO);
    // The grid rises 0.5 per 2 m texel along local x and 0.25 along local z; local x is world -Z, local z world +X.
    let tilt = Vec3::new(-0.125, 1.0, 0.25).normalize();
    assert!((a.normal - tilt).length() < 2e-3, "{:?} vs {tilt:?}", a.normal);
    // The dry corner is clamped to no depth (the rim and a wet texel's way to the dry one).
    assert_eq!(s.at(world(-3.0, -3.0)).expect("inside").depth, 0.0);
    assert_eq!(s.at(world(-4.0, -4.0)).expect("on the rim").depth, 0.0);
    assert_eq!(s.at(world(-2.5, -3.0)).expect("inside").depth, 0.0, "-0.25 clamps to 0");
    let corner = s.at(world(-4.0, -4.0)).expect("on the rim");
    assert!((corner.height - 3.5).abs() < 1e-5, "{corner:?}");
    // Between four centres (local 0, 0): the mean of texels 1..3 in both axes.
    let avg = (1.75 + 2.25 + 2.0 + 2.5) * 0.25; // 0.5i + 0.25j + 1 over i,j in {1,2}
    let m = s.at(world(0.0, 0.0)).expect("inside");
    assert!((m.height - (2.5 + avg)).abs() < 1e-5, "{m:?} vs {}", 2.5 + avg);
    // Outside the square (either axis): no sample, also through the trait.
    assert!(s.at(world(-4.1, 0.0)).is_none());
    assert!(s.at(world(0.0, 4.1)).is_none());
    assert!(sf_water::SimSurface::sample(&s, world(0.0, 4.1)).is_none());
    assert!(sf_water::SimSurface::sample(&s, world(0.5, 0.5)).is_some());
}

#[test]
fn the_normal_follows_the_tilt_in_the_world_frame() {
    // The frame rotated: open sea towards world -X, so local x is world -Z and local z is world +X.
    let frame = plain_frame();
    assert!((frame.ez - Vec2::new(1.0, 0.0)).length() < 1e-6);
    assert!((frame.ex - Vec2::new(0.0, -1.0)).length() < 1e-6);
    // A plane tilted in the local frame: level = 1 + 0.2 * lx + 0.05 * lz.
    let side = 8u32;
    let mut texels = Vec::with_capacity((side * side) as usize);
    for j in 0..side {
        for i in 0..side {
            let lx = -4.0 + (f64::from(i) + 0.5) * 1.0;
            let lz = -4.0 + (f64::from(j) + 0.5) * 1.0;
            #[allow(clippy::cast_possible_truncation)]
            texels.push([(1.0 + 0.2 * lx + 0.05 * lz) as f32, 1.0]);
        }
    }
    let s = ShoreSurface { frame, sea_level: 0.0, fade: 1.0, mip: 0, side, texels, flow: vec![[0.0, 0.0]; (side * side) as usize] };
    // World position of local (0.3, -0.2).
    let w = frame.to_world(Vec2::new(0.3, -0.2));
    let sample = s.at(DVec2::new(f64::from(w.x), f64::from(w.y))).expect("inside");
    // dh/dworld_x = 0.05 (local z along +X); dh/dworld_z = -0.2 (local x along -Z).
    let want = Vec3::new(-0.05, 1.0, 0.2).normalize();
    assert!((sample.normal - want).length() < 2e-3, "{:?} vs {want:?}", sample.normal);
    assert!((sample.height - (1.0 + 0.2 * 0.3 + 0.05 * -0.2)).abs() < 2e-3, "{}", sample.height);
}

/// `shore.readback_texels` is 128 by default; an override changes the mip and the side read back.
#[test]
fn the_tunable_override_changes_the_readback_mip() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    assert_eq!(base.readback_texels, 128);
    assert_eq!(readback_mip(1536, base.readback_texels), 4);
    let id = store.id_of(&READBACK_TEXELS).expect("registered");
    store.write(id, 64_u32, SetBy::User).expect("in range");
    let coarse = ShoreSettings::read(&mut store).expect("reads");
    assert_eq!(coarse.readback_texels, 64);
    assert_eq!(readback_mip(1536, coarse.readback_texels), 5);
    assert_eq!(readback_side(1536, 5), 48);
}

/// J6: the surface's weight for the query's blend across the window's edge is Swash's `domain_mask` on the edge
/// distance (smoothstep 0.1..3.0 m) times the window's fade: 1 in the interior and at 3 m in, 0 at the rim and
/// outside, and the fade scales it.
#[test]
fn the_surface_weight_is_swashs_domain_mask_times_the_fade() {
    let frame = plain_frame(); // 8 m square (half 4) at (10, -4), seaward -X
    let s = ShoreSurface { frame, sea_level: 0.0, fade: 1.0, mip: 0, side: 1, texels: vec![[0.0, 0.0]], flow: vec![[0.0, 0.0]] };
    let at = |local: Vec2| {
        let w = frame.to_world(local);
        DVec2::new(f64::from(w.x), f64::from(w.y))
    };
    let weight = |local: Vec2| sf_water::SimSurface::weight(&s, at(local));
    assert_eq!(weight(Vec2::ZERO), 1.0, "the interior is all sim");
    let e = |d: f32| -> f32 {
        let t = ((d - 0.1) / 2.9).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Local +Z edge distances e = 4 - |z|: at 3 m inside the edge (z 1) weight 1; at 1 m (z 3) the smoothstep;
    // at 0.05 m (z 3.95) and outside (z 4) weight 0.
    assert!((weight(Vec2::new(0.0, 1.0)) - 1.0).abs() < 1e-6, "3 m in is full");
    assert!((weight(Vec2::new(0.0, 3.0)) - e(1.0)).abs() < 1e-6, "1 m in: {}", weight(Vec2::new(0.0, 3.0)));
    assert!(weight(Vec2::new(0.0, 3.95)).abs() < 1e-6, "0.05 m in is 0");
    assert_eq!(weight(Vec2::new(0.0, 4.0)), 0.0, "the rim");
    // The corner uses max(|x|, |z|), the same edge distance as the shader.
    assert!((weight(Vec2::new(3.0, 3.0)) - e(1.0)).abs() < 1e-6);
    // The fade scales it (the moving window's ramp).
    let mut half = s.clone();
    half.fade = 0.5;
    assert!((sf_water::SimSurface::weight(&half, at(Vec2::new(0.0, 3.0))) - 0.5 * e(1.0)).abs() < 1e-6);
    assert_eq!(sf_water::SimSurface::weight(&half, at(Vec2::ZERO)), 0.5);
}
