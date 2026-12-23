fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time; let a = u.size.x / u.size.y;
    var c = mix(mix(u.tint.rgb, u.other.rgb, 0.22), dark() * 0.32, smoothstep(0.0, 1.0, uv.y));
    let sun = vec2f(0.34 * a, -0.42); let d = q - sun; let ang = d.x / d.y;
    var rays = 0.0;
    rays += pow(noise(vec2f(ang * 6.0 + t * 0.07, t * 0.09)), 2.0) + 0.6 * pow(noise(vec2f(ang * 15.0 - t * 0.05, t * 0.13 + 7.0)), 2.0);
    c = screen(c, mix(u.accent.rgb, u.other.rgb, 0.3) * rays * exp(-uv.y * 1.9) * (0.42 + 0.22 * u.beat));
    let w = vec2f(q.x * 5.0, uv.y * 13.0 + 1.0);
    let net = 1.0 - abs(noise(w + vec2f(t * 0.3, t * 0.1)) + noise(w * 1.3 - vec2f(t * 0.24, 4.0)) - 1.0);
    c = screen(c, u.accent.rgb * pow(net, 9.0) * 0.30 * exp(-uv.y * 9.0));
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let p = q * (4.0 + 4.0 * k) + vec2f(sin(t * 0.13 + k) * 0.8, t * (0.05 + 0.02 * k));
        let s = dots(p, k * 17.0, 0.02, 0.12 - 0.02 * k, 0.95);
        c = screen(c, u.accent.rgb * s.x * step(0.35, s.y) * (0.24 - 0.03 * k) * (0.6 + 0.4 * sin(t * 0.7 + s.y * 40.0)));
    }
    return c;
}
