{
    let turned = get_camera_rotation_effect_space();
    axis_x = turned[0];
    axis_y = turned[1];
    axis_z = turned[2];
    let far = distance(get_camera_position_effect_space(), particle.position);
    color = vec4(color.rgb * view.exposure, color.a * smoothstep(0.3, 1.2, far / particle.size));
}
