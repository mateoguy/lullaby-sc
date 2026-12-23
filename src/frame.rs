//! Кадр: какая часть картинки или видео видна в окне. Рамкой служит само окно, поэтому кадр подходит любой его форме.
//! Пока человек кадр не трогал, плеер подбирает его сам: убирает поля, ищет главное, а слишком высокое показывает почти целиком.
use crate::{App, State, backdrop::{self, Kind}, media, on_ui, prefs};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const FILE: &str = "frames.json";
pub const MOST: f32 = 5.0;

/// Середина кадра в долях картинки и масштаб: 0 картинка видна целиком, 1 заполняет окно, больше приближает.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Frame { pub x: f32, pub y: f32, pub zoom: f32 }

/// Что плеер понял о картинке: где она сама без полей и где на ней главное (в долях картинки без полей).
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Study { pub left: f32, pub top: f32, pub right: f32, pub bottom: f32, pub x: f32, pub y: f32 }
impl Default for Study { fn default() -> Self { Self { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0, x: 0.5, y: 0.5 } } }
impl Study {
    fn sane(self) -> Option<Self> {
        let all = [self.left, self.top, self.right, self.bottom, self.x, self.y];
        (all.iter().all(|v| (0.0..=1.0).contains(v)) && self.right - self.left > 0.1 && self.bottom - self.top > 0.1).then_some(self)
    }
    fn part(&self, pic: (f32, f32)) -> (f32, f32) { (pic.0 * (self.right - self.left), pic.1 * (self.bottom - self.top)) }
}

/// Что видно в окне, в долях всего файла: начало и размах. `edge` это границы картинки без полей.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View { pub at: [f32; 4], pub edge: [f32; 4] }
impl Default for View { fn default() -> Self { Self { at: [0.0, 0.0, 1.0, 1.0], edge: [0.0, 0.0, 1.0, 1.0] } } }
impl View {
    /// Картинка закрывает не всё окно: по краям будет её размытое продолжение.
    pub fn open(&self) -> bool { let ([x, y, w, h], [l, t, r, b]) = (self.at, self.edge); x < l - 0.0005 || y < t - 0.0005 || x + w > r + 0.0005 || y + h > b + 0.0005 }
}

fn scales(win: (f32, f32), pic: (f32, f32)) -> (f32, f32) { let (a, b) = (win.0 / pic.0, win.1 / pic.1); (a.min(b), a.max(b)) }
fn scale(win: (f32, f32), pic: (f32, f32), zoom: f32) -> f32 { let (whole, fill) = scales(win, pic); if zoom >= 1.0 { fill * zoom } else { whole * (fill / whole).powf(zoom.max(0.0)) } }
fn zoom_of(win: (f32, f32), pic: (f32, f32), s: f32) -> f32 {
    let (whole, fill) = scales(win, pic);
    if s >= fill || fill / whole < 1.001 { (s / fill).max(1.0) } else { ((s / whole).ln() / (fill / whole).ln()).clamp(0.0, 1.0) }
}
/// Сколько картинки помещается в окно по ширине и высоте.
fn span(win: (f32, f32), pic: (f32, f32), zoom: f32) -> (f32, f32) { let s = scale(win, pic, zoom); (win.0 / (pic.0 * s), win.1 / (pic.1 * s)) }

/// Возвращает кадр в границы: пустоты там, где её можно избежать, не бывает.
pub fn settle(win: (f32, f32), pic: (f32, f32), f: Frame) -> Frame {
    let fine = |v: f32, d: f32| if v.is_finite() { v } else { d };
    let zoom = fine(f.zoom, 1.0).clamp(0.0, MOST);
    let (w, h) = span(win, pic, zoom);
    let mid = |c: f32, s: f32| if s >= 1.0 { 0.5 } else { fine(c, 0.5).clamp(s / 2.0, 1.0 - s / 2.0) };
    Frame { x: mid(f.x, w), y: mid(f.y, h), zoom }
}

