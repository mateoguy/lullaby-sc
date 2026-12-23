//! Самопроверка без мыши. Режим в SC_BENCH, результат пишется в SC_LOG.
use crate::{App, Part, backdrop, log, with};
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, rc::Rc, time::{Duration, Instant}};

thread_local!(static LEVELS: RefCell<Vec<(Instant, f64)>> = const { RefCell::new(vec![]) });
pub fn level(v: f64) { LEVELS.with(|l| l.borrow_mut().push((Instant::now(), v))); }

fn sample(what: &str) {
    LEVELS.with(|l| l.borrow_mut().clear());
    with(|s| s.js("{let i=0;const t=setInterval(()=>{cmd.level();if(++i>45)clearInterval(t)},15)}".into()));
    log(format!("-- {what}"));
}

fn levels(what: &str) {
    LEVELS.with(|l| {
        let l = l.borrow();
        let v: Vec<f64> = l.iter().map(|x| x.1).collect();
        let (Some(a), Some(z)) = (v.first(), v.last()) else { return log(format!("{what}: нет замеров")) };
        let span = (a - z).abs().max(0.0001);
        let jump = v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max) / span;
        let turns = v.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < -1e-6).count();
        let done = l.iter().find(|x| (x.1 - z).abs() < span * 0.02).map_or(0, |x| (x.0 - l[0].0).as_millis());
        log(format!("{what}: {a:.2} -> {z:.2}, самый большой шаг {:.0}% пути, разворотов {turns}, доехал за {done} мс; {}", jump * 100.0, v.iter().step_by(4).map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" ")));
    });
}

