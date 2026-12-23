struct U { size: vec2f, time: f32, beat: f32, tint: vec4f, accent: vec4f, other: vec4f, src: vec4f, snow: vec4f, fall: vec4f, view: vec4f, edge: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var tex2: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var tex3: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

fn hash(p: vec2f) -> f32 { var q = fract(p.xyx * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn hash2(p: vec2f) -> vec2f { var q = fract(p.xyx * vec3f(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
fn noise(p: vec2f) -> f32 {
    let i = floor(p); let f = fract(p); let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), w.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), w.x), w.y);
}
fn fbm(p0: vec2f) -> f32 {
    var p = p0; var s = 0.0; var a = 0.5;
    for (var i = 0; i < 4; i++) { s += a * noise(p); p = mat2x2f(1.6, 1.2, -1.2, 1.6) * p + 17.3; a *= 0.5; }
    return s / 0.9375;
}
fn sat(v: f32) -> f32 { return clamp(v, 0.0, 1.0); }
fn screen(a: vec3f, b: vec3f) -> vec3f { return 1.0 - (1.0 - clamp(a, vec3f(0.0), vec3f(1.0))) * (1.0 - clamp(b, vec3f(0.0), vec3f(1.0))); }
fn dark() -> vec3f { return u.tint.rgb * 0.5; }
fn sky(y: f32) -> vec3f { return mix(dark(), u.tint.rgb, y); }
/// Координаты, где высота экрана равна единице: картинка одинаковая на любом мониторе.
fn wide(uv: vec2f) -> vec2f { return vec2f(uv.x * u.size.x / u.size.y, uv.y); }
fn px() -> f32 { return 1.0 / u.size.y; }

/// Мягкие круги в клетках: огоньки, звезды, снег. Возвращает яркость и случайное число клетки.
fn dots(p: vec2f, seed: f32, small: f32, big: f32, soft: f32) -> vec2f {
    let c = floor(p); let f = p - c;
    let r = hash2(c + seed); let k = hash(c * 1.7 + seed + 5.1);
    let size = mix(small, big, k * k);
    let at = size + (1.0 - 2.0 * size) * r;
    let d = length(f - at);
    return vec2f(1.0 - smoothstep(size * (1.0 - soft), size, d), k);
}

fn flakes(q: vec2f) -> f32 {
    // Количество (fall.x): в скольких клетках есть снежинка. За серединой добавляются дальние мелкие слои.
    let much = u.fall.x; let soft = mix(0.75, 0.30, u.fall.y);
    var s = 0.0;
    for (var i = 0; i < select(6, 10, much > 0.5); i++) {
        let k = f32(i);
        let share = select(min(much * 1.1, 0.9), (much - 0.5) * 1.8, i > 5);
        let scale = 3.2 + 3.1 * k;
        var p = q * scale;
        p.y -= u.time * (0.62 + 0.10 * k);
        p.x += sin(u.time * (0.22 + 0.04 * k) + k * 2.1 + p.y * 0.35) * 0.55 + u.time * 0.10 * sin(k * 1.7);
        let d = dots(p, k * 31.7, 0.060, 0.13 - 0.006 * k, min(soft + 0.4 * f32(i == 0), 0.95));
        // Снежинка проступает плавно, поэтому под ползунком ничего не мигает.
        let here = smoothstep(0.0, 0.05, share - hash(floor(p) * 1.3 + k * 11.9 + 2.7));
        s += d.x * here * select(max(0.85 - 0.09 * k, 0.48), 0.32, i == 0);
    }
    return sat(s);
}

/// Плотность снега: от прозрачной дымки до густых хлопьев.
fn thick() -> f32 { return mix(0.10, 0.94, u.fall.y); }

fn drift(q: vec2f) -> f32 { return u.snow.y * min(u.fall.x * 2.0, 1.5) * (0.050 + 0.075 * noise(vec2f(q.x * 1.5 + 3.0, 1.0)) + 0.018 * noise(vec2f(q.x * 5.0, 4.0))); }

fn snowed(col: vec3f, uv: vec2f) -> vec3f {
    let q = wide(uv);
    let white = select(vec3f(0.93, 0.95, 1.0), vec3f(0.62, 0.68, 0.80), u.snow.z > 0.5);
    var c = mix(col, white, flakes(q) * thick() * u.snow.x);
    let top = 1.0 - drift(q);
    if (u.snow.y > 0.001) {
        let depth = (q.y - top) / 0.14;
        let body = mix(white, mix(u.tint.rgb, white, 0.42), sat(depth * 0.9 + 0.1 * noise(q * 60.0)));
        c = mix(c, body, smoothstep(-1.5 * px(), 1.5 * px(), q.y - top) * 0.92);
    }
    return c;
}

@fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let uv = at.xy / u.size;
    var c = scene(uv);
    if (u.snow.x > 0.001) { c = snowed(c, uv); }
    // Едва заметный шум вместо полос на плавных переходах.
    let n = fract(52.9829189 * fract(dot(at.xy, vec2f(0.06711056, 0.00583715)))) + hash(at.xy) - 1.0;
    return vec4f(clamp(c + n / 255.0, vec3f(0.0), vec3f(1.0)), 1.0);
}
