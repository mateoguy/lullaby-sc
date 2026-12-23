//! Живой фон. Кадры готовит отдельный поток на видеокарте, интерфейс только показывает готовое.
//! Если устройство не успевает, сначала падает разрешение фона, потом его частота, а кнопки остаются плавными.
use crate::{App, formula::Formula, frame::{self, Shot, View}, log, stage::{self, Fall, Paint, Stage}, video::{self, Video}};
use windows::Win32::{Media::Audio::{Endpoints::IAudioMeterInformation, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender}, System::{Com::*, Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}}};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer, Weak, wgpu_30::wgpu::Texture};
use std::{path::{Path, PathBuf}, sync::{Condvar, Mutex, atomic::{AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Kind { Off, #[default] Glow, Haze, Silk, Ink, Waves, Deep, Embers, Stars, Rain, Snow, Dusk, City, Vinyl, Mine, Picture(PathBuf), Video(PathBuf) }

impl Kind {
    /// Готовые фоны в том порядке, в каком их видно в плеере.
    pub fn scenes() -> &'static [Kind] {
        use Kind::*;
        &[Glow, Haze, Silk, Ink, Waves, Deep, Embers, Stars, Rain, Snow, Dusk, City, Vinyl]
    }
    pub fn title(&self) -> &'static str {
        // НАДПИСИ
        match self { Kind::Off => "No background", Kind::Glow => "Aurora", Kind::Haze => "Haze", Kind::Silk => "Silk", Kind::Ink => "Ink", Kind::Waves => "Waves", Kind::Deep => "Deep water", Kind::Embers => "Sparks", Kind::Stars => "Stars", Kind::Rain => "Rain", Kind::Snow => "Snowfall", Kind::Dusk => "Sunset", Kind::City => "City lights", Kind::Vinyl => "Vinyl", Kind::Mine => "Your background", Kind::Picture(_) => "Your picture", Kind::Video(_) => "Your video" }
        // КОНЕЦ НАДПИСЕЙ
    }
    /// Имя для помощника и файла сборки.
    pub fn word(&self) -> String { match self { Kind::Off => "none".into(), k => format!("{k:?}").to_lowercase() } }
    pub fn from_word(w: &str) -> Option<Kind> { [Kind::Off, Kind::Mine].iter().chain(Kind::scenes()).find(|k| k.word() == w).cloned() }
    /// Где много мелкого движения, нужна полная частота.
    fn quick(&self) -> bool { matches!(self, Kind::Rain | Kind::Snow | Kind::Embers | Kind::Vinyl) }
}

type Mine = Option<(Formula, Option<Formula>)>;
/// Формула своего фона: яркость и сдвиг оттенка.
static MINE: Mutex<Mine> = Mutex::new(None);
pub fn set_mine(f: Mine) { *MINE.lock().unwrap() = f; change(|w| if w.kind == Kind::Mine { w.turn += 1; }); }

/// Насколько окно на виду: перед глазами, рядом, спрятано или не нужно совсем.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Sight { #[default] Front, Aside, Hidden, Asleep }

#[derive(Clone, Default)]
struct Wish { kind: Kind, tint: [f32; 3], accent: [f32; 3], sight: Sight, listen: bool, turn: u64, size: (u32, u32), snow: bool, fall: Fall, light: bool, playing: bool, track: u64, /// Кадр картинки или видео; `hand`: его сейчас двигает рука, догонять плавно не нужно.
    shot: Shot, hand: bool }

/// От чего зависит неподвижная картинка: пока это не изменилось, рисовать её заново незачем.
fn seen(w: &Wish) -> ((u32, u32), bool, bool, Shot) { (w.size, w.light, w.snow, w.shot) }

type Each = Box<dyn Fn(usize, Texture) + Send>;
static TILES: (Mutex<Option<(Vec<Kind>, Each)>>, Condvar) = (Mutex::new(None), Condvar::new());
static WISH: Mutex<Option<Wish>> = Mutex::new(None);
static WAKE: Condvar = Condvar::new();
/// Сколько микросекунд кадр ждал поток интерфейса. Ноль значит, что прошлый кадр ещё не показан.
static LAG: AtomicU64 = AtomicU64::new(1);
pub static FRAMES: AtomicU64 = AtomicU64::new(0);

fn change(f: impl FnOnce(&mut Wish)) {
    f(WISH.lock().unwrap().get_or_insert_default());
    WAKE.notify_all();
}
pub fn set(kind: Kind) { change(|w| if w.kind != kind { w.kind = kind; w.turn += 1; }); }
pub fn rest(sight: Sight) { let mut w = WISH.lock().unwrap(); let w = w.get_or_insert_default(); if w.sight != sight { w.sight = sight; WAKE.notify_all(); } }
pub fn size(w: u32, h: u32) { if w > 0 && h > 0 { change(|x| x.size = (w, h)); } }
/// Двигаться под музыку.
pub fn listen(on: bool) { change(|w| w.listen = on); }
/// Снег поверх любого фона. Пока играет музыка, внизу растёт сугроб, на новом треке он осыпается.
pub fn snow(on: bool, light: bool) { change(|w| (w.snow, w.light) = (on, light)); }
pub fn fall(f: Fall) { change(|w| w.fall = f); }
pub fn aim(shot: Shot, hand: bool) { change(|w| (w.shot, w.hand) = (shot, hand)); }
/// Размер картинки или видео, которое сейчас на фоне.
static PICTURE: Mutex<Option<(f32, f32)>> = Mutex::new(None);
pub fn picture() -> Option<(f32, f32)> { *PICTURE.lock().unwrap() }
pub fn playing(on: bool) { change(|w| w.playing = on); }
pub fn new_track() { change(|w| w.track += 1); }
pub fn rgb(c: slint::Color) -> [f32; 3] { [c.red() as f32, c.green() as f32, c.blue() as f32] }
pub fn colors(tint: slint::Color, accent: slint::Color) { change(|w| { w.tint = rgb(tint); w.accent = rgb(accent); }); }
#[cfg(feature = "lab")]
pub fn falls() -> Fall { WISH.lock().unwrap().as_ref().map(|w| w.fall).unwrap_or_default() }
/// Какой кадр фону велено показывать. Для чужого файла пусто.
#[cfg(feature = "lab")]
pub fn aimed(p: &Path) -> Shot { WISH.lock().unwrap().as_ref().filter(|w| matches!(&w.kind, Kind::Picture(f) | Kind::Video(f) if f == p)).map(|w| w.shot).unwrap_or_default() }
#[cfg(feature = "lab")]
pub fn tone() -> ([f32; 3], [f32; 3]) { WISH.lock().unwrap().as_ref().map(|w| (w.tint, w.accent)).unwrap_or_default() }
pub fn from_file(p: PathBuf) -> Kind {
    let picture = p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "webp", "gif"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    if picture { Kind::Picture(p) } else { Kind::Video(p) }
}
/// Плитки готовых фонов приходят по одной. Их рисует отдельный поток, чтобы сам фон в это время не замирал.
pub fn tiles(kinds: Vec<Kind>, each: impl Fn(usize, Texture) + Send + 'static) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    *TILES.0.lock().unwrap() = Some((kinds, Box::new(each)));
    TILES.1.notify_all();
    ONCE.call_once(|| { std::thread::spawn(draw_tiles); });
}

fn draw_tiles() {
    let Some((d, q)) = stage::gpu() else { return };
    let mut s = Stage::new(d, q);
    loop {
        let (kinds, each) = { let mut t = TILES.0.lock().unwrap(); loop { if let Some(x) = t.take() { break x } t = TILES.1.wait(t).unwrap(); } };
        let (w, mine) = (WISH.lock().unwrap().clone().unwrap_or_default(), MINE.lock().unwrap().clone());
        let p = Paint { time: 31.0, beat: 0.2, snow: 0.0, fall: Fall::default(), ..paint(&w, w.tint, w.accent) };
        for (i, k) in kinds.iter().enumerate() {
            // Сменились цвета или закрыли настройки: эти плитки уже не нужны.
            if TILES.0.lock().unwrap().is_some() { break }
            if let Some(t) = s.tile(k, mine.as_ref(), 384, 216, &p) { each(i, t); }
        }
    }
}

/// Второй цвет фона: сосед основного по цветовому кругу.
fn paint(w: &Wish, tint: [f32; 3], accent: [f32; 3]) -> Paint { let accent = crate::media::vivid(accent, 1.7); Paint { tint, accent, other: crate::media::turn(accent, 0.13), light: w.light, snow: w.snow as u8 as f32, fall: w.fall, ..Default::default() } }

pub fn start(ui: Weak<App>) { std::thread::spawn(move || work(ui)); }

/// Что сейчас служит фоном, кроме сцен.
enum Reel { None, Still, Film(Video), Flip(Flip) }

fn work(ui: Weak<App>) {
    let mut stage = stage::gpu().map(|(d, q)| Stage::new(d, q));
    let (mut turn, mut reel, mut tint, mut accent) = (0, Reel::None, [43.0, 42.0, 51.0], [216.0, 212.0, 232.0]);
    let (mut offset, mut base, mut clock) = (0.0f64, Instant::now(), Instant::now());
    let (mut time, mut drift, mut track) = (0.0f32, 0.0f32, 0);
    // Кадр, который сейчас на экране: к новому он подъезжает плавно.
    let (mut at, mut fitted, mut gliding) = (None::<[f32; 4]>, (0, 0), false);
    let (mut ear, mut mine, mut drawn, mut battery) = (Ear::default(), None, None, (false, None::<Instant>));
    loop {
        let wish = {
            let mut w = WISH.lock().unwrap();
            let mut slept = None;
            loop {
                if let Some(x) = w.as_ref() {
                    let moving = x.snow || gliding || !matches!(x.kind, Kind::Off | Kind::Picture(_)) || matches!(reel, Reel::Flip(_));
                    // Закрытое окно тоже получает один верный кадр: иначе, показавшись, оно на миг вытащило бы старый, нарисованный под другой размер.
                    let stale = x.turn != turn || drawn != Some(seen(x));
                    if x.size.0 > 0 && (stale || moving && x.sight != Sight::Asleep) { break }
                    slept.get_or_insert_with(Instant::now);
                }
                w = WAKE.wait(w).unwrap();
            }
            // Пока фон спал, видео не играло: иначе после долгого сна пришлось бы догонять все пропущенные кадры.
            if let Some(s) = slept { base += s.elapsed(); }
            w.clone().unwrap()
        };
        if wish.turn != turn {
            // Старый кадр больше никуда не едет: иначе без фона поток крутился бы вхолостую и завалил окно сообщениями.
            (turn, reel, drawn, at, gliding) = (wish.turn, Reel::None, None, None, false);
            *PICTURE.lock().unwrap() = None;
            mine = MINE.lock().unwrap().clone();
            if let Some(s) = &mut stage { s.unplug(); }
            let opened = match &wish.kind {
                Kind::Picture(p) => open_picture(p, stage.as_mut(), &ui).map(|r| reel = r),
                Kind::Video(p) => Video::open(p, wish.size, stage.is_some()).map(|v| { *PICTURE.lock().unwrap() = Some(v.size()); reel = Reel::Film(v); base = Instant::now(); offset = 0.0; }).map_err(|e| e.to_string()),
                k => if stage.as_mut().is_none_or(|s| s.load(k, mine.as_ref())) { Ok(()) } else { Err("the scene did not compile".into()) },
            };
            if opened.is_ok() && picture().is_some() { crate::on_ui(|s| s.show_frame()); }
            if let Err(e) = opened {
                log(format!("фон: {e}"));
                fail(matches!(wish.kind, Kind::Mine));
                change(|w| if w.turn == turn { w.kind = Kind::Glow; w.turn += 1; });
                continue;
            }
        }
        if wish.kind == Kind::Off && !wish.snow { drawn = Some(seen(&wish)); show(&ui, None); continue }
        // Цвет перетекает, а не переключается.
        for i in 0..3 { tint[i] += (wish.tint[i] - tint[i]) * 0.07; accent[i] += (wish.accent[i] - accent[i]) * 0.07; }
        if battery.1.is_none_or(|a| a.elapsed().as_secs() > 5) { battery = (on_battery(), Some(Instant::now())); }
        let lag = LAG.load(Relaxed);
        let slow = stage.as_ref().is_none_or(|s| s.cost > 9.0) || battery.0;
        let step = Duration::from_micros(match wish.sight {
            Sight::Hidden | Sight::Asleep => 50_000,
            _ if lag > 40_000 => 100_000,
            _ if lag > 22_000 => 50_000,
            Sight::Front if !slow && (wish.kind.quick() || wish.snow || gliding || wish.hand) => 16_600,
            _ => 33_300,
        });
        let past = clock.elapsed();
        if past < step && !matches!(reel, Reel::Film(_)) { std::thread::sleep(step - past); }
        let past = clock.elapsed().as_secs_f32().min(0.12);
        clock = Instant::now();
        let beat = if wish.listen && !matches!(reel, Reel::Film(_)) { ear.beat() } else { 0.0 };
        time += past * (1.0 + 1.6 * beat);
        if wish.track != track { drift -= past * (0.35 + drift) * 1.4; if drift <= 0.04 { track = wish.track; } } else if wish.playing { drift = (drift + past / 200.0).min(1.0); }
        let view = match picture() {
            Some(pic) => {
                let to = frame::target((wish.size.0 as f32, wish.size.1 as f32), pic, &wish.shot);
                let mut now = at.filter(|_| !wish.hand && fitted == wish.size && wish.sight != Sight::Asleep).unwrap_or(to.at);
                gliding = (0..4).any(|i| (now[i] - to.at[i]).abs() > 0.0006);
                if gliding { for i in 0..4 { now[i] += (to.at[i] - now[i]) * 0.22; } } else { now = to.at; }
                (at, fitted) = (Some(now), wish.size);
                View { at: now, ..to }
            }
            None => { gliding = false; View::default() }
        };
        let mut p = Paint { time, beat, drift: drift.max(0.0), view, ..paint(&wish, tint, accent) };
        let mut fresh = true;
        match &mut reel {
            Reel::Film(v) => {
                let _ = v.fit(((wish.size.0 as f32 / view.at[2]) as u32, (wish.size.1 as f32 / view.at[3]) as u32));
                // Кадры, на которые нет времени, раскодируем, но не копируем.
                let due = base.elapsed().as_secs_f64();
                let r = loop {
                    let mut plain = None;
                    let planar = v.planar;
                    let mut take = |f: &stage::Film| match &mut stage { Some(s) if planar => { s.film(f); } _ => plain = video::rgb(f) };
                    match v.next(if LAG.load(Relaxed) != 0 { Some(&mut take) } else { None }) {
                        Ok((t, looped)) => {
                            if looped { base = Instant::now(); offset = t; break Ok((t, plain)) }
                            if t - offset >= due - 0.012 { break Ok((t, plain)) }
                        }
                        Err(e) => break Err(e),
                    }
                };
                match r {
                    Ok((t, plain)) => {
                        let ahead = (t - offset) - base.elapsed().as_secs_f64();
                        if ahead > 0.5 || ahead < -1.0 { base = Instant::now(); offset = t; } else if ahead > 0.0 { std::thread::sleep(Duration::from_secs_f64(ahead)); }
                        match (plain, &mut stage) { (Some(b), Some(s)) => s.picture(b.width(), b.height(), b.as_bytes(), true), (Some(b), None) => show(&ui, Some(Pic::Plain(b, view))), _ => {} }
                    }
                    Err(e) => { log(format!("видео остановилось: {e}")); fail(false); change(|w| if w.turn == turn { w.kind = Kind::Glow; w.turn += 1; }); continue }
                }
            }
            Reel::Flip(f) => match f.due() {
                Ok(Some((w, h, px))) => match &mut stage { Some(s) => s.picture(w, h, &px, false), None => show(&ui, Some(Pic::Plain(SharedPixelBuffer::clone_from_slice(&px, w, h), view))) },
                Ok(None) => fresh = wish.snow || gliding || drawn != Some(seen(&wish)),
                Err(e) => { log(format!("анимация: {e}")); fail(false); change(|w| if w.turn == turn { w.kind = Kind::Glow; w.turn += 1; }); continue }
            },
            _ => {}
        }
        let Some(s) = &mut stage else {
            // Без видеокарты живых сцен нет: спокойный переход цвета, который ничего не стоит.
            if matches!(reel, Reel::None) { show(&ui, Some(Pic::Plain(plain(tint, accent), View::default()))); std::thread::sleep(Duration::from_millis(400)); }
            else if gliding || drawn != Some(seen(&wish)) { let _ = ui.upgrade_in_event_loop(move |ui| aim_plain(&ui, view)); }
            drawn = Some(seen(&wish));
            continue;
        };
        if LAG.load(Relaxed) == 0 || !fresh { continue }
        if matches!(wish.kind, Kind::Picture(_) | Kind::Video(_)) { p.beat = 0.0; }
        if let Some(t) = s.draw(&wish.kind, mine.as_ref(), wish.size, &p) { show(&ui, Some(Pic::Gpu(t))); }
        drawn = Some(seen(&wish));
    }
}

fn on_battery() -> bool { let mut s = SYSTEM_POWER_STATUS::default(); unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus == 0 } }

fn open_picture(p: &Path, stage: Option<&mut Stage>, ui: &Weak<App>) -> Result<Reel, String> {
    if let Some(mut f) = Flip::open(p) {
        // Одна картинка в файле: это просто фото, крутить нечего.
        let first = f.next();
        if let (Some(a), true) = (first, f.next().is_some()) { *PICTURE.lock().unwrap() = Some((a.buffer().width() as f32, a.buffer().height() as f32)); return Ok(Reel::Flip(Flip::open(p).ok_or("файл пропал")?)) }
    }
    let img = crate::media::picture(p, if stage.is_some() { 3840 } else { 1600 }).ok_or("картинка не открылась")?;
    *PICTURE.lock().unwrap() = Some((img.width() as f32, img.height() as f32));
    match stage { Some(s) => s.picture(img.width(), img.height(), img.as_bytes(), true), None => show(ui, Some(Pic::Plain(img, View::default()))) }
    Ok(Reel::Still)
}

/// GIF и WebP с движением. Кадры раскодируются по одному, поэтому память не растёт даже у длинных.
struct Flip { path: PathBuf, frames: image::Frames<'static>, at: Instant, hold: Duration }

impl Flip {
    fn open(p: &Path) -> Option<Self> {
        use image::AnimationDecoder;
        let file = || Some(std::io::BufReader::new(std::fs::File::open(p).ok()?));
        let mut head = [0u8; 12];
        std::io::Read::read_exact(&mut file()?, &mut head).ok()?;
        let frames = if head.starts_with(b"GIF8") { image::codecs::gif::GifDecoder::new(file()?).ok()?.into_frames() }
            else if &head[8..] == b"WEBP" { let d = image::codecs::webp::WebPDecoder::new(file()?).ok()?; if !d.has_animation() { return None } d.into_frames() } else { return None };
        Some(Self { path: p.into(), frames, at: Instant::now(), hold: Duration::ZERO })
    }
    fn next(&mut self) -> Option<image::Frame> { self.frames.next().and_then(Result::ok) }
    /// Следующий кадр, если ему пора. В конце начинаем сначала.
    fn due(&mut self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
        if self.at.elapsed() < self.hold { return Ok(None) }
        let f = match self.next() { Some(f) => f, None => { self.frames = Self::open(&self.path).ok_or("файл пропал")?.frames; self.next().ok_or("в файле нет кадров")? } };
        let (n, d) = f.delay().numer_denom_ms();
        // Нулевая пауза в старых GIF означает «как обычно», то есть десятую долю секунды.
        let ms = if d > 0 { n / d } else { 0 };
        self.hold = Duration::from_millis(if ms < 15 { 100 } else { ms as u64 });
        self.at = Instant::now();
        let b = f.into_buffer();
        Ok(Some((b.width(), b.height(), b.into_raw())))
    }
}

enum Pic { Gpu(Texture), Plain(SharedPixelBuffer<Rgba8Pixel>, View) }

/// Без видеокарты кадр выставляет само окно: сдвигает и растягивает картинку.
fn aim_plain(ui: &App, v: View) { let [x, y, w, h] = v.at; ui.set_view_x(x); ui.set_view_y(y); ui.set_view_w(w); ui.set_view_h(h); }

/// Крошечная копия картинки: растянутая на всё окно, она мягко заполняет место по бокам. С видеокартой это делает шейдер.
fn tiny(b: &SharedPixelBuffer<Rgba8Pixel>, edge: [f32; 4]) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = (b.width() as f32, b.height() as f32);
    let (pw, ph) = ((edge[2] - edge[0]) * w, (edge[3] - edge[1]) * h);
    let (tw, th) = if pw > ph { (32, (32.0 * ph / pw).round().max(2.0) as u32) } else { ((32.0 * pw / ph).round().max(2.0) as u32, 32) };
    let (from, mut out) = (b.as_slice(), SharedPixelBuffer::<Rgba8Pixel>::new(tw, th));
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y, mut sum) = (i as u32 % tw, i as u32 / tw, [0u32; 3]);
        for k in 0..64u32 {
            let at = |v: u32, k: u32, n: u32, lo: f32, size: f32, all: u32| ((lo * all as f32 + (v as f32 + (k as f32 + 0.5) / 8.0) / n as f32 * size) as u32).min(all - 1);
            let c = from[(at(y, k / 8, th, edge[1], ph, b.height()) * b.width() + at(x, k % 8, tw, edge[0], pw, b.width())) as usize];
            for (s, v) in sum.iter_mut().zip([c.r, c.g, c.b]) { *s += v as u32; }
        }
        let [r, g, b] = sum.map(|v| (v as f32 / 64.0 * 0.78) as u8);
        *p = Rgba8Pixel { r, g, b, a: 255 };
    }
    out
}

