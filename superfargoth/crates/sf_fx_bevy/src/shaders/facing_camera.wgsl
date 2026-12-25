    let turned = get_camera_rotation_effect_space();
    let aside = vec2(cos(particle.f32x4_2.w), sin(particle.f32x4_2.w));
    axis_x = turned[0] * aside.x + turned[1] * aside.y;
    axis_y = turned[1] * aside.x - turned[0] * aside.y;
    axis_z = turned[2];
    size = vec3(thin, thin, 1.0);
    color.a *= kept;
