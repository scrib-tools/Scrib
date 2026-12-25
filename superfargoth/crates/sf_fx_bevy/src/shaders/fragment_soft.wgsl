{
    // Fades over its last metres before what is solid behind it. Both depths are near / distance along the view's axis.
    let on_view = (in.position.xy - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let solid = textureLoad(material_texture_DEPTH_SLOT, vec2<i32>(on_view * vec2<f32>(textureDimensions(material_texture_DEPTH_SLOT))), 0).r;
    let room = view.clip_from_view[3][2] * (1.0 / max(solid, 1e-7) - 1.0 / max(in.position.z, 1e-7));
    color.a *= smoothstep(0.0, max(particle.f32x2_1.y, 1e-3), room);
}
