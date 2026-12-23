//! Всё личное: сборка под себя, действия, свои фоны, Wallpaper Engine, окошко помощника и продолжение с того же места.
use crate::{frame, api::RawTrack, backdrop::{self, Kind}, helper::{self, Link, Say, Way}, custom::{self, Act, Custom}, formula::Formula, *};
use slint::Color;
use std::{path::Path, time::Instant};

const IMAGES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif"];
const VIDEOS: &[&str] = &["mp4", "m4v", "mov", "wmv", "mkv", "webm", "avi"];
const LAST: &str = "last.json";
/// Сколько обоев показывать, пока не попросили все.
const FEW: usize = 6;

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Last { name: String, tracks: Vec<RawTrack>, at: usize, pos: f64 }

#[derive(Default)]
pub struct Talk { pub chat: Option<helper::Chat>, pub link: Option<Link>, /// Кого подключаем прямо сейчас.
    pick: Option<&'static helper::Brain>, models: Vec<String>, turn: u32, pub heard: Option<Instant>, pub lines: Rc<VecModel<Line>>, timer: slint::Timer }

impl State {
    // ---------- цвета и сборка ----------

    pub fn paint(&mut self, tint: Color, accent: Color) { self.mood = (tint, accent); self.repaint(); }

    fn repaint(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let t = &self.custom.theme;
        let own = |s: &str, accent, d| if t.follow_cover { d } else { custom::color(s).map_or(d, |p| media::readable(p, accent)) };
        ui.set_now_tint(own(&t.tint, false, self.mood.0));
        ui.set_now_accent(own(&t.accent, true, self.mood.1));
        ui.set_own_colors(!t.follow_cover && !(t.tint.is_empty() && t.accent.is_empty()));
        if ui.get_panel() { self.tiles(&ui); }
    }

    /// Применяет уже проверенную сборку.
    pub fn apply_custom(&mut self, c: Custom) {
        let Some(ui) = self.ui.upgrade() else { return };
        let scene = c.scene.as_ref().and_then(|s| Some((Formula::parse(&s.light).ok()?, Formula::parse(&s.hue).ok())));
        let gone = scene.is_none() && self.prefs.backdrop == Kind::Mine;
        backdrop::set_mine(scene);
        let look = ui.global::<Look>();
        look.set_round(c.theme.corners);
        look.set_cards(c.theme.cards);
        look.set_speed(c.theme.speed);
        ui.set_own(ModelRc::new(VecModel::from(c.buttons.iter().map(|b| Own { name: b.name.trim().into(), icon: custom::icon(&b.icon).unwrap_or_default().into() }).collect::<Vec<_>>())));
        self.shape.adopt([c.layout.clone(), c.narrow.clone()], c.buttons.iter().map(|b| b.name.trim().to_string()).collect());
        let shelves = (&c.hide, &c.first) != (&self.custom.hide, &self.custom.first);
        self.custom = c;
        self.repaint();
        if shelves { self.show_home(); }
        if gone { self.set_backdrop(Kind::Glow); }
        if ui.get_panel() { self.panel_opened(); }
    }

    /// Раскладку поменяли руками.
    pub fn layout_changed(&mut self) {
        [self.custom.layout, self.custom.narrow] = self.shape.spots().clone();
        self.unsaved = true;
        self.remember();
    }

    /// Всё, что пишется на диск, пишется здесь.
    pub fn save_all(&mut self) {
        if std::mem::take(&mut self.unsaved) { match custom::write(&self.custom) { Ok(()) => { if self.wrote.len() > 5 { self.wrote.remove(0); } self.wrote.push(self.custom.clone()) } Err(e) => self.say(&e) } }
        self.keep_window();
        prefs::write("settings.json", &self.prefs);
        self.save_last();
        let Some(ui) = self.ui.upgrade() else { return };
        let g = shape::Shape::grid(&ui);
        let now = self.playing.and_then(|(id, i)| self.track(id, i));
        prefs::write("now.json", &serde_json::json!({
            "playing": now.map(|t| format!("{} ({})", t.title, t.artist)), "sounding": ui.get_playing(), "volume": (self.prefs.volume * 100.0).round(),
            "background": match &self.prefs.backdrop { Kind::Picture(_) => "own picture".into(), Kind::Video(_) => "video".into(), k => k.word() }, "dimming": (self.prefs.shade * 100.0).round(),
            "light mode": self.prefs.light, "winter look": ui.get_festive(), "snowfall": (self.prefs.snowfall * 100.0).round(), "snowdensity": (self.prefs.snow_density * 100.0).round(), "window is narrow": g.narrow, "cells across": g.cols, "cells down": g.rows, "home shelves": self.home.iter().map(|b| api::shown(&b.0)).collect::<Vec<_>>(),
        }));
    }

