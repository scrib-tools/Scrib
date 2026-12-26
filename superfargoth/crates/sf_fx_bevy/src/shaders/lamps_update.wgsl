    // Each for itself: the far light all share, and the lamps near it.
    {
        let to_eye = normalize(s.lamp_eye.xyz - particle.position + vec3(0.0, 1e-4, 0.0));
        var reaches = s.lamp_far.xyz;
LAMP_LINES        particle.hdr_color = vec4(particle.hdr_color.rgb * reaches, particle.hdr_color.a);
    }
