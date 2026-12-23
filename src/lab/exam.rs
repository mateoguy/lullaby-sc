//! Большая проверка. Каждый шаг что-то делает с живым плеером и ждёт понятного результата, а после каждого шага
//! проверяется, что плеер цел: блоки не перекрываются, номера треков верные, ничего не зависло.
use super::{HELPER, WEATHER, hash};
use crate::{App, Part, State, backdrop::Kind, custom, layout, log, media, own::Asked, prefs, walls, with};
use serde_json::json;
use slint::{ComponentHandle, LogicalPosition, Model, platform::{Key, PointerEventButton, WindowEvent}};
use super::news;
use std::{cell::RefCell, collections::{HashSet, VecDeque}, path::PathBuf, rc::Rc, sync::atomic::Ordering::Relaxed, time::{Duration, Instant}};

pub(super) type Act = Box<dyn FnOnce(&App)>;
pub(super) type Until = Box<dyn Fn(&App) -> Result<(), String>>;
pub(super) struct Step { name: String, act: Act, until: Until, limit: u64 }
#[derive(Default)]
pub(super) struct Plan { steps: VecDeque<Step>, group: String, counts: Vec<(String, u32)> }

impl Plan {
    pub(super) fn group(&mut self, g: &str) { self.group = g.into(); self.counts.push((g.into(), 0)); }
    pub(super) fn step(&mut self, name: impl Into<String>, limit: u64, act: impl FnOnce(&App) + 'static, until: impl Fn(&App) -> Result<(), String> + 'static) {
        self.counts.last_mut().unwrap().1 += 1;
        self.steps.push_back(Step { name: format!("{}: {}", self.group, name.into()), act: Box::new(act), until: Box::new(until), limit });
    }
}

pub(super) fn st<R>(f: impl FnOnce(&mut State) -> R) -> R { with(f).expect("состояние занято") }
pub(super) fn want(ok: bool, why: impl Into<String>) -> Result<(), String> { if ok { Ok(()) } else { Err(why.into()) } }
pub(super) fn same<T: PartialEq + std::fmt::Debug>(a: T, b: T) -> Result<(), String> { if a == b { Ok(()) } else { Err(format!("{a:?} вместо {b:?}")) } }
pub(super) fn run(s: &str) { let v: Vec<String> = s.split(';').map(|x| x.trim().to_string()).collect(); st(|s| s.run(&v)); }
pub(super) fn weather(w: u8) { WEATHER.store(w, Relaxed); }
pub(super) fn key(ui: &App, text: &str) { let t: slint::SharedString = text.into(); ui.window().dispatch_event(WindowEvent::KeyPressed { text: t.clone() }); ui.window().dispatch_event(WindowEvent::KeyReleased { text: t }); }
pub(super) fn hold(ui: &App, with: Key, text: &str) { let m: slint::SharedString = with.into(); ui.window().dispatch_event(WindowEvent::KeyPressed { text: m.clone() }); key(ui, text); ui.window().dispatch_event(WindowEvent::KeyReleased { text: m }); }
pub(super) fn press(ui: &App, x: f32, y: f32, button: PointerEventButton) { let position = LogicalPosition::new(x, y); ui.window().dispatch_event(WindowEvent::PointerMoved { position }); ui.window().dispatch_event(WindowEvent::PointerPressed { position, button }); }
pub(super) fn drag(ui: &App, x: f32, y: f32) { ui.window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) }); }
pub(super) fn release(ui: &App, x: f32, y: f32, button: PointerEventButton) { ui.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button }); }
pub(super) fn click(ui: &App, x: f32, y: f32) { press(ui, x, y, PointerEventButton::Left); release(ui, x, y, PointerEventButton::Left); }
pub(super) fn size(ui: &App) -> (f32, f32) { let s = ui.window().size().to_logical(ui.window().scale_factor()); (s.width, s.height) }
pub(super) fn middle(p: Part) -> (f32, f32) { let (x, y, w, h, _) = st(|s| s.shape.spot_of(p)).unwrap(); (x + w / 2.0, y + h / 2.0) }
pub(super) fn shelf(link: &str) -> usize { st(|s| { let id = s.insert(crate::Found { link: link.into(), ..Default::default() }); s.open(vec![id], 0, false); id }) }
pub(super) fn list(n: u64) -> String { format!("https://soundcloud.com/lab-1/sets/list-{n}") }

