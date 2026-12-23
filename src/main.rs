//! Нативный плеер. Интерфейс рисует Slint, звук идёт через официальный виджет SoundCloud в WebView2.
#![windows_subsystem = "windows"]
slint::include_modules!();

mod api;
mod backdrop;
mod custom;
mod formula;
mod frame;
mod helper;
#[cfg(feature = "lab")]
mod lab;
#[cfg(not(feature = "lab"))]
mod lab { pub fn real() -> bool { false }
    pub fn on() -> bool { false } }
mod lang;
mod layout;
mod lists;
mod mcp;
mod media;
mod own;
mod prefs;
mod setup;
mod shape;
mod stage;
mod swing;
mod system;
mod video;
mod walls;

use api::{Account, Fail, Found, RawTrack, Section};
use lang::{t, tf};
use media::Cover;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel, Weak};
use wry::WebViewBuilderExtWindows;
use std::{cell::RefCell, collections::{HashMap, HashSet, VecDeque}, io::Write, path::PathBuf, rc::Rc, time::{Duration, Instant}};

/// Стартовый набор первых версий. Теперь его роль играет «Главная».
const STARTER: &[&str] = &[
    "https://soundcloud.com/odesza", "https://soundcloud.com/forss/sets/soulhack", "https://soundcloud.com/flume", "https://soundcloud.com/porter-robinson",
    "https://soundcloud.com/madeon", "https://soundcloud.com/disclosuremusic", "https://soundcloud.com/bonobo", "https://soundcloud.com/tycho", "https://soundcloud.com/kaytranada",
];
const SIGN_IN: &str = "https://soundcloud.com/signin";
const HOME: &str = "https://soundcloud.com/";
pub const COLLECTED: &str = "collected";

#[derive(serde::Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Event {
    Ready,
    Offline,
    Tracks { id: usize, ok: bool, tracks: Vec<RawTrack> },
    Play { link: String },
    Pause { link: String },
    Finish { link: String },
    Error { link: String },
    Pos { link: String, pos: f64 },
    #[cfg_attr(not(feature = "lab"), allow(dead_code))]
    Level { level: f64 },
}

/// Одна обложка. Записи никогда не удаляются, поэтому номер остаётся верным, даже если экран сменился, пока шёл ответ.
struct Entry { found: Found, row: Shelf, rows: Rc<VecModel<Track>>, loading: bool, cover_asked: bool, thumb_asked: bool }

/// Полка на странице.
struct Row { ids: Vec<usize>, items: Rc<VecModel<Shelf>> }

/// Порядок, в котором играет открытый список.
struct Deck { id: usize, order: Vec<usize>, at: usize }

/// Поиск: у каждой вкладки свои находки и своё продолжение.
#[derive(Default)]
struct Hunt { words: String, tab: usize, turn: u32, busy: bool, asked: [bool; 4], next: [Option<String>; 4], songs: Option<usize>, cards: [Vec<usize>; 4], fail: Option<Fail>, visible: (usize, usize), model: Rc<VecModel<Shelf>> }

pub struct State {
    ui: Weak<App>,
    all: Vec<Entry>,
    known: HashMap<String, usize>,
    /// То, что пользователь добавил сам. Сохраняется в links.txt.
    library: Vec<usize>,
    /// Треки, отмеченные сердечком. Сохраняются в collected.json.
    collected: Vec<RawTrack>,
    account: Vec<(String, Vec<usize>)>,
    pages: [Vec<Row>; 2],
    seen: HashMap<(usize, usize), (usize, usize)>,
    thumbs: VecDeque<usize>,
    view: Vec<usize>,
    model: Rc<VecModel<Shelf>>,
    hunt: Hunt,
    lists: lists::Lists,
    popped: lists::Pop,
    frames: frame::Frames,
    /// Плитка «Новый плейлист».
    plus: Option<usize>,
    last_put: Option<RawTrack>,
    deleted: Option<(usize, lists::List)>,
    web: Option<wry::WebView>,
    web_ready: bool,
    /// Форма входа. Кроме неё, от сайта ничего не видно.
    pub door: Option<wry::WebView>,
    door_timer: slint::Timer,
    /// Невидимая страница, которая продлевает вход, и когда это было в последний раз.
    renew: Option<wry::WebView>,
    renew_timer: slint::Timer,
    renewed: Option<Instant>,
    signed: bool,
    /// Без входа плеер закрыт: 0 открыт, 1 ещё проверяем вход, 2 нужно войти. `refused`: этот вход SoundCloud уже не принял.
    gate: i32,
    refused: String,
    /// Только что вышли: ждём, пока браузер забудет прежний вход, иначе форма не покажется.
    leaving: bool,
    /// Продление начато. Браузер для него появляется чуть позже, а отказы от SoundCloud приходят по нескольку сразу.
    renewing: bool,
    token_seen: String,
    looking: bool,
    /// Списки, которые ждут продления входа.
    late: Vec<usize>,
    arts: HashMap<String, Option<Image>>,
    /// Крупные обложки соседних треков: нужны, чтобы листать большой плеер без ожидания.
    big: VecDeque<(String, Image, slint::Color, slint::Color)>,
    visible: (usize, usize),
    playing: Option<(usize, usize)>,
    deck: Option<Deck>,
    queue: VecDeque<(usize, usize)>,
    /// Полка с похожими треками, готовая сменить закончившийся список.
    radio: Option<usize>,
    radio_for: u64,
    heard: HashSet<u64>,
    wanted: Option<usize>,
    link: String,
    duration: f64,
    position: f64,
    seed: u64,
    pub prefs: prefs::Prefs,
    pub shape: shape::Shape,
    pub custom: custom::Custom,
    /// Сборка изменилась и ещё не записана.
    unsaved: bool,
    /// Что плеер сам записал недавно.
    wrote: Vec<custom::Custom>,
    /// Цвета последней обложки. Что из них увидит пользователь, решает сборка.
    mood: (slint::Color, slint::Color),
    home: Vec<(String, String, Vec<usize>)>,
    walls: Vec<walls::Wallpaper>,
    walls_other: usize,
    /// Открыто системное окно выбора файла.
    asking: bool,
    talk: own::Talk,
    pub taskbar: Option<system::Taskbar>,
    preview_timer: slint::Timer,
    controls: Option<system::Controls>,
    /// Размер обычного окна, чтобы вернуться к нему из полоски.
    roomy: Option<slint::PhysicalSize>,
    /// Трек с прошлого раза стоит на паузе вот здесь (мс).
    resume: Option<f64>,
    /// Куда перемотать, как только трек заиграет.
    jump: Option<f64>,
    /// Включили раньше, чем проснулся звук.
    eager: Option<(usize, usize)>,
    misses: u32,
    offline: bool,
    stuck: slint::Timer,
    message_timer: slint::Timer,
    settle: slint::Timer,
    save_timer: slint::Timer,
    sleep_timer: slint::Timer,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

/// Вызов из рабочего потока в поток интерфейса.
pub fn on_ui(f: impl FnOnce(&mut State) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || soon(f));
}

/// Если состояние занято (например, открывается браузер), ждём, а не теряем событие.
fn soon(f: impl FnOnce(&mut State) + 'static) {
    if STATE.with(|s| s.try_borrow_mut().is_ok()) { with(f); } else { slint::Timer::single_shot(Duration::from_millis(15), move || soon(f)); }
}

pub fn log(text: impl AsRef<str>) {
    if let Some(path) = std::env::var_os("SC_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) { let _ = writeln!(f, "{}", text.as_ref()); }
    }
}

fn clock(ms: f64) -> SharedString {
    let s = (ms / 1000.0).max(0.0) as u64;
    if s >= 3600 { slint::format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { slint::format!("{}:{:02}", s / 60, s % 60) }
}

fn explain(f: Fail) -> &'static str {
    t(match f {
        Fail::Login => "SoundCloud asks you to sign in again",
        Fail::Blocked => "SoundCloud does not answer right now. Wait a little and try again",
        Fail::Net => "Could not reach SoundCloud. Check the internet connection",
    })
}

/// Слух воспринимает громкость не линейно: без этой кривой у нижнего края любой сдвиг кажется скачком.
fn gain(v: f32) -> f64 { (v.clamp(0.0, 1.0) as f64).powf(2.5) * 100.0 }

fn row_of(t: &RawTrack) -> Track {
    Track {
        title: t.title.as_str().into(), artist: t.artist.as_str().into(), dead: t.blocked,
        dur: if t.blocked { crate::t("n/a").into() } else if t.snip { crate::t("preview").into() } else { clock(t.dur) },
        ..Default::default()
    }
}

impl State {
    fn js(&self, code: String) { if let Some(w) = &self.web { let _ = w.evaluate_script(&code); } }

    pub fn say(&mut self, text: &str) { (self.last_put, self.deleted) = (None, None); self.show_note(text, ""); }
    /// Сообщение с кнопкой: например, вернуть удалённое.
    pub fn say_with(&mut self, text: &str, action: &str) { self.show_note(text, action) }

