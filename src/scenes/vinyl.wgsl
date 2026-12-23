fn scene(uv: vec2f) -> vec3f {
    let q = wide(uv); let a = u.size.x / u.size.y; let t = u.time;
    var c = mix(u.tint.rgb * 0.95, dark() * 0.7, sat(length(uv - vec2f(0.25, 0.15)) * 0.95));
    let at = vec2f(max(a * 0.74, a - 0.62), 0.56); let d = q - at; let r = length(d); let big = 0.66; let e = 1.2 * px();
    c *= 1.0 - 0.5 * exp(-max(length(d - vec2f(0.015, 0.03)) - big, 0.0) * 16.0);
    let ang = atan2(d.y, d.x); let spin = ang - t * 0.55;
    let track = noise(vec2f(r * 46.0, 3.0));
    // Канавки тоньше точки экрана сливаются в ровный тон, а не рябят.
    let groove = mix(0.5, 0.5 + 0.5 * sin(r * 1500.0), sat(0.0045 / px() - 1.6) * 0.8);
    let wob = 0.10 * sin(spin * 2.0) + 0.05 * sin(spin * 5.0 + 1.0);
    let cone = pow(abs(cos(ang * 1.0 + 0.65 + wob * 0.25)), 26.0) + 0.5 * pow(abs(cos(ang + 2.15 - wob * 0.2)), 40.0);
    var disc = dark() * 0.22 + 0.012;
    disc += mix(u.accent.rgb, u.other.rgb, sat(r * 1.3)) * cone * (0.34 + 0.22 * u.beat) * mix(0.55, 1.0, groove) * mix(0.6, 1.0, track);
    disc += u.tint.rgb * 0.10 * groove;
    let gap = 1.0 - 0.6 * f32(abs(fract(r * 9.0 + 0.3) - 0.5) < 0.018);
    disc *= gap;
    let label = 0.205;
    let paper = mix(u.accent.rgb * 0.66, u.other.rgb * 0.60, step(0.0, sin(spin))) * 0.97;
    let ring = smoothstep(e, 0.0, abs(r - label * 0.80) - 0.0012) * 0.25 + smoothstep(e, 0.0, abs(r - label * 0.34) - 0.0012) * 0.25;
    disc = mix(disc, paper * (1.0 - ring), 1.0 - smoothstep(label - e, label + e, r));
    disc = mix(disc, dark() * 0.4, 1.0 - smoothstep(0.013 - e, 0.013 + e, r));
    disc = screen(disc, u.accent.rgb * 0.25 * smoothstep(0.006, 0.0, abs(r - big + 0.004)));
    return mix(c, disc, 1.0 - smoothstep(big - e, big + e, r));
}
