//! Свои фоны записываются формулой. Она умеет только считать числа: ни файлов, ни сети, ни циклов в ней нет.
//! Рисует видеокарта, а расчет на процессоре нужен проверкам: по нему сверяется, что она посчитала то же самое.
#![cfg_attr(not(test), allow(dead_code))]
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
enum Op { Num(f32), X, Y, T, Beat, R, A, Neg, One(fn(f32) -> f32, &'static str), Two(fn(f32, f32) -> f32, &'static str), Three(fn(f32, f32, f32) -> f32, &'static str) }

#[derive(Clone, Debug)]
pub struct Formula { ops: Vec<Op>, depth: usize }

pub const HELP: &str = "Variables: x and y (0..1, left to right and top to bottom), t (seconds), beat (0..1, the hit of the music), r (distance from the center), a (angle around the center, radians), pi.
Operations: + - * / % ^ and brackets. Functions: sin cos tan abs sqrt floor fract exp sign min(a,b) max(a,b) pow(a,b) step(edge,x) noise(x,y) mix(a,b,k) clamp(x,from,to) smooth(from,to,x).";

// Рядом с каждой функцией стоит её имя в шейдере: готовый фон считает видеокарта.
fn one(n: &str) -> Option<Op> {
    let (f, g): (fn(f32) -> f32, _) = match n { "sin" => (f32::sin, "sin"), "cos" => (f32::cos, "cos"), "tan" => (f32::tan, "tan"), "abs" => (f32::abs, "abs"), "sqrt" => (|v| v.max(0.0).sqrt(), "f_sqrt"), "floor" => (f32::floor, "floor"), "fract" => (|v| v - v.floor(), "fract"), "exp" => (|v| v.min(40.0).exp(), "f_exp"), "sign" => (|v| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 }, "sign"), _ => return None };
    Some(Op::One(f, g))
}
fn two(n: &str) -> Option<Op> {
    let (f, g): (fn(f32, f32) -> f32, _) = match n { "min" => (f32::min, "min"), "max" => (f32::max, "max"), "pow" => (power, "f_pow"), "step" => (|e, x| if x < e { 0.0 } else { 1.0 }, "step"), "noise" => (noise, "f_noise"), "mod" => (rest, "f_rest"), _ => return None };
    Some(Op::Two(f, g))
}
fn three(n: &str) -> Option<Op> {
    let (f, g): (fn(f32, f32, f32) -> f32, _) = match n { "mix" => (|a, b, k| a + (b - a) * k, "mix"), "clamp" => (|v, a, b| v.max(a.min(b)).min(b.max(a)), "f_clamp"), "smooth" => (|a, b, v| { let k = ((v - a) / if (b - a).abs() < 1e-6 { 1e-6 } else { b - a }).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }, "f_smooth"), _ => return None };
    Some(Op::Three(f, g))
}
fn power(a: f32, b: f32) -> f32 { if a < 0.0 && b.fract() != 0.0 { 0.0 } else { a.powf(b) } }
fn rest(a: f32, b: f32) -> f32 { if b == 0.0 { 0.0 } else { a.rem_euclid(b) } }
fn noise(x: f32, y: f32) -> f32 {
    let (x, y) = (x.clamp(-1e6, 1e6), y.clamp(-1e6, 1e6));
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let h = |x: i32, y: i32| { let v = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u32; let v = (v ^ (v >> 13)).wrapping_mul(1_274_126_177); ((v ^ (v >> 16)) & 0xffff) as f32 / 65535.0 };
    let s = |v: f32| v * v * (3.0 - 2.0 * v);
    let (u, v) = (s(x - x.floor()), s(y - y.floor()));
    let m = |a: f32, b: f32, k: f32| a + (b - a) * k;
    m(m(h(ix, iy), h(ix + 1, iy), u), m(h(ix, iy + 1), h(ix + 1, iy + 1), u), v)
}

struct Reader<'a> { s: &'a [u8], at: usize, out: Vec<Op>, nest: usize }