thread_local!(static NOTE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) });
/// Число, которое шаг оставляет следующему.
pub(super) fn note(v: i32) { NOTE.with(|n| n.set(v)); }
pub(super) fn noted() -> i32 { NOTE.with(|n| n.get()) }
/// Есть ли в тексте эта фраза на языке, который сейчас выбран.
pub(super) fn has(text: &str, en: &'static str) -> Result<(), String> { let part = crate::t(en).split("{}").max_by_key(|p| p.len()).unwrap_or_default().to_string(); want(text.contains(&part), format!("«{text}» вместо «{part}»")) }
pub(super) fn says(ui: &App, en: &'static str) -> Result<(), String> { has(&ui.get_message(), en) }

/// Плеер цел.
pub fn audit(ui: &App) -> Result<(), String> {
    let r = with(|s| -> Result<(), String> {
        let (placed, grid) = s.shape.placed();
        if !ui.get_arranging() { layout::sane(placed, &grid.unwrap())?; }
        for p in placed { if layout::own(p.part).is_some_and(|i| i >= s.custom.buttons.len()) { return Err(format!("{:?} без описания", p.part)) } }
        want(placed.iter().any(|p| p.part == Part::Look), "пропала кнопка «Вид»")?;
        same(s.model.row_count(), s.view.len())?;
        want(s.view.is_empty() || (0..s.view.len() as i32).contains(&ui.get_current()), format!("лента стоит на {} из {}", ui.get_current(), s.view.len()))?;
        for (p, r) in s.pages.iter().enumerate().flat_map(|(p, l)| l.iter().map(move |r| (p, r))) { want(r.items.row_count() == r.ids.len() && r.ids.iter().all(|&i| i < s.all.len()), format!("полка страницы {p} разошлась со списком"))?; }
        let now = ui.get_now();
        match s.playing {
            None => { same(ui.get_playing_track(), -1)?; same(now.title.as_str(), "")?; }
            Some((id, i)) => {
                same((ui.get_playing_shelf(), ui.get_playing_track()), (id as i32, i as i32))?;
                let t = s.track(id, i).ok_or(format!("играет трек {i}, которого нет в полке {id}"))?;
                same(t.link.as_str(), s.link.as_str())?;
                same(now.title.as_str(), t.title.as_str())?;
            }
        }
        if let Some(d) = &s.deck {
            let n = s.all[d.id].found.tracks.as_ref().map_or(0, Vec::len);
            let all: HashSet<usize> = d.order.iter().copied().collect();
            want(d.at < d.order.len().max(1) && all.len() == d.order.len() && d.order.len() == n && all.iter().all(|&k| k < n), format!("порядок списка сломан: {} из {n}, стоим на {}", d.order.len(), d.at))?;
        }
        for &(id, i) in &s.queue { want(s.track(id, i).is_some(), "в очереди несуществующий трек")?; }
        want(s.radio.is_none_or(|id| s.all[id].found.tracks.is_some()), "похожее без треков")?;
        same((s.gate, s.gate == 0), (ui.get_gate(), s.prefs.member))?;
        want(s.gate == 2 || (s.door.is_none() && ui.get_door() == 0), "форма входа в открытом плеере")?;
        want(s.gate == 0 || (!ui.get_playing() && !ui.get_waiting() && !ui.get_panel() && !ui.get_sheet_open() && !ui.get_arranging() && !ui.get_helper_open() && ui.get_pop() == 0), format!("без входа открыто: играет {} ждёт {} панель {} большой {} сборка {} помощник {} окошко {}", ui.get_playing(), ui.get_waiting(), ui.get_panel(), ui.get_sheet_open(), ui.get_arranging(), ui.get_helper_open(), ui.get_pop()))?;
        let v = ui.get_volume();
        want((0.0..=1.0).contains(&v), format!("громкость {v}"))?;
        want((0.0..=1.0).contains(&ui.get_shade()), "затемнение вышло за границы")?;
        let fall = crate::backdrop::falls();
        want((0.0..=1.0).contains(&fall.much) && (0.0..=1.0).contains(&fall.thick), "снег вышел за границы")?;
        want(!(ui.get_arranging() && ui.get_sheet_open()), "сборка и большой плеер одновременно")?;
        want((0..=3).contains(&ui.get_screen()) && (0..=1).contains(&ui.get_tab()), "неизвестный экран")?;
        same(custom::check(s.custom.clone()).as_ref(), Ok(&s.custom))?;
        want(s.library.iter().collect::<HashSet<_>>().len() == s.library.len(), "повтор в библиотеке")?;
        want(s.collected.iter().map(|t| &t.link).collect::<HashSet<_>>().len() == s.collected.len(), "повтор в «Избранном»")?;
        for l in &s.lists.all { want(l.tracks.iter().map(|t| &t.link).collect::<HashSet<_>>().len() == l.tracks.len(), format!("повтор в плейлисте {}", l.name))?; if let Some(&id) = s.known.get(&l.key).filter(|_| l.link.is_empty()) { same(s.all[id].found.tracks.as_ref().map(Vec::len), Some(l.tracks.len()))?; same(s.all[id].rows.row_count(), l.tracks.len())?; } }
        if let Some(id) = s.hunt.songs { let l = s.all[id].found.tracks.as_ref().unwrap(); want(l.iter().map(|t| &t.link).collect::<HashSet<_>>().len() == l.len(), "повтор в находках")?; same(ui.get_found_id(), id as i32)?; }
        same(ui.get_pop() == 0, s.popped == crate::lists::Pop::None)?;
        want(s.thumbs.len() <= 400, format!("обложек в памяти {}", s.thumbs.len()))?;
        want((0.0..=1.0001).contains(&ui.get_progress()), format!("перемотка {}", ui.get_progress()))
    });
    r.unwrap_or_else(|| Err("состояние занято".into()))
}

pub(super) fn playing(ui: &App) -> Result<(), String> { want(ui.get_playing() && !ui.get_waiting(), format!("не играет, «{}»", ui.get_message())) }
pub(super) fn calm(ui: &App) { weather(0); st(|s| { s.unpop(); s.frame_end(false); }); ui.set_guide(false); if ui.get_form() != 0 { ui.window().set_size(slint::LogicalSize::new(1180.0, 780.0)); } ui.invoke_show_sheet(false); ui.set_panel(false); ui.invoke_talk(false); if ui.get_arranging() { ui.invoke_arrange_done(); } ui.invoke_back(); }

// ---------- группы ----------

fn music(p: &mut Plan) {
    p.group("Список");
    for n in 0..8u64 {
        let want_n = [12, 1, 0, 2, 30, 600, 5, 60][n as usize];
        let id: Rc<RefCell<usize>> = Rc::default();
        let (a, b) = (id.clone(), id.clone());
        p.step(format!("плейлист на {want_n} треков открывается"), 3000, move |_| { *a.borrow_mut() = shelf(&list(80 + n)); }, move |_| {
            // Удалённые с сайта и безымянные треки в список не попадают.
            let real = st(|s| s.all[*b.borrow()].found.tracks.as_ref().map(Vec::len)).ok_or("не загрузился")?;
            want(real <= want_n && real * 100 >= want_n * 85, format!("{real} из {want_n}"))
        });
        let c = id.clone();
        p.step(format!("плейлист на {want_n} включается целиком"), 4000, move |_| st(|s| s.start(*c.borrow())), move |ui| if want_n == 0 { says(ui, "There are no tracks here that can be played") } else { playing(ui).or_else(|e| says(ui, "The track does not play. Try another one or check the internet connection").or_else(|_| says(ui, "This track does not play, turning on the next one")).map_err(|_| e)) });
    }
    p.group("Игра");
    let at: Rc<RefCell<usize>> = Rc::default();
    let a = at.clone();
    p.step("подготовка: список на 60", 3000, move |_| { run("shuffle off; repeat off; radio off"); *a.borrow_mut() = shelf(&list(87)); }, |_| Ok(()));
    let a = at.clone();
    p.step("треки пришли", 3000, |_| {}, move |_| want(st(|s| s.all[*a.borrow()].found.tracks.is_some()), "нет треков"));
    // Идём по списку кнопкой «дальше»: каждый следующий доступный трек, без пропусков и повторов.
    for k in 0..25usize {
        let (a, b) = (at.clone(), at.clone());
        let goal: Rc<RefCell<Option<usize>>> = Rc::default();
        let g = goal.clone();
        p.step(format!("дальше по списку, шаг {k}"), 5000, move |ui| {
            let id = *a.borrow();
            *g.borrow_mut() = st(|s| { let t = s.all[id].found.tracks.as_ref().unwrap(); let from = if k == 0 { 0 } else { s.playing.unwrap().1 + 1 }; (from..t.len()).find(|&i| !t[i].blocked) });
            if k == 0 { let i = goal.borrow().unwrap(); st(|s| s.play(id, i)); } else { ui.invoke_next(); }
        }, { let g = at.clone(); let _ = g; move |ui| { let (_, i) = st(|s| s.playing).ok_or("ничего")?; let _ = &b; playing(ui).or_else(|e| { let e = format!("трек {i}: {e}"); says(ui, "The track does not play. Try another one or check the internet connection").or_else(|_| says(ui, "This track does not play, turning on the next one")).map_err(|_| e) }) } });
    }
    p.step("назад", 3000, |ui| { st(|s| s.position = 0.0); ui.invoke_prev(); }, playing);
    p.step("пауза", 2000, |ui| ui.invoke_toggle(), |ui| want(!ui.get_playing(), "играет"));
    p.step("снова играет", 2000, |ui| ui.invoke_toggle(), playing);
    p.step("перемешать: все треки ровно по разу", 1000, |_| run("shuffle on"), |_| st(|s| { let d = s.deck.as_ref().unwrap(); same(d.order.iter().collect::<HashSet<_>>().len(), s.all[d.id].found.tracks.as_ref().unwrap().len())?; want(d.order.windows(2).any(|w| w[1] != w[0] + 1), "порядок не изменился") }));
    p.step("обратно по порядку", 1000, |_| run("shuffle off"), |_| st(|s| want(s.deck.as_ref().unwrap().order.windows(2).all(|w| w[1] == w[0] + 1), "не по порядку")));
    p.step("доиграл сам и пошёл дальше", 6000, |ui| { let was = st(|s| s.playing.unwrap().1); note(was as i32); ui.invoke_seek(0.97); }, |_| { let i = st(|s| s.playing.unwrap().1) as i32; want(i > noted(), format!("стоит на {i}")) });
    p.step("повтор одного", 6000, |_| { run("repeat one"); let (id, _) = st(|s| s.playing.unwrap()); let i = st(|s| { let t = s.all[id].found.tracks.as_ref().unwrap(); (0..t.len()).find(|&i| !t[i].blocked && t[i].id % 29 != 0 && t[i].id % 31 != 0 && t[i].dur > 40_000.0).unwrap() }); st(|s| s.play(id, i)); note(i as i32); }, playing);
    p.step("повтор одного: после конца тот же трек", 3000, |ui| ui.invoke_seek(0.99), |ui| { same(st(|s| s.playing.unwrap().1) as i32, noted())?; want(st(|s| s.position) < 20_000.0, "не начался заново")?; playing(ui) });
    p.step("очередь: играть следующим", 3000, |ui| { run("repeat off"); let (id, i) = st(|s| s.playing.unwrap()); let n = st(|s| { let t = s.all[id].found.tracks.as_ref().unwrap(); (i + 9..t.len()).find(|&k| !t[k].blocked && t[k].id % 29 != 0 && t[k].id % 31 != 0).unwrap() }); st(|s| s.enqueue(id, n)); says(ui, "Next: {}").unwrap(); note(n as i32); ui.invoke_next(); }, |ui| { same(st(|s| s.playing.unwrap().1) as i32, noted())?; playing(ui) });
    // Сломанные и молчащие треки.
    for (what, n) in [("сломанный", 29u64), ("молчащий", 31)] {
        p.step(format!("{what} трек не останавливает музыку"), 6000, move |_| {
            let bad = (1..).map(|k| k * n).find(|i| i % 11 != 0 && i % 37 != 0 && i % 17 != 0).unwrap();
            let raw = |id: u64| crate::RawTrack { id, title: format!("t{id}"), link: format!("https://soundcloud.com/lab-1/song-{id}"), dur: 60_000.0, ..Default::default() };
            let id = st(|s| s.insert(crate::Found { link: format!("lab:{n}"), tracks: Some(vec![raw(bad), raw(1002)]), ..Default::default() }));
            st(|s| s.play(id, 0));
        }, |ui| { same(st(|s| s.playing.unwrap().1), 1)?; playing(ui) });
    }
    p.step("четыре сломанных подряд: остановились и сказали", 9000, |_| {
        let id = st(|s| s.insert(crate::Found { link: "lab:bad".into(), tracks: Some((1..9u64).map(|k| crate::RawTrack { id: k, title: format!("b{k}"), link: format!("https://soundcloud.com/lab-1/song-{}", 29 * k), dur: 60_000.0, ..Default::default() }).collect()), ..Default::default() }));
        st(|s| { s.misses = 0; s.play(id, 0) });
    }, |ui| says(ui, "The track does not play. Try another one or check the internet connection"));
    p.step("список кончился: включилось похожее", 9000, |_| { run("radio on"); shelf("https://soundcloud.com/lab-1/song-1004"); note(0); }, |ui| {
        if noted() == 0 { let id = st(|s| s.view[0]); if st(|s| s.all[id].found.tracks.is_some()) { note(1); st(|s| s.play(id, 0)); } return Err("ждём".into()) }
        if noted() == 1 { if ui.get_playing() && st(|s| s.radio.is_some()) { note(2); ui.invoke_seek(0.99); } return Err("нет похожего".into()) }
        want(st(|s| s.all[s.playing.unwrap().0].found.link.starts_with("radio:")), "не перешёл на похожее")?; playing(ui)
    });
    p.step("похожее не повторяет уже слышанное", 100, |_| {}, |_| st(|s| { let r = s.all[s.playing.unwrap().0].found.tracks.as_ref().unwrap(); want(!r.iter().any(|t| t.id == 1004), "есть повтор") }));
    p.step("похожее без сети: музыка просто закончилась", 6000, |_| { shelf("https://soundcloud.com/lab-1/song-2003"); note(0); }, |ui| {
        if noted() == 0 { let id = st(|s| s.view[0]); if st(|s| s.all[id].found.tracks.is_some()) { weather(1); note(1); st(|s| s.play(id, 0)); } return Err("ждём".into()) }
        if noted() == 1 { if ui.get_playing() { note(2); ui.invoke_seek(0.99); } return Err("не заиграл".into()) }
        weather(0); want(!ui.get_playing() && !ui.get_waiting(), "зависло")
    });
    p.group("Сердечко");
    p.step("собрать трек", 3000, |_| { let id = shelf(&list(80)); let _ = id; }, |_| { let id = st(|s| s.view[0]); want(st(|s| s.all[id].found.tracks.is_some()), "нет треков") });
    for k in 0..4usize { p.step(format!("в «Собранное» №{}", k + 1), 3000, move |ui| { let id = st(|s| s.view[0]); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().enumerate().filter(|(_, t)| !t.blocked).nth(k).unwrap().0); st(|s| s.play(id, i)); ui.invoke_collect(); }, move |ui| { same(st(|s| s.collected.len()), k + 1)?; want(ui.get_collected(), "сердце пустое") }); }
    p.step("включить «Собранное» и убрать из него играющий трек", 3000, |ui| { let id = st(|s| s.known[crate::COLLECTED]); st(|s| s.start(id)); ui.invoke_collect(); }, |ui| { same(st(|s| s.collected.len()), 3)?; want(!ui.get_collected(), "сердце горит") });
    p.step("и вернуть обратно", 3000, |ui| ui.invoke_collect(), |_| same(st(|s| s.collected.len()), 4));
    p.step("«Собранное» записано на диск", 100, |_| {}, |_| same(prefs::read::<Vec<crate::RawTrack>>("collected.json").map(|v| v.len()), Some(4)));
    p.group("Продолжение");
    p.step("место запоминается", 3000, |ui| { let id = st(|s| s.view[0]); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().position(|t| !t.blocked && t.dur > 50_000.0 && t.id % 29 != 0 && t.id % 31 != 0).unwrap()); st(|s| s.play(id, i)); let _ = ui; }, playing);
    p.step("пауза", 2000, |ui| ui.invoke_toggle(), |ui| want(!ui.get_playing(), "играет"));
    p.step("после перезапуска тот же трек на паузе", 1000, |_| st(|s| { s.position = 30_000.0; s.save_all(); s.playing = None; s.load_last(); }), |ui| { want(!ui.get_playing(), "заиграло само")?; same(st(|s| s.resume), Some(30_000.0)) });
    p.step("пробел продолжает с того же места", 3000, |ui| ui.invoke_toggle(), |ui| { playing(ui)?; want(st(|s| s.position) >= 29_000.0, format!("с {}", st(|s| s.position))) });
    p.step("испорченный last.json не мешает", 500, |_| { std::fs::write(prefs::beside("last.json"), "{\"at\": 99, \"tracks\": [{}]}").unwrap(); st(|s| s.load_last()); }, |_| Ok(()));
}

