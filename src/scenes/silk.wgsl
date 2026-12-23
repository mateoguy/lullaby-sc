fn cloth(p: vec2f) -> f32 {
    let t = u.time * 0.12; var q = p * vec2f(1.7, 2.1);
    for (var i = 1; i < 5; i++) { let k = f32(i); q += vec2f(sin(q.y * (0.9 + 0.55 * k) + t * 1.3 + k * 1.9), cos(q.x * (0.8 + 0.5 * k) - t + k * 2.7)) * (0.46 / k); }
    return sin(q.x * 2.1 + q.y * 1.4) * 0.5 + 0.22 * sin(q.x * 4.6 - q.y * 2.2 + t);
}
fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let e = 0.004;
    let h = cloth(q);
    let n = normalize(vec3f((h - cloth(q + vec2f(e, 0.0))) / e, (h - cloth(q + vec2f(0.0, e))) / e, 2.6));
    let l = normalize(vec3f(-0.55, -0.75, 0.75));
    let diff = sat(dot(n, l));
    let shine = pow(sat(dot(reflect(-l, n), vec3f(0.0, 0.0, 1.0))), 14.0);
    var c = mix(dark() * 0.75, mix(u.tint.rgb, u.accent.rgb, 0.46), smoothstep(0.15, 1.0, diff));
    c = mix(c, u.other.rgb * 0.5, 0.40 * sat(-h) * diff);
    return screen(c, u.accent.rgb * shine * (0.30 + 0.22 * u.beat));
}
