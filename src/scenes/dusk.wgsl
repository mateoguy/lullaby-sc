fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let a = u.size.x / u.size.y; let t = u.time;
    let hot = mix(u.accent.rgb, u.other.rgb, 0.25);
    var c = mix(mix(dark(), u.other.rgb, 0.16), mix(u.tint.rgb, hot, 0.52), smoothstep(0.0, 0.66, uv.y));
    let at = vec2f(0.60 * a, 0.50 + 0.012 * sin(t * 0.05)); let d = length(q - at);
    c = screen(c, hot * (0.42 * exp(-d * 3.0) + 0.10 * u.beat * exp(-d * 6.0)));
    let bars = smoothstep(0.35, 0.65, noise(vec2f(q.x * 1.3 - t * 0.012, uv.y * 26.0))) * smoothstep(0.10, 0.0, abs(uv.y - at.y - 0.05) - 0.06);
    c = mix(c, mix(hot, vec3f(1.0, 0.96, 0.9), 0.45) * 0.86, (1.0 - smoothstep(0.128, 0.128 + 1.5 * px(), d)) * (1.0 - 0.55 * bars));
    let cl = smoothstep(0.52, 0.86, fbm(vec2f(q.x * 1.2 + t * 0.010, uv.y * 7.5 + 3.0))) * smoothstep(0.62, 0.30, uv.y);
    c = mix(c, screen(c, hot * 0.34), cl);
    for (var i = 0; i < 6; i++) {
        let k = f32(i); let x = q.x * (1.1 + 0.42 * k) + t * 0.004 * (1.0 + k) + k * 11.0;
        let top = 0.60 + 0.068 * k - (0.17 - 0.020 * k) * (noise(vec2f(x, k)) * 0.72 + noise(vec2f(x * 2.7, k + 4.0)) * 0.22 + noise(vec2f(x * 8.0, k + 9.0)) * 0.06) + 0.05;
        let dd = uv.y - top;
        let body = mix(mix(mix(u.tint.rgb, hot, 0.40), dark() * 0.42, sat(k / 4.6)), mix(u.tint.rgb, hot, 0.30 - 0.05 * k), sat(dd * 4.0) * (0.55 - 0.09 * k));
        c = mix(c, body, smoothstep(-px(), px(), dd));
    }
    return c;
}