impl Reader<'_> {
    fn peek(&mut self) -> u8 { while self.at < self.s.len() && self.s[self.at].is_ascii_whitespace() { self.at += 1; } self.s.get(self.at).copied().unwrap_or(0) }
    fn eat(&mut self, c: u8) -> bool { let ok = self.peek() == c; if ok { self.at += 1; } ok }
    fn push(&mut self, op: Op) -> Result<(), String> { if self.out.len() >= 400 { return Err("The formula is too long".into()) } self.out.push(op); Ok(()) }

    fn sum(&mut self) -> Result<(), String> {
        self.nest += 1;
        if self.nest > 60 { return Err("Too many nested brackets".into()) }
        self.product()?;
        loop {
            let (f, g): (fn(f32, f32) -> f32, _) = match self.peek() { b'+' => (|a, b| a + b, "+"), b'-' => (|a, b| a - b, "-"), _ => break };
            self.at += 1;
            self.product()?;
            self.push(Op::Two(f, g))?;
        }
        self.nest -= 1;
        Ok(())
    }
    fn product(&mut self) -> Result<(), String> {
        self.sign()?;
        loop {
            let (f, g): (fn(f32, f32) -> f32, _) = match self.peek() { b'*' => (|a, b| a * b, "*"), b'/' => (|a, b| if b == 0.0 { 0.0 } else { a / b }, "f_div"), b'%' => (rest, "f_rest"), _ => return Ok(()) };
            self.at += 1;
            self.sign()?;
            self.push(Op::Two(f, g))?;
        }
    }
    fn sign(&mut self) -> Result<(), String> {
        let mut minus = false;
        while matches!(self.peek(), b'-' | b'+') { minus ^= self.s[self.at] == b'-'; self.at += 1; }
        self.atom()?;
        if self.eat(b'^') {
            self.nest += 1;
            if self.nest > 60 { return Err("Too many nested powers".into()) }
            self.sign()?;
            self.nest -= 1;
            self.push(Op::Two(power, "f_pow"))?;
        }
        if minus { self.push(Op::Neg)?; }
        Ok(())
    }
    fn atom(&mut self) -> Result<(), String> {
        let c = self.peek();
        if self.eat(b'(') { self.sum()?; return if self.eat(b')') { Ok(()) } else { Err("A closing bracket is missing".into()) } }
        let from = self.at;
        if c.is_ascii_digit() || c == b'.' {
            while self.at < self.s.len() && (self.s[self.at].is_ascii_digit() || self.s[self.at] == b'.') { self.at += 1; }
            let t = std::str::from_utf8(&self.s[from..self.at]).unwrap_or_default();
            return self.push(Op::Num(t.parse().map_err(|_| format!("Not a number: {t}"))?));
        }
        while self.at < self.s.len() && self.s[self.at].is_ascii_alphabetic() { self.at += 1; }
        let name = std::str::from_utf8(&self.s[from..self.at]).unwrap_or_default().to_string();
        if name.is_empty() { return Err(if c == 0 { "The formula breaks off".into() } else { format!("Unexpected character at position {}", from + 1) }) }
        if self.eat(b'(') {
            let mut n = 0;
            loop { self.sum()?; n += 1; if !self.eat(b',') { break } }
            if !self.eat(b')') { return Err(format!("A bracket is missing after {name}")) }
            let op = match n { 1 => one(&name), 2 => two(&name), 3 => three(&name), _ => None };
            return self.push(op.ok_or(format!("There is no function {name} with {n} values"))?);
        }
        let op = match name.as_str() { "x" => Op::X, "y" => Op::Y, "t" => Op::T, "beat" => Op::Beat, "r" => Op::R, "a" => Op::A, "pi" => Op::Num(TAU / 2.0), _ => return Err(format!("Unknown name: {name}")) };
        self.push(op)
    }
}

impl Formula {
    pub fn parse(s: &str) -> Result<Self, String> {
        if s.len() > 1200 { return Err("The formula is longer than 1200 characters".into()) }
        let mut r = Reader { s: s.as_bytes(), at: 0, out: vec![], nest: 0 };
        r.sum()?;
        if r.peek() != 0 || r.at < r.s.len() { return Err(format!("Unexpected text at position {}", r.at + 1)) }
        let (mut now, mut depth) = (0usize, 0usize);
        for op in &r.out { now = match op { Op::Neg | Op::One(..) => now, Op::Two(..) => now - 1, Op::Three(..) => now - 2, _ => now + 1 }; depth = depth.max(now); }
        Ok(Self { ops: r.out, depth })
    }

    /// Та же формула на языке видеокарты.
    pub fn shader(&self) -> String {
        let mut stack: Vec<String> = vec![];
        for op in &self.ops {
            let mut pop = || stack.pop().unwrap_or_else(|| "0.0".into());
            let made = match op {
                Op::Num(v) => { let v = v.clamp(-1e30, 1e30); format!("f32({v:?})") }
                Op::X => "x".into(), Op::Y => "y".into(), Op::T => "t".into(), Op::Beat => "beat".into(), Op::R => "r".into(), Op::A => "a".into(),
                Op::Neg => format!("(-{})", pop()),
                Op::One(_, g) => format!("{g}({})", pop()),
                Op::Two(_, g) => { let (b, a) = (pop(), pop()); if g.len() == 1 { format!("({a} {g} {b})") } else { format!("{g}({a}, {b})") } }
                Op::Three(_, g) => { let (c, b, a) = (pop(), pop(), pop()); format!("{g}({a}, {b}, {c})") }
            };
            stack.push(made);
        }
        stack.pop().unwrap_or_else(|| "0.0".into())
    }

