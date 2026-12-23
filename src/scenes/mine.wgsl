fn f_sqrt(v: f32) -> f32 { return sqrt(max(v, 0.0)); }
fn f_exp(v: f32) -> f32 { return exp(min(v, 40.0)); }
fn f_div(a: f32, b: f32) -> f32 { return select(a / select(b, 1.0, b == 0.0), 0.0, b == 0.0); }
fn f_rest(a: f32, b: f32) -> f32 { let d = abs(select(b, 1.0, b == 0.0)); return select(a - d * floor(a / d), 0.0, b == 0.0); }
fn f_pow(a: f32, b: f32) -> f32 {
    if (a < 0.0) { let whole = fract(b) == 0.0; let odd = fract(abs(b) * 0.5) > 0.25; return select(0.0, select(1.0, -1.0, odd) * pow(-a, b), whole); }
    return pow(a, b);
}
fn f_clamp(v: f32, a: f32, b: f32) -> f32 { return min(max(v, min(a, b)), max(a, b)); }
fn f_smooth(a: f32, b: f32, v: f32) -> f32 { let w = select(b - a, 0.000001, abs(b - a) < 0.000001); let k = clamp((v - a) / w, 0.0, 1.0); return k * k * (3.0 - 2.0 * k); }
fn f_noise(a: f32, b: f32) -> f32 { return noise(clamp(vec2f(a, b), vec2f(-100000.0), vec2f(100000.0))); }
fn light(x: f32, y: f32, t: f32, beat: f32, r: f32, a: f32) -> f32 { return LIGHT; }
fn hue(x: f32, y: f32, t: f32, beat: f32, r: f32, a: f32) -> f32 { return HUE; }
fn turned(c: vec3f, by: f32) -> vec3f {
    let k = vec3f(0.57735); let s = sin(by * 6.28318); let o = cos(by * 6.28318);
    return clamp(c * o + cross(k, c) * s + k * dot(k, c) * (1.0 - o), vec3f(0.0), vec3f(1.0));
}
fn scene(uv: vec2f) -> vec3f {
    let d = vec2f((uv.x - 0.5) * u.size.x / u.size.y, uv.y - 0.5); let r = length(d); let a = atan2(d.y, d.x + 0.0000001);
    let l = light(uv.x, uv.y, u.time, u.beat, r, a); let h = hue(uv.x, uv.y, u.time, u.beat, r, a);
    return mix(sky(uv.y), turned(u.accent.rgb, fract(clamp(h, -100000.0, 100000.0))), clamp(l, 0.0, 1.0) * 0.62);
}