/// Кадр, который плеер подобрал сам.
pub fn auto(win: (f32, f32), pic: (f32, f32), s: &Study) -> Frame {
    let pic = s.part(pic);
    let (whole, fill) = scales(win, pic);
    let (keep, shape) = (whole / fill, win.0 / win.1);
    // Вертикальное видео в широком окне: обрезка оставила бы от него треть, поэтому показываем больше, а бока мягко дополняем.
    let tall = keep < 0.5 && win.0 / pic.0 > win.1 / pic.1 && (1.15..2.8).contains(&shape);
    let zoom = if tall { zoom_of(win, pic, (win.1 / (pic.1 * (0.5 + (0.5 - keep) * 1.1))).max(fill * 0.45)) } else { 1.0 };
    settle(win, pic, Frame { x: s.x, y: s.y, zoom })
}

pub fn view(win: (f32, f32), pic: (f32, f32), s: &Study, f: Frame) -> View {
    let part = s.part(pic);
    let f = settle(win, part, f);
    let ((w, h), (kw, kh)) = (span(win, part, f.zoom), (s.right - s.left, s.bottom - s.top));
    View { at: [s.left + (f.x - w / 2.0) * kw, s.top + (f.y - h / 2.0) * kh, w * kw, h * kh], edge: [s.left, s.top, s.right, s.bottom] }
}

/// Кадр, который должен быть на экране: свой, а если его нет, подобранный.
pub fn target(win: (f32, f32), pic: (f32, f32), shot: &Shot) -> View {
    let s = shot.study.unwrap_or_default();
    view(win, pic, &s, shot.mine.unwrap_or_else(|| auto(win, pic, &s)))
}

/// Рука сдвинула картинку на долю окна.
pub fn drag(win: (f32, f32), pic: (f32, f32), s: &Study, f: Frame, by: (f32, f32)) -> Frame {
    let part = s.part(pic); let (w, h) = span(win, part, f.zoom);
    settle(win, part, Frame { x: f.x - by.0 * w, y: f.y - by.1 * h, ..f })
}

/// Приближение: точка под курсором остаётся под курсором.
pub fn zoom(win: (f32, f32), pic: (f32, f32), s: &Study, f: Frame, to: f32, at: (f32, f32)) -> Frame {
    let part = s.part(pic); let to = to.clamp(0.0, MOST);
    let ((w0, h0), (w1, h1)) = (span(win, part, f.zoom), span(win, part, to));
    settle(win, part, Frame { x: f.x + (at.0 - 0.5) * (w0 - w1), y: f.y + (at.1 - 0.5) * (h0 - h1), zoom: to })
}

/// Ползунок: первая четверть от «целиком» до «заполнить», дальше приближение.
pub fn to_bar(zoom: f32) -> f32 { if zoom <= 1.0 { zoom * 0.25 } else { 0.25 + 0.75 * zoom.ln() / MOST.ln() } }
pub fn from_bar(v: f32) -> f32 { let v = v.clamp(0.0, 1.0); if v <= 0.25 { v * 4.0 } else { MOST.powf((v - 0.25) / 0.75) } }

// ---------- что на картинке ----------

type Small = SharedPixelBuffer<Rgba8Pixel>;

