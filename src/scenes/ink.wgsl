fn scene(uv: vec2f) -> vec3f {
    let t = u.time * 0.035; let p = wide(uv) * 1.9;
    let a = vec2f(fbm(p + vec2f(0.0, t)), fbm(p + vec2f(5.2, 1.3 - t)));
    let b = vec2f(fbm(p + 3.2 * a + vec2f(1.7 + t * 1.6, 9.2)), fbm(p + 3.2 * a + vec2f(8.3, 2.8 + t * 1.3)));
    let f = fbm(p + 3.4 * b);
    let veins = pow(1.0 - abs(2.0 * f - 1.0), 7.0);
    var c = mix(dark() * 0.35, u.tint.rgb * 0.95, smoothstep(0.25, 0.8, f));
    c = mix(c, u.accent.rgb * 0.62, smoothstep(0.45, 0.95, b.x) * 0.75);
    c = mix(c, u.other.rgb * 0.5, smoothstep(0.55, 1.0, a.y) * 0.6);
    return screen(c, mix(u.accent.rgb, u.other.rgb, a.x) * veins * (0.16 + 0.22 * u.beat));
}
