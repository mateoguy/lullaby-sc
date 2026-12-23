fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time;
    var c = mix(dark() * 0.38, u.tint.rgb * 0.9, smoothstep(0.0, 1.0, uv.y));
    for (var i = 0; i < 4; i++) {
        let k = f32(i); let scale = 5.2 - 0.95 * k;
        let p = q * scale + vec2f(t * (0.016 + 0.010 * k) * select(-1.0, 1.0, i % 2 == 0) + k * 5.3, 0.22 * sin(t * 0.09 + k));
        let cell = floor(p); let f = p - cell; let h = hash2(cell + k * 19.0); let m = hash(cell * 1.3 + k * 7.0 + 2.0);
        let size = 0.17 + 0.19 * m; let d = length(f - (size + (1.0 - 2.0 * size) * h));
        let edge = 1.5 * px() * scale + 0.012 * k;
        let disc = 1.0 - smoothstep(size - edge, size + edge, d);
        let rim = disc * smoothstep(size * 0.70, size, d);
        let live = step(0.42, fract(m * 9.7)) * (0.55 + 0.45 * sin(t * (0.25 + 0.4 * h.x) + m * 60.0));
        let low = smoothstep(-0.15, 0.75, uv.y);
        let warm = mix(mix(u.accent.rgb, u.other.rgb, h.y), vec3f(1.0, 0.93, 0.84), 0.22 * h.x);
        c = screen(c, warm * (disc * 0.20 + rim * 0.15) * live * low * (0.85 + 0.6 * u.beat));
    }
    return c;
}