    pub fn show_home(&mut self) {
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        let c = &self.custom;
        let mut list: Vec<_> = self.home.iter().filter(|b| !c.hide.iter().any(|h| same(h, &b.0) || same(h, &api::shown(&b.0)))).cloned().collect();
        list.sort_by_key(|b| c.first.iter().position(|f| same(f, &b.0) || same(f, &api::shown(&b.0))).unwrap_or(usize::MAX));
        self.set_page(0, list);
        self.mark();
    }

    // ---------- действия ----------

    pub fn run(&mut self, list: &[String]) {
        if self.gate > 0 { return }
        for (i, a) in list.iter().enumerate() {
            match custom::act(a) {
                Err(e) => return self.say(&e),
                Ok(Act::Wait(s)) => {
                    let rest = list[i + 1..].to_vec();
                    slint::Timer::single_shot(Duration::from_secs_f32(s), move || soon(move |s| s.run(&rest)));
                    return;
                }
                Ok(a) => self.act(a),
            }
        }
    }

    fn act(&mut self, a: Act) {
        let Some(ui) = self.ui.upgrade() else { return };
        let flag = |want: Option<bool>, now: bool| want.unwrap_or(!now);
        match a {
            Act::Toggle => self.toggle(),
            Act::Play => if !ui.get_playing() { self.toggle() },
            Act::Pause => if ui.get_playing() { self.toggle() },
            Act::Next => self.step(true),
            Act::Prev => self.step(false),
            Act::Collect => self.collect(),
            Act::Add => self.quick_add(),
            Act::Snow(w) => { let on = flag(w, ui.get_festive()); self.set_snow(on); }
            Act::Top(w) => { self.prefs.on_top = flag(w, self.prefs.on_top); self.apply_look(); self.remember(); }
            Act::Refresh => self.refresh(),
            Act::Arrange => self.shape.arrange(!ui.get_arranging()),
            Act::Panel => ui.set_panel(!ui.get_panel()),
            // Сразу и в настройки: иначе следующее действие той же кнопки вернуло бы прежнюю громкость.
            Act::Volume(v) => { self.prefs.volume = v; ui.set_volume(v); }
            Act::VolumeBy(v) => { self.prefs.volume = (ui.get_volume() + v).clamp(0.0, 1.0); ui.set_volume(self.prefs.volume); }
            Act::Shade(v) => { self.prefs.shade = v; ui.set_shade(v); self.remember(); }
            Act::Frame(f) => if !self.frame_say(f) { self.say(t("Put a picture or a video in the background first")) },
            Act::Snowfall(v) => self.set_fall(v, self.prefs.snow_density),
            Act::SnowDensity(v) => self.set_fall(self.prefs.snowfall, v),
            Act::Sleep(m) => self.sleep_for(m),
            Act::Shuffle(w) => if flag(w, self.prefs.shuffle) != self.prefs.shuffle { self.flip_shuffle() },
            Act::Repeat(n) => self.set_repeat(n),
            Act::Radio(w) => { self.prefs.radio = flag(w, self.prefs.radio); self.apply_look(); self.look_ahead(); self.ready_next(); self.remember(); }
            Act::Light(w) => { self.prefs.light = flag(w, self.prefs.light); self.apply_look(); self.remember(); }
            Act::Pulse(w) => { self.prefs.pulse = flag(w, self.prefs.pulse); self.apply_look(); self.remember(); }
            Act::Sheet(w) => { let on = flag(w, ui.get_sheet_open()); ui.invoke_show_sheet(on); }
            Act::Full(w) => { let on = flag(w, ui.get_wide()); ui.invoke_go_wide(on); }
            Act::Scene(n) => {
                if n == "mine" && self.custom.scene.is_none() { return self.say(t("There is no background of your own yet. Ask the assistant to make one")) }
                self.set_backdrop(Kind::from_word(&n).unwrap_or_default());
            }
            Act::Open(i) => ui.invoke_to_tab(i),
            Act::Search(q) => ui.invoke_look_for(q.into()),
            Act::Start(link) => { let id = self.insert(Found { link, ..Default::default() }); self.start(id); }
            Act::Say(t) => self.say(&t),
            Act::Wait(_) => {}
        }
    }