    /// Считает сразу целую строку точек: так в разы быстрее, чем по одной.
    pub fn row(&self, y: f32, t: f32, beat: f32, aspect: f32, out: &mut [f32], work: &mut Vec<f32>) {
        let w = out.len();
        work.clear();
        work.resize(w * (self.depth + 1), 0.0);
        let mut top = 0;
        let xs = |i: usize| (i as f32 + 0.5) / w as f32;
        for op in &self.ops {
            match *op {
                Op::Num(v) => { work[top * w..(top + 1) * w].fill(v); top += 1; }
                Op::T => { work[top * w..(top + 1) * w].fill(t); top += 1; }
                Op::Beat => { work[top * w..(top + 1) * w].fill(beat); top += 1; }
                Op::Y => { work[top * w..(top + 1) * w].fill(y); top += 1; }
                Op::X => { for (i, v) in work[top * w..(top + 1) * w].iter_mut().enumerate() { *v = xs(i); } top += 1; }
                Op::R => { for (i, v) in work[top * w..(top + 1) * w].iter_mut().enumerate() { *v = ((xs(i) - 0.5) * aspect).hypot(y - 0.5); } top += 1; }
                Op::A => { for (i, v) in work[top * w..(top + 1) * w].iter_mut().enumerate() { *v = (y - 0.5).atan2((xs(i) - 0.5) * aspect); } top += 1; }
                Op::Neg => for v in &mut work[(top - 1) * w..top * w] { *v = -*v; },
                Op::One(f, _) => for v in &mut work[(top - 1) * w..top * w] { *v = f(*v); },
                Op::Two(f, _) => { let (l, r) = work.split_at_mut((top - 1) * w); for (a, b) in l[(top - 2) * w..].iter_mut().zip(&r[..w]) { *a = f(*a, *b); } top -= 1; }
                Op::Three(f, _) => { let (l, r) = work.split_at_mut((top - 2) * w); let (b, c) = r.split_at(w); for (i, a) in l[(top - 3) * w..].iter_mut().enumerate() { *a = f(*a, b[i], c[i]); } top -= 2; }
            }
        }
        for (o, v) in out.iter_mut().zip(work.iter()) { *o = if v.is_finite() { *v } else { 0.0 }; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn calc(s: &str) -> f32 { let mut o = [0.0; 1]; Formula::parse(s).unwrap().row(0.5, 2.0, 1.0, 1.6, &mut o, &mut vec![]); o[0] }
    #[test]
    fn counts_like_a_person() {
        for (s, v) in [("1+2*3", 7.0), ("(1+2)*3", 9.0), ("-2^2", -4.0), ("2^3^2", 512.0), ("7%4", 3.0), ("min(3,2)+max(1,5)", 7.0), ("clamp(9,0,1)", 1.0), ("mix(0,10,0.3)", 3.0), ("x", 0.5), ("t*beat", 2.0), ("--3", 3.0), ("1/0", 0.0), ("sqrt(-1)", 0.0), ("r", 0.0), ("2 - 3 - 4", -5.0)] {
            assert!((calc(s) - v).abs() < 1e-4, "{s} = {}", calc(s));
        }
    }
    #[test]
    fn rejects_nonsense_with_words() {
        for s in ["", " ", "1+", "(1", "sin()", "sin(1,2)", "foo", "foo(1)", "1 2", "x;y", "привет", "1..2", "sin", "import os", "../../x", ")", "min(1)"] { let e = Formula::parse(s).unwrap_err(); assert!(!e.is_empty(), "{s}"); }
        assert!(Formula::parse(&"(".repeat(5000)).is_err() && Formula::parse(&"-".repeat(1100)).is_err() && Formula::parse(&format!("1{}", "+1".repeat(500))).is_err() && Formula::parse(&"2^".repeat(300)).is_err());
    }
    /// Пятьдесят тысяч случайных строк: ни одна не роняет разбор, а принятые дают обычные числа.
    #[test]
    fn random_formulas_never_break() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut rnd = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        let bits = ["x", "y", "t", "beat", "r", "a", "sin(", "cos(", "noise(", "mix(", "pow(", "exp(", "(", ")", "+", "-", "*", "/", "%", "^", ",", "1", "0", "99999", ".5", " ", "ж", "\0"];
        let (mut good, mut work) = (0, vec![]);
        for _ in 0..50_000 {
            let s: String = (0..1 + rnd(14)).map(|_| bits[rnd(bits.len())]).collect();
            if let Ok(f) = Formula::parse(&s) { good += 1; let mut o = [0.0; 7]; f.row(0.3, 1e5, 0.7, 1.7, &mut o, &mut work); assert!(o.iter().all(|v| v.is_finite()), "{s}"); }
        }
        assert!(good > 500, "{good}");
    }
}
