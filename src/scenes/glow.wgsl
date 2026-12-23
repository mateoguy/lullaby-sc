fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time;
    var c = sky(uv.y) * 0.9;
    let s = dots(q * 26.0, 3.0, 0.012, 0.05, 0.9);
    c += u.accent.rgb * s.x * step(0.75, s.y) * (0.35 + 0.25 * sin(t * (0.6 + s.y) + s.y * 90.0)) * (1.0 - uv.y);
    var light = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let x = q.x * (0.62 + 0.12 * k) + k * 3.7;
        let warp = noise(vec2f(x * 1.1 + t * 0.045, t * 0.05 + k * 5.0));
        let fold = x * 1.6 + warp * 2.6;
        let edge = 0.70 - 0.13 * k + 0.30 * (noise(vec2f(x * 1.3 + t * 0.05, k * 7.0 + t * 0.035)) - 0.5) + 0.035 * sin(fold * 3.0 + t * 0.2);
        let ray = mix(0.35, 1.0, noise(vec2f(fold * 8.0, t * 0.22 + k))) * mix(0.6, 1.0, noise(vec2f(fold * 27.0, t * 0.4 - k)));
        let d = edge - uv.y;
        let body = select(exp(d * 34.0), exp(-d * (3.0 + 2.2 * (1.0 - ray))), d > 0.0);
        let power = body * ray * smoothstep(0.15, 0.85, noise(vec2f(x * 0.9 - t * 0.06, k * 3.1 + t * 0.02)));
        light += mix(u.accent.rgb, u.other.rgb, sat(d * 2.4)) * power * (0.50 + 0.22 * u.beat);
    }
    return screen(c, light);
}