    fn show_note(&mut self, text: &str, action: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_message(text.into());
        ui.set_message_action(action.into());
        let weak = self.ui.clone();
        self.message_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(if action.is_empty() { 3600 } else { 6000 }), move || { if let Some(ui) = weak.upgrade() { ui.set_message("".into()); } });
    }

    fn edit(&mut self, id: usize, f: impl FnOnce(&mut Shelf)) {
        f(&mut self.all[id].row);
        let row = &self.all[id].row;
        for (at, _) in self.view.iter().enumerate().filter(|(_, v)| **v == id) { self.model.set_row_data(at, row.clone()); }
        for b in self.pages.iter().flatten() {
            for (at, _) in b.ids.iter().enumerate().filter(|(_, v)| **v == id) { b.items.set_row_data(at, row.clone()); }
        }
        for (at, _) in self.hunt.cards[self.hunt.tab].iter().enumerate().filter(|(_, v)| **v == id) { self.hunt.model.set_row_data(at, row.clone()); }
    }

    /// Настройки пишем с задержкой, чтобы движение ползунка не дёргало диск.
    fn remember(&mut self) {
        self.save_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(700), || soon(|s| s.save_all()));
    }

    /// Середина окна: здесь окошко появляется, если кнопки рядом нет.
    pub fn middle(&self) -> (f32, f32) { self.ui.upgrade().map_or((0.0, 0.0), |u| { let s = u.window().size().to_logical(u.window().scale_factor()); (s.width / 2.0, s.height / 2.0) }) }

    pub fn set_snow(&mut self, on: bool) { self.prefs.snow = if on == system::holidays() { None } else { Some(on) }; self.apply_look(); self.remember(); }

    pub fn set_fall(&mut self, much: f32, thick: f32) {
        (self.prefs.snowfall, self.prefs.snow_density) = (much.clamp(0.0, 1.0), thick.clamp(0.0, 1.0));
        if let Some(ui) = self.ui.upgrade() { ui.set_snowfall(self.prefs.snowfall); ui.set_snow_density(self.prefs.snow_density); }
        backdrop::fall(stage::Fall { much: self.prefs.snowfall, thick: self.prefs.snow_density });
        self.remember();
    }

    fn center(&self) -> usize { self.ui.upgrade().map_or(0, |u| u.get_current().max(0) as usize) }

    // ---------- обложки ----------

    /// Одна и та же ссылка всегда получает одну запись, где бы она ни встретилась.
    fn insert(&mut self, mut found: Found) -> usize {
        let ours = found.link.starts_with("own:") || ["likes", "history", COLLECTED].contains(&found.link.as_str());
        let lasting = ours || found.link.starts_with("https://");
        if let Some(&id) = self.known.get(&found.link).filter(|_| lasting) {
            if self.all[id].found.cover.is_empty() { self.all[id].found.cover = found.cover; }
            // Название могли сменить на сайте, или в плеере выбрали другой язык.
            if !found.name.is_empty() && found.name != self.all[id].found.name { self.edit(id, |s| s.title = found.name.as_str().into()); self.all[id].found.name = found.name; }
            if let Some(t) = found.tracks.filter(|_| ours) { self.relist(id, t); }
            return id;
        }
        let id = self.all.len();
        if lasting { self.known.insert(found.link.clone(), id); }
        let rows = Rc::new(VecModel::default());
        let note = if found.album && !found.author.is_empty() { tf("Album, {}", &[&found.author]) } else { found.author.clone() };
        let row = Shelf {
            id: id as i32,
            title: if found.name.is_empty() { media::name_from_link(&found.link) } else { found.name.clone() }.into(),
            note: note.into(),
            tint: slint::Color::from_rgb_u8(0x2b, 0x2a, 0x33),
            accent: slint::Color::from_rgb_u8(0xd8, 0xd4, 0xe8),
            tracks: ModelRc::from(rows.clone()),
            ..Default::default()
        };
        let tracks = found.tracks.take();
        self.all.push(Entry { found, row, rows, loading: false, cover_asked: false, thumb_asked: false });
        if let Some(t) = tracks { self.fill(id, t); }
        id
    }

    fn fill(&mut self, id: usize, tracks: Vec<RawTrack>) {
        let tracks = self.merged(&self.all[id].found.link, tracks);
        let rows: Vec<Track> = tracks.iter().map(|t| { let art = self.arts.get(&t.art).cloned().flatten(); Track { has_art: art.is_some(), art: art.unwrap_or_default(), ..row_of(t) } }).collect();
        let e = &mut self.all[id];
        e.rows.set_vec(rows);
        let (n, author) = (tracks.len(), e.found.author.clone());
        e.found.tracks = Some(tracks);
        let songs = tf("Tracks: {}", &[&n]);
        self.edit(id, |s| {
            s.state = 1;
            s.note = if s.plus { "".into() } else if author.is_empty() { songs.into() } else { slint::format!("{author}. {songs}") };
        });
        if self.view.get(self.center()) == Some(&id) || self.hunt.songs == Some(id) { self.load_arts(); }
        if self.wanted == Some(id) { self.wanted = None; self.start(id); }
    }

    /// Кнопка «Добавить» нужна только там, где добавлять есть что.
    fn mark(&mut self) {
        let mine: HashSet<usize> = self.account.iter().flat_map(|(_, l)| l.iter().copied()).collect();
        let kept: HashSet<usize> = self.library.iter().copied().collect();
        for id in 0..self.all.len() {
            let k = kept.contains(&id);
            let a = !k && !mine.contains(&id) && self.all[id].found.link.starts_with("https://");
            if (self.all[id].row.addable, self.all[id].row.kept) != (a, k) { self.edit(id, |s| { s.addable = a; s.kept = k; }); }
        }
    }

    // ---------- страницы ----------

    fn set_page(&mut self, page: usize, blocks: Vec<(String, String, Vec<usize>)>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let mut show = vec![];
        self.pages[page] = blocks.into_iter().map(|(title, note, ids)| {
            let items = Rc::new(VecModel::from(ids.iter().map(|&i| self.all[i].row.clone()).collect::<Vec<_>>()));
            show.push(Block { title: api::shown(&title).into(), note: note.into(), items: ModelRc::from(items.clone()) });
            Row { ids, items }
        }).collect();
        let model = ModelRc::new(VecModel::from(show));
        if page == 0 { ui.set_home(model) } else { ui.set_mine(model) }
        // Полки могли остаться на месте, а содержимое сменилось: догружаем обложки для видимого.
        let seen: Vec<_> = self.seen.iter().filter(|(k, _)| k.0 == page).map(|(k, v)| (k.1, *v)).collect();
        for (row, (a, z)) in seen { self.cards(page, row, a, z); }
    }

    fn got_home(&mut self, r: Result<Vec<Section>, Fail>) {
        if let Some(ui) = self.ui.upgrade() { ui.set_home_busy(false); }
        match r {
            Err(Fail::Login) if self.renew_soon() => {}
            Err(e) => { log(format!("home: {e:?}")); if self.home.is_empty() && !std::mem::replace(&mut self.offline, true) { self.say(explain(e)); } }
            Ok(list) => {
                self.offline = false;
                log(format!("home: {} sections, {} items", list.len(), list.iter().map(|s| s.items.len()).sum::<usize>()));
                self.home = list.into_iter().map(|s| { let ids = s.items.into_iter().map(|f| self.insert(f)).collect(); (s.title, s.note, ids) }).collect();
                self.show_home();
            }
        }
    }

    fn ask_home(&mut self) {
        if let Some(ui) = self.ui.upgrade() { ui.set_home_busy(true); }
        api::home(|r| on_ui(|s| s.got_home(r)));
    }

    fn rebuild_mine(&mut self) {
        let mut blocks: Vec<(String, String, Vec<usize>)> = self.account.iter().map(|(t, ids)| (t.clone(), String::new(), ids.clone())).collect();
        let list = self.collected.clone();
        let cover = list.first().map(|t| t.art.clone()).unwrap_or_default();
        let known = self.known.contains_key(COLLECTED);
        if !list.is_empty() || known {
            let id = self.insert(Found { link: COLLECTED.into(), name: t("Favorites").into(), cover, tracks: Some(list), ..Default::default() });
            if !self.collected.is_empty() { match blocks.iter_mut().find(|b| b.0 == api::TRACKS) { Some(b) => b.2.insert(0, id), None => blocks.insert(0, (api::TRACKS.into(), String::new(), vec![id])) } }
        }
        // Свои плейлисты вместе с плейлистами аккаунта: человеку незачем помнить, где какой лежит.
        self.show_lists();
        let own: Vec<usize> = std::iter::once(self.plus_card()).chain(self.lists.all.iter().filter(|l| l.link.is_empty()).filter_map(|l| self.known.get(&l.key).copied())).collect();
        match blocks.iter_mut().find(|b| b.0 == api::PLAYLISTS) {
            Some(b) => { b.2.splice(0..0, own); }
            None => { let at = blocks.iter().position(|b| b.0 == api::TRACKS).map_or(0, |i| i + 1); blocks.insert(at, (api::PLAYLISTS.into(), String::new(), own)) }
        }
        let mine: HashSet<usize> = self.account.iter().flat_map(|(_, l)| l.iter().copied()).collect();
        let extra: Vec<usize> = self.library.iter().rev().copied().filter(|i| !mine.contains(i)).collect();
        if !extra.is_empty() { blocks.push(("Added to the player".into(), String::new(), extra)); }
        self.set_page(1, blocks);
        self.mark();
    }

    fn in_use(&self, id: usize) -> bool { self.playing.is_some_and(|p| p.0 == id) || self.deck.as_ref().is_some_and(|d| d.id == id) || self.queue.iter().any(|q| q.0 == id) || self.radio == Some(id) || self.eager.is_some_and(|e| e.0 == id) }

    /// На экране показались карточки с `from` по `to`.
    fn cards(&mut self, page: usize, row: usize, from: usize, to: usize) {
        self.seen.insert((page, row), (from, to));
        let Some(r) = self.pages[page].get(row) else { return };
        let ids: Vec<usize> = r.ids.iter().copied().skip(from).take(to.saturating_sub(from) + 2).collect();
        for id in ids { self.thumb(id); }
    }

    fn thumb(&mut self, id: usize) {
        if self.all[id].thumb_asked { return }
        // Обложку без адреса узнаём вместе с треками.
        if self.all[id].found.cover.is_empty() { return if self.all[id].found.tracks.is_none() { self.load(id) } }
        self.all[id].thumb_asked = true;
        let url = self.all[id].found.cover.replace("-large.", "-t300x300.");
        media::cover(url, true, move |c| on_ui(move |s| s.got_thumb(id, c)));
    }

    fn got_thumb(&mut self, id: usize, c: Option<Cover>) {
        let Some(c) = c else { return };
        self.edit(id, |s| { s.thumb = Image::from_rgba8(c.pixels); s.has_thumb = true; s.tint = c.tint; s.accent = c.accent; });
        // Пока ничего не играет, плеер берёт цвет у первой обложки на главной.
        // Серая обложка настроения не задаёт, тогда остаётся свой фиолетовый.
        let lively = { let [r, g, b] = backdrop::rgb(c.accent); r.max(g).max(b) - r.min(g).min(b) > 28.0 };
        if lively && self.playing.is_none() && self.pages[0].first().and_then(|r| r.ids.first()) == Some(&id) {
            self.paint(c.tint, c.accent);
        }
        self.thumbs.push_back(id);
        while self.thumbs.len() > 160 {
            let old = self.thumbs.pop_front().unwrap();
            if self.on_screen(old) { self.thumbs.push_back(old); break }
            self.all[old].thumb_asked = false;
            self.edit(old, |s| { s.has_thumb = false; s.thumb = Image::default(); });
        }
    }

    fn on_screen(&self, id: usize) -> bool {
        self.view.contains(&id) || self.hunt.cards[self.hunt.tab].contains(&id) || self.targets().iter().any(|t| t.2 == id) || self.seen.iter().any(|(&(p, r), &(a, z))| self.pages[p].get(r).is_some_and(|b| b.ids.iter().skip(a).take(z.saturating_sub(a) + 2).any(|&i| i == id)))
    }

    fn start_item(&mut self, page: usize, row: usize, col: usize) {
        let Some(&id) = self.pages[page].get(row).and_then(|r| r.ids.get(col)) else { return };
        if Some(id) == self.plus { return self.new_list() }
        if self.playing.is_some_and(|p| p.0 == id) { return self.toggle() }
        self.start(id);
    }

    /// Включить список целиком. Если треки ещё не пришли, заиграет сразу, как придут.
    fn start(&mut self, id: usize) {
        match self.all[id].found.tracks.as_ref().map(|t| (0..t.len()).filter(|&i| !t[i].blocked).collect::<Vec<_>>()) {
            None => { self.wanted = Some(id); if self.all[id].row.state == 2 { self.edit(id, |s| s.state = 0); } self.load(id); self.say(t("Loading tracks")); }
            Some(ok) if ok.is_empty() => self.say(t("There are no tracks here that can be played")),
            Some(ok) => { let i = if self.prefs.shuffle { ok[self.random(ok.len())] } else { ok[0] }; self.play(id, i); }
        }
    }

    // ---------- лента ----------

    fn open_item(&mut self, page: usize, row: usize, col: usize) {
        let Some(r) = self.pages[page].get(row) else { return };
        if col >= r.ids.len() { return }
        if Some(r.ids[col]) == self.plus { return self.new_list() }
        // Плитка «Новый плейлист» в ленту не попадает.
        let shift = r.ids[..col].iter().filter(|i| Some(**i) == self.plus).count();
        let ids = r.ids.iter().copied().filter(|i| Some(*i) != self.plus).collect();
        self.open(ids, col - shift, false);
    }

    fn new_list(&mut self) {
        let at = self.middle();
        self.pop(lists::Pop::Name(None), t("New playlist"), vec![], at);
    }

    fn open(&mut self, ids: Vec<usize>, at: usize, found: bool) {
        self.view = ids;
        self.model.set_vec(self.view.iter().map(|&i| self.all[i].row.clone()).collect::<Vec<_>>());
        if let Some(ui) = self.ui.upgrade() { ui.invoke_jump(at as i32); ui.set_from_search(found); ui.set_screen(2); }
        self.moved();
    }

    /// Открыть один список, например артиста. «Назад» вернёт туда, откуда пришли.
    pub fn open_alone(&mut self, id: usize) {
        let found = self.ui.upgrade().is_some_and(|u| u.get_screen() == 3 || (u.get_screen() == 2 && u.get_from_search()));
        self.mark();
        self.open(vec![id], 0, found);
    }

    /// Список удалили: закрываем его, если он открыт.
    fn leave(&mut self, id: usize) {
        if !self.view.contains(&id) { return }
        self.view.clear();
        self.model.set_vec(vec![]);
        if let Some(ui) = self.ui.upgrade() { if ui.get_screen() == 2 { ui.invoke_back(); } }
    }

    /// Показать список, который сейчас играет.
    fn open_playing(&mut self) {
        let Some((id, _)) = self.playing else { return };
        let found = self.ui.upgrade().is_some_and(|u| u.get_from_search());
        if let Some(at) = self.view.iter().position(|&v| v == id) { let v = self.view.clone(); return self.open(v, at, found) }
        let home = self.row_with(id);
        let (ids, at) = home.unwrap_or((vec![id], 0));
        self.open(ids, at, false);
    }

    /// Полка, на которой лежит список, и его место на ней.
    fn row_with(&self, id: usize) -> Option<(Vec<usize>, usize)> {
        self.pages.iter().flatten().filter(|r| r.ids.contains(&id)).map(|r| r.ids.iter().copied().filter(|i| Some(*i) != self.plus).collect::<Vec<_>>()).find_map(|ids| ids.iter().position(|&v| v == id).map(|at| (ids.clone(), at)))
    }

    /// Лента сдвинулась: обложки нужны сразу, а треки запрашиваем, когда движение закончится.
    fn moved(&mut self) {
        let cur = self.center();
        for at in 0..self.view.len() {
            let (id, far) = (self.view[at], at.abs_diff(cur));
            if far <= 9 && !self.all[id].cover_asked && !self.all[id].found.cover.is_empty() {
                self.all[id].cover_asked = true;
                let url = self.all[id].found.cover.replace("-large.", "-t500x500.");
                media::cover(url, true, move |c| on_ui(move |s| s.got_cover(id, c)));
            } else if far > 24 && self.all[id].row.has_cover {
                self.all[id].cover_asked = false;
                self.edit(id, |s| { s.has_cover = false; s.cover = Image::default(); });
            }
        }
        self.settle.start(slint::TimerMode::SingleShot, Duration::from_millis(160), || soon(|s| { s.load_near(); s.load_arts(); }));
    }

    fn got_cover(&mut self, id: usize, c: Option<Cover>) {
        let Some(c) = c else { return };
        self.edit(id, |s| { s.cover = Image::from_rgba8(c.pixels); s.has_cover = true; s.tint = c.tint; s.accent = c.accent; });
    }

    fn load_near(&mut self) {
        let cur = self.center();
        for at in [cur, cur + 1, cur.wrapping_sub(1)] { if let Some(&id) = self.view.get(at) { self.load(id); } }
        // Без обложки ленту не нарисовать, поэтому неизвестные ссылки рядом узнаём сразу.
        let bare: Vec<usize> = self.view.iter().enumerate().filter(|(at, i)| at.abs_diff(cur) <= 9 && self.all[**i].found.cover.is_empty()).map(|(_, &i)| i).collect();
        for id in bare { self.load(id); }
    }

    fn load(&mut self, id: usize) {
        let e = &mut self.all[id];
        if e.loading || e.row.state != 0 || !e.found.link.starts_with("https://") { return }
        e.loading = true;
        api::tracks(e.found.link.clone(), move |r| on_ui(move |s| s.got_tracks(id, r)));
    }

    fn got_tracks(&mut self, id: usize, r: Result<Found, Fail>) {
        self.all[id].loading = false;
        match r {
            Ok(f) => self.describe(id, f),
            Err(Fail::Login) if self.renew_soon() => self.late.push(id),
            // API не ответил: спрашиваем официальный виджет.
            Err(e) => { log(format!("api {e:?} for shelf {id}, asking widget")); self.all[id].row.state = 3; self.look_next(); }
        }
    }

    fn look_next(&mut self) {
        if self.looking || !self.web_ready { return }
        if let Some(id) = (0..self.all.len()).find(|&i| self.all[i].row.state == 3) {
            self.looking = true;
            self.js(format!("cmd.lookup({id},{})", serde_json::json!(self.all[id].found.link)));
        }
    }

    fn describe(&mut self, id: usize, mut f: Found) {
        let tracks = f.tracks.take().unwrap_or_default();
        let old = &mut self.all[id].found;
        let fresh_cover = old.cover.is_empty() && !f.cover.is_empty();
        let mut changed = fresh_cover;
        for (o, n) in [(&mut old.name, f.name), (&mut old.author, f.author)] { if !n.is_empty() && *o != n { *o = n; changed = true; } }
        if fresh_cover { old.cover = f.cover; }
        let name = old.name.clone();
        if !name.is_empty() { self.edit(id, |s| s.title = name.as_str().into()); }
        self.fill(id, tracks);
        if fresh_cover {
            if self.on_screen(id) { self.thumb(id); }
            if self.view.contains(&id) { self.moved(); }
        }
        if changed && self.library.contains(&id) { self.save(); }
    }

    /// Маленькие обложки грузим только для строк, которые видно.
    fn load_arts(&mut self) {
        if let Some(&id) = self.view.get(self.center()) { let (a, z) = self.visible; self.arts_for(id, a, z); }
        if let Some(id) = self.hunt.songs { let (a, z) = self.hunt.visible; self.arts_for(id, a, z); }
    }

    fn arts_for(&mut self, id: usize, from: usize, to: usize) {
        for i in from..to {
            let Some(url) = self.all[id].found.tracks.as_ref().and_then(|t| t.get(i)).map(|t| t.art.clone()) else { break };
            let Some(mut row) = self.all[id].rows.row_data(i) else { break };
            if row.has_art || url.is_empty() { continue }
            match self.arts.get(&url) {
                Some(Some(img)) => { row.art = img.clone(); row.has_art = true; self.all[id].rows.set_row_data(i, row); }
                Some(None) => {}
                None => {
                    self.arts.insert(url.clone(), None);
                    media::cover(url.replace("-large.", "-t120x120."), false, move |c| on_ui(move |s| {
                        if let Some(c) = c { s.arts.insert(url, Some(Image::from_rgba8(c.pixels))); s.load_arts(); }
                    }));
                }
            }
        }
    }

    // ---------- что играет ----------

    fn track(&self, id: usize, i: usize) -> Option<&RawTrack> { self.all.get(id)?.found.tracks.as_ref()?.get(i) }

    fn random(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed % n.max(1) as u64) as usize
    }

    fn deal(&mut self, id: usize, index: usize, fresh: bool) {
        let n = self.all[id].found.tracks.as_ref().map_or(0, Vec::len);
        if let Some(d) = self.deck.as_mut().filter(|d| !fresh && d.id == id && d.order.len() == n) {
            if let Some(at) = d.order.iter().position(|&k| k == index) { d.at = at; return }
        }
        let mut order: Vec<usize> = (0..n).collect();
        let mut at = index;
        if self.prefs.shuffle && n > 1 {
            order.swap(0, index);
            for i in (2..n).rev() { let j = 1 + self.random(i); order.swap(i, j); }
            at = 0;
        }
        self.deck = Some(Deck { id, order, at });
    }

    fn play(&mut self, id: usize, index: usize) {
        if self.gate > 0 { return }
        if self.track(id, index).is_none() { return self.say(t("The tracks are still loading")) }
        if self.begin(id, index) { self.deal(id, index, false); }
    }

    /// Запускает трек, не трогая порядок списка: так играет и очередь.
    fn begin(&mut self, id: usize, index: usize) -> bool {
        let Some(ui) = self.ui.upgrade().filter(|_| self.gate == 0) else { return false };
        let Some(raw) = self.track(id, index).cloned() else { return false };
        if raw.blocked { self.say(t("This track is not available in your country")); return false }
        // Нажали раньше, чем проснулся звук: запомним и включим, как только сможем.
        if !self.web_ready { self.eager = Some((id, index)); self.say(if self.offline { explain(Fail::Net) } else { t("The sound is starting, the track will turn on by itself") }); return false }
        let back = self.resume.take().filter(|p| *p > 0.0 && self.playing == Some((id, index)));
        self.eager = None;
        self.show_track(id, index, &raw);
        self.jump = back;
        if let Some(p) = back { self.position = p; ui.set_time_now(clock(p)); if raw.dur > 0.0 { ui.set_progress((p / raw.dur) as f32); } }
        self.heard.insert(raw.id);
        ui.set_waiting(true);
        if let Some(c) = &self.controls { c.track(&raw.title, &raw.artist, &raw.art.replace("-large.", "-t500x500.")); }
        self.js(format!("cmd.play({})", serde_json::json!(raw.link)));
        // Виджет иногда молчит: ни звука, ни ошибки.
        let link = raw.link;
        self.stuck.start(slint::TimerMode::SingleShot, Duration::from_millis(if lab::on() { 900 } else { 12_000 }), move || { let link = link.clone(); soon(move |s| s.event(Event::Error { link })); });
        self.remember();
        true
    }

    /// Интерфейс отвечает сразу, не дожидаясь виджета.
    fn show_track(&mut self, id: usize, index: usize, raw: &RawTrack) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.playing = Some((id, index));
        self.link = raw.link.clone();
        self.duration = raw.dur;
        self.position = 0.0;
        ui.set_playing(false);
        ui.set_playing_shelf(id as i32);
        let first = ui.get_playing_track() < 0;
        ui.set_playing_track(index as i32);
        if first { self.shape.refresh(); }
        ui.set_time_all(clock(raw.dur));
        ui.set_time_now(clock(0.0));
        ui.set_seconds((raw.dur / 1000.0) as f32);
        ui.set_progress(0.0);
        ui.set_has_wave(false);
        ui.set_collected(self.collected.iter().any(|t| t.link == raw.link));
        ui.set_heading(if raw.artist.is_empty() { raw.title.clone() } else { format!("{}, {}", raw.title, raw.artist) }.into());
        backdrop::new_track();
        if let Some(b) = &self.taskbar { b.stale(); }
        let big = self.big_art(raw).map(|b| (b.1.clone(), b.2, b.3));
        if let Some(b) = &big { self.paint(b.1, b.2); }
        let art = big.map(|b| b.0).or_else(|| self.arts.get(&raw.art).cloned().flatten());
        ui.set_now(Track { has_art: art.is_some(), art: art.unwrap_or_default(), ..row_of(raw) });
        self.want_big(raw);
        if !raw.wave.is_empty() {
            let link = raw.link.clone();
            media::wave(raw.wave.clone(), move |w| on_ui(move |s| if let (Some(w), Some(ui), true) = (w, s.ui.upgrade(), s.link == link) { ui.set_wave(Image::from_rgba8(w)); ui.set_has_wave(true); }));
        }
    }

    /// Прошлый трек уже на экране, пусть он будет и в карточке Windows.
    fn card(&self) {
        let (Some(c), Some((id, i))) = (&self.controls, self.playing) else { return };
        let Some(t) = self.all[id].found.tracks.as_ref().and_then(|t| t.get(i)) else { return };
        c.track(&t.title, &t.artist, &t.art.replace("-large.", "-t500x500."));
        c.playing(false);
    }

    fn toggle(&mut self) {
        if self.gate > 0 { return }
        match self.playing {
            Some((id, i)) if self.resume.is_some() => { self.begin(id, i); }
            Some(_) => self.js("cmd.toggle()".into()),
            None => if let Some(&id) = self.pages.iter().flatten().next().and_then(|r| r.ids.first()) { self.start(id) },
        }
    }

    fn seek(&mut self, ms: f64) {
        let Some(ui) = self.ui.upgrade().filter(|_| self.playing.is_some() && ms.is_finite()) else { return };
        let ms = ms.clamp(0.0, self.duration.max(0.0));
        if self.resume.is_none() { return self.js(format!("cmd.seek({ms})")) }
        (self.resume, self.position) = (Some(ms), ms);
        if self.duration > 0.0 { ui.set_progress((ms / self.duration) as f32); }
        ui.set_time_now(clock(ms));
    }

    fn big_art(&self, t: &RawTrack) -> Option<&(String, Image, slint::Color, slint::Color)> { self.big.iter().find(|b| b.0 == t.art) }

    fn want_big(&mut self, t: &RawTrack) {
        if t.art.is_empty() || self.big_art(t).is_some() { return }
        let key = t.art.clone();
        media::cover(t.art.replace("-large.", "-t500x500."), true, move |c| on_ui(move |s| {
            let Some(c) = c else { return };
            if s.big.iter().any(|b| b.0 == key) { return }
            s.big.push_back((key.clone(), Image::from_rgba8(c.pixels), c.tint, c.accent));
            if s.big.len() > 8 { s.big.pop_front(); }
            let current = s.playing.and_then(|(id, i)| s.track(id, i)).is_some_and(|t| t.art == key);
            if let (true, Some(ui)) = (current, s.ui.upgrade()) {
                let mut now = ui.get_now();
                now.art = s.big.back().unwrap().1.clone();
                now.has_art = true;
                ui.set_now(now);
                s.paint(c.tint, c.accent);
            }
            s.show_sides();
        }));
    }

    /// Соседние треки для большого плеера и заодно подготовка следующего в движке.
    fn show_sides(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let side = |s: &Self, at: Option<(usize, usize)>| at.and_then(|(id, i)| s.track(id, i)).map(|t| {
            let art = s.big_art(t).map(|b| b.1.clone());
            Track { has_art: art.is_some(), art: art.unwrap_or_default(), ..row_of(t) }
        }).unwrap_or_default();
        ui.set_after(side(self, self.coming()));
        ui.set_before(side(self, self.beside(false)));
    }

    /// Соседний трек списка, который можно включить.
    fn beside(&self, forward: bool) -> Option<(usize, usize)> {
        let d = self.deck.as_ref()?;
        let t = self.all[d.id].found.tracks.as_ref()?;
        let n = d.order.len();
        let ok = |at: &usize| t.get(d.order[*at]).is_some_and(|t| !t.blocked);
        let at = match (forward, self.prefs.repeat == 1) {
            (true, true) => (1..=n).map(|k| (d.at + k) % n).find(ok),
            (true, false) => (d.at + 1..n).find(ok),
            (false, _) => (0..d.at).rev().find(ok),
        }?;
        Some((d.id, d.order[at]))
    }

    /// Что заиграет следующим: очередь, потом список, потом похожее.
    fn coming(&self) -> Option<(usize, usize)> {
        self.queue.front().copied().or_else(|| self.beside(true)).or_else(|| {
            let id = self.radio?;
            self.all[id].found.tracks.as_ref()?.iter().position(|t| !t.blocked).map(|i| (id, i))
        })
    }

    fn step(&mut self, forward: bool) {
        if self.gate > 0 { return }
        if !forward {
            let back = self.beside(false).filter(|_| self.position <= 4000.0);
            return match back { Some((id, i)) => self.play(id, i), None => self.seek(0.0) };
        }
        while let Some((id, i)) = self.queue.pop_front() { if self.begin(id, i) || !self.web_ready { return } }
        match self.coming() {
            Some((id, i)) => self.play(id, i),
            None if self.playing.is_some() => self.say(t(if self.prefs.radio { "Looking for similar tracks, one moment" } else { "This is the last track" })),
            None => {}
        }
    }

    /// Список подходит к концу: заранее ищем похожее, чтобы музыка не прервалась и не пошла по кругу.
    fn look_ahead(&mut self) {
        let Some((id, i)) = self.playing else { return };
        if !self.prefs.radio || self.prefs.repeat != 0 || self.beside(true).is_some() { self.radio = None; return }
        let Some(t) = self.track(id, i).cloned() else { return };
        if t.id == 0 || (self.radio_for == t.id && self.radio.is_some()) { return }
        self.radio = None;
        self.radio_for = t.id;
        api::related(t.id, move |r| on_ui(move |s| {
            let list: Vec<RawTrack> = match r { Ok(l) => l, Err(e) => { log(format!("related: {e:?}")); s.radio_for = 0; return } };
            if s.radio_for != t.id { return }
            // Уже игравшее не повторяем. Если нового нет совсем, лучше повторить, чем замолчать.
            let fresh: Vec<RawTrack> = list.iter().filter(|x| !s.heard.contains(&x.id)).cloned().collect();
            let list = if fresh.iter().any(|t| !t.blocked) { fresh } else { list };
            if list.is_empty() { return }
            log(format!("radio: {} similar tracks", list.len()));
            let id = s.insert(Found { link: format!("radio:{}", t.id), name: tf("Similar to {}", &[&t.title]), cover: list[0].art.clone(), tracks: Some(list), ..Default::default() });
            s.radio = Some(id);
            s.ready_next();
        }));
    }

    fn ready_next(&mut self) {
        let next = self.coming();
        if let Some(t) = next.and_then(|(id, i)| self.track(id, i)).cloned() { self.want_big(&t); self.js(format!("cmd.prepare({})", serde_json::json!(t.link))); }
        if let Some(t) = self.beside(false).and_then(|(id, i)| self.track(id, i)).cloned() { self.want_big(&t); }
        self.show_sides();
    }

    fn event(&mut self, e: Event) {
        let Some(ui) = self.ui.upgrade() else { return };
        match e {
            Event::Ready => {
                self.web_ready = true;
                self.offline = false;
                self.js(format!("cmd.volume({:.4})", gain(ui.get_volume())));
                self.look_next();
                self.check_sign(false);
                // Проверки идут от имени выдуманного человека. Без входа начинает только группа gate.
                #[cfg(feature = "lab")]
                if let Some(u) = std::env::var("SC_AS_USER").ok().and_then(|v| v.parse().ok()).or((lab::on() && !lab::real() && !std::env::var("SC_EXAM").is_ok_and(|v| v == "gate")).then_some(7)){ if self.token_seen.is_empty() { self.token_seen = "lab".into(); self.unlock(); self.ask_home(); } self.ask_account(Some(u)); }
                self.settle_gate();
                if let Some((id, i)) = self.eager.take() { self.play(id, i); }
            }
            Event::Offline => {
                let first = !std::mem::replace(&mut self.offline, true);
                if self.gate > 0 { self.check_sign(false); self.settle_gate(); } else if first { self.say(explain(Fail::Net)); }
            }
            Event::Tracks { id, ok, tracks } => {
                self.looking = false;
                if id >= self.all.len() { return }
                if ok { let f = api::describe(&self.all[id].found.link, tracks); self.describe(id, f); } else { self.wanted = self.wanted.filter(|&w| w != id); self.edit(id, |s| s.state = 2); }
                self.look_next();
            }
            // Песня успела загрузиться уже после того, как плеер закрылся.
            Event::Play { .. } if self.gate > 0 => self.js("cmd.pause()".into()),
            Event::Play { link } if link == self.link => {
                self.stuck.stop();
                self.misses = 0;
                if let Some(p) = self.jump.take() { self.js(format!("cmd.seek({p})")); }
                self.sounding(true);
                ui.set_waiting(false);
                self.look_ahead();
                self.ready_next();
            }
            Event::Pause { link } if link == self.link => { self.sounding(false); self.remember(); }
            Event::Finish { link } if link == self.link => {
                ui.set_playing(false);
                if self.prefs.repeat == 2 { if let Some((id, i)) = self.playing { self.begin(id, i); } } else { self.step(true); }
            }
            Event::Error { link } if link == self.link => {
                self.stuck.stop();
                ui.set_playing(false);
                ui.set_waiting(false);
                self.misses += 1;
                // Один сломанный трек не должен останавливать весь список, но и листать без конца незачем.
                let more = self.misses < 4 && self.prefs.repeat != 2 && self.coming().is_some();
                self.say(t(if more { "This track does not play, turning on the next one" } else { "The track does not play. Try another one or check the internet connection" }));
                if more { self.step(true); }
            }
            Event::Pos { link, pos } if link == self.link => {
                self.position = pos;
                if self.duration > 0.0 { ui.set_progress((pos / self.duration) as f32); }
                ui.set_time_now(clock(pos));
            }
            #[cfg(feature = "lab")]
            Event::Level { level } => lab::bench::level(level),
            _ => {}
        }
    }

    fn sounding(&mut self, on: bool) {
        if let Some(ui) = self.ui.upgrade() { ui.set_playing(on); }
        if let Some(c) = &self.controls { c.playing(on); }
        if let Some(b) = &mut self.taskbar { b.playing(on); }
        backdrop::playing(on);
    }

    fn enqueue(&mut self, id: usize, i: usize) {
        if self.gate > 0 { return }
        if self.playing.is_none() { return self.play(id, i) }
        let Some(name) = self.track(id, i).map(|t| t.title.clone()) else { return };
        self.queue.push_back((id, i));
        self.say(&tf("Next: {}", &[&name]));
        self.ready_next();
    }

    /// Сердечко: трек остаётся в «Избранном» внутри плеера. В аккаунт SoundCloud ничего не пишется.
    fn collect(&mut self) { match self.current() { Some(t) => self.collect_track(t), None => self.say(t("Turn on a track first")) } }

    pub fn collect_track(&mut self, song: RawTrack) {
        let had = self.collected.iter().position(|c| c.link == song.link);
        let now = song.link == self.link;
        match had { Some(at) => { self.collected.remove(at); } None => self.collected.insert(0, song) }
        if !prefs::write("collected.json", &self.collected) { self.say(t("Could not save Favorites. Check the free space on the disk")) } else { self.say(t(if had.is_some() { "Removed from Favorites" } else { "Added to Favorites" })) }
        if let Some(ui) = self.ui.upgrade().filter(|_| now) { ui.set_collected(had.is_none()); }
        // Музыка при этом не сбивается: список сам переносит то, что играет.
        self.rebuild_mine();
    }

    // ---------- поиск ----------

    fn search(&mut self, q: String) {
        let Some(ui) = self.ui.upgrade() else { return };
        let q = q.trim().to_string();
        if q.is_empty() {
            self.hunt = Hunt { turn: self.hunt.turn + 1, model: self.hunt.model.clone(), ..Default::default() };
            self.hunt.model.set_vec(vec![]);
            ui.set_hunt(0); ui.set_hunt_busy(false); ui.set_hunt_note("".into()); ui.set_found_id(-1); ui.set_found_tracks(ModelRc::default());
            return;
        }
        // Ссылку вставили прямо в поиск: открываем её саму.
        if q.contains("soundcloud.com/") { if media::clean_link(&q).is_some() { ui.invoke_leave_search(); return self.add_text(&q) } }
        ui.set_screen(3);
        if q == self.hunt.words && self.hunt.fail.is_none() { return }
        // Прошлые находки остаются на экране, пока не придут новые: ничего не мигает.
        self.hunt = Hunt { words: q, tab: self.hunt.tab, turn: self.hunt.turn + 1, songs: self.hunt.songs, cards: std::mem::take(&mut self.hunt.cards), visible: self.hunt.visible, model: self.hunt.model.clone(), ..Default::default() };
        self.hunt_ask(false);
    }

    /// Спрашивает первую страницу открытой вкладки или следующую.
    fn hunt_ask(&mut self, more: bool) {
        let h = &mut self.hunt;
        let (tab, turn) = (h.tab, h.turn);
        if h.words.is_empty() || h.busy || (more && h.next[tab].is_none()) { return }
        h.busy = true;
        let next = if more { h.next[tab].take() } else { None };
        let words = h.words.clone();
        if let Some(ui) = self.ui.upgrade() { ui.set_hunt_busy(!more); }
        api::search(words, tab, next, move |r| on_ui(move |s| if s.hunt.turn == turn { s.hunt_got(tab, more, r) }));
    }

    fn hunt_got(&mut self, tab: usize, more: bool, r: Result<api::Hits, Fail>) {
        self.hunt.busy = false;
        match r {
            Err(Fail::Login) if self.renew_soon() => { self.hunt.fail = Some(Fail::Login); }
            Err(e) => { log(format!("search: {e:?}")); if more { return } (self.hunt.fail, self.hunt.asked[tab]) = (Some(e), true); if tab == 0 { self.hunt.songs = None; } else { self.hunt.cards[tab].clear(); } }
            Ok(hits) => {
                (self.hunt.fail, self.hunt.asked[tab]) = (None, true);
                self.hunt.next[tab] = hits.next;
                if tab == 0 {
                    let mut list = match self.hunt.songs { Some(id) if more => self.all[id].found.tracks.clone().unwrap_or_default(), _ => vec![] };
                    let had: HashSet<String> = list.iter().map(|t| t.link.clone()).collect();
                    list.extend(hits.tracks.into_iter().filter(|t| !had.contains(&t.link)));
                    match self.hunt.songs {
                        // Список мог уже играть: продолжаем его, а не заводим новый.
                        Some(id) if more => self.relist(id, list),
                        _ => { let cover = list.first().map(|t| t.art.clone()).unwrap_or_default(); self.hunt.songs = if list.is_empty() { None } else { Some(self.insert(Found { link: "search:".into(), name: tf("Search: {}", &[&self.hunt.words]), cover, tracks: Some(list), ..Default::default() })) }; }
                    }
                } else {
                    let ids: Vec<usize> = hits.cards.into_iter().map(|f| self.insert(f)).collect();
                    if !more { self.hunt.cards[tab].clear(); }
                    for id in ids { if !self.hunt.cards[tab].contains(&id) { self.hunt.cards[tab].push(id); } }
                    self.mark();
                }
            }
        }
        self.hunt_show(tab, more);
        // Пока ждали ответ, могли открыть другую вкладку.
        if self.hunt.tab != tab && !self.hunt.asked[self.hunt.tab] { self.hunt_ask(false); }
    }

    fn hunt_show(&mut self, tab: usize, more: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        // Песни готовим, даже если пока открыта другая вкладка: вернутся, а они уже на месте.
        if tab == 0 {
            ui.set_found_id(self.hunt.songs.map_or(-1, |i| i as i32));
            ui.set_found_tracks(self.hunt.songs.map_or_else(ModelRc::default, |i| ModelRc::from(self.all[i].rows.clone())));
        }
        if tab != self.hunt.tab { return }
        ui.set_hunt_busy(self.hunt.busy);
        ui.set_hunt_note(match self.hunt.fail { Some(e) => explain(e), None => t("Nothing was found. Check the spelling or look on another tab") }.into());
        if tab == 0 { self.load_arts(); } else {
            let rows: Vec<Shelf> = self.hunt.cards[tab].iter().map(|&i| self.all[i].row.clone()).collect();
            let old = self.hunt.model.row_count();
            if more && rows.len() >= old { for r in rows.into_iter().skip(old) { self.hunt.model.push(r); } } else { self.hunt.model.set_vec(rows); }
            ui.set_found_cards(ModelRc::from(self.hunt.model.clone()));
            let (a, z) = self.hunt.visible;
            self.hunt_cards(a, z.max(a + 12));
        }
        if !more { ui.invoke_hunt_top(); }
    }

    fn hunt_tab(&mut self, i: usize) {
        if i > 3 || i == self.hunt.tab { return }
        self.hunt.tab = i;
        if let Some(ui) = self.ui.upgrade() { ui.set_hunt(i as i32); }
        if self.hunt.asked[i] || self.hunt.busy { self.hunt_show(i, false); if self.hunt.busy { if let Some(ui) = self.ui.upgrade() { ui.set_hunt_busy(true); } } } else { self.hunt.cards[i].clear(); self.hunt.fail = None; self.hunt_ask(false); self.hunt_show(i, false); }
    }

    fn hunt_cards(&mut self, a: usize, z: usize) {
        self.hunt.visible = (a, z);
        let ids: Vec<usize> = self.hunt.cards[self.hunt.tab].iter().copied().skip(a).take(z.saturating_sub(a)).collect();
        for id in ids { self.thumb(id); }
    }

    // ---------- библиотека ----------

    fn save(&mut self) {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let all: Vec<String> = self.library.iter().map(|&i| &self.all[i].found).map(|f| [&f.link, &f.name, &f.author, &f.cover].map(|s| clean(s)).join("\t")).collect();
        if std::fs::write(prefs::beside("links.txt"), all.join("\n")).is_err() { self.say(t("Could not save the library. Check the free space on the disk")) }
    }

    fn keep(&mut self, id: usize) {
        if !self.library.contains(&id) { self.library.push(id); self.save(); }
        self.rebuild_mine();
        self.say(t("Added to My Music"));
    }

    fn drop_shelf(&mut self, id: usize) {
        self.library.retain(|&i| i != id);
        self.save();
        self.rebuild_mine();
        self.say(t("Removed from My Music"));
    }

    pub fn add_text(&mut self, text: &str) {
        if self.gate > 0 { return }
        let Some(link) = media::clean_link(text) else { return self.say(t("Copy a SoundCloud link and try again")) };
        let id = self.insert(Found { link, ..Default::default() });
        if let Some(ui) = self.ui.upgrade() { if ui.get_screen() == 3 { ui.invoke_leave_search(); } }
        // Просто открываем. Сохранить в «Мою музыку» можно кнопкой, случайная ссылка там не нужна.
        match self.row_with(id) { Some((ids, at)) => self.open(ids, at, false), None => self.open_alone(id) }
    }

    // ---------- вход ----------

    fn browser(&self, url: &str, place: wry::Rect) -> Option<wry::WebView> {
        let ui = self.ui.upgrade()?;
        let mut ctx = wry::WebContext::new(Some(profile_dir()));
        let made = wry::WebViewBuilder::new_with_web_context(&mut ctx).with_url(if lab::on() && !lab::real() { "about:blank" } else { url }).with_bounds(place).with_visible(false).with_focused(false)
            .with_additional_browser_args(BROWSER).with_initialization_script(&DOOR.replace("$BASE", &{ let c = ui.get_now_tint().darker(0.35); format!("rgb({},{},{})", c.red(), c.green(), c.blue()) }))
            .with_ipc_handler(|r| if r.body() == "form" { on_ui(|s| s.show_door()); })
            // Вход через Apple, Google и Facebook идёт во всплывающем окне. Без обработчика wry его молча блокирует.
            .with_new_window_req_handler(|url, _| {
                log(format!("popup {}", url.split('?').next().unwrap_or_default()));
                if url.starts_with("https://") || url == "about:blank" { wry::NewWindowResponse::Allow } else { wry::NewWindowResponse::Deny }
            })
            .build_as_child(&ui.window().window_handle());
        made.map_err(|e| log(format!("browser: {e}"))).ok()
    }

    /// Форма входа SoundCloud в карточке плеера. Профиль тот же, что у звука, поэтому вход запоминается. Пароль плеер не видит.
    pub fn open_door(&mut self) {
        // Полоске и маленькому окошку форма не по размеру: там только кнопка.
        let Some(ui) = self.ui.upgrade().filter(|u| self.gate == 2 && u.get_form() < 2) else { return };
        if self.door.is_some() { return }
        self.end_renew();
        ui.set_gate_lost(false);
        ui.set_gate_why("".into());
        ui.set_door(1);
        self.door = self.browser(SIGN_IN, door_bounds(&ui));
        if self.door.is_none() { ui.set_door(0); ui.set_gate_why(t("The sign-in form did not open. Restart the player").into()); return ui.set_gate_lost(true) }
        let since = Instant::now();
        let asked = std::cell::Cell::new(false);
        self.door_timer.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || { with(|s| {
            s.check_sign(true);
            let waiting = s.door.is_some() && s.ui.upgrade().is_some_and(|u| u.get_door() == 1);
            // Формы долго нет: может, пропал интернет. Тогда говорим об этом прямо.
            if waiting && since.elapsed().as_secs() >= if lab::on() { 2 } else { 7 } && !asked.replace(true) { api::reach(|ok| if !ok { on_ui(|s| s.door_lost()) }); }
            // Форма так и не нашлась: сайт мог её переделать. Лучше показать страницу как есть, чем пустоту.
            if s.door.is_some() && since.elapsed().as_secs() > 15 && s.ui.upgrade().is_some_and(|u| u.get_door() == 1) { if let Some(w) = &s.door { let _ = w.evaluate_script("window.scOpen&&scOpen()"); } s.show_door(); }
        }); });
    }

    /// До SoundCloud не достучаться: вместо пустой формы причина и кнопка.
    fn door_lost(&mut self) {
        let Some(ui) = self.ui.upgrade().filter(|u| self.gate == 2 && u.get_door() != 2) else { return };
        self.close_door();
        ui.set_gate_lost(true);
    }

    /// Закрывает плеер, пока человек не войдёт. `note`: почему пришлось входить снова.
    fn lock(&mut self, note: &str) {
        self.gate = 2;
        if self.playing.is_some() && self.ui.upgrade().is_some_and(|u| u.get_playing() || u.get_waiting()) { self.stuck.stop(); self.js("cmd.pause()".into()); self.sounding(false); }
        self.eager = None;
        if self.prefs.member { self.prefs.member = false; self.remember(); }
        self.unpop();
        self.frame_end(false);
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_waiting(false);
        ui.set_home_busy(false);
        ui.set_gate_note(note.into());
        ui.set_gate(2);
        ui.set_message("".into());
        ui.invoke_shut();
        // Создание браузера само крутит очередь событий, поэтому не сейчас, а сразу после.
        Self::door_soon(Instant::now());
    }

    fn door_soon(since: Instant) {
        slint::Timer::single_shot(Duration::from_millis(40), move || soon(move |s| {
            if s.leaving && since.elapsed().as_secs() < 4 && s.web.as_ref().is_some_and(|w| !cookie(w).is_empty()) { return Self::door_soon(since) }
            s.leaving = false;
            if s.ui.upgrade().is_some_and(|u| !u.get_gate_lost()) { s.open_door(); }
        }));
    }

    fn unlock(&mut self) {
        self.gate = 0;
        if !self.prefs.member { self.prefs.member = true; self.remember(); }
        self.close_door();
        if let Some(ui) = self.ui.upgrade() { ui.set_gate_lost(false); ui.set_gate_note("".into()); ui.set_gate(0); }
    }

    /// Браузер проснулся, и вход уже проверен: либо он есть, либо нужна форма.
    fn settle_gate(&mut self) { if self.token_seen.is_empty() && self.gate != 2 { self.lock(""); } }

    /// Окно стало меньше или больше: полоске форма не помещается, а большому окну нужна.
    fn fit_gate(&mut self) {
        if self.gate != 2 { return }
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_form() == 2 { self.close_door(); } else if self.door.is_none() && !ui.get_gate_lost() { slint::Timer::single_shot(Duration::from_millis(30), || soon(|s| s.open_door())); }
    }

    pub fn show_door(&mut self) {
        let (Some(w), Some(ui)) = (&self.door, self.ui.upgrade()) else { return };
        ui.set_door(2);
        let _ = (w.set_bounds(door_bounds(&ui)), w.set_visible(true), w.focus());
    }

    pub fn close_door(&mut self) {
        self.door_timer.stop();
        self.door = None;
        if let Some(ui) = self.ui.upgrade() { ui.set_door(0); }
    }

    /// Вход у SoundCloud живёт около суток. Невидимая страница продлевает его так же, как это делает сам сайт.
    /// Возвращает true, если продление началось и вопрос стоит повторить позже.
    fn renew_soon(&mut self) -> bool {
        if self.renewing { return true }
        if self.token_seen.is_empty() || self.renewed.is_some_and(|r| r.elapsed().as_secs() < 600) { return false }
        self.renewed = Some(Instant::now());
        self.renewing = true;
        log("renewing the sign-in");
        // Создание браузера само крутит очередь событий, поэтому не сейчас, а сразу после.
        slint::Timer::single_shot(Duration::from_millis(30), || soon(|s| {
            if !s.renewing { return }
            s.renew = s.browser(HOME, wry::Rect { position: wry::dpi::PhysicalPosition::new(0, 0).into(), size: wry::dpi::PhysicalSize::new(1, 1).into() });
            let since = Instant::now();
            s.renew_timer.start(slint::TimerMode::Repeated, Duration::from_millis(700), move || { with(|s| {
                let fresh = s.renew.as_ref().map(cookie).filter(|c| !c.is_empty() && *c != s.token_seen);
                if fresh.is_none() && since.elapsed().as_secs() < if lab::on() { 3 } else { 25 } { return }
                s.end_renew();
                match fresh { Some(t) => { log("the sign-in is renewed"); s.signed_in(t) } None => { s.signed_out(); s.lock(explain(Fail::Login)); } }
                // Повторяем то, что сорвалось.
                for id in std::mem::take(&mut s.late) { s.load(id); }
                if s.hunt.fail == Some(Fail::Login) { s.hunt.fail = None; s.hunt_ask(false); }
            }); });
        }));
        true
    }

    fn end_renew(&mut self) { self.renew_timer.stop(); (self.renew, self.renewing) = (None, false); }

    fn signed_in(&mut self, token: String) {
        self.token_seen = token.clone();
        self.unlock();
        api::set_token(Some(token));
        self.ask_account(None);
        self.ask_home();
    }

    fn signed_out(&mut self) {
        self.signed = false;
        // Этот вход больше не годится: пока браузер помнит его же, снова не пробуем.
        self.refused = std::mem::take(&mut self.token_seen);
        api::set_token(None);
        self.account.clear();
        if let Some(ui) = self.ui.upgrade() { ui.set_user("".into()); }
        self.rebuild_mine();
        self.home_away();
    }

    /// Чужому глазу полки прошлого аккаунта ни к чему.
    fn home_away(&mut self) { self.got_home(Ok(vec![])); }

    /// Выход из аккаунта: стираем всё, что браузер помнит о входе. Свои плейлисты и избранное остаются.
    pub fn sign_out(&mut self) {
        if let Some(w) = &self.web { if let Err(e) = w.clear_all_browsing_data() { log(format!("sign out: {e}")); } }
        self.end_renew();
        self.renewed = None;
        self.signed_out();
        self.leaving = true;
        self.lock(t("You are signed out"));
    }

    /// Вход хранит сам браузер. Плеер берёт его оттуда при запуске и держит только в памяти.
    fn check_sign(&mut self, at_door: bool) {
        let Some(token) = (if at_door { self.door.as_ref() } else { self.web.as_ref() }).map(cookie) else { return };
        if token.is_empty() || token == self.token_seen || token == self.refused { return }
        self.signed_in(token);
    }

    fn ask_account(&mut self, user: Option<u64>) {
        // Ответ мог прийти уже после выхода или смены аккаунта: чужой музыке в плеере не место.
        let asked_as = self.token_seen.clone();
        api::account(user, move |r| on_ui(move |s| if user.is_some() || s.token_seen == asked_as { s.got_account(r) }));
    }

    fn got_account(&mut self, r: Result<Account, Fail>) {
        match r {
            Err(Fail::Login) if self.renew_soon() => {}
            Err(e) => {
                log(format!("account: {e:?}"));
                if e == Fail::Login { self.signed_out(); self.lock(explain(e)); } else { self.say(explain(e)); }
            }
            Ok(a) => {
                log(format!("account: {}", a.sections.iter().map(|s| s.items.len().to_string()).collect::<Vec<_>>().join("+")));
                self.signed = true;
                self.account = a.sections.into_iter().map(|s| (s.title, s.items.into_iter().map(|f| self.insert(f)).collect())).collect();
                if let Some(ui) = self.ui.upgrade() { ui.set_user(if a.name.trim().is_empty() { t("Account") } else { &a.name }.into()); }
                self.rebuild_mine();
            }
        }
    }

    fn refresh(&mut self) {
        self.say(t("Refreshing"));
        // Плейлисты могли измениться на сайте: при следующем открытии прочитаем их заново.
        for id in 0..self.all.len() {
            if self.all[id].row.state != 1 || self.in_use(id) || !self.all[id].found.link.starts_with("https://") { continue }
            self.all[id].found.tracks = None;
            self.edit(id, |s| s.state = 0);
        }
        self.load_near();
        self.ask_home();
        self.ask_account(None);
    }

    // ---------- вид ----------

    pub fn apply_look(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let p = &self.prefs;
        ui.set_volume(p.volume); ui.set_shade(p.shade); ui.set_shuffle(p.shuffle); ui.set_repeat(p.repeat); ui.set_radio(p.radio); ui.set_pulse(p.pulse); ui.set_on_top(p.on_top); ui.set_behind(p.behind); ui.set_lang(p.lang.as_str().into());
        let festive = p.snow.unwrap_or_else(system::holidays);
        ui.set_festive(festive); ui.set_snow(match p.snow { None => 0, Some(true) => 1, Some(false) => 2 });
        backdrop::snow(festive && !p.light, false);
        ui.set_snowfall(p.snowfall); ui.set_snow_density(p.snow_density);
        backdrop::fall(stage::Fall { much: p.snowfall, thick: p.snow_density });
        ui.global::<Look>().set_light(p.light);
        ui.set_busy_backdrop(matches!(p.backdrop, backdrop::Kind::Picture(_) | backdrop::Kind::Video(_)));
        backdrop::listen(p.pulse);
        let scene = if p.light { backdrop::Kind::Off } else { p.backdrop.clone() };
        // Сначала кадр, потом картинка: иначе она мелькнула бы с чужим.
        self.aim(false);
        backdrop::set(scene);
        let p = &self.prefs;
        use backdrop::Kind::*;
        let file = match &p.backdrop { Picture(f) | Video(f) => Some(f), _ => None };
        let at = |i: Option<usize>| i.map_or(-1, |i| i as i32);
        ui.set_engine_on(at(self.walls.iter().position(|w| Some(&w.file) == file)));
        ui.set_own_on(at(p.media.iter().position(|m| Some(m) == file).map(|i| i + 1)));
        let scenes = backdrop::Kind::scenes();
        ui.set_wall_on(match &p.backdrop { Off => 0, Mine => scenes.len() as i32 + 1, k => at(scenes.iter().position(|s| s == k).map(|i| i + 1)) });
    }

    pub fn set_backdrop(&mut self, k: backdrop::Kind) {
        self.frame_end(false);
        self.prefs.backdrop = k;
        self.prefs.light = false;
        self.apply_look();
        self.remember();
    }

    fn pick_wall(&mut self, i: i32) {
        let scenes = backdrop::Kind::scenes();
        self.set_backdrop(match i as usize { 0 => backdrop::Kind::Off, i if i <= scenes.len() => scenes[i - 1].clone(), i if i == scenes.len() + 1 && self.custom.scene.is_some() => backdrop::Kind::Mine, _ => return });
    }

    fn next_scene(&mut self) {
        let mut all = backdrop::Kind::scenes().to_vec();
        if self.custom.scene.is_some() { all.push(backdrop::Kind::Mine); }
        all.push(backdrop::Kind::Off);
        let at = all.iter().position(|k| *k == self.prefs.backdrop).map_or(0, |i| (i + 1) % all.len());
        self.set_backdrop(all[at].clone());
        self.say(t(all[at].title()));
    }

    fn set_sleep(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.sleep_for(match ui.get_sleep_min() { 0 => 15, 1..=15 => 30, 16..=30 => 60, _ => 0 });
    }

    pub fn sleep_for(&mut self, min: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let min = min.clamp(0, 600);
        ui.set_sleep_min(min);
        if min == 0 { self.sleep_timer.stop(); return self.say(t("The sleep timer is off")) }
        self.say(&tf("The music will stop in {} min", &[&min]));
        self.sleep_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(min as u64 * 60), || soon(|s| if let Some(ui) = s.ui.upgrade() { ui.set_sleep_min(0); if ui.get_playing() { s.toggle(); } }));
    }

    fn flip_shuffle(&mut self) {
        self.prefs.shuffle = !self.prefs.shuffle;
        if let Some((id, i)) = self.deck.as_ref().and_then(|d| Some((d.id, *d.order.get(d.at)?))) { self.deal(id, i, true); }
        self.say(t(if self.prefs.shuffle { "Shuffle is on" } else { "Playing in order" }));
        self.apply_look(); self.look_ahead(); self.ready_next(); self.remember();
    }

    pub fn set_repeat(&mut self, n: i32) {
        self.prefs.repeat = n.rem_euclid(3);
        self.say(t(["Repeat is off", "Repeating the list", "Repeating the track"][self.prefs.repeat as usize]));
        self.apply_look(); self.look_ahead(); self.ready_next(); self.remember();
    }

    /// Запоминаем, где и какого размера окно. Развёрнутое и свёрнутое не в счёт.
    pub fn keep_window(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let w = ui.window();
        self.prefs.maximized = w.is_maximized();
        if w.is_maximized() || w.is_minimized() || w.is_fullscreen() { return }
        let (p, s) = (w.position(), w.size());
        self.prefs.window = Some((p.x, p.y, s.width, s.height));
    }

    /// Размер окна одной кнопкой: обычное, столбик или полоска.
    pub fn fit(&mut self, to: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let w = ui.window();
        let k = w.scale_factor();
        if to != 0 && ui.get_form() == 0 && !w.is_maximized() { self.roomy = Some(w.size()); }
        ui.set_panel(false);
        if ui.get_wide() { ui.invoke_go_wide(false); }
        if w.is_maximized() { w.set_maximized(false); }
        let size = match to { 0 => self.roomy.unwrap_or(slint::PhysicalSize::new((1180.0 * k) as u32, (780.0 * k) as u32)), 1 => slint::PhysicalSize::new((340.0 * k) as u32, (820.0 * k) as u32), _ => slint::PhysicalSize::new((420.0 * k) as u32, (72.0 * k) as u32) };
        w.set_size(size);
        system::keep_on_screen(&ui, size.width as i32, size.height as i32);
    }

    /// Windows попросила превью свёрнутого окна.
    pub fn preview(&mut self, w: u32, h: u32, full: bool) {
        let (Some(ui), Some(bar)) = (self.ui.upgrade(), &self.taskbar) else { return };
        match ui.window().take_snapshot() { Ok(shot) => bar.picture(&shot, w, h, full), Err(e) => return log(format!("preview: {e}")) }
        // Пока на превью смотрят, оно живое. Отвели курсор: запросов больше нет, и работа прекращается сама.
        if self.prefs.behind { self.preview_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(160), || soon(|s| if let Some(b) = &s.taskbar { b.stale(); })); }
    }

    pub fn pick_lang(&mut self, code: &str) {
        self.prefs.lang = code.into();
        lang::choose(code);
        self.unpop();
        self.relabel();
        self.remember();
    }

    /// Язык сменился: заново подписываем то, что плеер назвал сам.
    fn relabel(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if let Some(id) = self.plus { self.edit(id, |s| s.title = t("New playlist").into()); }
        for id in 0..self.all.len() { if let Some(l) = self.all[id].found.tracks.clone() { self.fill(id, l); } }
        self.rebuild_mine();
        self.show_home();
        self.ask_home();
        if self.signed { self.ask_account(None); }
        if let Some(b) = &self.taskbar { b.refresh(); }
        if ui.get_panel() { self.panel_opened(); }
        self.apply_look();
    }

    /// Интернет пропадал: пробуем снова сами, без сообщений и кнопок.
    fn heal(&mut self) {
        if !self.web_ready { self.js("location.reload()".into()); }
        if self.gate == 0 && self.home.is_empty() && self.ui.upgrade().is_some_and(|u| !u.get_home_busy()) { self.ask_home(); }
    }
}

