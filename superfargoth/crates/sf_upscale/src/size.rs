//! Which render resolution, jitter and mip bias belong to an output size and a ratio (output over render, per axis).
//! AMD's own functions behind plain names (`super-resolution-upscaler.md` of its SDK).

use sp_fidelity::fsr3upscaler::{ffx_fsr3_upscaler_get_jitter_offset, ffx_fsr3_upscaler_get_jitter_phase_count};

/// The resolution to render at for `output`: rounded down, never 0.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "texture sizes")]
pub fn render_size(output: [u32; 2], ratio: f32) -> [u32; 2] {
    output.map(|n| ((n as f32 / ratio.max(1.0)) as u32).max(1))
}

/// How many frames the jitter takes to repeat: 8 times the area ratio.
#[expect(clippy::cast_possible_wrap, clippy::cast_sign_loss, reason = "texture widths")]
pub fn jitter_phases(render_width: u32, output_width: u32) -> u32 {
    ffx_fsr3_upscaler_get_jitter_phase_count(render_width.max(1) as i32, output_width as i32).max(1) as u32
}

/// The offset of `frame` in pixels of the render resolution, each axis in -0.5..0.5 (Halton 2, 3).
#[expect(clippy::cast_possible_wrap, reason = "below the phase count")]
pub fn jitter(frame: u32, phases: u32) -> [f32; 2] {
    let phases = phases.max(1);
    ffx_fsr3_upscaler_get_jitter_offset((frame % phases) as i32, phases as i32).map_or([0.0; 2], |(x, y)| [x, y])
}

/// What to add to the mip level of textures, so that they keep the detail of the output resolution.
#[expect(clippy::cast_precision_loss, reason = "texture widths")]
pub fn mip_bias(render_width: u32, output_width: u32) -> f32 {
    (render_width.max(1) as f32 / output_width.max(1) as f32).log2() - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Render resolutions at 1080p and 4K, jitter sequence lengths and mip biases of AMD's five modes.
    #[test]
    fn sizes_phases_and_biases_are_amds() {
        for (ratio, hd, uhd, phases, bias) in [
            (1.0, [1920, 1080], [3840, 2160], 8, -1.0),
            (1.5, [1280, 720], [2560, 1440], 18, -1.58),
            (1.7, [1129, 635], [2258, 1270], 23, -1.76),
            (2.0, [960, 540], [1920, 1080], 32, -2.0),
            (3.0, [640, 360], [1280, 720], 72, -2.58),
        ] {
            assert_eq!(render_size([1920, 1080], ratio), hd);
            assert_eq!(render_size([3840, 2160], ratio), uhd);
            assert_eq!(jitter_phases(uhd[0], 3840), phases);
            assert!((mip_bias(uhd[0], 3840) - bias).abs() < 0.01, "{ratio}");
        }
    }

    #[test]
    fn a_size_never_vanishes_and_a_ratio_never_enlarges() {
        assert_eq!(render_size([1, 2], 3.0), [1, 1]);
        assert_eq!(render_size([100, 50], 0.5), [100, 50]);
        assert!(mip_bias(0, 0).is_finite() && jitter_phases(0, 1) >= 1);
    }

    #[test]
    fn jitter_stays_in_the_pixel_averages_out_and_repeats() {
        let offsets: Vec<[f32; 2]> = (0..32).map(|n| jitter(n, 32)).collect();
        assert!(offsets.iter().flatten().all(|o| o.abs() <= 0.5));
        for axis in 0..2 {
            assert!((offsets.iter().map(|o| o[axis]).sum::<f32>() / 32.0).abs() < 0.03);
        }
        assert_eq!(jitter(0, 32).map(f32::to_bits), jitter(32, 32).map(f32::to_bits));
        assert_eq!(jitter(7, 0).map(f32::to_bits), jitter(0, 1).map(f32::to_bits));
        assert!(jitter(u32::MAX, 18)[0].is_finite());
    }
}