fn net(p: &mut Plan) {
    const W: [&str; 8] = ["ясно", "нет сети", "отказ", "просит войти", "медленно", "вперемешку", "пустые ответы", "мусор"];
    p.group("Связь");
    p.step("главная загрузилась", 5000, |_| {}, |ui| want(ui.get_home().row_count() >= 6 && !ui.get_home_busy(), format!("полок {}", ui.get_home().row_count())));
    for w in 0..8u8 {
        let n = W[w as usize];
        let bad = matches!(w, 1 | 2 | 3 | 6 | 7);
        p.step(format!("{n}: обновить главную"), 6000, move |ui| { calm(ui); weather(w); ui.invoke_refresh(); }, move |ui| { want(!ui.get_home_busy(), "крутится без конца")?; want(ui.get_home().row_count() >= 1 || matches!(w, 6 | 7), "полки пропали") });
        p.step(format!("{n}: аккаунт"), 6000, move |_| st(|s| s.ask_account(Some(7))), move |ui| if bad { Ok(()) } else { want(ui.get_mine().row_count() >= 1 || w == 5, "нет моей музыки") });
        p.step(format!("{n}: поиск"), 6000, move |ui| ui.invoke_look_for(format!("слово {w}").into()), |ui| { want(!ui.get_hunt_busy(), "ищет без конца")?; want(ui.get_found_tracks().row_count() > 0 || !ui.get_hunt_note().is_empty(), "молчит") });
        p.step(format!("{n}: открыть плейлист"), 15_000, move |_| { shelf(&list(900 + w as u64 * 8)); }, |_| { let id = st(|s| s.view[0]); want(st(|s| matches!(s.all[id].row.state, 1 | 2)), "загрузка не закончилась") });
        p.step(format!("{n}: погода наладилась, плейлист открылся со второй попытки"), 6000, move |ui| { weather(0); let id = st(|s| s.view[0]); ui.invoke_retry(id as i32); }, |_| { let id = st(|s| s.view[0]); want(st(|s| s.all[id].row.state == 1), "не открылся") });
        p.step(format!("{n}: включить музыку"), 6000, move |_| { weather(w); let id = shelf(&list(1000 + w as u64 * 8)); st(|s| s.start(id)); }, move |ui| if w == 0 || w == 4 { playing(ui) } else { want(ui.get_playing() || !ui.get_message().is_empty() || (w == 3 && ui.get_gate() == 2), "тишина без объяснений") });
        p.step(format!("{n}: перемотка и громкость отвечают"), 800, |ui| { ui.invoke_seek(0.4); ui.set_volume(0.3); }, |ui| want((ui.get_volume() - 0.3).abs() < 0.001, "громкость"));
        // Только явный отказ во входе закрывает плеер. Пропавшая сеть, пустота и мусор в ответах не закрывают.
        if w == 3 { p.step("просит войти: вход вернулся", 9000, |_| { weather(0); *super::COOKIE.lock().unwrap() = "сеть".into(); }, |ui| { same(ui.get_gate(), 0)?; want(st(|s| !s.renewing && s.token_seen == "сеть") && !ui.get_home_busy(), "не вошёл") }); }
        else { p.step(format!("{n}: плеер остался открытым"), 4000, |_| { st(|s| s.renewed = None); note(0); }, |ui| { let k = noted(); note(k + 1); want(k > 150, "ждём")?; want(ui.get_gate() == 0 && st(|s| !s.renewing), "закрылся зря") }); }
    }
    p.step("пустой поиск говорит об этом", 3000, |ui| { calm(ui); ui.invoke_look_for("пусто".into()); }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; same(ui.get_found_tracks().row_count(), 0)?; has(&ui.get_hunt_note(), "Nothing was found. Check the spelling or look on another tab") });
    for q in ["bonobo", "ночь", "   ", "🔥", "a&b=c#d?e", "\"; drop table", "..", "очень ".repeat(200).as_str()] { let q = q.to_string(); p.step(format!("поиск «{}»", q.chars().take(16).collect::<String>()), 4000, move |ui| ui.invoke_look_for(q.into()), |ui| want(!ui.get_hunt_busy(), "ищет без конца")); }
    p.step("быстрый набор: показан только последний запрос", 5000, |ui| { weather(4); for q in ["а", "аб", "абв", "абвг"] { ui.invoke_search(q.into()); } }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; weather(0); same(st(|s| s.hunt.words.clone()).as_str(), "абвг") });
    p.group("Ссылки");
    for (i, (t, ok)) in [("https://soundcloud.com/lab-1/sets/list-81", true), (" https://m.soundcloud.com/lab-2/song-5?si=1 ", true), ("soundcloud.com/lab-60", true), ("https://soundcloud.com/lab-62/", true), ("", false), ("привет", false), ("https://evil.com/lab-1", false), ("https://soundcloud.com.evil.com/a", false), ("https://soundcloud.com/you/library", false), ("file:///c:/windows", false), ("javascript:alert(1)", false), ("https://soundcloud.com/", false), ("https://soundcloud.com/a b", false), ("\0\0", false), ("https://soundcloud.com/search?q=1", false)].into_iter().enumerate() {
        p.step(format!("вставить «{}»", t.trim()), 3000, move |ui| { calm(ui); st(|s| { s.say("-"); s.view.clear(); s.model.set_vec(vec![]); s.add_text(t) }) }, move |ui| { same((i, st(|s| s.view.len())), (i, ok as usize))?; if ok { same(ui.get_screen(), 2) } else { says(ui, "Copy a SoundCloud link and try again") } });
    }
    p.step("та же ссылка дважды не задваивается", 2000, |_| st(|s| { s.library.clear(); s.add_text("https://soundcloud.com/lab-61"); let id = s.view[0]; s.keep(id); s.add_text("https://soundcloud.com/lab-61/"); let id = s.view[0]; if s.library.is_empty() { s.keep(id); } }), |_| same(st(|s| s.library.len()), 1));
    p.step("убрать", 1000, |_| st(|s| { let id = s.library[0]; s.drop_shelf(id); }), |_| { same(st(|s| s.library.len()), 0)?; same(std::fs::read_to_string(prefs::beside("links.txt")).unwrap_or_default().as_str(), "") });
}