pub fn start(ui: &App) -> Option<slint::Timer> {
    let mode = std::env::var("SC_BENCH").ok()?;
    let frames: Rc<RefCell<Vec<Instant>>> = Rc::default();
    let sink = frames.clone();
    let born = Instant::now();
    // Отдельно от кадров: замирает ли сам плеер. Когда рисовать нечего, кадров нет, но это не рывок.
    let last = std::cell::Cell::new(Instant::now());
    let beat = slint::Timer::default();
    beat.start(slint::TimerMode::Repeated, Duration::from_millis(3), move || { let gap = last.replace(Instant::now()).elapsed().as_millis(); if gap > 20 { log(format!("замер на {gap} мс на {:.2} с", born.elapsed().as_secs_f32())); } });
    std::mem::forget(beat);
    ui.on_probe(move |_| {
        let (mut f, now) = (sink.borrow_mut(), Instant::now());
        if let Some(gap) = f.last().map(|l| (now - *l).as_millis()).filter(|g| *g > 25 && *g < 1000) { log(format!("рывок {gap} мс на {:.2} с", born.elapsed().as_secs_f32())); }
        f.push(now);
        0.0
    });
    let (weak, timer, mut n) = (ui.as_weak(), slint::Timer::default(), 0);
    let mut drawn = 0;
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade() else { return };
        n += 1;
        let shelf = || ui.get_shelves().row_data(ui.get_current() as usize).unwrap_or_default();
        let state = |name: &str| {
            let s = shelf();
            log(format!("[{name}] экран={} лента: {} шт, {} «{}» ({}) треков={} | играет={} полка={} №{} «{}» {} | дальше «{}» | «{}»", ui.get_screen(), ui.get_shelves().row_count(), ui.get_current(), s.title, s.note, s.tracks.row_count(),
                ui.get_playing(), ui.get_playing_shelf(), ui.get_playing_track(), ui.get_now().title, ui.get_time_now(), ui.get_after().title, ui.get_message()));
        };
        let titles = |m: slint::ModelRc<crate::Block>| m.iter().map(|b| format!("{} ({})", b.title, b.items.row_count())).collect::<Vec<_>>().join(", ");
        let add = |l: &str| { with(|s| s.add_text(l)); };
        let grab = |p: Part| with(|s| s.shape.spot_of(p)).flatten().unwrap();
        let center = |p: Part| { let (x, y, w, h, _) = grab(p); (x + w / 2.0, y + h / 2.0) };
        let size = || { let s = ui.window().size().to_logical(ui.window().scale_factor()); (s.width, s.height) };
        match (mode.as_str(), n) {
            // Плавность каждого экрана.
            ("smooth", 24) => { log(format!("home: {}", titles(ui.get_home()))); frames.borrow_mut().clear(); drawn = backdrop::FRAMES.load(std::sync::atomic::Ordering::Relaxed); }
            ("smooth", 25..=44) => ui.invoke_scroll_page(if n % 2 == 0 { -240.0 } else { 240.0 }),
            ("smooth", 45) => { report("страница вниз-вверх", &frames); log(format!("кадров фона в секунду: {}", (backdrop::FRAMES.load(std::sync::atomic::Ordering::Relaxed) - drawn) / 5)); }
            ("smooth", 46..=61) => ui.invoke_slide_row(if n % 2 == 0 { 420.0 } else { -400.0 }),
            ("smooth", 62) => { report("полка вбок", &frames); ui.invoke_open_item(0, 0, 0); }
            ("smooth", 74) => frames.borrow_mut().clear(),
            ("smooth", 75..=94) => ui.invoke_go(ui.get_current() + if (n - 75) / 5 % 2 == 0 { 1 } else { -1 }),
            ("smooth", 95) => { report("лента обложек", &frames); state("список"); }
            ("smooth", 96..=115) => ui.invoke_scroll_list(if (n - 96) / 5 % 2 == 0 { -300.0 } else { 300.0 }),
            ("smooth", 116) => report("список треков", &frames),
            // Звук, перемешивание, очередь, похожее, сердечко.
            ("play", 20) => { log(format!("home: {}", titles(ui.get_home()))); ui.invoke_open_item(0, 1, 1); }
            ("play", 30) => { state("открыта полка"); ui.invoke_play(shelf().id, 0); }
            ("play", 46) => { state("играет"); ui.invoke_enqueue(shelf().id, 4); }
            ("play", 48) => { state("в очереди №4"); ui.invoke_next(); }
            ("play", 58) => { state("после очереди"); ui.invoke_next(); }
            ("play", 68) => { state("вернулись к списку, ждём №1"); ui.invoke_seek(0.985); }
            ("play", 94) => { state("трек доиграл сам, ждём №2"); ui.invoke_prev(); }
            ("play", 104) => { state("назад"); ui.invoke_toggle(); }
            ("play", 108) => { state("пауза"); }
            // Снимки настоящих экранов. Ничего не включает.
            ("tour", 24) => super::exam::snap(&ui, "1"),
            ("tour", 25) => ui.invoke_scroll_page(-900.0),
            ("tour", 34) => { super::exam::snap(&ui, "2"); ui.invoke_to_tab(1); }
            ("tour", 42) => { super::exam::snap(&ui, "3"); ui.invoke_open_item(1, 0, 0); }
            ("tour", 54) => { super::exam::snap(&ui, "4"); ui.invoke_show_sheet(true); }
            ("tour", 60) => { super::exam::snap(&ui, "5"); ui.invoke_show_sheet(false); ui.set_panel(true); }
            ("tour", 68) => super::exam::snap(&ui, "6"),
            // Открываются ли все до одного плейлисты и артисты с главной и из «Моей музыки».
            ("all", 20..=160) => with(|s| { let i = n - 20; if i < s.all.len() { s.load(i); } }).unwrap_or_default(),
            ("all", 176) => with(|s| {
                for (i, e) in s.all.iter().enumerate() { let t = e.found.tracks.as_ref().map(Vec::len); if t.is_none_or(|t| t == 0) { log(format!("полка {i}: состояние {} треков {t:?} {}", e.row.state, e.found.link)); } }
                log(format!("всего полок {}, загружено {}, треков {}", s.all.len(), s.all.iter().filter(|e| e.found.tracks.as_ref().is_some_and(|t| !t.is_empty())).count(), s.all.iter().filter_map(|e| e.found.tracks.as_ref()).map(Vec::len).sum::<usize>()));
            }).unwrap_or_default(),
            // Половина трека, потом перезапуск: продолжить с того же места.
            ("mid", 20) => ui.invoke_open_item(0, 1, 1),
            ("mid", 30) => ui.invoke_play(shelf().id, 0),
            ("mid", 42) => ui.invoke_seek(0.5),
            ("mid", 50) | ("resume", 16 | 44) => state("сейчас"),
            ("resume", 20) => ui.invoke_toggle(),
            ("radio", 20) => add("https://soundcloud.com/forss/flickermood"),
            ("radio", 32) => ui.invoke_play(shelf().id, 0),
            ("radio", 50) => { state("единственный трек"); ui.invoke_collect(); ui.invoke_seek(0.99); }
            ("radio", 76) => { state("список кончился"); ui.invoke_open_playing(); ui.invoke_collect(); }
            ("radio", 82) => { state("открыт играющий список"); log(format!("моя музыка: {}", titles(ui.get_mine()))); ui.invoke_set_shuffle(); }
            ("radio", 84) => { state("перемешано"); ui.invoke_set_repeat(); ui.invoke_set_repeat(); ui.invoke_seek(0.99); }
            ("radio", 108) => { state("повтор одного: тот же трек"); ui.invoke_toggle(); }
            // Громкость: уровень снимается прямо в движке.
            ("volume", 18) => ui.set_volume(0.8),
            ("volume", 24) => { sample("резко 80% -> 40%"); ui.set_volume(0.4); }
            ("volume", 29) => { levels("одним движением"); ui.set_volume(0.5); }
            ("volume", 34) => { sample("чуть-чуть"); ui.invoke_louder(-0.04); }
            ("volume", 39) => { levels("один щелчок колеса"); }
            ("volume", 40) => { sample("сразу до нуля"); ui.invoke_mute(); }
            ("volume", 45) => { levels("без звука"); ui.invoke_mute(); }
            ("volume", 50) => log(format!("вернулось: {:.2}", ui.get_volume())),
            // Сборка интерфейса.
            ("arrange", 18) => ui.invoke_arrange_start(),
            ("arrange", 22) => { frames.borrow_mut().clear(); let (x, y) = center(Part::Shuffle); ui.invoke_grab_down(x, y); }
            ("arrange", 23..=34) => { let (w, h) = size(); let t = (n - 23) as f32 / 11.0; let (x, y) = center(Part::Shuffle); ui.invoke_grab_move(x + (w - 60.0 - x) * t, y + (h * 0.45 - y) * t); }
            ("arrange", 35) => ui.invoke_grab_up(),
            ("arrange", 39) => { report("перетаскивание", &frames); log(format!("перемешать у правого края: {:?}", grab(Part::Shuffle))); let (x, y) = center(Part::Repeat); ui.invoke_grab_down(x, y); }
            ("arrange", 40..=45) => { let (x, y) = center(Part::Prev); let _ = y; ui.invoke_grab_move(x, size().1 - 30.0); }
            ("arrange", 46) => { log(format!("держим повтор над «назад», «назад» отъехал: {:?}", grab(Part::Prev))); ui.invoke_grab_up(); }
            ("arrange", 50) => { let (x, y) = center(Part::Search); ui.invoke_grab_down(x, y); }
            ("arrange", 51..=56) => { let (w, h) = size(); ui.invoke_grab_move(w / 2.0, h * 0.45); }
            ("arrange", 57) => { ui.invoke_grab_up(); let (x, y) = center(Part::Look); ui.invoke_grab_down(x, y); }
            ("arrange", 58..=61) => { let (w, h) = size(); ui.invoke_grab_move(w / 2.0, h * 0.45); }
            ("arrange", 62) => { ui.invoke_grab_up(); }
            ("arrange", 66) => { log(format!("поиск в лотке: {}, «Вид» в лотке: {}", grab(Part::Search).4, grab(Part::Look).4)); ui.invoke_arrange_done(); }
            ("arrange", 72) => { ui.invoke_arrange_start(); ui.invoke_arrange_preset(2); }
            ("arrange", 78) => ui.invoke_arrange_done(),
            // Виды для снимков.
            ("look", 28) => ui.invoke_open_item(0, 1, 2),
            ("look", 36) => ui.invoke_play(shelf().id, 0),
            ("look", 48) => ui.invoke_show_sheet(true),
            ("look", 56) => ui.invoke_flip(true),
            ("look", 66) => { state("после листания"); ui.invoke_show_sheet(false); }
            ("look", 70) => ui.set_panel(true),
            ("look", 82) => { ui.set_panel(false); ui.invoke_to_tab(1); }
            ("mine", 14) => ui.invoke_to_tab(1),
            ("mine", 30) => { log(format!("моя музыка: {}", titles(ui.get_mine()))); ui.invoke_scroll_page(-500.0); }
            ("search", 16) => ui.invoke_look_for("bonobo".into()),
            ("search", 28) => { log(format!("нашлось треков {}, первый «{}»", ui.get_found_tracks().row_count(), ui.get_found_tracks().row_data(0).unwrap_or_default().title)); super::exam::snap(&ui, "found"); ui.invoke_play(ui.get_found_id(), 0); }
            ("search", 36) => ui.invoke_hunt_more(),
            ("search", 44) => { state("playing result"); log(format!("после второй страницы {}", ui.get_found_tracks().row_count())); ui.invoke_hunt_tab(1); }
            ("search", 50) => { log(format!("плейлистов {}", ui.get_found_cards().row_count())); super::exam::snap(&ui, "sets"); ui.invoke_hunt_open(0); }
            ("search", 54) => { state("found shelf"); log(format!("addable={}", shelf().addable)); ui.invoke_keep(shelf().id); }
            ("search", 58) => { log(format!("addable after keep={} kept={}, моя музыка: {}", shelf().addable, shelf().kept, titles(ui.get_mine()))); ui.invoke_drop_shelf(shelf().id); }
            ("search", 62) => { log(format!("после удаления: addable={}, моя музыка: {}", shelf().addable, titles(ui.get_mine()))); ui.invoke_back(); ui.invoke_look_for("qzxjwvkqpzzxq".into()); }
            ("search", 74) => { log(format!("ничего: {} {}", ui.get_found_tracks().row_count(), ui.get_hunt_note())); super::exam::snap(&ui, "none"); }
            // Форма входа в карточке и её закрытие.
            ("site", 16) => { ui.invoke_to_tab(0); with(|s| s.lock("")); }
            ("site", 60) => { log(format!("форма: {}", ui.get_door())); with(|s| s.unlock()); }
            _ => {}
        }
        if (mode.as_str(), n) == ("smooth", 118) { frames.borrow_mut().clear(); }
        if (mode.as_str(), n) == ("smooth", 126) { log(format!("кадров интерфейса без движения за 2 с: {}", frames.borrow().len())); }
    });
    Some(timer)
}

fn report(name: &str, frames: &RefCell<Vec<Instant>>) {
    let mut f = frames.borrow_mut();
    let mut d: Vec<f64> = f.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).filter(|d| *d < 1000.0).collect();
    f.clear();
    if d.is_empty() { return log(format!("{name}: no frames")) }
    d.sort_by(f64::total_cmp);
    let avg = d.iter().sum::<f64>() / d.len() as f64;
    let p = |q: f64| d[((d.len() - 1) as f64 * q) as usize];
    log(format!("{name}: {} frames, avg {avg:.2} ms ({:.0} fps), p95 {:.2}, p99 {:.2}, max {:.2}", d.len(), 1000.0 / avg, p(0.95), p(0.99), p(1.0)));
}