/// Оба окна браузера делят один профиль, поэтому и настройки у них обязаны быть одинаковыми.
/// Мультимедийными клавишами управляет сам плеер, иначе Windows показывала бы два источника звука.
const BROWSER: &str = "--disable-features=msWebOOUI,msPdfOOUI,HardwareMediaKeyHandling --autoplay-policy=no-user-gesture-required";

fn engine() -> std::borrow::Cow<'static, [u8]> {
    #[cfg(feature = "lab")]
    if lab::on() { return lab::engine().into() }
    include_bytes!("../assets/engine.html").as_slice().into()
}

fn profile_dir() -> PathBuf {
    // Проверки идут в своём профиле и не трогают вход пользователя.
    if let Some(p) = std::env::var_os("SC_PROFILE") { return p.into() }
    own_dir(&std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir))
}

/// Раньше плеер назывался sc-player. Профиль переезжает вместе с входом, а если он занят, остаётся на старом месте до следующего раза.
fn own_dir(base: &std::path::Path) -> PathBuf {
    let (new, old) = (base.join("lullaby-sc"), base.join("sc-player"));
    if !new.exists() && old.is_dir() && std::fs::rename(&old, &new).is_err() { return old }
    new
}

/// Под шапкой карточки, которую рисует сам плеер.
fn door_bounds(ui: &App) -> wry::Rect {
    wry::Rect {
        position: wry::dpi::LogicalPosition::new(ui.get_door_x() as f64 + 8.0, ui.get_door_y() as f64 + 58.0).into(),
        size: wry::dpi::LogicalSize::new((ui.get_door_w() as f64 - 16.0).max(50.0), (ui.get_door_h() as f64 - 66.0).max(50.0)).into(),
    }
}

