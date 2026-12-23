fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time;
    var c = mix(dark() * 0.42, u.tint.rgb * 0.85, smoothstep(0.1, 1.0, uv.y));
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let s = dots(vec2f(q.x * (2.0 + 1.3 * k) + k * 0.4, (uv.y - 0.40) * (2.6 + 1.3 * k) + k), 60.0 + k * 7.0, 0.16, 0.40, 0.85);
        let band = smoothstep(0.34, 0.55, uv.y) * smoothstep(0.92, 0.68, uv.y);
        c = screen(c, mix(u.accent.rgb, u.other.rgb, fract(s.y * 5.0)) * s.x * band * step(0.35, s.y) * (0.20 + 0.08 * sin(t * 0.3 + s.y * 30.0) + 0.08 * u.beat));
    }
    for (var i = 0; i < 5; i++) {
        let k = f32(i); let dense = 16.0 + 15.0 * k;
        let x = (q.x + uv.y * (0.045 + 0.006 * k)) * dense; let col = floor(x);
        let h = hash2(vec2f(col, k * 13.0 + 2.0));
        let y = uv.y * (0.95 + 0.28 * k) - t * (1.55 - 0.12 * k) * (0.85 + 0.3 * h.x) + h.y * 7.0;
        let cell = floor(y); let f = fract(y); let on = step(0.52, hash(vec2f(col + 0.5, cell + k * 3.0)));
        let len = 0.10 + 0.12 * h.y;
        let streak = smoothstep(1.0 - len, 1.0 - 0.012, f) * smoothstep(1.0, 1.0 - 0.010, f);
        let thin = 1.0 - smoothstep(0.02, 0.085 + 0.012 * k, abs(fract(x) - 0.5));
        c = screen(c, mix(vec3f(0.85), u.accent.rgb, 0.6) * streak * thin * on * (0.40 - 0.055 * k));
    }
    let g = vec2f(q.x * 5.5, (uv.y - 0.80) * 30.0 + 0.5); let cell = floor(g);
    if (uv.y > 0.80) {
        let h = hash2(cell + floor(t * 0.9 + hash(cell) * 9.0) * 3.7); let life = fract(t * 0.9 + hash(cell) * 9.0);
        let d = length((g - cell - 0.5 - (h - 0.5) * 0.3) * vec2f(1.0, 1.0)) - life * 0.34;
        c = screen(c, u.accent.rgb * (1.0 - smoothstep(0.0, 0.045, abs(d))) * (1.0 - life) * 0.26);
    }
    return c;
}