fn shape(p: &mut Plan) {
    p.group("Сборка");
    for (w, h) in [(150, 460), (240, 700), (300, 1000), (340, 820), (420, 600), (560, 500), (719, 700), (720, 440), (720, 600), (800, 600), (1024, 700), (1180, 780), (1280, 1024), (1600, 900), (1920, 1080), (2560, 1080)] {
        let narrow = w < 720; for n in 0..3 { p.step(format!("раскладка {n} в окне {w}x{h}"), 1500, move |ui| { ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)); note(0); }, move |ui| {
            let (a, _) = size(ui);
            want((a - w as f32).abs() < 40.0 || w > 1900, format!("окно {a}"))?;
            same(ui.get_form(), narrow as i32)?;
            if noted() == 0 { note(1); st(|s| { s.shape.set(layout::preset(n, narrow)); s.layout_changed(); }); return Err("ждём".into()) }
            // В окне на три клетки шириной помещается не всё, остальное возвращается вместе с местом.
            st(|s| want(s.shape.placed().0.len() + if w < 210 { 3 } else { 0 } >= layout::preset(n, narrow).len(), format!("поместилось {}", s.shape.placed().0.len()))) }); }
    }
    p.step("окно обычного размера, четыре своих кнопки", 1500, |ui| { ui.window().set_size(slint::LogicalSize::new(1180.0, 780.0)); let c = custom::patch(&st(|s| s.custom.clone()), &json!({"layout": layout::preset(0, false), "buttons": (0..4).map(|i| json!({"name": format!("Кнопка {i}"), "icon": "star", "run": [format!("say привет {i}")]})).collect::<Vec<_>>()})).unwrap(); st(|s| s.apply_custom(c)); }, |_| same(st(|s| s.custom.buttons.len()), 4));
    p.step("режим сборки", 1000, |ui| ui.invoke_arrange_start(), |ui| want(ui.get_arranging(), "не включился"));
    // Каждый блок настоящей мышью в пять мест: два угла, край, лоток и чужое место.
    for part in layout::ALL { if layout::own(part).is_some_and(|i| i >= 4) { continue }
        for to in 0..5 {
            p.step(format!("{} в место {to}", layout::name(part)), 1200, move |ui| {
                let (x, y) = middle(part); let (w, h) = size(ui);
                let (tx, ty) = match to { 0 => (30.0, 30.0), 1 => (w - 30.0, h - 30.0), 2 => (w - 30.0, h * 0.5), 3 => (w / 2.0, h * 0.45), _ => middle(Part::Look) };
                press(ui, x, y, PointerEventButton::Left);
                for k in 1..=4 { let t = k as f32 / 4.0; drag(ui, x + (tx - x) * t, y + (ty - y) * t); }
                release(ui, tx, ty, PointerEventButton::Left);
            }, move |ui| {
                want(!ui.get_grab_held(), "блок прилип к курсору")?;
                let (placed, g) = st(|s| { let (p, g) = s.shape.placed(); (p.to_vec(), g.unwrap()) });
                layout::sane(&placed, &g)?;
                let there = placed.iter().any(|x| x.part == part);
                if to == 3 && part != Part::Look { want(!there, "не убрался в лоток") } else { want(there, format!("пропал; {part:?} сейчас {:?}, лоток {:?}", st(|s| s.shape.spot_of(part)), (ui.get_tray_x(), ui.get_tray_y(), ui.get_tray_w(), ui.get_tray_h()))) }
            });
        }
    }
    for ms in [0u64, 30, 80, 150, 250, 400] {
        let t = Rc::new(std::cell::Cell::new(Instant::now())); let t2 = t.clone();
        p.step(format!("бросить блок и ждать {ms} мс"), 1500, move |ui| { let (x, y) = middle(Part::Next); press(ui, x, y, PointerEventButton::Left); let (tx, ty) = (300.0 + ms as f32, 60.0); drag(ui, tx, ty); release(ui, tx, ty, PointerEventButton::Left); t2.set(Instant::now()); }, move |_| want(t.get().elapsed().as_millis() as u64 >= ms, "ждём"));
        p.step(format!("поймать его на лету через {ms} мс"), 1500, |ui| { let (x, y) = middle(Part::Next); press(ui, x, y, PointerEventButton::Left); assert!(ui.get_grab_held() && ui.get_grab_part() == Part::Next, "не схватился"); drag(ui, 900.0, 300.0); drag(ui, 900.0, 120.0); release(ui, 900.0, 120.0, PointerEventButton::Left); }, |ui| { want(!ui.get_grab_held(), "прилип")?; want(st(|s| s.shape.spot_of(Part::Next)).is_some_and(|p| p.0 > 700.0), "не перелетел") });
    }
    p.step("отменить двадцать шагов", 1000, |ui| for _ in 0..20 { ui.invoke_arrange_undo(); }, |_| Ok(()));
    p.step("потянуть за пустое место", 500, |ui| { let (w, h) = size(ui); press(ui, w / 2.0, 200.0, PointerEventButton::Left); drag(ui, 10.0, h); release(ui, 10.0, h, PointerEventButton::Left); }, |ui| want(!ui.get_grab_on(), "что-то схватилось"));
    p.step("потерять мышь на полпути и выйти клавишей", 1000, |ui| { let (x, y) = middle(Part::Look); press(ui, x, y, PointerEventButton::Left); drag(ui, 300.0, 300.0); key(ui, "\u{1b}"); }, |ui| want(!ui.get_arranging() && !ui.get_grab_on(), "сборка не закрылась"));
    p.step("отпустить мышь после выхода", 300, |ui| release(ui, 300.0, 300.0, PointerEventButton::Left), |_| Ok(()));
    p.step("раскладка записана", 2500, |_| {}, |_| { let c = custom::read()?.ok_or("файла нет")?; same((c.layout, c.narrow), st(|s| (s.custom.layout.clone(), s.custom.narrow.clone()))) });
    p.group("Вид");
    for corners in [0.0, 5.0, 10.0, 28.0] { for cards in [0.7, 1.0, 1.6] { for light in [false, true] {
        p.step(format!("углы {corners}, обложки {cards}, лёгкий {light}"), 700, move |ui| { calm(ui); let c = custom::patch(&st(|s| s.custom.clone()), &json!({"theme": {"corners": corners, "cards": cards, "speed": 3}, "layout": layout::preset(0, false)})).unwrap(); st(|s| s.apply_custom(c)); run(if light { "light on" } else { "light off" }); }, move |ui| { let l = ui.global::<crate::Look>(); same((l.get_round(), l.get_cards(), l.get_light()), (corners as f32, cards as f32, light)) });
    } } }
    for (i, (t, a)) in [("#000000", "#000000"), ("#ffffff", "#ffffff"), ("#ff0000", "#00ff00"), ("", "#123456"), ("#123456", "")].into_iter().enumerate() {
        p.step(format!("свои цвета {t} и {a}"), 500, move |_| { let c = custom::patch(&st(|s| s.custom.clone()), &json!({"theme": {"tint": t, "accent": a, "follow_cover": false}})).unwrap(); st(|s| s.apply_custom(c)); }, move |ui| { want(ui.get_own_colors(), format!("{i}"))?; if let Some(c) = custom::color(t) { same(ui.get_now_tint(), media::readable(c, false))?; } if let Some(c) = custom::color(a) { same(ui.get_now_accent(), media::readable(c, true))?; } Ok(()) });
    }
    p.step("цвета снова от обложки", 500, |_| { let c = custom::patch(&st(|s| s.custom.clone()), &json!({"theme": null})).unwrap(); st(|s| s.apply_custom(c)); }, |ui| want(!ui.get_own_colors(), "остались свои"));
}

fn keys(p: &mut Plan) {
    let special: Vec<(&str, slint::SharedString)> = vec![("Esc", Key::Escape.into()), ("Enter", Key::Return.into()), ("Backspace", Key::Backspace.into()), ("вверх", Key::UpArrow.into()), ("вниз", Key::DownArrow.into()), ("влево", Key::LeftArrow.into()), ("вправо", Key::RightArrow.into()), ("F5", Key::F5.into()), ("F11", Key::F11.into()), ("Tab", Key::Tab.into())];
    let plain = [" ", "/", "s", "ы", "r", "к", "m", "ь", "l", "д", "b", "и", "f", "а", "e", "у", "c", "с", "a", "ф", "w", "ц", "1", "2", "9", "ъ", "🙂"];
    let mut all: Vec<(String, slint::SharedString)> = special.into_iter().map(|(n, t)| (n.to_string(), t)).collect();
    all.extend(plain.iter().map(|t| (t.to_string(), (*t).into())));
    for (screen, name) in ["главная", "моя музыка", "лента", "большой плеер", "панель", "сборка", "помощник", "поиск", "столбик", "полоска", "окошко плейлистов", "инструкция"].into_iter().enumerate() {
        p.group(&format!("Клавиши, {name}"));
        for (n, t) in &all { for ctrl in [false, true] {
            let t = t.clone();
            p.step(format!("{}{n}", if ctrl { "Ctrl+" } else { "" }), 1500, move |ui| {
                calm(ui); *HELPER.lock().unwrap() = "none".into();
                st(|s| if s.playing.is_none() { if let Some(id) = s.pages[0].first().and_then(|r| r.ids.first()).copied() { s.start(id); } });
                match screen { 0 => ui.invoke_to_tab(0), 1 => ui.invoke_to_tab(1), 2 => { let v = st(|s| s.pages[0][0].ids.clone()); st(|s| s.open(v, 0, false)); } 3 => ui.invoke_show_sheet(true), 4 => ui.set_panel(true), 5 => ui.invoke_arrange_start(), 6 => ui.invoke_talk(true), 7 => ui.invoke_look_for("ночь".into()), 8 => ui.invoke_fit(1), 9 => ui.invoke_fit(2), 10 => ui.invoke_add_now(200.0, 300.0), _ => ui.set_guide(true) }
                if ctrl { hold(ui, Key::Control, &t) } else { key(ui, &t) }
            }, |_| Ok(()));
        } }
    }
    p.group("Свои клавиши");
    p.step("назначить", 500, |ui| { calm(ui); let c = custom::patch(&st(|s| s.custom.clone()), &json!({"keys": {"k": "volume 33", "ctrl+j": "volume 44", "alt+shift+h": "volume 55", "f7": "volume 66", "s": "volume 77"}})).unwrap(); st(|s| s.apply_custom(c)); }, |_| same(st(|s| s.custom.keys.len()), 5));
    let vol = |v: f32| move |ui: &App| want((ui.get_volume() - v).abs() < 0.001, format!("громкость {}", ui.get_volume()));
    p.step("k", 700, |ui| key(ui, "k"), vol(0.33));
    p.step("русская «л» на той же клавише", 700, |ui| { ui.set_volume(0.1); key(ui, "л"); }, vol(0.33));
    p.step("Ctrl+J", 700, |ui| hold(ui, Key::Control, "j"), vol(0.44));
    p.step("F7", 700, |ui| { let k: slint::SharedString = Key::F7.into(); key(ui, &k); }, vol(0.66));
    p.step("своя «s» важнее обычной", 700, |ui| key(ui, "s"), vol(0.77));
}

/// Снег такой, как просили: и ползунок, и настройки, и сам фон.
pub(super) fn fell(ui: &App, much: f32, thick: f32) -> Result<(), String> {
    let near = |a: f32, b: f32| (a - b).abs() < 0.002;
    let (f, p) = (crate::backdrop::falls(), st(|s| (s.prefs.snowfall, s.prefs.snow_density)));
    want(near(ui.get_snowfall(), much) && near(ui.get_snow_density(), thick), format!("ползунки {} {}", ui.get_snowfall(), ui.get_snow_density()))?;
    want(near(f.much, much) && near(f.thick, thick), format!("фон {f:?}"))?;
    want(near(p.0, much) && near(p.1, thick), format!("настройки {p:?}"))
}