    /// Своя клавиша. Возвращает false, если такой нет и решать должен сам плеер.
    pub fn key(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool) -> bool {
        let Some(run) = custom::key_name(text, ctrl, alt, shift).and_then(|k| self.custom.keys.get(&k).cloned()) else { return false };
        slint::Timer::single_shot(Duration::ZERO, move || soon(move |s| s.run(&[run])));
        true
    }

    // ---------- продолжение с того же места ----------

    fn save_last(&self) {
        let Some((id, i)) = self.playing else { return };
        let Some(t) = self.all[id].found.tracks.as_ref().filter(|t| i < t.len()) else { return };
        let from = i.saturating_sub(50);
        prefs::write(LAST, &Last { name: self.all[id].row.title.to_string(), tracks: t[from..(from + 300).min(t.len())].to_vec(), at: i - from, pos: self.resume.unwrap_or(self.position) });
    }

    /// Прошлый трек стоит на паузе там, где его оставили.
    pub fn load_last(&mut self) {
        let Some(l) = prefs::read::<Last>(LAST) else { return };
        let Some(t) = l.tracks.get(l.at).filter(|t| !t.blocked && media::clean_link(&t.link).is_some()).cloned() else { return };
        let Some(ui) = self.ui.upgrade() else { return };
        let id = self.insert(Found { link: "last:".into(), name: l.name, cover: l.tracks[0].art.clone(), tracks: Some(l.tracks), ..Default::default() });
        self.deal(id, l.at, true);
        self.show_track(id, l.at, &t);
        let pos = if l.pos.is_finite() && l.pos > 0.0 && l.pos < t.dur - 10_000.0 { l.pos } else { 0.0 };
        self.resume = Some(pos);
        self.position = pos;
        if t.dur > 0.0 { ui.set_progress((pos / t.dur) as f32); }
        ui.set_time_now(clock(pos));
        self.show_sides();
    }

    // ---------- свои картинки и видео ----------

    /// Плитки с фонами рисует видеокарта в текущих цветах. Пока их нет, стоит спокойный переход.
    fn tiles(&self, ui: &App) {
        let plain = Image::from_rgba8(backdrop::plain(backdrop::rgb(ui.get_now_tint()), backdrop::rgb(ui.get_now_accent())));
        let old = ui.get_walls();
        let mut kinds = Kind::scenes().to_vec();
        if self.custom.scene.is_some() { kinds.push(Kind::Mine); }
        let mut tiles = vec![Wall { title: t(Kind::Off.title()).into(), icon: "M5 5l14 14 M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0z".into(), ..Default::default() }];
        for (i, k) in kinds.iter().enumerate() {
            let name = self.custom.scene.as_ref().map(|s| s.name.trim()).filter(|n| *k == Kind::Mine && !n.is_empty()).unwrap_or(t(k.title()));
            let was = old.row_data(i + 1).filter(|w| w.has_art).map(|w| w.art);
            tiles.push(Wall { title: name.into(), art: was.unwrap_or_else(|| plain.clone()), has_art: true, ..Default::default() });
        }
        ui.set_walls(ModelRc::new(VecModel::from(tiles)));
        backdrop::tiles(kinds, |i, t| on_ui(move |s| if let Some(ui) = s.ui.upgrade() {
            let m = ui.get_walls();
            if let (Ok(t), Some(mut w)) = (Image::try_from(t), m.row_data(i + 1)) { w.art = t; m.set_row_data(i + 1, w); }
        }));
    }

    pub fn panel_opened(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.tiles(&ui);
        self.show_media();
        if self.walls.is_empty() && !self.prefs.engine.is_empty() {
            let roots = self.prefs.engine.clone();
            media::paint(Box::new(move || { let f = walls::collect(roots); on_ui(move |s| s.got_walls(f, Asked::Remembered)); }));
        }
    }