/// Смотрит на несколько кадров сразу: у видео они из разных мест, и чёрная заставка никого не обманет.
pub fn study(all: &[Small]) -> Study {
    let Some(first) = all.first() else { return Study::default() };
    let (w, h) = (first.width() as usize, first.height() as usize);
    let all: Vec<&Small> = all.iter().filter(|p| (p.width() as usize, p.height() as usize) == (w, h)).collect();
    if w < 16 || h < 16 { return Study::default() }
    let light = |p: &Rgba8Pixel| 0.299 * p.r as f32 + 0.587 * p.g as f32 + 0.114 * p.b as f32;
    // Поле: строка одного цвета с самым краем во всех кадрах.
    let plain = |at: &dyn Fn(&Small, usize) -> Rgba8Pixel, n: usize| all.iter().all(|p| {
        let edge = at(p, 0);
        (0..n).filter(|&i| { let c = at(p, i); (light(&c) - light(&edge)).abs() > 14.0 || (c.r as i32 - edge.r as i32).abs() > 26 || (c.b as i32 - edge.b as i32).abs() > 26 }).count() * 50 <= n
    });
    let near = |a: Rgba8Pixel, b: Rgba8Pixel| (light(&a) - light(&b)).abs() < 14.0;
    let same = |f: &dyn Fn(&Small) -> (Rgba8Pixel, Rgba8Pixel)| all.iter().all(|p| { let (a, b) = f(p); near(a, b) });
    let rows = |up: bool| (0..h * 2 / 5).take_while(|&i| { let y = |i: usize| if up { i } else { h - 1 - i }; plain(&|p, x| p.as_slice()[y(i) * w + x], w) && same(&|p| (p.as_slice()[y(0) * w], p.as_slice()[y(i) * w])) }).count();
    let cols = |left: bool| (0..w * 2 / 5).take_while(|&i| { let x = |i: usize| if left { i } else { w - 1 - i }; plain(&|p, y| p.as_slice()[y * w + x(i)], h) && same(&|p| (p.as_slice()[x(0)], p.as_slice()[x(i)])) }).count();
    // Поля бывают с двух сторон и почти одинаковые. Чёрное небо сверху полем не считаем.
    let pair = |a: usize, b: usize, n: usize| if a > 0 && b > 0 && a.abs_diff(b) <= 1 + n / 40 { let cut = |v: usize| (v + 1) as f32 / n as f32; (cut(a), 1.0 - cut(b)) } else { (0.0, 1.0) };
    let ((top, bottom), (left, right)) = (pair(rows(true), rows(false), h), pair(cols(true), cols(false), w));
    let Some(s) = (Study { left, top, right, bottom, x: 0.5, y: 0.5 }).sane().filter(|s| s.right - s.left > 0.19 && s.bottom - s.top > 0.19) else { return Study::default() };
    let (x, y) = subject(&all, w, ((left * w as f32) as usize, (top * h as f32) as usize, (right * w as f32) as usize, (bottom * h as f32) as usize));
    Study { x, y, ..s }
}