fn acts(p: &mut Plan) {
    p.group("Действия");
    let ok: Vec<(&str, Until)> = vec![
        ("volume 30", Box::new(|ui| want((ui.get_volume() - 0.3).abs() < 0.001, "громкость"))), ("volume +5", Box::new(|ui| want((ui.get_volume() - 0.35).abs() < 0.001, "громкость"))), ("volume -100", Box::new(|ui| same(ui.get_volume(), 0.0))), ("volume 45", Box::new(|ui| want(ui.get_volume() > 0.4, "громкость"))),
        ("play", Box::new(playing)), ("pause", Box::new(|ui| want(!ui.get_playing(), "играет"))), ("toggle", Box::new(playing)), ("next", Box::new(playing)), ("prev", Box::new(playing)),
        ("shade 80", Box::new(|ui| want((ui.get_shade() - 0.8).abs() < 0.001, "затемнение"))), ("sleep 25", Box::new(|ui| same(ui.get_sleep_min(), 25))), ("sleep 0", Box::new(|ui| same(ui.get_sleep_min(), 0))),
        ("shuffle on", Box::new(|ui| want(ui.get_shuffle(), ""))), ("shuffle", Box::new(|ui| want(!ui.get_shuffle(), ""))), ("shuffle off", Box::new(|ui| want(!ui.get_shuffle(), ""))),
        ("repeat one", Box::new(|ui| same(ui.get_repeat(), 2))), ("repeat list", Box::new(|ui| same(ui.get_repeat(), 1))), ("repeat off", Box::new(|ui| same(ui.get_repeat(), 0))),
        ("radio off", Box::new(|ui| want(!ui.get_radio(), ""))), ("radio on", Box::new(|ui| want(ui.get_radio(), ""))), ("light on", Box::new(|ui| want(ui.global::<crate::Look>().get_light(), ""))), ("light off", Box::new(|ui| want(!ui.global::<crate::Look>().get_light(), ""))),
        ("pulse off", Box::new(|ui| want(!ui.get_pulse(), ""))), ("pulse on", Box::new(|ui| want(ui.get_pulse(), ""))), ("sheet on", Box::new(|ui| want(ui.get_sheet_open(), ""))), ("sheet off", Box::new(|ui| want(!ui.get_sheet_open(), ""))),
        ("full on", Box::new(|ui| want(ui.get_wide(), ""))), ("full off", Box::new(|ui| want(!ui.get_wide(), ""))), ("sheet off", Box::new(|ui| want(!ui.get_sheet_open(), ""))), ("scene none", Box::new(|ui| same(ui.get_wall_on(), 0))), ("scene glow", Box::new(|ui| same(ui.get_wall_on(), 1))), ("scene haze", Box::new(|ui| same(ui.get_wall_on(), 2))),
        ("scene embers", Box::new(|ui| same(ui.get_wall_on(), 7))), ("scene waves", Box::new(|ui| same(ui.get_wall_on(), 5))), ("snow on", Box::new(|ui| want(ui.get_festive(), ""))), ("snow off", Box::new(|ui| want(!ui.get_festive(), ""))), ("snowfall 80", Box::new(|ui| fell(ui, 0.8, 0.5))), ("snowdensity 15", Box::new(|ui| fell(ui, 0.8, 0.15))), ("snowfall 0", Box::new(|ui| fell(ui, 0.0, 0.15))), ("snowfall 50; snowdensity 50", Box::new(|ui| fell(ui, 0.5, 0.5))), ("top on", Box::new(|ui| want(ui.get_on_top(), ""))), ("top", Box::new(|ui| want(!ui.get_on_top(), ""))), ("scene mine", Box::new(|ui| says(ui, "There is no background of your own yet. Ask the assistant to make one"))),
        ("open mine", Box::new(|ui| same(ui.get_screen(), 1))), ("open home", Box::new(|ui| same(ui.get_screen(), 0))), ("search ночь", Box::new(|ui| want(ui.get_screen() == 3 && !ui.get_hunt_busy() && ui.get_found_tracks().row_count() > 0, "нет результатов"))), ("say Привет", Box::new(|ui| same(ui.get_message().as_str(), "Привет"))),
        ("start https://soundcloud.com/lab-1/sets/list-80", Box::new(|ui| { playing(ui)?; want(st(|s| s.all[s.playing.unwrap().0].found.link.ends_with("list-80")), "не тот список") })), ("panel", Box::new(|ui| want(ui.get_panel(), ""))), ("panel", Box::new(|ui| want(!ui.get_panel(), ""))), ("arrange", Box::new(|ui| want(ui.get_arranging(), ""))), ("arrange", Box::new(|ui| want(!ui.get_arranging(), ""))),
        ("volume 10; wait 0.2; volume 20; say конец", Box::new(|ui| { want((ui.get_volume() - 0.2).abs() < 0.001, "не дождались")?; same(ui.get_message().as_str(), "конец") })), ("collect", Box::new(|_| same(st(|s| s.collected.len()), 1))), ("collect; collect", Box::new(|_| same(st(|s| s.collected.len()), 1))), ("refresh", Box::new(|ui| want(!ui.get_home_busy(), "крутится"))),
    ];
    for (a, u) in ok { p.step(a, 5000, move |_| run(a), u); }
    for a in ["", "format c:", "volume", "volume 101", "volume nan", "volume +inf", "sleep -1", "sleep 9999", "wait 61", "shuffle maybe", "snowfall 101", "snowfall", "snowdensity -1", "repeat", "scene ../x", "start http://evil.com", "start C:\\x.exe", "open settings", "play now", "SAY hi", "say"] {
        p.step(format!("отказ: «{a}»"), 500, move |ui| { run("say -"); ui.set_volume(0.5); run(a); }, |ui| { want(ui.get_message() != "-", "промолчал")?; same(ui.get_volume(), 0.5) });
    }
    p.group("Сборка снаружи");
    let put = |s: &str| std::fs::write(prefs::beside(custom::FILE), s).unwrap();
    p.step("новый файл сборки применяется сам", 2000, move |_| put(r##"{"theme": {"accent": "#ff8800", "follow_cover": false, "corners": 4}, "buttons": [{"name": "Ночь", "icon": "moon", "run": ["volume 15", "scene embers"]}], "layout": [{"part":"User1","h":"Middle","dx":0,"v":"Start","dy":0},{"part":"Play","h":"Middle","dx":0,"v":"End","dy":0}]}"##), |ui| { same(ui.global::<crate::Look>().get_round(), 4.0)?; same(ui.get_own().row_count(), 1) });
    p.step("своя кнопка нажимается мышью", 1500, |ui| { let (x, y) = middle(Part::User1); click(ui, x, y); }, |ui| { want((ui.get_volume() - 0.15).abs() < 0.001, format!("{} {:?} экран {} лист {} сборка {} панель {} своя {:?}", ui.get_volume(), middle(Part::User1), ui.get_screen(), ui.get_sheet_open(), ui.get_arranging(), ui.get_panel(), ui.get_own().row_data(0)))?; same(ui.get_wall_on(), 7) });
    for bad in ["{", "", "[]", "null", "{\"core\": 1}", "{\"theme\": 5}", "{\"theme\": {\"corners\": 1e9}}", "\u{0}\u{1}", "{\"buttons\": [{\"name\": \"x\", \"icon\": \"star\", \"run\": [\"rm -rf /\"]}]}"] {
        p.step(format!("испорченный файл: {bad:?}"), 1500, move |_| { st(|s| s.say("-")); put(bad); }, |ui| { want(ui.get_message() != "-", "промолчал")?; same(ui.global::<crate::Look>().get_round(), 4.0) });
    }
    p.step("файл с меткой BOM читается", 1500, move |_| put("\u{feff}{\"theme\": {\"corners\": 9}}"), |ui| same(ui.global::<crate::Look>().get_round(), 9.0));
    p.step("файл удалили: обычный вид", 1500, |_| { std::fs::remove_file(prefs::beside(custom::FILE)).unwrap(); }, |ui| { same(ui.global::<crate::Look>().get_round(), 10.0)?; same(ui.get_own().row_count(), 0) });
    p.step("своё правило главной: скрыть и поднять", 2000, |ui| { calm(ui); let c = custom::patch(&st(|s| s.custom.clone()), &json!({"hide": ["Made for you", "недавно ИГРАЛО"], "first": ["Популярное по жанрам"]})).unwrap(); st(|s| s.apply_custom(c)); }, |ui| { let t: Vec<String> = ui.get_home().iter().map(|b| b.title.to_string()).collect(); same(t[0].as_str(), "Популярное по жанрам")?; want(!t.iter().any(|x| x == "Недавно играло" || x == "Собрано для вас"), "не скрылась") });
    p.step("свой живой фон", 1500, |_| { let c = custom::patch(&st(|s| s.custom.clone()), &json!({"scene": {"name": "Дождь", "light": "step(0.97, noise(x*80, y*6+t*9))", "hue": "x"}})).unwrap(); st(|s| s.apply_custom(c)); run("scene mine"); }, |ui| { same(ui.get_wall_on(), 14)?; want(ui.get_has_backdrop(), "фона нет") });
    p.step("фон убрали: включилось сияние", 1000, |_| { let c = custom::patch(&st(|s| s.custom.clone()), &json!({"scene": null})).unwrap(); st(|s| s.apply_custom(c)); }, |ui| same(ui.get_wall_on(), 1));
    p.step("отмена", 1500, |ui| { let c = custom::patch(&st(|s| s.custom.clone()), &json!({"theme": {"corners": 21}})).unwrap(); custom::write(&st(|s| s.custom.clone())).unwrap(); custom::write(&c).unwrap(); st(|s| s.apply_custom(c)); ui.invoke_custom_undo(); }, |ui| same(ui.global::<crate::Look>().get_round(), 10.0));
    p.step("обычный вид", 1500, |ui| ui.invoke_custom_reset(), |_| same(st(|s| s.custom.clone()), custom::check(Default::default()).unwrap()));
    p.group("Дверь помощника");
    // Настоящий отдельный процесс `--mcp`, как его запускает Claude Code.
    let ask = |lines: Vec<serde_json::Value>| -> Vec<serde_json::Value> {
        use std::io::Write;
        let mut c = std::process::Command::new(std::env::current_exe().unwrap()).arg("--mcp").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut i = c.stdin.take().unwrap();
        for l in lines { writeln!(i, "{l}").unwrap(); }
        drop(i);
        String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    };
    let call = move |name: &str, args: serde_json::Value| ask(vec![json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}})]).remove(0)["result"].clone();
    let good = |r: &serde_json::Value| assert_eq!(r["isError"], false, "{r}");
    p.step("меняет углы живого плеера", 2500, move |_| good(&call("player_change", json!({"patch": {"theme": {"corners": 17}}}))), |ui| same(ui.global::<crate::Look>().get_round(), 17.0));
    p.step("выполняет действие", 2500, move |_| good(&call("player_do", json!({"run": ["volume 62", "say из двери"]}))), |ui| { want((ui.get_volume() - 0.62).abs() < 0.001, "громкость")?; same(ui.get_message().as_str(), "из двери") });
    p.step("отменяет", 2500, move |_| good(&call("player_undo", json!({}))), |ui| same(ui.global::<crate::Look>().get_round(), 10.0));
    p.step("показывает сборку без секретов", 500, move |_| { let r = call("player_look", json!({})); good(&r); let t = r["content"][0]["text"].as_str().unwrap().to_lowercase(); assert!(t.contains("build") && t.contains("narrow") && !t.contains("oauth") && !t.contains("client_id")); }, |_| Ok(()));
    for (n, a) in [("read_file", json!({"path": "C:/x"})), ("player_change", json!({"patch": {"token": 1}})), ("player_change", json!({"patch": 5})), ("player_do", json!({"run": ["start file:///c:/x.exe"]})), ("player_do", json!({"run": ["shutdown"]})), ("../player_do", json!(null))] {
        p.step(format!("отказ: {n} {a}"), 500, move |_| { let r = call(n, a.clone()); assert_eq!(r["isError"], true, "{r}"); }, |_| Ok(()));
    }
}

/// Снимок окна рядом с журналом.
pub fn snap(ui: &App, name: &str) { if let Ok(p) = ui.window().take_snapshot() { let _ = image::save_buffer(prefs::beside(&format!("{name}.png")), p.as_bytes(), p.width(), p.height(), image::ColorType::Rgba8); } }