    fn show_media(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let add = Wall { title: t("Add").into(), icon: "M12 5v14 M5 12h14".into(), ..Default::default() };
        let names = self.prefs.media.iter().map(|p| Wall { title: p.file_stem().unwrap_or_default().to_string_lossy().as_ref().into(), icon: "M7 4v16l13-8z".into(), ..Default::default() });
        ui.set_own_walls(ModelRc::new(VecModel::from(std::iter::once(add).chain(names).collect::<Vec<_>>())));
        for (i, p) in self.prefs.media.iter().enumerate() {
            let path = p.clone();
            let show = move |img: Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>| on_ui(move |s| {
                // Пока картинка читалась, список мог измениться.
                let Some(ui) = s.ui.upgrade().filter(|_| s.prefs.media.get(i) == Some(&path)) else { return };
                let m = ui.get_own_walls();
                if let (Some(img), Some(mut w)) = (img, m.row_data(i + 1)) { w.art = Image::from_rgba8(img); w.has_art = true; m.set_row_data(i + 1, w); }
            });
            if is_image(p) { media::file(p.clone(), 220, show); } else { let p = p.clone(); media::paint(Box::new(move || show(video::still(&p, 220)))); }
        }
    }

    /// Окно выбора живёт в своём потоке, чтобы плеер не замирал.
    pub fn add_media(&mut self) {
        if lab::on() || std::mem::replace(&mut self.asking, true) { return }
        std::thread::spawn(|| {
            let both: Vec<&str> = VIDEOS.iter().chain(IMAGES).copied().collect();
            let pick = rfd::FileDialog::new().set_title(t("Choose videos or pictures for the background")).add_filter(t("Videos and pictures"), &both).pick_files().unwrap_or_default();
            on_ui(|s| s.asking = false);
            check_media(pick);
        });
    }

    pub fn got_media(&mut self, good: Vec<PathBuf>, bad: Vec<String>) {
        for p in &good { if !self.prefs.media.contains(p) { self.prefs.media.insert(0, p.clone()); } }
        self.prefs.media.truncate(200);
        let fresh = !good.is_empty();
        if let Some(p) = good.into_iter().next() { self.set_backdrop(backdrop::from_file(p)); }
        self.show_media();
        self.apply_look();
        self.remember();
        // Новый файл сразу можно подвинуть и приблизить.
        if fresh { self.frame_start(); }
        match bad.as_slice() { [] => {} [one] => self.say(&tf("Could not open {}. Windows does not know this format, try mp4", &[one])), many => self.say(&tf("Files that did not open: {}. Try mp4", &[&many.len()])) }
    }

    pub fn drop_media(&mut self, i: usize) {
        if i >= self.prefs.media.len() { return }
        let p = self.prefs.media.remove(i);
        self.frame_end(false);
        self.forget_frame(&p);
        if matches!(&self.prefs.backdrop, Kind::Picture(f) | Kind::Video(f) if *f == p) { self.set_backdrop(Kind::Glow); }
        self.show_media();
        self.apply_look();
        self.remember();
        self.say(t("Removed from the list. The file itself stays where it was"));
    }

    /// Файл перестал открываться уже во время показа.
    pub fn backdrop_failed(&mut self, formula: bool) {
        self.set_backdrop(Kind::Glow);
        self.say(t(if formula { "The video card cannot draw this formula. Aurora is on instead" } else { "This background cannot be opened: the file is missing or the format is not supported. Aurora is on instead" }));
    }

    // ---------- Wallpaper Engine ----------

    /// Адрес папки вписали руками или вставили из проводника.
    pub fn connect_walls(&mut self, text: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_engine_busy() { return }
        if text.trim().is_empty() { return if self.first_guide(&ui) {} else { ui.set_engine_note(t("Paste the address of the folder into the field above, or click Choose folder").into()) } }
        let Some(d) = walls::address(text) else { return ui.set_engine_note(t("This does not look like a folder address. It should start with a disk letter, for example D:\\Steam").into()) };
        if !d.is_dir() { return ui.set_engine_note(t("There is no such folder on this computer. Check the address").into()) }
        ui.set_engine_busy(true);
        media::run(Box::new(move || { let f = walls::from_folder(&d); on_ui(move |s| s.got_walls(f, Asked::Folder)); }));
    }

    /// В первый раз сначала показываем картинки, где искать папку.
    fn first_guide(&mut self, ui: &App) -> bool {
        if std::mem::replace(&mut self.prefs.guided, true) { return false }
        self.remember();
        ui.set_guide(true);
        true
    }

    pub fn pick_walls(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.first_guide(&ui) || lab::on() || std::mem::replace(&mut self.asking, true) { return }
        std::thread::spawn(|| {
            let dir = rfd::FileDialog::new().set_title(t("Choose the wallpaper_engine folder")).pick_folder();
            on_ui(|s| s.asking = false);
            if let Some(d) = dir { let f = walls::from_folder(&d); on_ui(move |s| s.got_walls(f, Asked::Folder)); }
        });
    }

