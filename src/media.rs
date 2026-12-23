//! Сеть и картинки: всё в рабочих потоках, интерфейс не ждёт.
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use std::{collections::{HashMap, VecDeque}, sync::{Arc, Condvar, Mutex, OnceLock}};

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Kind { Profile, Playlist, Track }
pub struct Cover { pub pixels: SharedPixelBuffer<Rgba8Pixel>, pub tint: Color, pub accent: Color }

pub type Job = Box<dyn FnOnce() + Send>;

struct Pool { jobs: Mutex<VecDeque<Job>>, wake: Condvar, newest: bool }

impl Pool {
    fn start(threads: usize, newest: bool) -> &'static Pool {
        let p: &'static Pool = Box::leak(Box::new(Pool { jobs: Default::default(), wake: Condvar::new(), newest }));
        for _ in 0..threads {
            std::thread::spawn(move || loop {
                let job = { let mut q = p.jobs.lock().unwrap(); loop { match if p.newest { q.pop_back() } else { q.pop_front() } { Some(j) => break j, None => q = p.wake.wait(q).unwrap() } } };
                // Сбой в одной задаче не должен уносить с собой рабочий поток.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            });
        }
        p
    }
    fn add(&self, job: Job) { self.jobs.lock().unwrap().push_back(job); self.wake.notify_one(); }
}

/// Запросы к SoundCloud: по очереди.
pub fn run(job: Job) { static P: OnceLock<&'static Pool> = OnceLock::new(); P.get_or_init(|| Pool::start(5, false)).add(job); }
/// Картинки: сначала последние попросившие, ведь именно они сейчас на экране. Медленные обложки не задерживают запросы.
pub fn paint(job: Job) { static P: OnceLock<&'static Pool> = OnceLock::new(); P.get_or_init(|| Pool::start(6, true)).add(job); }

pub fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(12))).build().into())
}

pub fn clean_link(text: &str) -> Option<String> {
    let t = text.trim();
    let rest = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let (host, path) = rest.split_once('/')?;
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let host = match host { "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com" => "soundcloud.com", _ => return None };
    // Служебные страницы сайта и списки, которые виджет играть не умеет.
    const PAGES: &[&str] = &["you", "search", "discover", "stream", "feed", "library", "signin", "login", "logout", "connect", "upload", "settings", "charts", "messages", "notifications", "pages", "terms-of-use", "people", "tags", "player", "oembed", "jobs", "imprint", "download", "home"];
    let mut parts = path.split('/');
    if PAGES.contains(&parts.next()?) || (matches!(parts.next(), Some("likes" | "reposts" | "following" | "followers" | "comments" | "spotlight")) && parts.next().is_none()) { return None }
    (!path.is_empty() && !path.contains(char::is_whitespace)).then(|| format!("https://{host}/{path}"))
}

pub fn kind(link: &str) -> Kind {
    let mut parts = link.split('/').skip(4);
    match parts.next() { None => Kind::Profile, Some("sets") if parts.next().is_some() => Kind::Playlist, Some("tracks" | "popular-tracks" | "albums" | "sets" | "reposts" | "likes") => Kind::Profile, _ => Kind::Track }
}

pub fn name_from_link(link: &str) -> String {
    let words = link.rsplit('/').next().unwrap_or_default().replace(['-', '_'], " ");
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

pub fn text(url: &str) -> Option<String> { agent().get(url).call().ok()?.body_mut().read_to_string().ok() }

/// Сжатые картинки держим в памяти до закрытия плеера: вернуться к обложке можно мгновенно, а места они почти не занимают.
fn bytes(url: &str) -> Option<Arc<Vec<u8>>> {
    #[cfg(feature = "lab")]
    if crate::lab::on() { return crate::lab::image(url).map(Arc::new) }
    static SEEN: OnceLock<Mutex<HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(b) = seen.lock().unwrap().get(url) { return Some(b.clone()) }
    let b = Arc::new(agent().get(url).call().ok()?.body_mut().read_to_vec().ok()?);
    let mut map = seen.lock().unwrap();
    if map.len() > 1500 { map.clear(); }
    map.insert(url.into(), b.clone());
    Some(b)
}

pub fn cover(url: String, colors: bool, done: impl FnOnce(Option<Cover>) + Send + 'static) {
    paint(Box::new(move || done(fetch_cover(&url, colors))));
}

fn fetch_cover(url: &str, colors: bool) -> Option<Cover> {
    let bytes = bytes(url).or_else(|| bytes(&["-t120x120.", "-t300x300.", "-t500x500."].iter().fold(url.to_string(), |u, s| u.replace(s, "-large."))))?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (tint, accent) = if colors { palette(&img) } else { Default::default() };
    Some(Cover { pixels: SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()), tint, accent })
}

