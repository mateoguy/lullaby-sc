fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time; let a = u.size.x / u.size.y;
    var c = mix(dark() * 0.55, u.tint.rgb, smoothstep(0.0, 1.15, uv.y));
    c = screen(c, u.accent.rgb * 0.26 * (0.8 + 0.4 * u.beat) * exp(-length((q - vec2f(a * 0.5, 1.16)) * vec2f(0.62, 1.5)) * 2.5));
    for (var i = 0; i < 6; i++) {
        let k = f32(i); let scale = 2.6 + 2.5 * k;
        var p = q * scale;
        p.y += t * (0.20 + 0.055 * k);
        p.x += 0.42 * sin(p.y * 0.8 + t * 0.21 + k * 2.0) + k * 0.37;
        let big = select(0.10, 0.36, i < 2);
        let s = dots(p, k * 23.0, big * 0.3, big, select(0.92, 0.55, i < 2));
        let live = step(0.30, s.y) * (0.65 + 0.35 * sin(t * (0.9 + s.y) + s.y * 70.0)) * smoothstep(0.0, 0.55, uv.y + 0.18);
        let core = pow(s.x, select(1.5, 1.0, i < 2));
        c = screen(c, mix(u.accent.rgb, u.other.rgb, fract(s.y * 7.0) * 0.7) * core * live * select(0.62, 0.11, i < 2) * (0.8 + 0.5 * u.beat));
    }
    return c;
}