/// Где на снимке главное: там больше мелких деталей, цвета и кожи. Если всё одинаково, это середина.
fn subject(all: &[&Small], w: usize, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> (f32, f32) {
    let (cw, ch) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    if cw < 12 || ch < 12 { return (0.5, 0.5) }
    let mut heat = vec![0f32; cw * ch];
    for p in all {
        let px = p.as_slice();
        let n = (cw * ch) as f32;
        let mean = (y0..y1).flat_map(|y| &px[y * w + x0..y * w + x1]).fold([0f32; 3], |m, c| [m[0] + c.r as f32 / n, m[1] + c.g as f32 / n, m[2] + c.b as f32 / n]);
        let l = |x: usize, y: usize| { let c = px[y * w + x]; 0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32 };
        for y in 1..ch - 1 { for x in 1..cw - 1 {
            let (a, b) = (x + x0, y + y0);
            let c = px[b * w + a];
            let detail = ((l(a + 1, b) - l(a - 1, b)).abs() + (l(a, b + 1) - l(a, b - 1)).abs()).min(90.0) / 90.0;
            let odd = ((c.r as f32 - mean[0]).powi(2) + (c.g as f32 - mean[1]).powi(2) + (c.b as f32 - mean[2]).powi(2)).sqrt().min(200.0) / 200.0;
            let (r, g, bl) = (c.r as f32, c.g as f32, c.b as f32);
            let skin = (r > 80.0 && r > g * 1.08 && g > bl * 1.02 && r - bl > 20.0 && r - bl < 130.0) as u8 as f32;
            heat[y * cw + x] += detail + 0.7 * odd + 0.35 * skin;
        } }
    }
    // Лучшее окно в две пятых картинки. Середине небольшая фора.
    let mut sum = vec![0f64; (cw + 1) * (ch + 1)];
    for y in 0..ch { for x in 0..cw { sum[(y + 1) * (cw + 1) + x + 1] = heat[y * cw + x] as f64 + sum[y * (cw + 1) + x + 1] + sum[(y + 1) * (cw + 1) + x] - sum[y * (cw + 1) + x]; } }
    let (bw, bh) = ((cw * 2 / 5).max(4), (ch * 2 / 5).max(4));
    let total = sum[ch * (cw + 1) + cw];
    if total <= 0.0 { return (0.5, 0.5) }
    let even = total * (bw * bh) as f64 / (cw * ch) as f64;
    let (mut best, mut at) = (0.0, (0.5, 0.5));
    for y in 0..=ch - bh { for x in 0..=cw - bw {
        let s = sum[(y + bh) * (cw + 1) + x + bw] - sum[y * (cw + 1) + x + bw] - sum[(y + bh) * (cw + 1) + x] + sum[y * (cw + 1) + x];
        let c = ((x as f64 + bw as f64 / 2.0) / cw as f64, (y as f64 + bh as f64 / 2.0) / ch as f64);
        let s = s / even * (1.0 - 0.25 * ((c.0 - 0.5).powi(2) + (c.1 - 0.5).powi(2)));
        if s > best { (best, at) = (s, c); }
    } }
    // Чем увереннее находка, тем дальше от середины можно уйти.
    let sure = ((best - 1.12) / 0.5).clamp(0.0, 1.0) as f32;
    (0.5 + (at.0 as f32 - 0.5) * sure, 0.5 + (at.1 as f32 - 0.5) * sure)
}

pub fn look_at(path: &Path) -> Option<Study> {
    let all = if crate::own::is_image(path) { vec![media::picture(path, 160)?] } else { crate::video::samples(path, 160) };
    (!all.is_empty()).then(|| study(&all))
}

// ---------- память ----------

/// Что известно об одном файле. `mine` появляется, когда человек настроил кадр сам.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Shot { pub study: Option<Study>, #[serde(skip_serializing_if = "Option::is_none")] pub mine: Option<Frame> }

/// Кадры всех файлов и открытая сейчас настройка.
#[derive(Default)]
pub struct Frames { all: BTreeMap<String, Shot>, busy: Vec<PathBuf>, pub open: Option<Open> }
/// Настройка кадра: какой файл, что было до неё и что сейчас.
#[derive(Clone)]
pub struct Open { path: PathBuf, was: Option<Frame>, now: Option<Frame> }

fn key(p: &Path) -> String { p.to_string_lossy().into_owned() }

pub fn load() -> Frames {
    let mut all: BTreeMap<String, Shot> = prefs::read(FILE).unwrap_or_default();
    for s in all.values_mut() { s.study = s.study.and_then(Study::sane); s.mine = s.mine.filter(|f| [f.x, f.y, f.zoom].iter().all(|v| v.is_finite())); }
    Frames { all, ..Default::default() }
}

impl Frames {
    fn save(&mut self) {
        // Лишнее забываем, но не то, что человек настроил сам.
        while self.all.len() > 400 { let Some(k) = self.all.iter().find(|s| s.1.mine.is_none()).map(|s| s.0.clone()) else { break }; self.all.remove(&k); }
        prefs::write(FILE, &self.all);
    }
    pub fn of(&self, p: &Path) -> Shot { self.all.get(&key(p)).copied().unwrap_or_default() }
}

impl State {
    fn framed(&self) -> Option<PathBuf> { match &self.prefs.backdrop { Kind::Picture(p) | Kind::Video(p) => Some(p.clone()), _ => None } }

    /// Говорит фону, какой кадр показывать. Незнакомый файл сначала изучает отдельный поток.
    pub fn aim(&mut self, now: bool) {
        let Some(p) = self.framed() else { return backdrop::aim(Default::default(), now) };
        let mut shot = self.frames.of(&p);
        if let Some(o) = self.frames.open.as_ref().filter(|o| o.path == p) { shot.mine = o.now; }
        backdrop::aim(shot, now);
        if shot.study.is_none() && !self.frames.busy.contains(&p) {
            self.frames.busy.push(p.clone());
            media::paint(Box::new(move || { let s = look_at(&p); on_ui(move |me| me.studied(p, s)); }));
        }
    }

    pub fn studied(&mut self, p: PathBuf, s: Option<Study>) {
        self.frames.busy.retain(|b| *b != p);
        // Файл не прочитался: о нём скажет сам фон, а здесь обойдёмся серединой.
        self.frames.all.entry(key(&p)).or_default().study = Some(s.unwrap_or_default());
        self.frames.save();
        if self.framed() == Some(p) { self.aim(false); self.show_frame(); }
    }

    pub fn forget_frame(&mut self, p: &Path) { if self.frames.all.remove(&key(p)).is_some() { self.frames.save(); } }

    /// Размер окна, картинки и её разбор. Без них двигать нечего.
    fn easel(&self, ui: &App) -> Option<((f32, f32), (f32, f32), Study)> {
        let (win, pic) = (ui.window().size(), backdrop::picture()?);
        (win.width > 0 && win.height > 0).then(|| ((win.width as f32, win.height as f32), pic, self.framed().and_then(|p| self.frames.of(&p).study).unwrap_or_default()))
    }

    fn current_frame(&self, ui: &App) -> Option<Frame> {
        let (win, pic, s) = self.easel(ui)?;
        let mine = self.frames.open.as_ref().map(|o| o.now).unwrap_or_else(|| self.framed().and_then(|p| self.frames.of(&p).mine));
        Some(mine.unwrap_or_else(|| auto(win, pic, &s)))
    }

    pub fn show_frame(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_framing(self.frames.open.is_some());
        if let Some(o) = &self.frames.open { ui.set_frame_auto(o.now.is_none()); }
        if let Some(f) = self.current_frame(&ui) { ui.set_frame_zoom(to_bar(f.zoom)); }
    }

    pub fn frame_start(&mut self) {
        let Some(path) = self.framed() else { return };
        if self.frames.open.is_some() || self.prefs.light || self.gate > 0 { return }
        let was = self.frames.of(&path).mine;
        self.frames.open = Some(Open { path, was, now: was });
        self.show_frame();
    }

    fn put_frame(&mut self, f: Option<Frame>, now: bool) {
        if let Some(o) = &mut self.frames.open { o.now = f; self.aim(now); self.show_frame(); }
    }
    pub fn frame_drag(&mut self, dx: f32, dy: f32) { self.reframe(true, |win, pic, s, f| drag(win, pic, s, f, (dx, dy))); }
    /// `by` умножает масштаб, а ниже «заполнить» сдвигает его к «целиком».
    pub fn frame_wheel(&mut self, by: f32, x: f32, y: f32) { self.reframe(false, |win, pic, s, f| { let to = from_bar(to_bar(f.zoom) + by); zoom(win, pic, s, f, to, (x, y)) }); }
    pub fn frame_slide(&mut self, v: f32) { self.reframe(true, |win, pic, s, f| zoom(win, pic, s, f, from_bar(v), (0.5, 0.5))); }
    fn reframe(&mut self, now: bool, change: impl FnOnce((f32, f32), (f32, f32), &Study, Frame) -> Frame) {
        let Some(ui) = self.ui.upgrade().filter(|_| self.frames.open.is_some()) else { return };
        if let (Some((win, pic, s)), Some(f)) = (self.easel(&ui), self.current_frame(&ui)) { self.put_frame(Some(change(win, pic, &s, f)), now); }
    }
    pub fn frame_auto(&mut self) { self.put_frame(None, false); }
    pub fn frame_whole(&mut self) { self.put_frame(Some(Frame { x: 0.5, y: 0.5, zoom: 0.0 }), false); }

    pub fn frame_end(&mut self, keep: bool) {
        let Some(o) = self.frames.open.take() else { return };
        let mine = if keep { o.now } else { o.was };
        if mine != self.frames.of(&o.path).mine { self.frames.all.entry(key(&o.path)).or_default().mine = mine; self.frames.save(); }
        self.aim(false);
        self.show_frame();
    }

    /// Кадр словами: для помощника и своих кнопок.
    pub fn frame_say(&mut self, f: Option<Frame>) -> bool {
        let Some(p) = self.framed() else { return false };
        self.frame_end(false);
        self.frames.all.entry(key(&p)).or_default().mine = f;
        self.frames.save();
        self.aim(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIDE: (f32, f32) = (1920.0, 1080.0);
    fn close(a: f32, b: f32) -> bool { (a - b).abs() < 0.002 }
    fn paint(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Small {
        let mut b = Small::new(w, h);
        for (i, p) in b.make_mut_slice().iter_mut().enumerate() { let c = f(i as u32 % w, i as u32 / w); *p = Rgba8Pixel { r: c[0], g: c[1], b: c[2], a: 255 }; }
        b
    }
    fn busy(x: u32, y: u32) -> [u8; 3] { let v = ((x * 37 + y * 61) % 97) as u8; [90 + v, 60 + v, 80 + v / 2] }

    #[test]
    fn frame_never_leaves_a_hole() {
        let s = Study::default();
        for win in [WIDE, (340.0, 820.0), (420.0, 72.0), (240.0, 240.0), (3840.0, 1080.0)] { for pic in [WIDE, (1080.0, 1920.0), (500.0, 500.0), (4000.0, 300.0), (20.0, 900.0)] {
            for zoom_to in [0.0, 0.3, 1.0, 1.7, 5.0] { for (x, y) in [(0.5, 0.5), (-3.0, 9.0), (1.0, 0.0), (f32::NAN, 0.2)] {
                let v = view(win, pic, &s, Frame { x, y, zoom: zoom_to });
                let [l, t, w, h] = v.at;
                assert!(v.at.iter().all(|a| a.is_finite()), "{win:?} {pic:?} {v:?}");
                // Картинка нигде не сплющена.
                assert!(((win.0 / w / pic.0) / (win.1 / h / pic.1) - 1.0).abs() < 0.01, "сплющило {win:?} {pic:?} {v:?}");
                for (from, size) in [(l, w), (t, h)] { if size <= 1.0 { assert!(from > -0.002 && from + size < 1.002, "дыра {win:?} {pic:?} {zoom_to} {v:?}"); } else { assert!(close(from + size / 2.0, 0.5), "не по центру {v:?}"); } }
                if zoom_to >= 1.0 { assert!(!v.open(), "{win:?} {pic:?} {v:?}"); }
            } }
            // Целиком значит целиком.
            let v = view(win, pic, &s, Frame { x: 0.1, y: 0.9, zoom: 0.0 });
            assert!(v.at[2] > 0.998 && v.at[3] > 0.998, "{v:?}");
        } }
    }

    #[test]
    fn hand_moves_the_picture_exactly() {
        let (pic, s) = ((4000.0, 3000.0), Study::default());
        let f = Frame { x: 0.5, y: 0.5, zoom: 2.0 };
        let [_, _, w, h] = view(WIDE, pic, &s, f).at;
        let d = drag(WIDE, pic, &s, f, (0.1, -0.2));
        assert!(close(d.x, 0.5 - 0.1 * w) && close(d.y, 0.5 + 0.2 * h), "{d:?}");
        assert_eq!(drag(WIDE, pic, &s, d, (0.0, 0.0)), d);
        // Точка под курсором не уезжает.
        let under = |f: Frame, at: (f32, f32)| { let [x, y, w, h] = view(WIDE, pic, &s, f).at; (x + at.0 * w, y + at.1 * h) };
        for to in [1.6, 2.4, 4.9] { let at = (0.3, 0.6); let z = zoom(WIDE, pic, &s, f, to, at); let (a, b) = (under(f, at), under(z, at)); assert!(close(a.0, b.0) && close(a.1, b.1), "{to}: {a:?} {b:?}"); }
        for i in 0..=100 { let v = i as f32 / 100.0; assert!(close(to_bar(from_bar(v)), v), "{v}"); }
        assert!(close(from_bar(0.25), 1.0) && close(from_bar(1.0), MOST) && from_bar(0.0) == 0.0);
    }

    #[test]
    fn auto_shows_what_matters() {
        let s = Study::default();
        // Обычные обои просто заполняют окно.
        for pic in [WIDE, (3840.0, 2160.0), (1600.0, 1200.0), (2560.0, 1080.0), (500.0, 500.0)] { assert_eq!(auto(WIDE, pic, &s).zoom, 1.0, "{pic:?}"); }
        // Видео с телефона видно больше чем наполовину, и бока дополнены.
        let v = view(WIDE, (1080.0, 1920.0), &s, auto(WIDE, (1080.0, 1920.0), &s));
        assert!(v.at[3] > 0.6 && v.at[3] < 0.9 && v.open(), "{v:?}");
        // В узком столбике и в полоске пустых боков не бывает.
        for win in [(340.0, 820.0), (420.0, 72.0), (900.0, 1000.0)] { for pic in [WIDE, (1080.0, 1920.0)] { assert!(!view(win, pic, &s, auto(win, pic, &s)).open(), "{win:?} {pic:?}"); } }
        // Главное справа: в столбике видно его, а не середину.
        let right = Study { x: 0.8, ..s };
        let [x, _, w, _] = view((340.0, 820.0), WIDE, &right, auto((340.0, 820.0), WIDE, &right)).at;
        assert!(x < 0.8 && x + w > 0.8 && x > 0.5, "{x} {w}");
        // Поля не попадают в кадр.
        let bars = Study { top: 0.13, bottom: 0.87, ..s };
        let v = view(WIDE, WIDE, &bars, auto(WIDE, WIDE, &bars));
        assert!(v.at[1] >= 0.129 && v.at[1] + v.at[3] <= 0.871, "{v:?}");
    }

    #[test]
    fn study_finds_bars_and_the_subject() {
        let bars = paint(160, 90, |x, y| if !(12..78).contains(&y) { [0, 0, 0] } else { busy(x, y) });
        let s = study(std::slice::from_ref(&bars));
        assert!((0.13..0.16).contains(&s.top) && (0.84..0.87).contains(&s.bottom) && s.left == 0.0 && s.right == 1.0, "{s:?}");
        // Белые поля по бокам: снимок экрана телефона.
        let s = study(&[paint(160, 90, |x, y| if !(55..105).contains(&x) { [255, 255, 255] } else { busy(x, y) })]);
        assert!((0.33..0.37).contains(&s.left) && (0.63..0.67).contains(&s.right), "{s:?}");
        // Чёрная заставка в начале видео ничего не портит, а кадр без полей их и не получает.
        let black = paint(160, 90, |_, _| [0, 0, 0]);
        assert_eq!(study(std::slice::from_ref(&black)), Study::default());
        assert_eq!(study(&[black, bars.clone()]).top, study(std::slice::from_ref(&bars)).top);
        assert_eq!((study(&[bars, paint(160, 90, busy)]).top, study(&[]).x), (0.0, 0.5));
        // Ночное небо сверху: это не поле.
        let s = study(&[paint(160, 90, |x, y| if y < 40 { [2, 2, 6] } else { busy(x, y) })]);
        assert_eq!((s.top, s.bottom), (0.0, 1.0));
        assert!(s.y > 0.55, "{s:?}");
        // Яркий предмет справа на спокойном фоне.
        let s = study(&[paint(160, 90, |x, y| if (118..142).contains(&x) && (30..62).contains(&y) { let c = busy(x, y); [255 - c[0] / 3, c[1], 40] } else { [70, 90, 110] })]);
        assert!(s.x > 0.66 && (0.35..0.65).contains(&s.y), "{s:?}");
        for (w, h) in [(1, 1), (3, 200), (17, 17)] { study(&[paint(w, h, busy)]); }
    }
}
