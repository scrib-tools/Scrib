/// Behind `fog` (its light, what it lets through), laid over what is there.
fn fx_fogged(rgb: vec3<f32>, fog: vec4<f32>) -> vec3<f32> {
    return rgb * fog.a + fog.rgb;
}
