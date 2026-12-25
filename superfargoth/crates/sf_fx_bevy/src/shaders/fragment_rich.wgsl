var fx_cover = particle.f32x3_1.x;
{
    // `erode`: cell and rise in metres, bend in widths of the card, feather. How much of the card is left is its opacity; the rest of
    // its alpha (thinner than a pixel, right before the eye) only fades it.
    let erode = particle.f32x4_3;
    let left = clamp(particle.hdr_color.a, 0.0, 1.0);
    let height = 1.0 - uv.y;
    var bite = 0.0;
    if (erode.x > 0.0) {
        let seed = u32(particle.f32x3_1.y * 65535.0);
        // The picture runs up: what is at a height now was lower before.
        let at = (vec2(uv.x - 0.5, height * TALL) * particle.size - vec2(0.0, erode.y * particle.age)) / erode.x;
        let blobs = (fx_blobs(at, seed) * 2.0 + fx_blobs(at * 2.0, seed + 1u)) / 3.0;
        // Nothing is pushed over the card's sides, where it would be cut.
        let aside = uv.x * 2.0 - 1.0;
        uv.x += (blobs.x * 2.0 - 1.0) * erode.z * height * height * (1.0 - aside * aside);
        bite = blobs.y * height;
    }
    let picture = PICTURE;
    var thick = picture.a;
    var shown = thick * color.a;
    if (erode.x > 0.0) {
        // Its thickness, bitten into the more the higher; what lies under what is gone is eaten.
        let body = thick * (1.0 - bite);
        let gone = 1.0 - left;
        thick = max(body - gone, 0.0);
        shown = smoothstep(0.0, max(erode.w, 1e-3), thick) * color.a / max(particle.hdr_color.a, 1e-4);
    }
    // `core` shines, or is lit, as the edge's colour is; it may have none.
    let core = particle.f32x3_0 * (particle.f32x2_0.y + particle.f32x2_0.x * view.exposure);
    color = vec4(mix(color.rgb, core, thick * particle.f32x3_1.z) * picture.rgb, shown);
}
