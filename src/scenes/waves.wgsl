fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let t = u.time;
    var c = mix(mix(u.tint.rgb, u.accent.rgb, 0.16), u.tint.rgb * 0.9, sat(uv.y * 2.2));
    let sun = length(q - vec2f(0.72 * u.size.x / u.size.y, 0.30));
    c = screen(c, u.accent.rgb * (0.30 * exp(-sun * 3.6)));
    for (var i = 0; i < 7; i++) {
        let k = f32(i);
        let tall = 0.030 + 0.006 * k + 0.022 * u.beat;
        let top = 0.40 + 0.088 * k + tall * sin(q.x * (3.1 - 0.18 * k) + t * (0.16 + 0.05 * k) + k * 1.9) + 0.35 * tall * sin(q.x * (7.3 - 0.4 * k) - t * (0.24 + 0.04 * k) + k * 3.1);
        let d = uv.y - top;
        let body = mix(mix(dark(), u.accent.rgb, 0.40 - 0.052 * k), mix(dark(), u.other.rgb, 0.18), sat(d * 3.2));
        let crest = u.accent.rgb * 0.22 * exp(-max(d, 0.0) * 42.0);
        c = mix(c, screen(body, crest), smoothstep(-px(), px(), d) * 0.94);
    }
    return c;
}
