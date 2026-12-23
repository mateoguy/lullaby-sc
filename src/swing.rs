//! Блок в руке: висит на курсоре за верхний край, отстаёт, раскачивается и мягко садится в клетку.
#[derive(Default, Clone, Debug)]
pub struct Swing { pub x: f32, pub y: f32, vx: f32, vy: f32, pub angle: f32, spin: f32, pub squash: f32, pop: f32, pub lift: f32 }

impl Swing {
    pub fn new(x: f32, y: f32) -> Self { Self { x, y, ..Default::default() } }

    /// `limit` — насколько сильно блок может наклониться: широкие качаются меньше.
    pub fn step(&mut self, tx: f32, ty: f32, held: bool, limit: f32, dt: f32) {
        // Мелкие шаги, чтобы движение не зависело от частоты кадров.
        let n = (dt / 0.004).ceil().clamp(1.0, 40.0) as i32;
        let h = (dt / n as f32).min(0.004);
        for _ in 0..n {
            let (k, c) = if held { (900.0, 52.0) } else { (330.0, 25.0) };
            let (ax, ay) = (k * (tx - self.x) - c * self.vx, k * (ty - self.y) - c * self.vy);
            self.vx += ax * h; self.vy += ay * h;
            self.x += self.vx * h; self.y += self.vy * h;
            // Маятник: рывок вправо оставляет низ слева.
            let (g, drag) = if held { (95.0, 5.0) } else { (260.0, 22.0) };
            let push = if held { (ax * 0.0032).clamp(-60.0, 60.0) } else { 0.0 };
            self.spin += (push - g * self.angle.sin() - drag * self.spin) * h;
            self.angle = (self.angle + self.spin * h).clamp(-limit, limit);
            if self.angle.abs() >= limit { self.spin *= 0.6; }
            // Лёгкое растяжение вверх и сжатие при посадке.
            self.pop += (-(ay * 0.0011).clamp(-26.0, 26.0) - 240.0 * self.squash - 17.0 * self.pop) * h;
            self.squash = (self.squash + self.pop * h).clamp(-0.16, 0.16);
            self.lift += ((if held { 1.0 } else { 0.0 }) - self.lift) * (h * 16.0);
        }
    }

    pub fn settled(&self, tx: f32, ty: f32) -> bool {
        (tx - self.x).abs() < 0.3 && (ty - self.y).abs() < 0.3 && self.vx.abs() + self.vy.abs() < 6.0 && self.angle.abs() < 0.004 && self.squash.abs() < 0.004 && self.lift < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hangs_swings_and_lands() {
        for dt in [0.004, 0.016, 0.1] {
            let mut s = Swing::new(100.0, 100.0);
            let mut most = 0f32;
            for i in 0..(0.5 / dt) as i32 { s.step(100.0 + i as f32 * dt * 1600.0, 100.0, true, 0.55, dt); most = most.max(s.angle.abs()); }
            assert!(most > 0.06, "не качается: {most} при {dt}");
            let mut t = 0.0;
            while !s.settled(40.0, 700.0) { s.step(40.0, 700.0, false, 0.55, dt); t += dt; assert!(t < 2.0, "не садится: {s:?} при {dt}"); }
            println!("dt {dt}: angle {most:.2} rad, lands in {t:.2} s");
        }
    }
}
