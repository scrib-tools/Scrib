// --------------------------------------------------------------------------- half size copy of the scene
// WESL port of the copy pass of Swash `src/render/spray/drops.wgsl:701-709` at commit `3ff9796` (MIT), verbatim;
// it has its own pipeline and bindings (group 0, binding 0 and 1), so it lives in its own module.
@group(0) @binding(0) var full: texture_2d<f32>;
@group(0) @binding(1) var fullSmp: sampler;
@vertex fn spray_copy_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn spray_copy_fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return textureSampleLevel(full, fullSmp, pos.xy * 2.0 / vec2f(textureDimensions(full)), 0.0);
}