fn show(ui: &Weak<App>, pic: Option<Pic>) {
    let soft = match &pic { Some(Pic::Plain(b, v)) if b.width() > 96 => Some(tiny(b, v.edge)), _ => None };
    let sent = Instant::now();
    LAG.store(0, Relaxed);
    let _ = ui.upgrade_in_event_loop(move |ui| {
        ui.set_has_backdrop(pic.is_some());
        aim_plain(&ui, match &pic { Some(Pic::Plain(_, v)) => *v, _ => View::default() });
        ui.set_view_soft(soft.map(Image::from_rgba8).unwrap_or_default());
        ui.set_backdrop(match pic { Some(Pic::Gpu(t)) => Image::try_from(t).unwrap_or_default(), Some(Pic::Plain(b, _)) => Image::from_rgba8(b), None => Image::default() });
        FRAMES.fetch_add(1, Relaxed);
        LAG.store((sent.elapsed().as_micros() as u64).max(1), Relaxed);
    });
}

fn fail(formula: bool) { crate::on_ui(move |s| s.backdrop_failed(formula)); }

/// Спокойный переход двух цветов обложки: фон и плитки там, где видеокарты нет.
pub fn plain(tint: [f32; 3], accent: [f32; 3]) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(96, 54);
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % 96) as f32 / 96.0, (i / 96) as f32 / 54.0);
        let k = 0.34 * (1.0 - ((x - 0.7).hypot(y - 0.2) * 1.1).min(1.0)).powi(2);
        let c: [u8; 3] = std::array::from_fn(|n| { let base = tint[n] * (0.55 + 0.45 * y); (base + (accent[n] - base) * k).clamp(0.0, 255.0) as u8 });
        *p = Rgba8Pixel { r: c[0], g: c[1], b: c[2], a: 255 };
    }
    out
}

