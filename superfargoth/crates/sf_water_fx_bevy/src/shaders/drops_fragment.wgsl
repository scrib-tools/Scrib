{
    let q = uv * 2.0 - 1.0;
    let body = max(1.0 - dot(q, q), 0.0);
    color.a *= body;
}