fn cookie(w: &wry::WebView) -> String {
    #[cfg(feature = "lab")]
    if lab::on() { let _ = w; return lab::COOKIE.lock().unwrap().clone() }
    let jar = w.cookies_for_url(HOME).unwrap_or_default();
    jar.iter().find(|c| c.name() == "oauth_token").map(|c| c.value().trim_matches('"').to_string()).unwrap_or_default()
}

/// Оставляет от страницы только форму входа и говорит, когда она готова.
const DOOR: &str = r#"(() => {
  if (window !== top || location.hostname !== 'soundcloud.com') return;
  const s = document.createElement('style'), form = 'iframe[src*="web-auth"]';
  s.textContent = `html,body{background:$BASE!important;overflow:hidden!important}body *{visibility:hidden!important}${form}{visibility:visible!important;position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;max-width:none!important;max-height:none!important;margin:0!important;border:0!important;z-index:2147483647!important}[data-sc-way]{transform:none!important;translate:none!important;scale:none!important;filter:none!important;backdrop-filter:none!important;perspective:none!important;contain:none!important;container-type:normal!important;will-change:auto!important;animation:none!important;transition:none!important;opacity:1!important;clip-path:none!important}`;
  const put = () => { if (!s.isConnected && !window.scBare) (document.head || document.documentElement)?.append(s); };
  window.scOpen = () => { window.scBare = true; s.remove(); };
  // Сдвинутый или уменьшенный родитель утащил бы форму за собой, поэтому весь путь до неё выпрямляем.
  const straighten = f => { for (let e = f.parentElement; e; e = e.parentElement) e.toggleAttribute('data-sc-way', !window.scBare); };
  let told = false;
  put();
  setInterval(() => { put(); const f = document.querySelector(form); if (f) straighten(f); if (f && !told && f.clientHeight > 100) { told = true; setTimeout(() => window.ipc.postMessage('form'), 400); } }, 100);
})()"#;

