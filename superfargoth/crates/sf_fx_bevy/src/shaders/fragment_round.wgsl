{
    let from_middle = uv * 2.0 - 1.0;
    color.a *= max(1.0 - dot(from_middle, from_middle), 0.0);
}
