/// The depth of what stops falling things at `texel` of the map: 1 upstream, 0 where nothing is and beyond the map.
fn fx_land_depth(texel: vec2<i32>) -> f32 {
    if (any(texel < vec2(0)) || any(texel >= vec2<i32>(textureDimensions(LANDING_PICTURE)))) {
        return 0.0;
    }
    let parts = textureLoad(LANDING_PICTURE, texel, 0).xy;
    return parts.x + parts.y / 1024.0;
}