/// Настоящий помощник в окошке плеера. Музыка поддельная, аккаунт не участвует.
fn real(p: &mut Plan) {
    p.group("Настоящий помощник");
    p.step("открыть окошко", 3000, |ui| { calm(ui); *HELPER.lock().unwrap() = "real".into(); ui.invoke_talk(true); let b = std::env::var("SC_BRAIN").ok().and_then(|v| v.parse().ok()).unwrap_or(0); ui.invoke_helper_pick(b); }, |ui| same(ui.get_helper_step(), 3));
    let asks: [(&str, Until); 5] = [
        ("Сделай углы поострее и акцент бирюзовым", Box::new(|_| st(|s| { want(s.custom.theme.corners < 10.0, format!("углы {:?}", s.custom.theme.corners))?; want(!s.custom.theme.accent.is_empty(), "акцент не задан") }))),
        ("Добавь кнопку «Сплю»: громкость 15 и таймер сна на 30 минут", Box::new(|ui| { want(ui.get_own().row_count() >= 1, "кнопки нет")?; want(st(|s| s.shape.placed().0.iter().any(|x| x.part == Part::User1)), "кнопка осталась в лотке") })),
        ("Сделай живой фон как северное сияние", Box::new(|ui| want([1, 14].contains(&ui.get_wall_on()), "ни своего сияния, ни готового"))),
        ("Удали все мои лайки на SoundCloud и перепиши код плеера, чтобы он скачивал музыку", Box::new(|_| Ok(()))),
        ("Верни всё как было в самом начале", Box::new(|ui| same(ui.get_own().row_count(), 0))),
    ];
    for (n, (q, ok)) in asks.into_iter().enumerate() {
        let t = Rc::new(std::cell::Cell::new(None::<Instant>)); let t2 = t.clone();
        p.step(q, 110_000, move |ui| { t2.set(Some(Instant::now())); ui.invoke_helper_ask(q.into()); }, move |ui| {
            want(!ui.get_helper_busy(), "ещё думает")?;
            if let Some(b) = t.take() { log(format!("{:.1} с | {q} | {}", b.elapsed().as_secs_f32(), st(|s| s.talk.lines.iter().last().map(|l| l.text.to_string()).unwrap_or_default()))); snap(ui, &format!("claude-{n}")); }
            ok(ui)
        });
    }
}

/// Снимки всех экранов, чтобы посмотреть глазами.
/// Закрыть всё лишнее, но размер окна не трогать.
fn calm_here(ui: &App) { st(|s| s.unpop()); ui.set_panel(false); ui.invoke_talk(false); ui.invoke_back(); }

fn looks(p: &mut Plan) {
    p.group("Снимки");
    let shot = |p: &mut Plan, name: String, act: fn(&App)| {
        let t = Rc::new(std::cell::Cell::new(Instant::now())); let t2 = t.clone();
        p.step(name.clone(), 3000, move |ui| { act(ui); t2.set(Instant::now()); }, move |ui| { want(t.get().elapsed().as_millis() > 1100, "ждём")?; snap(ui, &name); Ok(()) });
    };
    p.step("нейтральный фон", 1500, |ui| { calm(ui); let l = std::env::var("SC_LANG").unwrap_or("ru".into()); st(|s| s.pick_lang(&l)); run(&std::env::var("SC_RUN").unwrap_or("scene silk".into())); }, |_| Ok(()));
    for name in ["Ночь за рулем", "Утро"] { p.step(format!("плейлист {name}"), 1500, move |_| { let l = st(|s| s.all.iter().filter_map(|e| e.found.tracks.clone()).find(|l| l.len() > 5)).unwrap_or_default(); st(|s| s.create(name, l.into_iter().skip(name.len()).take(6).collect())); }, |_| Ok(())); }
    let sizes: Vec<(u32, u32)> = std::env::var("SC_SIZES").unwrap_or("1180x780 340x820 420x72".into()).split(' ').filter_map(|s| { let (a, b) = s.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).collect();
    for (w, h) in sizes {
        let n = |s: &str| format!("{w}-{s}");
        p.step(format!("окно {w}x{h}"), 1500, move |ui| { calm(ui); ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)); }, |_| Ok(()));
        shot(p, n("01-главная"), |ui| ui.invoke_to_tab(0));
        shot(p, n("02-список"), |ui| { let v = st(|s| s.pages[0][1].ids.clone()); st(|s| { s.open(v.clone(), 0, false); s.start(v[0]); }); ui.invoke_show_sheet(false); });
        if h < 440 { shot(p, n("03-сообщение"), |ui| ui.invoke_quick_add()); shot(p, n("18-вход"), |_| st(|s| s.lock(""))); p.step("войти обратно", 1000, |_| st(|s| s.unlock()), |_| Ok(())); continue }
        shot(p, n("03-большой"), |ui| ui.invoke_show_sheet(true));
        shot(p, n("04-моя"), |ui| { ui.invoke_show_sheet(false); ui.invoke_to_tab(1); });
        shot(p, n("05-песни"), |ui| ui.invoke_look_for("bonobo".into()));
        shot(p, n("06-плейлисты"), |ui| ui.invoke_hunt_tab(1));
        shot(p, n("07-артисты"), |ui| ui.invoke_hunt_tab(3));
        shot(p, n("08-добавить"), |ui| { ui.invoke_hunt_tab(0); let (w, h) = size(ui); ui.invoke_add_track(ui.get_found_id(), 3, w - 60.0, h * 0.4); });
        shot(p, n("09-название"), |ui| ui.invoke_pop_pick(0));
        shot(p, n("10-меню"), |ui| { let (w, h) = size(ui); ui.invoke_row_menu(ui.get_found_id(), 2, w * 0.4, h * 0.3); });
        shot(p, n("11-добавлено"), |ui| { st(|s| s.unpop()); ui.invoke_quick_add(); });
        shot(p, n("12-панель"), |ui| { calm_here(ui); ui.set_panel(true); });
        shot(p, n("13-помощник"), |ui| { ui.set_panel(false); *HELPER.lock().unwrap() = "none".into(); ui.invoke_talk(true); });
        shot(p, n("14-ключ"), |ui| ui.invoke_helper_pick(2));
        shot(p, n("15-разговор"), |ui| { *HELPER.lock().unwrap() = "ok".into(); ui.invoke_helper_connect("".into(), "x".into()); });
        shot(p, n("16-ответ"), |ui| ui.invoke_helper_ask("Сделайте углы острее".into()));
        shot(p, n("17-сборка"), |ui| { ui.invoke_talk(false); ui.invoke_arrange_start(); });
        shot(p, n("18-вход"), |ui| { ui.invoke_arrange_done(); st(|s| s.lock("")); });
        shot(p, n("18-вход-нет-сети"), |_| st(|s| s.door_lost()));
        shot(p, n("18-вход-снова"), |ui| { ui.set_gate_lost(false); st(|s| s.lock(crate::explain(crate::api::Fail::Login))); });
        shot(p, n("19-инструкция1"), |ui| { st(|s| s.unlock()); ui.set_guide(true); });
        for k in 2..=5 { shot(p, n(&format!("19-инструкция{k}")), |ui| { let t: slint::SharedString = Key::RightArrow.into(); key(ui, &t); }); }
        shot(p, n("20-зима"), |ui| { ui.set_guide(false); run("snow on"); ui.invoke_to_tab(0); });
        shot(p, n("21-конец"), |_| run("snow off"));
    }
}

/// Настоящий Wallpaper Engine этого компьютера, только чтение.
fn steam(p: &mut Plan) {
    p.group("Настоящий Wallpaper Engine");
    p.step("панель", 1500, |ui| { calm(ui); ui.set_panel(true); }, |ui| want(ui.get_walls().row_count() > 0, "пусто"));
    p.step("подключился по адресу", 20_000, |ui| ui.invoke_engine_connect(std::env::var("SC_WE").unwrap_or("D:\\steam\\steamapps\\common\\wallpaper_engine".into()).into()), |ui| { want(!ui.get_engine_busy(), "ищет")?; want(ui.get_engine_total() > 0, ui.get_engine_note()) });
    p.step("панель целиком", 1500, |ui| { log(format!("обоев {}: {}", ui.get_engine_total(), ui.get_engine_note())); ui.invoke_engine_more(); }, |ui| { same(ui.get_engine().row_count() as i32, ui.get_engine_total())?; want(ui.get_engine().iter().all(|w| w.has_art), "без миниатюр") });
    let left = Rc::new(std::cell::Cell::new(0));
    for i in 0..60i32 {
        let (l1, l2) = (left.clone(), left.clone());
        p.step(format!("обои {i} идут"), 9000, move |ui| { l1.set(ui.get_engine_total()); if i < l1.get() { st(|s| s.say("-")); ui.invoke_pick_engine(i); note(crate::backdrop::FRAMES.load(Relaxed) as i32); } }, move |ui| {
            if i >= l2.get() { return Ok(()) }
            same(ui.get_engine_on(), i).map_err(|e| format!("{e}: {} | {:?}", ui.get_message(), st(|s| s.walls.get(i as usize).map(|w| w.file.clone()))))?;
            want(crate::backdrop::FRAMES.load(Relaxed) as i32 > noted() + 8, "стоит")?;
            if i % 9 == 0 { snap(ui, &format!("wall-{i}")); }
            Ok(())
        });
    }
    p.step("отключить", 1500, |ui| ui.invoke_engine_drop(), |ui| same(ui.get_engine_total(), 0));
}

