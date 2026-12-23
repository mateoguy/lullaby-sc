/// Бикубическое увеличение за пять чтений: мелкое видео остается резким, без лестниц и мыла.
fn crisp(t: texture_2d<f32>, uv: vec2f) -> vec4f {
    let dim = vec2f(textureDimensions(t)); let p = uv * dim - 0.5; let f = fract(p); let c = floor(p) + 0.5;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f); let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2; let m = (c + w2 / w12) / dim; let l = (c - 1.0) / dim; let h = (c + 2.0) / dim;
    let a = textureSampleLevel(t, smp, vec2f(m.x, l.y), 0.0) * (w12.x * w0.y); let b = textureSampleLevel(t, smp, vec2f(l.x, m.y), 0.0) * (w0.x * w12.y);
    let d = textureSampleLevel(t, smp, m, 0.0) * (w12.x * w12.y); let e = textureSampleLevel(t, smp, vec2f(h.x, m.y), 0.0) * (w3.x * w12.y); let g = textureSampleLevel(t, smp, vec2f(m.x, h.y), 0.0) * (w12.x * w3.y);
    return (a + b + d + e + g) / (w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y);
}
fn pixel(uv: vec2f) -> vec4f {
    // Уменьшаем через готовые уменьшенные копии, увеличиваем бикубически.
    let zoom = u.src.x * dpdx(uv.x);
    if (zoom > 1.05) { return textureSampleLevel(tex, smp, uv, log2(zoom)); }
    return crisp(tex, uv);
}
fn paint(y: f32, c: vec2f) -> vec3f {
    let full = u.src.z > 1.5; let l = select((y - 0.0627) * 1.1644, y, full); let k = select(1.1384, 1.0, full);
    let m = select(vec4f(1.5748, 0.1873, 0.4681, 1.8556), vec4f(1.402, 0.3441, 0.7141, 1.772), u.src.w > 0.5) * k;
    return vec3f(l + m.x * c.y, l - m.y * c.x - m.z * c.y, l + m.w * c.x);
}
/// Видео с телефона лежит боком: переводит точку экрана в точку кадра.
fn laid(q: vec2f) -> vec2f {
    let t = u.fall.z;
    if (t < 0.5) { return q; }
    if (t < 1.5) { return vec2f(q.y, 1.0 - q.x); }
    if (t < 2.5) { return 1.0 - q; }
    return vec2f(1.0 - q.y, q.x);
}
fn sharp(p: vec2f) -> vec3f {
    let q = laid(p);
    if (u.src.z < 0.5) { return clamp(pixel(q).rgb, vec3f(0.0), vec3f(1.0)); }
    return clamp(paint(crisp(tex, q).r, textureSampleLevel(tex2, smp, q, 0.0).rg - 0.50196), vec3f(0.0), vec3f(1.0));
}
/// Точка крошечной копии: среднее по своему участку картинки.
fn tiny(at: vec2f) -> vec3f {
    let part = u.edge.zw - u.edge.xy; var c = vec3f(0.0);
    for (var i = 0; i < 64; i++) {
        let q = u.edge.xy + part * (at + (vec2f(f32(i % 8), f32(i / 8)) - 3.5) / 8.0) / vec2f(48.0, 27.0);
        if (u.src.z < 0.5) { c += textureSampleLevel(tex, smp, q, 3.0).rgb; } else { c += paint(textureSampleLevel(tex, smp, laid(q), 0.0).r, textureSampleLevel(tex2, smp, laid(q), 0.0).rg - 0.50196); }
    }
    return c / 64.0;
}
/// Размытое продолжение картинки: та же крошечная копия, растянутая сглаженно, без клеток.
fn soft(uv: vec2f) -> vec3f {
    let win = u.size.x / u.size.y; let pic = u.src.x * (u.edge.z - u.edge.x) / (u.src.y * (u.edge.w - u.edge.y));
    let k = select(vec2f(1.0, pic / win), vec2f(win / pic, 1.0), win < pic);
    let dim = vec2f(48.0, 27.0); let p = ((uv - 0.5) * k + 0.5) * dim - 0.5; let f = fract(p); let c = floor(p) + 0.5;
    let a = 1.0 - f; let w0 = a * a * a / 6.0; let w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0; let w2 = (4.0 - 6.0 * a * a + 3.0 * a * a * a) / 6.0; let w3 = f * f * f / 6.0;
    let g0 = w0 + w1; let g1 = w2 + w3; let l = (c - 1.0 + w1 / g0) / dim; let h = (c + 1.0 + w3 / g1) / dim;
    let t = (textureSampleLevel(tex3, smp, l, 0.0) * g0.x + textureSampleLevel(tex3, smp, vec2f(h.x, l.y), 0.0) * g1.x) * g0.y + (textureSampleLevel(tex3, smp, vec2f(l.x, h.y), 0.0) * g0.x + textureSampleLevel(tex3, smp, h, 0.0) * g1.x) * g1.y;
    return t.rgb * 0.78;
}
fn scene(uv: vec2f) -> vec3f {
    let q = u.view.xy + uv * u.view.zw;
    let c = sharp(clamp(q, u.edge.xy, u.edge.zw));
    let near = u.view.xy; let far = u.view.xy + u.view.zw;
    let side = vec2<bool>(near.x < u.edge.x - 0.0005 || far.x > u.edge.z + 0.0005, near.y < u.edge.y - 0.0005 || far.y > u.edge.w + 0.0005);
    if (!any(side)) { return c; }
    // Край картинки тает в продолжении, а не обрывается.
    let d = min(q - u.edge.xy, u.edge.zw - q) / u.view.zw * vec2f(u.size.x / u.size.y, 1.0);
    let k = select(vec2f(1.0), smoothstep(vec2f(0.0), vec2f(0.09), d), side);
    return mix(soft(uv), c, k.x * k.y);
}
