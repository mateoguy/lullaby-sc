fn scene(uv: vec2f) -> vec3f {
    let t = u.time; let a = u.size.x / u.size.y;
    let q = wide(uv) - vec2f(a * 0.5, 0.95);
    let g = t * 0.006; let r = mat2x2f(cos(g), sin(g), -sin(g), cos(g)) * q;
    var c = mix(dark() * 0.30, u.tint.rgb * 0.75, smoothstep(0.15, 1.1, uv.y));
    let band = r.x * 0.62 + r.y * 0.78 + 0.42;
    let cloud = fbm(r * 2.6 + 4.0); let dust = fbm(r * 5.2 + 11.0);
    let milk = exp(-band * band * 7.0) * smoothstep(0.28, 0.85, cloud) * smoothstep(0.75, 0.25, dust * 0.9);
    c = screen(c, mix(u.accent.rgb, u.other.rgb, cloud) * milk * (0.46 + 0.12 * u.beat));
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let s = dots(r * (13.0 + 13.0 * k), 40.0 + k * 9.0, 0.02, 0.13 - 0.012 * k, 0.96);
        let on = step(0.55 - 0.32 * exp(-band * band * 9.0), s.y);
        c = screen(c, mix(vec3f(0.95), u.accent.rgb, fract(s.y * 13.0)) * s.x * s.x * on * (0.72 - 0.11 * k) * (0.78 + 0.22 * sin(t * (0.7 + 2.0 * s.y) + s.y * 80.0)));
    }
    let n = floor(t / 11.0); let life = fract(t / 11.0) * 11.0;
    if (life < 1.1) {
        let h = hash2(vec2f(n, 3.0)); let dir = normalize(vec2f(select(-1.0, 1.0, h.x > 0.5), 0.42));
        let head = vec2f((0.25 + 0.5 * h.x) * a, 0.08 + 0.25 * h.y) + dir * life * 0.75;
        let d = wide(uv) - head; let along = dot(d, -dir); let off = abs(dot(d, vec2f(-dir.y, dir.x)));
        c = screen(c, u.accent.rgb * 0.8 * step(0.0, along) * exp(-along * 9.0) * exp(-off * off * 260000.0 / (1.0 + along * 4.0)) * sin(life / 1.1 * 3.14159));
    }
    return c;
}