fn start_sound(ui: &App) -> Result<wry::WebView, Box<dyn std::error::Error>> {
    let mut ctx = wry::WebContext::new(Some(profile_dir()));
    let handle = ui.window().window_handle();
    let builder = wry::WebViewBuilder::new_with_web_context(&mut ctx)
        .with_custom_protocol("engine".into(), |_, _| {
            wry::http::Response::builder().header("Content-Type", "text/html; charset=utf-8").body(engine()).unwrap()
        })
        .with_url("engine://localhost/")
        .with_ipc_handler(|req| {
            let body = req.body().clone();
            if !body.contains("\"pos\"") && !body.contains("\"level\"") { log(format!("event {}", body.chars().take(160).collect::<String>())); }
            // Через очередь: событие может прийти, пока состояние уже занято.
            match serde_json::from_str::<Event>(&body) { Ok(e) => on_ui(move |s| s.event(e)), Err(e) => log(format!("bad event: {e}")) }
        })
        .with_autoplay(true)
        .with_additional_browser_args(BROWSER)
        .with_focused(false)
        .with_bounds(wry::Rect { position: wry::dpi::PhysicalPosition::new(0, 0).into(), size: wry::dpi::PhysicalSize::new(1, 1).into() });
    Ok(builder.build_as_child(&handle)?)
}