/// Слушает общую громкость того, что звучит в колонках. Ничего не записывает: Windows отдаёт одно число, уровень прямо сейчас.
#[derive(Default)]
struct Ear { meter: Option<IAudioMeterInformation>, asked: Option<Instant>, top: f32, level: f32 }

impl Ear {
    fn beat(&mut self) -> f32 {
        // Наушники могли переключить, поэтому время от времени спрашиваем устройство заново.
        if self.asked.is_none_or(|a| a.elapsed().as_secs() > 5) { self.asked = Some(Instant::now()); self.meter = unsafe { meter().ok() }; }
        let peak = self.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0);
        // Подстраиваемся под громкость: на тихой музыке фон дышит так же, как на громкой.
        self.top = (self.top * 0.996).max(peak).max(0.0015);
        let now = (peak / self.top).powi(2) * if peak > 0.0004 { 1.0 } else { 0.0 };
        self.level += (now - self.level) * if now > self.level { 0.45 } else { 0.12 };
        self.level
    }
}

unsafe fn meter() -> windows::core::Result<IAudioMeterInformation> { unsafe {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_names_survive_a_round_trip() {
        for k in Kind::scenes().iter().chain(&[Kind::Off, Kind::Mine]) { assert_eq!(Kind::from_word(&k.word()).as_ref(), Some(k)); }
        assert!(Kind::from_word("picture").is_none() && Kind::from_word("").is_none());
        // Старые настройки со старыми именами фонов обязаны читаться.
        for w in ["Off", "Glow", "Haze", "Embers", "Waves", "Mine"] { assert!(serde_json::from_str::<Kind>(&format!("\"{w}\"")).is_ok()); }
    }
    #[test]
    fn plain_background_is_dark_enough() { let p = plain([46.0, 38.0, 60.0], [230.0, 200.0, 255.0]); assert!(p.as_slice().iter().all(|p| p.g < 120 && p.a == 255)); }
}
