fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let a = u.size.x / u.size.y; let t = u.time;
    var c = mix(dark() * 0.55, mix(u.tint.rgb, u.accent.rgb, 0.20), smoothstep(0.0, 0.85, uv.y));
    let moon = length(q - vec2f(0.76 * a, 0.22));
    c = screen(c, mix(u.accent.rgb, vec3f(1.0), 0.4) * (0.50 * (1.0 - smoothstep(0.052, 0.055, moon)) + 0.20 * exp(-moon * 5.0) * (1.0 + 0.5 * u.beat)));
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let top = 0.66 + 0.075 * k - (0.15 - 0.028 * k) * noise(vec2f(q.x * (0.9 + 0.35 * k) + k * 7.3, 2.0)) - 0.02 * noise(vec2f(q.x * 4.0 + k, 8.0));
        let d = uv.y - top;
        let snowy = mix(mix(u.tint.rgb, vec3f(0.80, 0.85, 0.96), 0.16 + 0.085 * k), dark(), sat(d * 2.3));
        // Ельник на дальних холмах: у каждой ели свой рост и три яруса веток.
        for (var j = 0; j < 2; j++) {
            let m = f32(j); let x = q.x * (26.0 - 5.0 * k) + k * 3.0 + m * 0.47; let h = hash(vec2f(floor(x), k + 5.0 + m * 9.0));
            let tall = (0.018 + 0.060 * h * h) * step(0.40, h) * (1.0 - 0.10 * k);
            let up = sat(-d / max(tall, 0.001)); let tier = fract(up * 3.0);
            let half = (1.0 - up) * 0.30 * (0.72 + 0.28 * (1.0 - tier)) + 0.02;
            let body = (1.0 - smoothstep(half - 0.03, half + 0.03, abs(fract(x) - 0.5))) * step(-tall, d) * step(d, 0.004) * step(0.001, tall) * f32(i < 3);
            c = mix(c, mix(dark() * 0.55, u.tint.rgb, 0.42 - 0.13 * k), body);
        }
        c = mix(c, snowy, smoothstep(-px(), px(), d));
    }
    return mix(c, vec3f(0.93, 0.95, 1.0), flakes(q) * min(thick() * 1.15, 1.0) * (1.0 - step(0.001, u.snow.x)));
}
