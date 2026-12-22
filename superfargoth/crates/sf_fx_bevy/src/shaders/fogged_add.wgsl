/// Behind `fog`, added to what is there: the fog's own light is in that already.
fn fx_fogged(rgb: vec3<f32>, fog: vec4<f32>) -> vec3<f32> {
    return rgb * fog.a;
}