    pub fn got_walls(&mut self, f: walls::Found, asked: Asked) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_engine_busy(false);
        log(format!("wallpaper engine: {} videos, {} other, {} folders", f.videos.len(), f.other, f.roots.len()));
        // Отключили, пока шёл поиск по запомненным папкам.
        if asked == Asked::Remembered && self.prefs.engine.is_empty() { return }
        if f.videos.is_empty() {
            let text = match asked {
                Asked::Remembered => t("The wallpaper folder is not available now. Connect the disk or choose the folder again").to_string(),
                _ if f.other > 0 => tf("Wallpapers found: {}, but none of them is a video. Only Wallpaper Engine itself can draw the other kinds", &[&f.other]),
                Asked::Folder => t("There are no wallpapers in this folder. You need the wallpaper_engine folder from Steam").into(),
            };
            return ui.set_engine_note(text.into());
        }
        // Вторая папка добавляется к первой, а не заменяет её.
        for r in f.roots { if !self.prefs.engine.contains(&r) { self.prefs.engine.push(r); } }
        let old = std::mem::take(&mut self.walls);
        self.walls = f.videos;
        for w in old { if asked == Asked::Folder && !self.walls.iter().any(|v| v.file == w.file) { self.walls.push(w); } }
        self.walls_other = f.other.max(if asked == Asked::Folder { self.walls_other } else { 0 });
        // Список уже раскрыли целиком: повторный поиск его не сворачивает.
        self.show_walls(if ui.get_engine().row_count() > FEW { usize::MAX } else { FEW });
        self.apply_look();
        self.remember();
    }