/// Если прошлый запуск ещё закрывается, WebView2 отвечает «занято» и помнит отказ до конца процесса.
/// Повторять внутри того же процесса бесполезно, поэтому плеер перезапускает сам себя.
fn launch_sound(ui: &App, started: std::time::Instant) {
    let tries: u32 = std::env::var("SC_RETRY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let fake = std::env::var_os("SC_BUSY").is_some() && tries < 3;
    let e = match if fake { Err("проверка отказа".into()) } else { start_sound(ui) } {
        Ok(w) => {
            soon(move |s| { s.web = Some(w); if tries == 3 { s.lock(t("Your previous sign-in is busy with another copy of the player. Restart the computer or sign in again")); } });
            return log(format!("sound engine {} ms", started.elapsed().as_millis()));
        }
        Err(e) => e,
    };
    log(format!("webview: {e}"));
    if tries >= 3 { return soon(|s| {
        s.lock("");
        // Без WebView2 не будет ни формы, ни звука. В Windows 11 он есть всегда, в старой Windows 10 его могли не поставить.
        let why = if wry::webview_version().is_err() { t("Windows is missing the Microsoft WebView2 component. Install it from microsoft.com and open the player again") } else { t("The sound did not start. Close the player and open it again") };
        if let Some(ui) = s.ui.upgrade() { ui.set_gate_why(why.into()); ui.set_gate_lost(true); }
    }) }
    slint::Timer::single_shot(Duration::from_millis(900), move || {
        let again = std::env::current_exe().and_then(|exe| {
            let mut c = std::process::Command::new(exe);
            // Последняя попытка идёт с запасным профилем: лучше музыка без входа, чем тишина.
            if tries == 2 { c.env("SC_PROFILE", profile_dir().with_extension("spare")); }
            c.env("SC_RETRY", (tries + 1).to_string()).spawn()
        });
        if again.is_ok() { let _ = slint::quit_event_loop(); }
    });
}

fn load_library(s: &mut State) {
    let saved = std::fs::read_to_string(prefs::beside("links.txt")).unwrap_or_default();
    let mut lines: Vec<Vec<String>> = saved.lines().map(|l| l.trim_end().split('\t').map(String::from).collect::<Vec<_>>()).filter(|p| media::clean_link(&p[0]).is_some()).collect();
    // Стартовый набор целиком подставила прошлая версия, пользователь его не выбирал.
    if STARTER.iter().all(|x| lines.iter().any(|l| l[0] == *x)) { lines.retain(|l| !STARTER.contains(&l[0].as_str())); }
    for l in lines {
        let at = |i: usize| l.get(i).cloned().unwrap_or_default();
        let id = s.insert(Found { link: at(0), name: at(1), author: at(2), cover: at(3), ..Default::default() });
        if !s.library.contains(&id) { s.library.push(id); }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    if std::env::args().any(|a| a == "--mcp") { mcp::serve(); return Ok(()) }
    #[cfg(feature = "lab")]
    if let Some(how) = std::env::args().skip_while(|a| a != "--fake-helper").nth(1) { lab::fake_claude(&how); return Ok(()) }
    #[cfg(feature = "lab")]
    if let Some(how) = std::env::args().skip_while(|a| a != "--fake-codex").nth(1) { lab::fake_codex(&how); return Ok(()) }
    #[cfg(feature = "lab")]
    if std::env::var("SC_EXAM").is_ok_and(|v| v == "setup") { return lab::installer::check() }
    if let Some(m) = setup::asked() { return setup::run(m) }
    let started = std::time::Instant::now();
    // Второй запуск просто показывает уже открытый плеер.
    let Some(lock) = system::claim() else { return Ok(()) };
    std::panic::set_hook(Box::new(|e| { let _ = std::fs::write(prefs::beside("crash.txt"), format!("lullaby-sc {}\n{e}\n", env!("CARGO_PKG_VERSION"))); log(format!("PANIC {e}")); }));
    api::warm();
    let ui = App::new()?;
    let model = Rc::new(VecModel::<Shelf>::default());
    ui.set_shelves(ModelRc::from(model.clone()));
    let mut p = prefs::read::<prefs::Prefs>("settings.json").unwrap_or_default().sane();
    #[cfg(feature = "lab")]
    if let Some(v) = std::env::var("SC_VOL").ok().and_then(|v| v.parse().ok()) { p.volume = v; }
    #[cfg(feature = "lab")]
    if lab::on() { p.lang = std::env::var("SC_LANG").unwrap_or("ru".into()); if p.snow.is_none() { p.snow = Some(false); } }
    lang::choose(&p.lang);
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    let old = std::mem::take(&mut p.layout);
    let fresh = !prefs::beside(custom::FILE).exists();
    let (mut own, note) = match custom::read() {
        Ok(Some(c)) => (c, None),
        // Прошлая версия хранила раскладку в настройках.
        Ok(None) => (custom::check(custom::Custom { layout: old, ..Default::default() }).unwrap_or_default(), None),
        // Испорченный файл откладываем в сторону, чтобы его можно было починить.
        Err(e) => { log(format!("custom: {e}")); let _ = std::fs::copy(prefs::beside(custom::FILE), prefs::beside("custom.broken.json")); (custom::check(Default::default()).unwrap_or_default(), Some(t("The build file is damaged, the standard look is on. A copy is in custom.broken.json"))) }
    };
    // Новая кнопка «В плейлист» появляется в своей раскладке один раз. Уберут: больше не вернётся.
    let taught = p.known < 1 && !fresh;
    if taught { layout::welcome_add(&mut own.layout); own = custom::check(own).unwrap_or_default(); }
    p.known = 1;
    match &p.backdrop {
        backdrop::Kind::Video(f) if f.to_string_lossy().contains("431960") => if let (true, Some(root)) = (p.engine.is_empty(), f.ancestors().nth(2)) { p.engine.push(root.into()); },
        backdrop::Kind::Video(f) | backdrop::Kind::Picture(f) => if !p.media.contains(f) && !p.engine.iter().any(|e| f.starts_with(e)) { p.media.push(f.clone()); },
        _ => {}
    }
    let shape = shape::Shape::new(&ui);
    STATE.with(|s| *s.borrow_mut() = Some(State {
        ui: ui.as_weak(), all: vec![], known: HashMap::new(), library: vec![], collected: prefs::read("collected.json").unwrap_or_default(), account: vec![],
        pages: [vec![], vec![]], seen: HashMap::new(), thumbs: VecDeque::new(), view: vec![], model, hunt: Hunt::default(), lists: lists::load(), frames: frame::load(), popped: lists::Pop::None, plus: None, last_put: None, deleted: None,
        web: None, web_ready: false, door: None, door_timer: slint::Timer::default(), renew: None, renew_timer: slint::Timer::default(), renewed: None, signed: false, gate: 0, refused: String::new(), leaving: false, renewing: false, token_seen: String::new(), looking: false, late: vec![],
        arts: HashMap::new(), big: VecDeque::new(), visible: (0, 12), playing: None, deck: None, queue: VecDeque::new(), radio: None, radio_for: 0, heard: HashSet::new(), wanted: None,
        link: String::new(), duration: 0.0, position: 0.0, seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1,
        prefs: p, shape, custom: custom::Custom::default(), unsaved: false, wrote: vec![], mood: (ui.get_now_tint(), ui.get_now_accent()), home: vec![], walls: vec![], walls_other: 0, asking: false, talk: own::Talk::default(),
        taskbar: None, preview_timer: slint::Timer::default(), controls: None, roomy: None, resume: None, jump: None, eager: None, misses: 0, offline: false, stuck: slint::Timer::default(),
        message_timer: slint::Timer::default(), settle: slint::Timer::default(), save_timer: slint::Timer::default(), sleep_timer: slint::Timer::default(),
    }));

    with(|s| {
        load_library(s);
        s.rebuild_mine();
        s.apply_custom(own);
        s.unsaved = taught;
        s.apply_look();
        s.load_last();
        // Кто входил раньше, видит плеер сразу, остальных встречает экран входа.
        if !s.prefs.member { s.gate = 1; ui.set_gate(1); }
        if let Some(n) = note { s.say(n); }
        let place = s.prefs.window.filter(|w| w.2 >= 100 && w.3 >= 40 && system::on_some_screen(w.0, w.1, w.2, w.3));
        if let (Some((x, y, w, h)), None) = (place, std::env::var_os("SC_AT")) { ui.window().set_position(slint::PhysicalPosition::new(x, y)); ui.window().set_size(slint::PhysicalSize::new(w, h)); }
        if s.prefs.maximized { ui.window().set_maximized(true); }
    });

    ui.on_play(|id, i| soon(move |s| s.play(id as usize, i as usize)));
    ui.on_enqueue(|id, i| soon(move |s| s.enqueue(id as usize, i as usize)));
    ui.on_toggle(|| soon(|s| s.toggle()));
    ui.on_next(|| soon(|s| s.step(true)));
    ui.on_prev(|| soon(|s| s.step(false)));
    ui.on_seek(|v| soon(move |s| s.seek(v as f64 * s.duration)));
    ui.on_set_volume(|v| soon(move |s| { s.js(format!("cmd.volume({:.4})", gain(v))); s.prefs.volume = v; s.remember(); }));
    ui.on_set_shuffle(|| soon(|s| s.flip_shuffle()));
    ui.on_set_repeat(|| soon(|s| { let n = s.prefs.repeat + 1; s.set_repeat(n); }));
    ui.on_set_sleep(|| soon(|s| s.set_sleep()));
    ui.on_collect(|| soon(|s| s.collect()));
    ui.on_moved_to(|_| soon(|s| s.moved()));
    ui.on_rows_shown(|a, b| soon(move |s| { s.visible = (a.max(0) as usize, b.max(0) as usize); s.load_arts(); }));
    ui.on_cards(|p, r, a, z| soon(move |s| s.cards(p as usize, r as usize, a.max(0) as usize, z.max(0) as usize)));
    ui.on_open_item(|p, r, c| soon(move |s| s.open_item(p as usize, r as usize, c as usize)));
    ui.on_start_item(|p, r, c| soon(move |s| s.start_item(p as usize, r as usize, c as usize)));
    ui.on_open_playing(|| soon(|s| s.open_playing()));
    ui.on_refresh(|| soon(|s| s.refresh()));
    ui.on_retry(|id| soon(move |s| { s.edit(id as usize, |x| x.state = 0); s.load(id as usize); }));
    ui.on_search(|q| soon(move |s| s.search(q.into())));
    ui.on_hunt_tab(|i| soon(move |s| s.hunt_tab(i as usize)));
    ui.on_hunt_more(|| soon(|s| s.hunt_ask(true)));
    ui.on_hunt_open(|i| soon(move |s| { let ids = s.hunt.cards[s.hunt.tab].clone(); if (i as usize) < ids.len() { s.open(ids, i as usize, true); } }));
    ui.on_hunt_start(|i| soon(move |s| if let Some(&id) = s.hunt.cards[s.hunt.tab].get(i as usize) { if s.playing.is_some_and(|p| p.0 == id) { s.toggle() } else { s.start(id) } }));
    ui.on_hunt_shown(|a, z| soon(move |s| s.hunt_cards(a.max(0) as usize, z.max(0) as usize)));
    ui.on_found_rows(|a, z| soon(move |s| if s.hunt.tab == 0 { s.hunt.visible = (a.max(0) as usize, z.max(0) as usize); s.load_arts(); }));
    ui.on_keep(|id| soon(move |s| s.keep(id as usize)));
    ui.on_drop_shelf(|id| soon(move |s| s.drop_shelf(id as usize)));
    ui.on_rename_list(|id| soon(move |s| { let at = s.middle(); s.pop(lists::Pop::Rename(id as usize), t("Playlist name"), vec![], at) }));
    ui.on_delete_list(|id| soon(move |s| s.delete_list(id as usize)));
    ui.on_paste(|| soon(|s| { let t = arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default(); s.add_text(&t); }));
    ui.on_message_do(|| soon(|s| s.message_action()));

    ui.on_pop_pick(|i| soon(move |s| s.pop_pick(i as usize)));
    ui.on_pop_name(|t| soon(move |s| s.pop_name(&t)));
    ui.on_pop_close(|| soon(|s| s.unpop()));
    ui.on_add_track(|id, i, x, y| soon(move |s| if let Some(t) = s.track(id as usize, i as usize).cloned() { s.ask_where(t, (x, y)) }));
    ui.on_row_menu(|id, i, x, y| soon(move |s| s.song_menu(id as usize, i as usize, (x, y - 34.0))));
    ui.on_add_now(|x, y| soon(move |s| match s.current() { Some(t) => s.ask_where(t, (x, y)), None => s.say(t("Turn on a track first")) }));
    ui.on_quick_add(|| soon(|s| s.quick_add()));

    let weak = ui.as_weak();
    ui.on_toned(move |t, a| { backdrop::colors(t, a); if let Some(ui) = weak.upgrade() { system::paint_title(&ui, t); } });
    // Окно назвало цвет ещё при создании, когда слушать было некому. Без этого фон остаётся чёрным, пока не попадётся цветная обложка.
    backdrop::colors(ui.get_want_tint(), ui.get_want_accent());
    ui.on_panel_opened(|| soon(|s| s.panel_opened()));
    ui.on_pick_wall(|i| soon(move |s| s.pick_wall(i)));
    ui.on_pick_engine(|i| soon(move |s| if let Some(f) = s.walls.get(i as usize).map(|w| w.file.clone()) { s.set_backdrop(backdrop::Kind::Video(f)) }));
    ui.on_set_shade(|v| soon(move |s| { s.prefs.shade = v; s.remember(); }));
    ui.on_set_fall(|much, thick| soon(move |s| s.set_fall(much, thick)));
    ui.on_frame_start(|| soon(|s| s.frame_start()));
    ui.on_frame_drag(|x, y| soon(move |s| s.frame_drag(x, y)));
    ui.on_frame_wheel(|by, x, y| soon(move |s| s.frame_wheel(by, x, y)));
    ui.on_frame_slide(|v| soon(move |s| s.frame_slide(v)));
    ui.on_frame_fit(|whole| soon(move |s| if whole { s.frame_whole() } else { s.frame_auto() }));
    ui.on_frame_end(|keep| soon(move |s| s.frame_end(keep)));
    ui.on_next_scene(|| soon(|s| s.next_scene()));
    ui.on_flip_radio(|| soon(|s| { s.prefs.radio = !s.prefs.radio; s.apply_look(); s.look_ahead(); s.ready_next(); s.remember(); }));
    ui.on_flip_pulse(|| soon(|s| { s.prefs.pulse = !s.prefs.pulse; s.apply_look(); s.remember(); }));
    ui.on_flip_top(|| soon(|s| { s.prefs.on_top = !s.prefs.on_top; s.apply_look(); s.remember(); }));
    ui.on_flip_behind(|| soon(|s| { s.prefs.behind = !s.prefs.behind; s.apply_look(); s.remember(); }));
    ui.on_flip_snow(|| soon(|s| { let on = !s.prefs.snow.unwrap_or_else(system::holidays); s.set_snow(on); }));
    ui.on_pick_lang(|c| soon(move |s| s.pick_lang(&c)));
    ui.on_fit(|n| soon(move |s| s.fit(n)));
    ui.on_flip_light(|| soon(|s| { s.prefs.light = !s.prefs.light; s.apply_look(); s.remember(); }));
    let weak = ui.as_weak();
    ui.on_fullscreen(move |on| if let (Some(ui), false) = (weak.upgrade(), lab::on()) { ui.window().set_fullscreen(on); });

    ui.on_pick_own(|i| soon(move |s| match (i as usize).checked_sub(1) { None => s.add_media(), Some(i) => if let Some(p) = s.prefs.media.get(i).cloned() { s.set_backdrop(backdrop::from_file(p)) } }));
    ui.on_drop_own(|i| soon(move |s| if i > 0 { s.drop_media(i as usize - 1) }));
    ui.on_engine_connect(|p| soon(move |s| s.connect_walls(&p)));
    ui.on_engine_folder(|| soon(|s| s.pick_walls()));
    ui.on_engine_more(|| soon(|s| s.show_walls(usize::MAX)));
    ui.on_engine_drop(|| soon(|s| s.drop_walls()));

    ui.on_own_key(|t, c, a, s| with(|st| st.key(&t, c, a, s)).unwrap_or(false));
    ui.on_run_own(|i| soon(move |s| if let Some(b) = s.custom.buttons.get(i as usize) { let run = b.run.clone(); s.run(&run); }));
    ui.on_custom_undo(|| soon(|s| s.custom_undo()));
    ui.on_custom_reset(|| soon(|s| s.custom_reset()));
    ui.on_helper_opened(|| soon(|s| s.helper_opened()));
    ui.on_helper_closed(|| soon(|s| s.helper_closed()));
    ui.on_helper_pick(|i| soon(move |s| s.helper_pick(i as usize)));
    ui.on_helper_check(|| soon(|s| s.helper_check()));
    ui.on_helper_connect(|a, k| soon(move |s| s.helper_connect(&a, &k)));
    ui.on_helper_site(|| soon(|s| s.helper_site()));
    ui.on_helper_change(|| soon(|s| s.helper_change()));
    ui.on_helper_copy(|| soon(|s| { let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(helper::recipe())).is_ok(); s.say(t(if ok { "The settings are copied" } else { "The clipboard is busy, try again" })); }));
    ui.on_helper_models(|x, y| soon(move |s| s.helper_models((x, y))));
    ui.on_helper_ask(|t| soon(move |s| s.helper_ask(&t)));
    ui.on_helper_stop(|| soon(|s| s.helper_stop()));

    ui.global::<Look>().on_arrange(|| soon(|s| if s.gate == 0 { s.shape.arrange(true) }));
    ui.on_arrange_start(|| soon(|s| if s.gate == 0 { s.shape.arrange(true) }));
    ui.on_arrange_done(|| soon(|s| s.shape.arrange(false)));
    ui.on_arrange_undo(move || soon(move |s| if s.shape.undo() { s.layout_changed() }));
    ui.on_arrange_preset(move |n| soon(move |s| { if let Some(ui) = s.ui.upgrade() { let narrow = shape::Shape::grid(&ui).narrow; s.shape.set(layout::preset(n, narrow)); s.layout_changed(); } }));
    ui.on_grab_down(|x, y| soon(move |s| s.shape.down(x, y)));
    ui.on_grab_move(|x, y| soon(move |s| s.shape.drag(x, y)));
    ui.on_grab_up(move || soon(move |s| if s.shape.up() { s.layout_changed() }));

    // Открываем после обработки клика: создание браузера само крутит очередь событий окна.
    ui.on_account(|x, y| soon(move |s| if s.signed { s.account_menu((x, y)) } else { s.refresh() }));
    ui.on_gate_again(|| slint::Timer::single_shot(Duration::from_millis(30), || soon(|s| s.open_door())));
    ui.on_gate_fit(|| soon(|s| s.fit_gate()));
    let weak = ui.as_weak();
    ui.on_resized(move || { if let Some(ui) = weak.upgrade() { let size = ui.window().size(); backdrop::size(size.width, size.height); soon(move |s| { s.shape.refresh(); s.keep_window(); if s.popped != lists::Pop::None { s.unpop(); } if let Some(w) = &s.door { let _ = w.set_bounds(door_bounds(&ui)); } }); } });

    stage::hook(ui.window());
    backdrop::start(ui.as_weak());
    // Невидимое окно фон не рисует, пока на него не посмотрят через панель задач.
    let (weak, rest) = (ui.as_weak(), slint::Timer::default());
    rest.start(slint::TimerMode::Repeated, Duration::from_millis(300), move || { let Some(ui) = weak.upgrade() else { return }; with(|s| {
        use backdrop::Sight::*;
        let small = ui.window().is_minimized();
        if let Some(b) = &mut s.taskbar { b.minimized(small); }
        let (covered, aside) = if lab::on() { (false, false) } else { system::watched(&ui) };
        let looked = s.prefs.behind && if small { s.taskbar.as_ref().is_some_and(|b| b.looked()) } else { covered && system::peeked() };
        backdrop::rest(if small || covered { if looked { Hidden } else { Asleep } } else if aside { Aside } else { Front });
    }); });
    let heal = slint::Timer::default();
    heal.start(slint::TimerMode::Repeated, Duration::from_secs(if lab::on() { 2 } else { 15 }), || { with(|s| s.heal()); });
    own::watch();

    // Сначала показываем окно, и только потом поднимаем звук.
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(60), move || {
        log(format!("window {} ms", started.elapsed().as_millis()));
        let Some(ui) = weak.upgrade() else { return };
        system::paint_title(&ui, ui.get_now_tint());
        let bar = system::Taskbar::new(&ui);
        soon(|s| s.taskbar = bar);
        match system::Controls::new(&ui) { Ok(c) => soon(|s| { s.controls = Some(c); s.card(); }), Err(e) => log(format!("media keys: {e}")) }
        launch_sound(&ui, started);
    });
    if let Some((x, y)) = std::env::var("SC_AT").ok().and_then(|v| v.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))) { ui.window().set_position(slint::PhysicalPosition::new(x, y)); }
    #[cfg(feature = "lab")]
    let _bench = (lab::bench::start(&ui), lab::exam::start(&ui));
    system::listen(&lock);
    ui.run()?;
    with(|s| s.save_all());
    // С этой минуты можно запускать новый плеер, даже если этот ещё закрывает звук.
    drop(lock);
    // WebView надо закрыть раньше окна.
    drop(STATE.with(|s| s.borrow_mut().take()));
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sign_in_moves_to_the_new_name() {
        let base = std::env::temp_dir().join(format!("lullaby-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sc-player/EBWebView")).unwrap();
        std::fs::write(base.join("sc-player/EBWebView/Cookies"), "вход").unwrap();
        // Пока файл открыт, Windows не даёт перенести папку: работаем со старой и ничего не теряем.
        let busy = std::fs::File::open(base.join("sc-player/EBWebView/Cookies")).unwrap();
        let first = super::own_dir(&base);
        assert_eq!(std::fs::read_to_string(first.join("EBWebView/Cookies")).unwrap(), "вход");
        drop(busy);
        let new = super::own_dir(&base);
        assert!(new.ends_with("lullaby-sc") && !base.join("sc-player").exists());
        assert_eq!(std::fs::read_to_string(new.join("EBWebView/Cookies")).unwrap(), "вход");
        // Новый профиль уже есть: старый, если появится снова, его не затрёт.
        std::fs::create_dir_all(base.join("sc-player")).unwrap();
        assert_eq!(super::own_dir(&base), new);
        assert!(new.join("EBWebView/Cookies").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