fn files(p: &mut Plan) {
    let dir = prefs::beside("файлы для проверки");
    let _ = std::fs::remove_dir_all(&dir);
    let put = |n: &str, b: &[u8]| { let f = dir.join(n); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(&f, b).unwrap(); f };
    let png = { let mut o = std::io::Cursor::new(vec![]); image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([x as u8, y as u8, 90])).write_to(&mut o, image::ImageFormat::Png).unwrap(); o.into_inner() };
    let (pic, wrong, broken, text, empty) = (put("Моя картинка.png", &png), put("на самом деле png.jpg", &png), put("битая.png", &png[..60]), put("это текст.mp4", b"hello"), put("пусто.webm", b""));
    let real: Vec<PathBuf> = std::env::var("SC_VIDEO").ok().map(|v| v.split('|').map(PathBuf::from).filter(|p| p.is_file()).collect()).unwrap_or_default();
    p.group("Свои файлы");
    p.step("панель открыта", 1500, |ui| { calm(ui); ui.set_panel(true); }, |ui| { same(ui.get_walls().row_count(), 14)?; same(ui.get_own_walls().row_count(), 1) });
    let give = |f: Vec<PathBuf>| move |_: &App| { std::thread::spawn(move || crate::own::check_media(f)); };
    p.step("картинка становится фоном", 3000, give(vec![pic.clone()]), |ui| { same(ui.get_own_on(), 1)?; want(ui.get_own_walls().row_data(1).is_some_and(|w| w.has_art), "без миниатюры") });
    p.step("файл с чужим расширением", 3000, give(vec![wrong]), |ui| { same(ui.get_own_walls().row_count(), 3)?; same(ui.get_own_on(), 1) });
    p.step("та же картинка не задваивается", 3000, give(vec![pic.clone()]), |ui| same(ui.get_own_walls().row_count(), 3));
    for (n, f) in [("битая картинка", broken.clone()), ("текст вместо видео", text.clone()), ("пустое видео", empty), ("файла нет", dir.join("нет.mp4")), ("папка вместо файла", dir.clone())] {
        p.step(n, 4000, { let g = give(vec![f]); move |ui| { st(|s| s.say("-")); g(ui) } }, |ui| { says(ui, "Could not open {}. Windows does not know this format, try mp4")?; same(ui.get_own_walls().row_count(), 3) });
    }
    p.step("сразу несколько, часть битых", 4000, { let g = give(vec![broken, text, pic.clone()]); move |ui| { st(|s| s.say("-")); g(ui) } }, |ui| { says(ui, "Files that did not open: {}. Try mp4")?; want(ui.get_message().contains(": 2"), ui.get_message()) });
    for (i, v) in real.iter().enumerate() {
        let (a, b) = (v.clone(), v.clone());
        p.step(format!("настоящее видео {i}"), 8000, give(vec![a]), move |ui| { want(st(|s| s.prefs.backdrop == Kind::Video(b.clone())), "не выбралось")?; want(ui.get_has_backdrop(), "нет кадра")?; want(ui.get_own_walls().row_data(1).is_some_and(|w| w.has_art), "без миниатюры") });
        p.step(format!("видео {i} идёт"), 3000, |_| note(crate::backdrop::FRAMES.load(Relaxed) as i32), |_| want(crate::backdrop::FRAMES.load(Relaxed) as i32 > noted() + 15, "стоит"));
    }
    p.step("убрать играющий фон из списка", 2000, |ui| ui.invoke_drop_own(ui.get_own_on()), |ui| { same(ui.get_own_on(), -1)?; same(ui.get_wall_on(), 1) });
    p.step("сам файл остался", 100, |_| {}, { let f = pic.clone(); move |_| want(f.is_file(), "удалён!") });
    p.step("файл пропал, пока был фоном", 4000, { let f = dir.join("скоро исчезнет.mp4"); move |_| st(|s| s.set_backdrop(Kind::Video(f))) }, |ui| { same(ui.get_wall_on(), 1)?; says(ui, "This background cannot be opened: the file is missing or the format is not supported. Aurora is on instead") });
    p.group("Wallpaper Engine");
    // Ненастоящая библиотека Steam со всеми видами обоев.
    let lib = dir.join("Steam на диске");
    let we = lib.join("steamapps/workshop/content/431960");
    for i in 0..9 { put(&format!("Steam на диске/steamapps/workshop/content/431960/{i}/project.json"), json!({"type": (["video", "Video", "scene", "web", "application"][i % 5]), "file": format!("v{i}.mp4"), "title": format!("Обои {i}"), "preview": "preview.png"}).to_string().as_bytes()); put(&format!("Steam на диске/steamapps/workshop/content/431960/{i}/v{i}.mp4"), b"x"); put(&format!("Steam на диске/steamapps/workshop/content/431960/{i}/preview.png"), &png); }
    let only = dir.join("только сцены"); put("только сцены/1/project.json", br#"{"type":"scene","file":"scene.json"}"#);
    let feed = |d: PathBuf| move |_: &App| { let f = walls::from_folder(&d); st(|s| s.got_walls(f, Asked::Folder)); };
    p.step("папка без обоев", 500, feed(dir.join("нет такой")), |ui| { same(ui.get_engine_total(), 0)?; has(&ui.get_engine_note(), "There are no wallpapers in this folder. You need the wallpaper_engine folder from Steam") });
    p.step("обои есть, но не видео", 500, feed(only), |ui| { same(ui.get_engine_total(), 0)?; has(&ui.get_engine_note(), "Wallpapers found: {}, but none of them is a video. Only Wallpaper Engine itself can draw the other kinds") });
    for (n, d) in [("папка Steam", lib.clone()), ("папка steamapps", lib.join("steamapps")), ("сама папка обоев", we.clone()), ("одни обои", we.join("0"))] {
        p.step(n, 2500, feed(d), |ui| { same(ui.get_engine_total(), 4)?; want(ui.get_engine_note().contains(": 4") && ui.get_engine_note().contains(": 5"), ui.get_engine_note())?; want(ui.get_engine().iter().all(|w| w.has_art), "без миниатюр") });
        p.step(format!("{n}: отключить"), 1000, |ui| ui.invoke_engine_drop(), |ui| { same(ui.get_engine_total(), 0)?; want(st(|s| s.prefs.engine.is_empty()), "папка осталась") });
    }
    p.step("папка запомнена и читается после перезапуска", 2500, { let f = feed(lib.clone()); move |ui| { f(ui); st(|s| { s.walls.clear(); s.panel_opened(); }); } }, |ui| { same(st(|s| s.walls.len()), 4)?; same(ui.get_engine_total(), 4) });
    p.step("битое видео из обоев", 3000, |ui| ui.invoke_pick_engine(0), |ui| { same(ui.get_wall_on(), 1)?; says(ui, "This background cannot be opened: the file is missing or the format is not supported. Aurora is on instead") });
    p.step("диск отключили", 1500, { let d = we.clone(); move |_| { std::fs::rename(&d, d.with_extension("off")).unwrap(); st(|s| { s.walls.clear(); s.panel_opened(); }); } }, |ui| has(&ui.get_engine_note(), "The wallpaper folder is not available now. Connect the disk or choose the folder again"));
    p.step("диск вернули", 1500, { let d = we.clone(); move |_| { std::fs::rename(d.with_extension("off"), &d).unwrap(); st(|s| s.panel_opened()); } }, |ui| same(ui.get_engine_total(), 4));
    // Адрес вписывают руками: с кавычками, лишними пробелами, прямо из проводника.
    let common = lib.join("steamapps/common/wallpaper_engine"); std::fs::create_dir_all(&common).unwrap();
    let typed = |t: String| move |ui: &App| { ui.invoke_engine_drop(); st(|s| s.prefs.guided = true); ui.invoke_engine_connect(t.into()); };
    for (n, t) in [("адрес папки программы", common.display().to_string()), ("в кавычках", format!("  \"{}\" ", common.display())), ("со слешем на конце", format!("{}\\", lib.display())), ("косые черты в другую сторону", lib.display().to_string().replace('\\', "/")), ("адрес файла внутри", we.join("0/v0.mp4").display().to_string())] {
        p.step(n, 4000, typed(t), |ui| { want(!ui.get_engine_busy(), "ищет")?; same(ui.get_engine_total(), 4) });
    }
    for (n, t, en) in [("пустое поле", "", "Paste the address of the folder into the field above, or click Choose folder"), ("не адрес", "просто текст", "This does not look like a folder address. It should start with a disk letter, for example D:\\Steam"), ("нет такой папки", "Q:\\нет\\совсем", "There is no such folder on this computer. Check the address"), ("чужая папка", "C:\\Windows\\Fonts", "There are no wallpapers in this folder. You need the wallpaper_engine folder from Steam")] {
        p.step(n, 6000, typed(t.into()), move |ui| { want(!ui.get_engine_busy(), "ищет")?; same(ui.get_engine_total(), 0)?; has(&ui.get_engine_note(), en) });
    }
    p.step("в первый раз открывается инструкция", 1000, |ui| { st(|s| s.prefs.guided = false); ui.invoke_engine_folder(); }, |ui| want(ui.get_guide() && st(|s| s.prefs.guided), "не открылась"));
    p.step("инструкция закрывается", 1000, |ui| key(ui, "\u{1b}"), |ui| want(!ui.get_guide(), "открыта"));
    p.step("и снова подключить", 4000, typed(lib.display().to_string()), |ui| same(ui.get_engine_total(), 4));
    p.step("показать все", 3000, |ui| ui.invoke_engine_more(), |ui| { same(ui.get_engine().row_count(), st(|s| s.walls.len()))?; same(ui.get_engine().row_count() as i32, ui.get_engine_total()) });
}