/// Волна трека: белые столбики на прозрачном фоне, цвет накладывает интерфейс.
pub fn wave(url: String, done: impl FnOnce(Option<SharedPixelBuffer<Rgba8Pixel>>) + Send + 'static) {
    paint(Box::new(move || done((|| {
        let v: serde_json::Value = serde_json::from_slice(&bytes(&url.replace(".png", ".json"))?).ok()?;
        let s: Vec<f64> = v["samples"].as_array()?.iter().filter_map(|x| x.as_f64()).collect();
        Some(bars(&s, v["height"].as_f64()?))
    })())));
}

fn bars(s: &[f64], top: f64) -> SharedPixelBuffer<Rgba8Pixel> {
    const N: usize = 240;
    let (w, h) = (N as u32 * 10, 96u32);
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let px = out.make_mut_slice();
    px.fill(Rgba8Pixel { r: 255, g: 255, b: 255, a: 0 });
    for i in 0..N {
        let part = &s[i * s.len() / N..(i + 1) * s.len() / N];
        let v = part.iter().sum::<f64>() / part.len().max(1) as f64 / top.max(1.0);
        let tall = ((v.clamp(0.0, 1.0).powf(1.4) * h as f64) as u32).clamp(5, h);
        for y in h - tall..h { for x in 0..6 { px[(y * w) as usize + i * 10 + 2 + x].a = 255; } }
    }
    out
}

/// Картинка с диска, уменьшенная до нужной ширины.
pub fn file(path: std::path::PathBuf, width: u32, done: impl FnOnce(Option<SharedPixelBuffer<Rgba8Pixel>>) + Send + 'static) {
    paint(Box::new(move || done(picture(&path, width))));
}