    pub fn show_walls(&mut self, n: usize) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_engine_total(self.walls.len() as i32);
        ui.set_engine_note(match (self.walls.len(), self.walls_other) { (0, _) => String::new(), (v, 0) => tf("Video wallpapers: {}", &[&v]), (v, o) => tf("Video wallpapers: {}. Other kinds, which only Wallpaper Engine itself can draw: {}", &[&v, &o]) }.into());
        ui.set_engine(ModelRc::new(VecModel::from(self.walls.iter().take(n).map(|w| Wall { title: w.title.as_str().into(), icon: "M7 4v16l13-8z".into(), ..Default::default() }).collect::<Vec<_>>())));
        for (i, w) in self.walls.iter().take(n).enumerate() {
            let file = w.file.clone();
            media::file(w.preview.clone(), 220, move |img| on_ui(move |s| {
                let Some(ui) = s.ui.upgrade().filter(|_| s.walls.get(i).is_some_and(|w| w.file == file)) else { return };
                let m = ui.get_engine();
                if let (Some(img), Some(mut w)) = (img, m.row_data(i)) { w.art = Image::from_rgba8(img); w.has_art = true; m.set_row_data(i, w); }
            }));
        }
        self.apply_look();
    }

    pub fn drop_walls(&mut self) {
        let was = matches!(&self.prefs.backdrop, Kind::Video(f) if self.walls.iter().any(|w| w.file == *f));
        self.prefs.engine.clear();
        self.walls.clear();
        self.walls_other = 0;
        self.show_walls(0);
        if was { self.set_backdrop(Kind::Glow); }
        self.remember();
        self.say(t("Wallpaper Engine is disconnected. Its files are untouched"));
    }

    // ---------- окошко помощника ----------

    pub fn helper_opened(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_lines(ModelRc::from(self.talk.lines.clone()));
        self.talk.timer.stop();
        if self.talk.link.is_some() { return self.helper_step(3) }
        // Прошлого помощника подключаем сами, без вопросов.
        let b = helper::brain(&self.prefs.brain);
        let link = b.and_then(|b| self.known_link(b));
        match (b, link) { (Some(b), Some(l)) => { self.talk.pick = Some(b); self.talk.link = Some(l); self.helper_step(3) } _ => self.helper_change() }
    }

    /// Всё, что уже известно о помощнике, если этого хватает для разговора.
    fn known_link(&self, b: &'static helper::Brain) -> Option<Link> {
        let model = self.prefs.models.get(b.id).cloned().unwrap_or_default();
        let link = |base: &str, key: Option<String>| Link { brain: b.id.into(), base: base.into(), key: key.unwrap_or_default(), model: model.clone() };
        match b.way {
            Way::Claude | Way::Codex => helper::ready(b).then(|| link("", None)),
            Way::Key(u) => system::secret(b.id).filter(|_| !model.is_empty()).map(|k| link(u, Some(k))),
            Way::Local(u) => (!model.is_empty()).then(|| link(u, None)),
            Way::Own => helper::address(&self.prefs.brain_address).filter(|_| !model.is_empty()).map(|u| link(&u, system::secret(b.id))),
        }
    }

    fn helper_step(&self, step: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        if let Some(b) = self.talk.pick {
            ui.set_helper_name(if b.id == "own" { t(b.name) } else { b.name }.into());
            ui.set_helper_wants_key(matches!(b.way, Way::Key(_)));
            ui.set_helper_wants_address(b.way == Way::Own);
            ui.set_helper_has_site(!b.site.is_empty());
        }
        let model = self.talk.link.as_ref().map(|l| l.model.rsplit('/').next().unwrap_or_default().to_string()).unwrap_or_default();
        ui.set_helper_model(model.into());
        ui.set_helper_note("".into());
        ui.set_helper_step(step);
        if step == 3 && ui.get_helper_open() { ui.invoke_talk_focus(); }
    }

    /// Список помощников. Галочкой отмечены те, кем уже можно пользоваться.
    pub fn helper_change(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.helper_stop();
        ui.set_helper_linking(false);
        self.talk.turn += 1;
        ui.set_brains(ModelRc::new(VecModel::from(helper::BRAINS.iter().map(|b| Choice {
            title: if b.id == "own" { t(b.name) } else { b.name }.into(), note: t(b.note).into(), on: self.known_link(b).is_some(), ..Default::default()
        }).collect::<Vec<_>>())));
        self.helper_step(0);
    }

    pub fn helper_pick(&mut self, i: usize) {
        let Some(b) = helper::BRAINS.get(i) else { return };
        // Другой помощник не должен видеть разговор с прежним.
        if self.talk.link.as_ref().is_some_and(|l| l.brain != b.id) { self.talk.lines.set_vec(vec![]); }
        (self.talk.pick, self.talk.chat, self.talk.link) = (Some(b), None, None);
        self.talk.models.clear();
        match (self.known_link(b), b.way) {
            (Some(l), _) => self.helper_ready(l),
            (None, Way::Claude | Way::Codex) => self.helper_step(1),
            _ => self.helper_step(2),
        }
    }

    fn helper_ready(&mut self, l: Link) {
        self.prefs.brain = l.brain.clone();
        if !l.model.is_empty() { self.prefs.models.insert(l.brain.clone(), l.model.clone()); }
        self.talk.link = Some(l);
        self.remember();
        self.helper_step(3);
    }

    pub fn helper_check(&mut self) {
        let Some(b) = self.talk.pick else { return };
        match self.known_link(b) { Some(l) => self.helper_ready(l), None => self.helper_note(t("Not found yet. If you have just installed the app, restart the player")) }
    }

    fn helper_note(&self, text: &str) { if let Some(ui) = self.ui.upgrade() { ui.set_helper_note(text.into()); } }

    /// Проверяем ключ настоящим вопросом: какие модели есть. Сохраняем только то, что сработало.
    pub fn helper_connect(&mut self, place: &str, key: &str) {
        let (Some(ui), Some(b)) = (self.ui.upgrade(), self.talk.pick) else { return };
        if ui.get_helper_linking() { return }
        let base = match b.way { Way::Key(u) | Way::Local(u) => u.to_string(), Way::Own => match helper::address(place) { Some(u) => u, None => return self.helper_note(t("Check the address. It should start with https://")) }, _ => return };
        let key: String = key.trim().to_string();
        if matches!(b.way, Way::Key(_)) && key.is_empty() { return self.helper_note(t("Paste the key into the field")) }
        if key.len() > 1000 || key.chars().any(|c| c.is_control() || c.is_whitespace() || !c.is_ascii()) { return self.helper_note(t("The key did not fit. Copy it again")) }
        ui.set_helper_linking(true);
        self.helper_note("");
        self.talk.turn += 1;
        let turn = self.talk.turn;
        let link = Link { brain: b.id.into(), base, key, model: String::new() };
        std::thread::spawn(move || { let r = helper::models(&link); on_ui(move |s| if s.talk.turn == turn { s.helper_linked(link, r) }); });
    }

    fn helper_linked(&mut self, mut link: Link, r: Result<(Vec<String>, String), String>) {
        if let Some(ui) = self.ui.upgrade() { ui.set_helper_linking(false); }
        match r {
            Err(e) => self.helper_note(&e),
            Ok((list, best)) if best.is_empty() => { let _ = list; self.helper_note(t("Connected, but there are no models yet. Download one and try again")) }
            Ok((list, best)) => {
                let saved = self.prefs.models.get(&link.brain).filter(|m| list.contains(m)).cloned();
                link.model = saved.unwrap_or(best);
                if !system::keep_secret(&link.brain, Some(link.key.as_str()).filter(|k| !k.is_empty())) && !link.key.is_empty() { self.say(t("Windows did not save the key. You will have to enter it again next time")); }
                if link.brain == "own" { self.prefs.brain_address = link.base.clone(); }
                self.talk.models = list;
                self.helper_ready(link);
            }
        }
    }

    pub fn helper_site(&self) { if let Some(b) = self.talk.pick { system::open(b.site) } }

    /// Выбор модели. Список спрашиваем один раз.
    pub fn helper_models(&mut self, at: (f32, f32)) {
        let Some(link) = self.talk.link.clone() else { return };
        if self.talk.models.is_empty() {
            let turn = self.talk.turn;
            std::thread::spawn(move || { let r = helper::models(&link); on_ui(move |s| if s.talk.turn == turn { match r { Ok((l, _)) if !l.is_empty() => { s.talk.models = l; s.helper_models(at) } Ok(_) => {} Err(e) => s.say(&e) } }); });
            return;
        }
        let items = self.talk.models.iter().take(300).map(|m| Choice { title: m.trim_start_matches("models/").into(), on: *m == link.model, ..Default::default() }).collect();
        self.pop(lists::Pop::Models, t("Model"), items, at);
    }

    pub fn pick_model(&mut self, i: usize) {
        let (Some(m), Some(mut l)) = (self.talk.models.get(i).cloned(), self.talk.link.clone()) else { return };
        self.helper_stop();
        l.model = m;
        self.talk.chat = None;
        self.helper_ready(l);
    }

    /// Закрытое окошко ещё немного помнит разговор, потом отпускает память.
    pub fn helper_closed(&mut self) {
        self.talk.timer.start(slint::TimerMode::SingleShot, Duration::from_secs(120), || soon(|s| if s.talk.heard.is_none() { s.talk.chat = None; }));
    }

    fn line(&mut self, me: bool, text: &str) {
        let l = &self.talk.lines;
        if l.row_count() > 200 { l.remove(0); }
        l.push(Line { me, text: text.into() });
    }

    pub fn helper_ask(&mut self, text: &str) {
        let text: String = text.trim().chars().take(4000).collect();
        let Some(link) = self.talk.link.clone() else { return self.helper_change() };
        if text.is_empty() || self.talk.heard.is_some() { return }
        // Разговор начат заново, но раньше уже был: напоминаем, о чём шла речь.
        let past: Vec<String> = if self.talk.chat.is_some() { vec![] } else { let l: Vec<Line> = self.talk.lines.iter().collect(); l.iter().rev().take(8).rev().map(|l| format!("{}: {}", if l.me { "User" } else { "You" }, l.text)).collect() };
        self.line(true, &text);
        self.save_all();
        let send = if past.is_empty() { text } else { format!("Earlier in this window:\n{}\n\nNow: {text}", past.join("\n")) };
        for _ in 0..2 {
            if self.talk.chat.is_none() {
                self.talk.turn += 1;
                let turn = self.talk.turn;
                match helper::start(link.clone(), move |say| on_ui(move |s| if s.talk.turn == turn { s.helper_said(say) })) {
                    Ok(c) => self.talk.chat = Some(c),
                    Err(e) => { self.line(false, &e); self.talk.link = None; return self.helper_step(1) }
                }
            }
            if self.talk.chat.as_mut().is_some_and(|c| c.send(&send)) {
                self.talk.heard = Some(Instant::now());
                self.helper_status(t("Thinking"));
                self.talk.timer.start(slint::TimerMode::Repeated, Duration::from_secs(2), || soon(|s| if s.talk.heard.is_some_and(|h| h.elapsed() > helper::patience() + Duration::from_secs(2)) { s.talk.turn += 1; s.talk.chat = None; s.helper_end(Some(t("The assistant has been silent for too long. Try again"))); }));
                return;
            }
            self.talk.chat = None;
        }
        self.line(false, t("The assistant closed right after the start. Check that its app works on its own"));
    }

    fn helper_status(&self, s: &str) { if let Some(ui) = self.ui.upgrade() { ui.set_helper_busy(!s.is_empty()); ui.set_helper_status(s.into()); } }

    fn helper_end(&mut self, note: Option<&str>) {
        self.talk.heard = None;
        self.talk.timer.stop();
        self.helper_status("");
        if let Some(n) = note { self.line(false, n); }
        if self.ui.upgrade().is_some_and(|u| !u.get_helper_open()) { self.helper_closed(); }
    }

    pub fn helper_stop(&mut self) {
        if self.talk.heard.is_none() { return }
        self.talk.turn += 1;
        self.talk.chat = None;
        self.helper_end(Some(t("Stopped")));
    }

    fn helper_said(&mut self, say: Say) {
        if self.talk.heard.is_some() { self.talk.heard = Some(Instant::now()); }
        match say {
            Say::Text(t) => self.line(false, &t),
            Say::Working => self.helper_status(t("Changing the player")),
            Say::Done => self.helper_end(None),
            Say::Fail(t) => { self.talk.turn += 1; self.talk.chat = None; self.helper_end(Some(&t)); }
            Say::Closed => { self.talk.chat = None; if self.talk.heard.is_some() { self.helper_end(Some(t("The assistant closed without answering. Check that its app is up to date and you are signed in there"))); } }
        }
    }

    /// Файл сборки изменился. Свою же запись пропускаем: пока она шла, пользователь мог подвинуть что-то ещё.
    fn outside(&mut self, c: Custom) {
        if self.wrote.contains(&c) { return }
        self.wrote.clear();
        if self.custom != c { self.unsaved = false; self.apply_custom(c); }
    }

    pub fn custom_undo(&mut self) {
        self.save_all();
        match custom::undo() {
            Ok(true) => { if let Ok(Some(c)) = custom::read() { self.apply_custom(c); } self.say(t("Undone")); }
            Ok(false) => self.say(t("Nothing to undo")),
            Err(e) => self.say(&e),
        }
    }

    pub fn custom_reset(&mut self) {
        let c = custom::check(Custom::default()).unwrap_or_default();
        if let Err(e) = custom::write(&c) { return self.say(&e) }
        self.unsaved = false;
        self.apply_custom(c);
        self.say(t("The standard look is on. Click Undo last change to return yours"));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Asked { Folder, Remembered }

pub fn is_image(p: &Path) -> bool { p.extension().is_some_and(|e| IMAGES.iter().any(|x| e.eq_ignore_ascii_case(x))) }

/// Прежде чем принять файл, открываем его по-настоящему: расширению верить нельзя.
pub fn check_media(list: Vec<PathBuf>) {
    if list.is_empty() { return }
    let (mut good, mut bad) = (vec![], vec![]);
    for p in list.into_iter().take(200) {
        let ok = if is_image(&p) { media::picture(&p, 64).is_some() } else { video::still(&p, 64).is_some() };
        if ok { good.push(p) } else { bad.push(p.file_name().unwrap_or_default().to_string_lossy().into_owned()) }
    }
    log(format!("media: {} good, {} bad", good.len(), bad.len()));
    // Разбираем картинку заранее: тогда она появится уже с правильным кадром.
    if let Some(p) = good.first().cloned() { let s = frame::look_at(&p); on_ui(move |me| me.studied(p, s)); }
    on_ui(move |s| s.got_media(good, bad));
}

/// Следит за тем, что меняет помощник снаружи: новой сборкой и просьбами что-то сделать.
pub fn watch() {
    let _ = std::fs::remove_file(prefs::beside(mcp::DO));
    std::thread::spawn(|| {
        let stamp = || std::fs::metadata(prefs::beside(custom::FILE)).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        let mut seen = stamp();
        loop {
            std::thread::sleep(Duration::from_millis(300));
            let now = stamp();
            if now != seen {
                seen = now;
                match custom::read() {
                    Ok(c) => { let c = c.unwrap_or_else(|| custom::check(Custom::default()).unwrap_or_default()); on_ui(move |s| s.outside(c)); }
                    Err(e) => { log(format!("custom: {e}")); on_ui(|s| s.say(t("The custom.json file has a mistake, so the look has not changed"))); }
                }
            }
            if let Some(run) = prefs::read::<Vec<String>>(mcp::DO) { let _ = std::fs::remove_file(prefs::beside(mcp::DO)); on_ui(move |s| s.run(&run)); }
        }
    });
}