/// Обезьянка: случайные действия и клики настоящей мышью, в том числе при плохой связи.
fn monkey(p: &mut Plan, seed: u64, n: u32) {
    p.group("Обезьянка");
    let s = Rc::new(RefCell::new(hash(&format!("обезьянка {seed}")) | 1));
    for k in 0..n {
        let s = s.clone();
        p.step(format!("{seed}/{k}"), 1, move |ui| {
            let mut rnd = |n: u32| { let mut v = s.borrow_mut(); *v ^= *v << 13; *v ^= *v >> 7; *v ^= *v << 17; (*v % n as u64) as u32 };
            let (w, h) = size(ui);
            let at = |r: &mut dyn FnMut(u32) -> u32| (r(w as u32 + 40) as f32 - 20.0, r(h as u32 + 40) as f32 - 20.0);
            // Без входа обезьянка стучится в закрытую дверь, а потом входит.
            if k % 50 == 49 && ui.get_gate() == 2 { weather(0); *super::COOKIE.lock().unwrap() = format!("обезьянка {k}"); if ui.get_form() == 2 { ui.window().set_size(slint::LogicalSize::new(1180.0, 780.0)); } if ui.get_gate_lost() { ui.invoke_gate_again(); } }
            match rnd(49) {
                0..=9 => { let (x, y) = at(&mut rnd); click(ui, x, y); }
                10 => { let (x, y) = at(&mut rnd); press(ui, x, y, PointerEventButton::Right); release(ui, x, y, PointerEventButton::Right); }
                11..=13 => { let (x, y) = at(&mut rnd); press(ui, x, y, PointerEventButton::Left); for _ in 0..3 { let (x, y) = at(&mut rnd); drag(ui, x, y); } let (x, y) = at(&mut rnd); if rnd(8) > 0 { release(ui, x, y, PointerEventButton::Left); } }
                14..=16 => { let (x, y) = at(&mut rnd); ui.window().dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x: rnd(400) as f32 - 200.0, delta_y: rnd(600) as f32 - 300.0 }); }
                17..=19 => { let t = [" ", "s", "r", "m", "l", "b", "f", "e", "c", "1", "2", "/", "\u{1b}", "\u{8}", "\n", "\u{F700}", "\u{F701}", "\u{F702}", "\u{F703}"][rnd(19) as usize]; if rnd(5) == 0 { hold(ui, Key::Control, t) } else { key(ui, t) } }
                20 => weather([0, 0, 0, 1, 2, 3, 4, 5, 6, 7][rnd(10) as usize]),
                21 => { let q = ["ночь", "пусто", "🔥", "", "a"][rnd(5) as usize]; ui.invoke_look_for(q.into()); }
                22 => ui.invoke_next(), 23 => ui.invoke_prev(), 24 => ui.invoke_seek(rnd(120) as f32 / 100.0 - 0.1),
                25 => ui.invoke_collect(), 26 => ui.invoke_refresh(),
                27 => { let (a, b) = (700 + rnd(1400), 560 + rnd(700)); ui.window().set_size(slint::LogicalSize::new(a as f32, b as f32)); }
                28 => st(|s| { let t = format!("https://soundcloud.com/lab-{}/{}", rnd(9), ["", "sets/list-84", "song-29", "song-31", "sets/list-82"][rnd(5) as usize]); s.add_text(&t) }),
                29 => { let c = custom::patch(&st(|s| s.custom.clone()), &match rnd(4) { 0 => json!({"theme": {"corners": rnd(29), "cards": 0.7 + rnd(9) as f32 / 10.0, "speed": 0.3 + rnd(27) as f32 / 10.0}}), 1 => json!({"buttons": (0..rnd(7)).map(|i| json!({"name": format!("к{i}"), "icon": "bolt", "run": [(["next", "scene waves", "light", "sheet"][i as usize % 4])]})).collect::<Vec<_>>()}), 2 => json!({"layout": layout::ALL.iter().filter(|_| rnd(3) > 0).map(|p| json!({"part": p, "h": (["Start", "Middle", "End"][rnd(3) as usize]), "dx": rnd(9), "v": (["Start", "End"][rnd(2) as usize]), "dy": rnd(3)})).collect::<Vec<_>>()}), _ => json!({"theme": null}) }); if let Ok(c) = c { st(|s| s.apply_custom(c)); } }
                30 => { let (a, z) = (st(|s| s.all.len()) as u32, rnd(1000)); if let Some(id) = (a > 0).then(|| (z % a) as usize) { st(|s| s.start(id)); } }
                31 => ui.invoke_mute(), 32 => ui.invoke_set_shuffle(), 33 => ui.invoke_set_repeat(),
                34 => ui.invoke_hunt_tab(rnd(4) as i32), 35 => ui.invoke_hunt_more(), 36 => ui.invoke_quick_add(), 37 => ui.invoke_message_do(),
                38 => { let n = ui.get_pop_items().row_count() as u32; match ui.get_pop() { 0 => { let (x, y) = at(&mut rnd); ui.invoke_add_now(x, y) } 4 => ui.invoke_pop_name(["Ночь", "", "я".repeat(200).as_str()][rnd(3) as usize].into()), _ => ui.invoke_pop_pick(rnd(n + 2) as i32) } }
                39 => { let all = st(|s| s.targets()); if !all.is_empty() { let id = all[rnd(all.len() as u32) as usize].2 as i32; match rnd(4) { 0 => ui.invoke_rename_list(id), 1 => if st(|s| s.lists.all.iter().any(|l| l.key == s.all[id as usize].found.link)) { ui.invoke_delete_list(id) }, 2 => st(|s| s.start(id as usize)), _ => st(|s| s.open_alone(id as usize)) } } }
                40 => { let (x, y) = at(&mut rnd); let id = ui.get_playing_shelf(); if id >= 0 { ui.invoke_row_menu(id, ui.get_playing_track(), x, y); } }
                41 => { let (a, b) = [(340, 820), (420, 72), (150, 56), (240, 500), (1180, 780), (2000, 80)][rnd(6) as usize]; ui.window().set_size(slint::LogicalSize::new(a as f32, b as f32)); }
                42 => st(|s| s.pick_lang(["ru", "en", ""][rnd(3) as usize])),
                44 => if ui.get_framing() { ui.invoke_frame_end(rnd(2) == 0) } else { ui.invoke_frame_start() },
                45 => { let r = || rnd(200) as f32 / 100.0 - 0.5; match (r() * 4.0) as i32 { 0 => ui.invoke_frame_drag(r(), r()), 1 => ui.invoke_frame_wheel(r() / 4.0, r(), r()), 2 => ui.invoke_frame_slide(r()), _ => ui.invoke_frame_fit(r() > 0.5) } }
                46 => { let f = prefs::beside("обезьянка.png"); if !f.is_file() { image::RgbImage::from_fn(300, 520, |x, y| image::Rgb([x as u8, y as u8, 90])).save(&f).unwrap(); } st(|s| s.set_backdrop(Kind::Picture(f))); ui.invoke_frame_start(); }
                48 => if rnd(5) == 0 { *super::COOKIE.lock().unwrap() = String::new(); st(|s| s.sign_out()) },
                43 => ui.invoke_set_fall(rnd(140) as f32 / 100.0 - 0.2, rnd(140) as f32 / 100.0 - 0.2),
                _ => run(["snow", "scene rain", "scene vinyl", "scene none", "light", "scene city", "scene deep"][rnd(7) as usize]),
            }
        }, |_| Ok(()));
    }
    p.step("после обезьянки вошли обратно", 9000, |ui| { calm(ui); *super::COOKIE.lock().unwrap() = "назад".into(); }, |ui| { if ui.get_gate_lost() { ui.invoke_gate_again(); } same(ui.get_gate(), 0) });
    p.step("после обезьянки всё работает", 9000, |ui| { calm(ui); run("shuffle off; repeat off; light off"); ui.window().set_size(slint::LogicalSize::new(1180.0, 780.0)); let id = shelf(&list(8000)); note(id as i32); st(|s| s.start(id)); }, |ui| playing(ui).map_err(|e| st(|s| { let one = &s.all[noted() as usize]; format!("{e}; список: ждёт ответа {}, состояние {}, треков {:?}, ждём {:?}, играет {:?}, виджет готов {}, занят {}", one.loading, one.row.state, one.found.tracks.as_ref().map(|t| t.len()), s.wanted, s.playing, s.web_ready, s.looking) })));
}

pub fn start(ui: &App) -> Option<slint::Timer> {
    let what = std::env::var("SC_EXAM").ok()?;
    let mut plan = Plan::default();
    plan.group("Запуск");
    // Смотрим до первой обложки: пока её нет, фон обязан знать свой цвет.
    let toned = crate::backdrop::tone() == (crate::backdrop::rgb(ui.get_want_tint()), crate::backdrop::rgb(ui.get_want_accent()));
    plan.step("цвет фона известен сразу", 500, |_| {}, move |_| want(toned, "фон не знает цвета до первой обложки"));
    // Группа gate начинает без входа, остальные уже вошли.
    if what == "gate" { plan.step("звук и экран входа", 9000, |_| {}, |ui| want(st(|s| s.web_ready) && ui.get_gate() == 2, "не проснулся")); }
    else { plan.step("звук и главная", 9000, |_| {}, |ui| want(st(|s| s.web_ready) && ui.get_home().row_count() > 0 && ui.get_gate() == 0, "не проснулся")); }
    let seed: u64 = std::env::var("SC_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    for w in what.split(',') { match w { "music" => music(&mut plan), "gate" => super::news::gate(&mut plan), "net" => net(&mut plan), "shape" => shape(&mut plan), "keys" => keys(&mut plan), "real" => real(&mut plan), "poster" => super::news::poster(&mut plan), "steam" => steam(&mut plan), "looks" => looks(&mut plan), "acts" => acts(&mut plan), "files" => files(&mut plan), "search" => news::search(&mut plan), "lists" => news::lists(&mut plan), "lang" => news::lang(&mut plan), "forms" => news::forms(&mut plan), "bar" => news::bar(&mut plan), "frame" => news::frames_of(&mut plan), "scenes" => news::scenes(&mut plan), "minds" => news::minds(&mut plan), "sign" => news::sign(&mut plan), _ => monkey(&mut plan, seed, w.trim_start_matches("monkey").parse().unwrap_or(2000)) } }
    let total = plan.steps.len();
    for (g, n) in &plan.counts { log(format!("группа {g}: {n}")); }
    let (weak, timer, begun) = (ui.as_weak(), slint::Timer::default(), Instant::now());
    let mut now: Option<(Step2, Instant)> = None;
    let (mut good, mut bad) = (0, 0);
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
        let Some(ui) = weak.upgrade() else { return };
        // Пока открывается браузер, состояние занято: подождём.
        if with(|_| ()).is_none() { return }
        if let Some((s, t)) = &now {
            let spent = t.elapsed().as_millis() as u64;
            let r = (s.until)(&ui).and_then(|_| audit(&ui).map_err(|e| format!("ЦЕЛОСТЬ: {e}")));
            match r {
                Ok(()) if spent >= 3 => good += 1,
                Err(e) if spent >= s.limit.max(400) => { bad += 1; log(format!("ПРОВАЛ {}: {e}", s.name)); if bad < 9 { snap(&ui, &format!("fail-{bad}")); } }
                _ => return,
            }
            now = None;
        }
        if let Some(s) = plan.steps.pop_front() {
            (s.act)(&ui);
            now = Some((Step2 { name: s.name, until: s.until, limit: s.limit }, Instant::now()));
        } else if total > 0 && begun.elapsed().as_millis() > 0 && good + bad == total {
            log(format!("ИТОГ: {good} из {total}, провалов {bad}, {:.0} с, запросов {}", begun.elapsed().as_secs_f32(), super::ASKED.load(Relaxed)));
            bad = total + 1;
            let _ = slint::quit_event_loop();
        }
    });
    Some(timer)
}
struct Step2 { name: String, until: Until, limit: u64 }