pub fn picture(path: &std::path::Path, width: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    use image::ImageDecoder;
    let mut from = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // Телефон хранит снимок боком и отдельно помечает, как его повернуть.
    let turn = from.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(from).ok()?;
    img.apply_orientation(turn);
    // Больше 8192 точек в высоту видеокарта может не принять.
    let img = if img.width() > width || img.height() > 8192 { img.thumbnail(width, 8192) } else { img }.to_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

/// Главный оттенок обложки, приведённый к фиксированной светлоте в OKLCH: белый текст читается всегда.
fn palette(img: &image::RgbaImage) -> (Color, Color) {
    const BINS: usize = 24;
    let mut bins = [(0f32, 0f32, 0f32); BINS];
    let (mut chroma, mut n) = (0f32, 0f32);
    for p in img.pixels().step_by(37) {
        let (a, b) = to_ab(p.0);
        let c = a.hypot(b);
        let k = ((b.atan2(a) / std::f32::consts::TAU + 1.0).fract() * BINS as f32) as usize % BINS;
        bins[k].0 += c; bins[k].1 += a * c; bins[k].2 += b * c;
        chroma += c; n += 1.0;
    }
    let best = bins.iter().copied().max_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or_default();
    let hue = best.2.atan2(best.1);
    let mean = if n > 0.0 { chroma / n } else { 0.0 };
    (from_lch(0.31, (mean * 0.9).min(0.075), hue), from_lch(0.86, (mean * 1.6).min(0.12), hue))
}

fn to_ab(p: [u8; 4]) -> (f32, f32) {
    let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    let (r, g, b) = (f(p[0]), f(p[1]), f(p[2]));
    let l = (0.412_221_5 * r + 0.536_332_5 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_04 * l + 0.782_771_77 * m - 0.808_675_77 * s)
}

/// Поворот оттенка: 1 это полный круг.
pub fn turn(c: [f32; 3], by: f32) -> [f32; 3] {
    let p = c.map(|v| v.clamp(0.0, 255.0) as u8);
    let ((a, b), l) = (to_ab([p[0], p[1], p[2], 255]), lightness(p));
    crate::backdrop::rgb(from_lch(l, a.hypot(b), b.atan2(a) + by * std::f32::consts::TAU))
}

/// Тот же цвет, но гуще: на большом фоне бледный акцент выглядит серым.
pub fn vivid(c: [f32; 3], more: f32) -> [f32; 3] {
    let p = c.map(|v| v.clamp(0.0, 255.0) as u8);
    let ((a, b), l) = (to_ab([p[0], p[1], p[2], 255]), lightness(p));
    let chroma = a.hypot(b);
    crate::backdrop::rgb(from_lch(l * 0.96, if chroma < 0.015 { chroma } else { (chroma * more).min(0.17) }, b.atan2(a)))
}

fn lightness(p: [u8; 3]) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    let (r, g, b) = (f(p[0]), f(p[1]), f(p[2]));
    0.210_454_26 * (0.412_221_5 * r + 0.536_332_5 * g + 0.051_445_99 * b).cbrt() + 0.793_617_8 * (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt() - 0.004_072_047 * (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt()
}

/// Свой цвет пользователя: фон остаётся тёмным, а акцент светлым, поэтому текст читается при любом выборе.
pub fn readable(p: [u8; 3], accent: bool) -> Color {
    let ((a, b), l) = (to_ab([p[0], p[1], p[2], 255]), lightness(p));
    if accent { from_lch(l.max(0.74), a.hypot(b).min(0.17), b.atan2(a)) } else { from_lch(l.clamp(0.08, 0.36), a.hypot(b).min(0.11), b.atan2(a)) }
}

fn from_lch(l0: f32, c: f32, h: f32) -> Color {
    let (a, b) = (c * h.cos(), c * h.sin());
    let l = (l0 + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (l0 - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (l0 - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let f = |v: f32| { let v = v.clamp(0.0, 1.0); ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8 };
    Color::from_rgb_u8(f(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s), f(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s), f(-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links() {
        assert_eq!(clean_link(" https://m.soundcloud.com/a/sets/b?si=1 ").as_deref(), Some("https://soundcloud.com/a/sets/b"));
        assert_eq!(clean_link("soundcloud.com/a/").as_deref(), Some("https://soundcloud.com/a"));
        for (l, k, n) in [("https://soundcloud.com/a", Kind::Profile, "A"), ("https://soundcloud.com/a/sets/my-mix", Kind::Playlist, "My mix"), ("https://soundcloud.com/a/song", Kind::Track, "Song"), ("https://soundcloud.com/a/tracks", Kind::Profile, "Tracks")] {
            assert_eq!((kind(l), name_from_link(l).as_str()), (k, n));
        }
        for bad in ["", "привет", "https://soundcloud.com/", "https://evil.com/soundcloud.com/a", "https://soundcloud.com.evil.com/a", "https://soundcloud.com/search?q=a", "https://soundcloud.com/you/sets", "https://soundcloud.com/a/likes"] { assert_eq!(clean_link(bad), None, "{bad}"); }
    }
    #[test]
    fn any_color_stays_readable() {
        let lum = |c: Color| { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c.red()) + 0.7152 * f(c.green()) + 0.0722 * f(c.blue()) };
        for r in (0..=255).step_by(17) { for g in (0..=255).step_by(17) { for b in (0..=255).step_by(17) {
            let p = [r as u8, g as u8, b as u8];
            let (t, a) = (lum(readable(p, false)), lum(readable(p, true)));
            assert!(1.05 / (t + 0.05) > 7.0, "белый текст на {p:?}: {:.1}", 1.05 / (t + 0.05));
            assert!((a + 0.05) / (t + 0.05) > 3.0, "кнопка {p:?}: {:.1}", (a + 0.05) / (t + 0.05));
        } } }
    }
    #[test]
    fn wave_survives_odd_data() {
        for s in [vec![], vec![5.0], vec![f64::NAN; 10], vec![140.0; 1800]] { assert_eq!(bars(&s, 140.0).width(), 2400); }
        assert!(bars(&[140.0; 1800], 140.0).as_slice()[2].a == 255 && bars(&[0.0; 1800], 140.0).as_slice()[2].a == 0);
    }
    #[test]
    fn colors() {
        let red = image::RgbaImage::from_pixel(50, 50, image::Rgba([220, 20, 20, 255]));
        let (t, a) = palette(&red);
        assert!(t.red() > t.green() && t.red() > t.blue() && t.red() < 110, "{t:?}");
        assert!(a.red() > 200, "{a:?}");
        let (g, _) = palette(&image::RgbaImage::from_pixel(50, 50, image::Rgba([128, 128, 128, 255])));
        assert!(g.red().abs_diff(g.blue()) < 4, "{g:?}");
    }
}
