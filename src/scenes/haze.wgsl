fn scene(uv: vec2f) -> vec3f {
    let t = u.time * 0.11; var q = wide(uv);
    q += 0.16 * vec2f(sin(q.y * 3.1 + t * 2.3), cos(q.x * 2.7 - t * 1.9)) + 0.07 * vec2f(sin(q.y * 6.7 - t * 3.0), cos(q.x * 5.9 + t * 2.6));
    let a = u.size.x / u.size.y;
    let cols = array<vec3f, 6>(dark() * 0.8, u.accent.rgb * 0.62, u.tint.rgb, u.other.rgb * 0.55, dark(), mix(u.accent.rgb, u.tint.rgb, 0.45) * 0.8);
    var c = vec3f(0.0); var w = 0.0;
    for (var i = 0; i < 6; i++) {
        let k = f32(i);
        let at = vec2f((0.5 + 0.52 * sin(t * (0.9 + 0.17 * k) + k * 2.4)) * a, 0.5 + 0.55 * cos(t * (0.7 + 0.21 * k) + k * 1.7));
        let d = dot(q - at, q - at);
        let p = (1.0 + 0.5 * u.beat * f32(i % 2)) / (d * d + 0.012);
        c += cols[i] * p; w += p;
    }
    return c / w;
}
