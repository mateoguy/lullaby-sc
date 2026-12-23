//! Проверки второй версии: поиск, плейлисты, языки, размеры окна, панель задач, фоны, помощники и вход.
use super::{COOKIE, HEARD, HELPER, VAULT, exam::*};
use crate::{App, RawTrack, backdrop::{self, Kind}, custom, layout, lists::{self, Pop}, prefs, system};
use serde_json::json;
use slint::{ComponentHandle, Model, platform::Key};
use std::{cell::{Cell, RefCell}, collections::HashSet, path::PathBuf, rc::Rc, sync::atomic::Ordering::Relaxed};

fn links(id: i32) -> Vec<String> { st(|s| s.all[id as usize].found.tracks.iter().flatten().map(|t| t.link.clone()).collect()) }
/// Без видеокарты фон обновляется пару раз в секунду: ждать пять кадров незачем.
fn enough() -> i32 { if std::env::var_os("SC_NO_GPU").is_some() { 1 } else { 5 } }
fn frames() -> i32 { backdrop::FRAMES.load(Relaxed) as i32 }
fn arrow(ui: &App, k: Key) { let t: slint::SharedString = k.into(); key(ui, &t); }
fn how(v: &str) { *HELPER.lock().unwrap() = v.into(); }
fn found_playable(ui: &App) -> usize { let id = ui.get_found_id() as usize; st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().position(|t| !t.blocked && t.id % 29 != 0 && t.id % 31 != 0 && t.dur > 50_000.0).unwrap()) }

pub(super) fn search(p: &mut Plan) {
    p.group("Поиск");
    p.step("сразу показывает песни", 4000, |ui| { calm(ui); ui.invoke_look_for("bonobo".into()); }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; same((ui.get_screen(), ui.get_hunt()), (3, 0))?; want(ui.get_found_tracks().row_count() > 30, format!("песен {}", ui.get_found_tracks().row_count())) });
    p.step("у видимых песен есть обложки", 4000, |ui| ui.invoke_found_rows(0, 12), |ui| { let n = ui.get_found_tracks().iter().take(12).filter(|t| t.has_art).count(); want(n >= 5, format!("обложек {n}")) });
    p.step("песня включается прямо из поиска", 4000, |ui| { let i = found_playable(ui); ui.invoke_play(ui.get_found_id(), i as i32); }, |ui| { playing(ui)?; same(ui.get_playing_shelf(), ui.get_found_id())?; same(ui.get_screen(), 3) });
    let was: Rc<RefCell<(String, usize)>> = Rc::default();
    for k in 0..3 {
        let (a, b) = (was.clone(), was.clone());
        p.step(format!("подгрузка вниз, страница {}", k + 2), 4000, move |ui| { *a.borrow_mut() = (ui.get_now().title.to_string(), ui.get_found_tracks().row_count()); ui.invoke_hunt_more(); }, move |ui| { let (t, n) = b.borrow().clone(); want(ui.get_found_tracks().row_count() > n, "не подгрузилось")?; same(ui.get_now().title.to_string(), t)?; playing(ui) });
    }
    p.step("дальше страниц нет: тишина без ошибок", 700, |ui| { note(ui.get_found_tracks().row_count() as i32); ui.invoke_hunt_more(); }, |ui| { same(ui.get_found_tracks().row_count() as i32, noted())?; want(!ui.get_hunt_busy(), "крутится") });
    p.step("«дальше» идёт по найденному", 4000, |ui| { note(ui.get_playing_track()); ui.invoke_next(); }, |ui| { want(ui.get_playing_track() > noted(), "стоит")?; same(ui.get_playing_shelf(), ui.get_found_id()) });
    for (tab, name) in [(1, "плейлисты"), (2, "альбомы"), (3, "артисты")] {
        p.step(format!("вкладка «{name}»"), 4000, move |ui| ui.invoke_hunt_tab(tab), move |ui| { want(!ui.get_hunt_busy(), "ищет")?; same(ui.get_hunt(), tab)?; want(ui.get_found_cards().row_count() >= 20, format!("карточек {}", ui.get_found_cards().row_count())) });
        p.step(format!("«{name}»: обложки"), 4000, |ui| ui.invoke_hunt_shown(0, 10), |ui| { let n = ui.get_found_cards().iter().take(10).filter(|t| t.has_thumb).count(); want(n >= 3, format!("обложек {n}")) });
        p.step(format!("«{name}»: ещё страница"), 4000, |ui| { note(ui.get_found_cards().row_count() as i32); ui.invoke_hunt_more(); }, |ui| { want(ui.get_found_cards().row_count() as i32 > noted(), "не подгрузилось")?; let ids: Vec<i32> = ui.get_found_cards().iter().map(|c| c.id).collect(); same(ids.iter().collect::<HashSet<_>>().len(), ids.len()) });
        p.step(format!("«{name}»: открыть карточку"), 4000, |ui| ui.invoke_hunt_open(4), |ui| { same((ui.get_screen(), ui.get_current()), (2, 4))?; want(ui.get_from_search(), "не помнит, откуда пришли")?; let id = st(|s| s.view[4]); want(st(|s| s.all[id].row.state == 1), "не загрузился") });
        p.step(format!("«{name}»: назад к находкам"), 1000, |ui| ui.invoke_back(), move |ui| { same((ui.get_screen(), ui.get_hunt()), (3, tab))?; want(ui.get_found_cards().row_count() > 20, "пусто") });
        p.step(format!("«{name}»: включить с карточки"), 5000, |ui| { let at = ui.get_found_cards().iter().position(|c| { let id = c.id as u64; let _ = id; c.state != 2 }).unwrap() as i32; ui.invoke_hunt_start(at + 2); }, |ui| want(ui.get_playing() || !ui.get_message().is_empty(), "тишина"));
    }
    p.step("обратно к песням без нового запроса", 700, |ui| { note(st(|s| s.hunt.turn) as i32); ui.invoke_hunt_tab(0); }, |ui| { same(ui.get_hunt(), 0)?; want(ui.get_found_tracks().row_count() > 60, "песни пропали")?; want(!ui.get_hunt_busy(), "ищет заново")?; same(st(|s| s.hunt.turn) as i32, noted()) });
    p.step("новый запрос не прерывает музыку", 4000, |ui| { let i = found_playable(ui); ui.invoke_play(ui.get_found_id(), i as i32); ui.invoke_look_for("другое".into()); }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; playing(ui)?; want(ui.get_playing_shelf() != ui.get_found_id(), "старый список подменили") });
    p.step("вкладка сохраняется при новом запросе", 4000, |ui| { ui.invoke_hunt_tab(1); ui.invoke_look_for("третье".into()); }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; same(ui.get_hunt(), 1)?; want(ui.get_found_cards().row_count() > 20, "пусто") });
    p.step("вкладки щёлкают быстрее ответа", 5000, |ui| { weather(4); ui.invoke_look_for("быстро".into()); for t in [0, 1, 2, 3, 2, 0] { ui.invoke_hunt_tab(t); } }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; weather(0); same(ui.get_hunt(), 0)?; want(ui.get_found_tracks().row_count() > 30, "пусто") });
    p.step("нет сети: сказано словами", 4000, |ui| { weather(1); ui.invoke_look_for("без сети".into()); }, |ui| { want(!ui.get_hunt_busy(), "ищет")?; same(ui.get_found_tracks().row_count(), 0)?; has(&ui.get_hunt_note(), "Could not reach SoundCloud. Check the internet connection") });
    p.step("сеть вернулась: тот же запрос проходит", 4000, |ui| { weather(0); ui.invoke_look_for("без сети".into()); }, |ui| want(ui.get_found_tracks().row_count() > 30, ui.get_hunt_note()));
    p.step("ссылка в поле поиска открывается сама", 4000, |ui| ui.invoke_look_for("https://soundcloud.com/lab-1/sets/list-80?si=1".into()), |ui| { same(ui.get_screen(), 2)?; same(st(|s| s.all[s.view[0]].found.link.clone()).as_str(), "https://soundcloud.com/lab-1/sets/list-80") });
    p.step("поиск закрыли: всё чисто", 1000, |ui| { ui.invoke_look_for("ещё".into()); ui.invoke_leave_search(); }, |ui| { same((ui.get_screen(), ui.get_tab(), ui.get_hunt()), (0, 0, 0))?; same(ui.get_found_tracks().row_count(), 0)?; same(ui.get_found_id(), -1) });
    p.step("печать в поле доводит до находок", 4000, |ui| ui.invoke_type_search("печатаю".into()), |ui| { same(ui.get_screen(), 3)?; want(ui.get_found_tracks().row_count() > 30, "пусто") });
    p.step("Esc закрывает поиск", 1500, |ui| arrow(ui, Key::Escape), |ui| want(ui.get_screen() != 3, "открыт"));
}

pub(super) fn lists(p: &mut Plan) {
    fn by(name: &str) -> Option<lists::List> { st(|s| s.lists.all.iter().find(|l| l.name == name).cloned()) }
    fn count(name: &str) -> usize { by(name).map_or(0, |l| l.tracks.len()) }
    fn id_of(name: &str) -> usize { let k = by(name).unwrap().key; st(|s| s.known[&k]) }
    fn pick(ui: &App, name: &str) { let i = ui.get_pop_items().iter().position(|c| c.title == name).unwrap_or_else(|| panic!("нет строки {name}")); ui.invoke_pop_pick(i as i32); }
    fn good(k: usize) -> impl Fn(&RawTrack) -> bool { move |t| !t.blocked && t.id % 29 != 0 && t.id % 31 != 0 && t.dur > 40_000.0 && k < 99 }
    p.group("Плейлисты");
    p.step("аккаунт загрузился", 5000, |ui| { calm(ui); st(|s| s.ask_account(Some(7))); }, |ui| want(ui.get_mine().row_count() >= 3 && !ui.get_user().is_empty(), "нет"));
    p.step("первая плитка в плейлистах: «Новый плейлист»", 1000, |ui| { ui.invoke_to_tab(1); let r = ui.get_mine().iter().position(|b| b.items.row_data(0).is_some_and(|c| c.plus)).expect("нет плитки"); ui.invoke_open_item(1, r as i32, 0); }, |ui| { same(ui.get_pop(), 4)?; same(ui.get_screen(), 1) });
    p.step("дать имя", 1000, |ui| ui.invoke_pop_name("  Ночь  ".into()), |ui| { same(ui.get_pop(), 0)?; same(by("Ночь").map(|l| l.tracks.len()), Some(0))?; says(ui, "Playlist created: {}") });
    p.step("записан на диск", 500, |_| {}, |_| same(prefs::read::<lists::Lists>(lists::FILE).map(|l| l.all.len()), Some(1)));
    p.step("то же имя получает номер", 1000, |ui| { st(|s| s.pop(Pop::Name(None), "", vec![], (0.0, 0.0))); ui.invoke_pop_name("Ночь".into()); }, |_| want(by("Ночь 2").is_some(), "нет"));
    p.step("пустое имя тоже годится", 1000, |ui| { st(|s| s.pop(Pop::Name(None), "", vec![], (0.0, 0.0))); ui.invoke_pop_name("   ".into()); }, |_| want(by(crate::t("New playlist")).is_some(), "нет"));
    let src = Rc::new(Cell::new(0usize));
    let a = src.clone();
    p.step("чужой плейлист на 60 треков", 3000, move |_| a.set(shelf(&list(87))), |_| { let id = st(|s| s.view[0]); want(st(|s| s.all[id].found.tracks.is_some()), "нет") });
    let a = src.clone();
    p.step("включить песню из него", 4000, move |_| { let id = a.get(); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().position(good(0)).unwrap()); st(|s| s.play(id, i)); }, playing);
    p.step("плюс у играющей песни спрашивает, куда", 1000, |ui| ui.invoke_add_now(300.0, 600.0), |ui| { same(ui.get_pop(), 1)?; want(ui.get_pop_items().row_count() >= 4, format!("строк {}", ui.get_pop_items().row_count())) });
    p.step("выбрать «Ночь»", 1000, |ui| pick(ui, "Ночь"), |ui| { same((ui.get_pop(), count("Ночь")), (0, 1))?; says(ui, "Added to the playlist: {}")?; same(ui.get_message_action().as_str(), crate::t("Change"))?; playing(ui) });
    p.step("кнопка «Изменить» открывает тот же выбор с галочкой", 1000, |ui| ui.invoke_message_do(), |ui| { same(ui.get_pop(), 1)?; want(ui.get_pop_items().iter().any(|c| c.title == "Ночь" && c.on), "нет галочки") });
    p.step("повторный выбор убирает", 1000, |ui| pick(ui, "Ночь"), |ui| { same(count("Ночь"), 0)?; says(ui, "Removed from the playlist: {}") });
    p.step("быстрое добавление летит в последний плейлист", 1000, |ui| { ui.invoke_message_do(); ui.invoke_quick_add(); }, |ui| { same((ui.get_pop(), count("Ночь")), (0, 1))?; playing(ui) });
    p.step("второй раз не задваивает", 1000, |ui| ui.invoke_quick_add(), |ui| { same(count("Ночь"), 1)?; says(ui, "Already in the playlist: {}") });
    for k in 0..8usize {
        let a = src.clone();
        p.step(format!("плюс в строке №{k}"), 1000, move |ui| { let id = a.get(); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().enumerate().filter(|(_, t)| good(0)(t)).nth(k + 1).unwrap().0); ui.invoke_add_track(id as i32, i as i32, 900.0, 300.0); pick(ui, "Ночь"); }, move |ui| { same(count("Ночь"), k + 2)?; playing(ui) });
    }
    p.step("новый плейлист сразу с песней", 1000, |ui| { ui.invoke_add_now(300.0, 600.0); ui.invoke_pop_pick(0); same(ui.get_pop(), 4).unwrap(); ui.invoke_pop_name("Утро".into()); }, |_| same(count("Утро"), 1));
    p.group("Свой плейлист играет");
    p.step("включить целиком", 4000, |_| { run("shuffle off; repeat off; radio off"); st(|s| s.start(s.known[&s.lists.all.iter().find(|l| l.name == "Ночь").unwrap().key.clone()])); }, |ui| { playing(ui)?; same(ui.get_playing_shelf(), id_of("Ночь") as i32) });
    let a = src.clone();
    p.step("добавить на ходу: порядок цел, песня станет последней", 1500, move |_| { let t = st(|s| s.all[a.get()].found.tracks.as_ref().unwrap().iter().filter(|t| good(0)(t)).nth(12).unwrap().clone()); let k = by("Ночь").unwrap().key; st(|s| s.put_in(&k, "Ночь", t)); }, |ui| { playing(ui)?; same(st(|s| s.deck.as_ref().map(|d| (d.order.len(), d.at, *d.order.last().unwrap()))), Some((10, 0, 9))) });
    p.step("убрать песню, которая играет: музыка не сбилась", 1500, |ui| { note(ui.get_playing_track()); let l = links(id_of("Ночь") as i32); st(|s| s.queue.clear()); let _ = l; ui.invoke_row_menu(ui.get_playing_shelf(), ui.get_playing_track(), 300.0, 300.0); let i = ui.get_pop_items().iter().position(|c| c.title == crate::t("Remove from this playlist")).unwrap(); ui.invoke_pop_pick(i as i32); }, |ui| { same(count("Ночь"), 9)?; playing(ui)?; want(ui.get_playing_shelf() != id_of("Ночь") as i32, "осталась в списке") });
    p.step("дальше: следующая из того же плейлиста", 4000, |ui| ui.invoke_next(), |ui| { playing(ui)?; same((ui.get_playing_shelf(), ui.get_playing_track()), (id_of("Ночь") as i32, 0)) });
    p.step("убрать песню перед той, что играет", 4000, |ui| { ui.invoke_next(); ui.invoke_next(); let id = id_of("Ночь"); let t = st(|s| s.track(id, 0).unwrap().clone()); note(ui.get_playing_track()); let k = by("Ночь").unwrap().key; st(|s| { s.popped = Pop::None; s.ask_where(t, (0.0, 0.0)); }); let _ = k; pick(ui, "Ночь"); }, |ui| { same(count("Ночь"), 8)?; same(ui.get_playing_track(), noted() - 1)?; playing(ui) });
    p.step("вперемешку и добавить ещё", 1500, { let a = src.clone(); move |_| { run("shuffle on"); let t = st(|s| s.all[a.get()].found.tracks.as_ref().unwrap().iter().filter(|t| good(0)(t)).nth(14).unwrap().clone()); let k = by("Ночь").unwrap().key; st(|s| s.put_in(&k, "Ночь", t)); } }, |ui| { same(st(|s| s.deck.as_ref().map(|d| d.order.iter().collect::<HashSet<_>>().len())), Some(9))?; playing(ui) });
    p.step("по порядку, повтор списка", 1000, |_| run("shuffle off; repeat off"), playing);
    p.group("Из рекомендаций");
    p.step("список кончился, включилось похожее", 9000, |ui| { run("radio on"); let id = id_of("Утро"); st(|s| s.start(id)); note(0); let _ = ui; }, |ui| {
        if noted() == 0 { if ui.get_playing() && st(|s| s.radio.is_some()) { note(1); ui.invoke_seek(0.99); } return Err("нет похожего".into()) }
        want(st(|s| s.all[s.playing.unwrap().0].found.link.starts_with("radio:")), "не перешёл на похожее")?; playing(ui)
    });
    p.step("понравилось: одно нажатие, и она в плейлисте", 1500, |ui| { note(count("Утро") as i32); let k = by("Утро").unwrap().key; st(|s| { s.lists.recent.retain(|r| *r != k); s.lists.recent.insert(0, k); }); key(ui, "a"); }, |ui| { same(count("Утро") as i32, noted() + 1)?; want(st(|s| s.all[s.playing.unwrap().0].found.link.starts_with("radio:")), "сбилось")?; playing(ui) });
    p.step("та же клавиша на русской раскладке", 1500, |ui| key(ui, "ф"), |ui| says(ui, "Already in the playlist: {}"));
    p.group("Плейлист из аккаунта");
    let theirs: Rc<RefCell<(String, String, usize)>> = Rc::default();
    let t = theirs.clone();
    p.step("есть среди вариантов", 2000, move |ui| { if let Some(x) = st(|s| s.targets()).into_iter().find(|x| x.0.starts_with("https://")) { *t.borrow_mut() = x; } st(|s| s.unpop()); let _ = ui; }, { let t = theirs.clone(); move |_| want(!t.borrow().0.is_empty(), format!("нет: {:?}", st(|s| s.targets()).len())) });
    let (t, u) = (theirs.clone(), theirs.clone());
    p.step("открыть его", 4000, move |_| { let id = t.borrow().2; st(|s| s.open_alone(id)); }, move |_| { let id = u.borrow().2; want(st(|s| s.all[id].found.tracks.is_some()), "не загрузился") });
    let (t, u) = (theirs.clone(), theirs.clone());
    p.step("добавить песню: она в конце списка", 1500, move |ui| { let (k, n, id) = t.borrow().clone(); note(links(id as i32).len() as i32); let song = st(|s| s.current().unwrap()); let _ = ui; st(|s| s.put_in(&k, &n, song)); }, move |_| { let id = u.borrow().2; let l = links(id as i32); same(l.len() as i32, noted() + 1)?; same(l.last().cloned(), st(|s| s.lists.at(&u.borrow().0).and_then(|l| l.tracks.last().map(|t| t.link.clone())))) });
    let (t, u) = (theirs.clone(), theirs.clone());
    p.step("аккаунт обновился, добавленное на месте", 5000, move |_| { let id = t.borrow().2; st(|s| { s.all[id].found.tracks = None; s.edit(id, |r| r.state = 0); s.load(id); }); }, move |_| { let id = u.borrow().2; same(links(id as i32).len() as i32, noted() + 1) });
    p.group("Правка плейлистов");
    p.step("переименовать", 1000, |ui| { ui.invoke_rename_list(id_of("Утро") as i32); same((ui.get_pop(), ui.get_pop_text().as_str()), (4, "Утро")).unwrap(); ui.invoke_pop_name("Рассвет".into()); }, |ui| { let id = id_of("Рассвет"); same(st(|s| s.all[id].row.title.clone()).as_str(), "Рассвет")?; says(ui, "New name: {}") });
    p.step("удалить, пока играет", 1500, |ui| { let id = id_of("Ночь"); st(|s| s.start(id)); st(|s| s.open_alone(id)); note(count("Ночь") as i32); ui.invoke_delete_list(id as i32); }, |ui| { want(by("Ночь").is_none(), "остался")?; want(ui.get_screen() != 2, "открыт")?; says(ui, "Playlist deleted: {}")?; want(!ui.get_mine().iter().any(|b| b.items.iter().any(|c| c.title == "Ночь")), "виден в «Моей музыке»") });
    p.step("вернуть кнопкой в сообщении", 1500, |ui| ui.invoke_message_do(), |ui| { same(count("Ночь") as i32, noted())?; want(ui.get_mine().iter().any(|b| b.items.iter().any(|c| c.title == "Ночь")), "не виден") });
    p.step("новый плейлист не занимает место удалённого", 1500, |ui| { ui.invoke_delete_list(id_of("Рассвет") as i32); st(|s| s.create("Полдень", vec![])); }, |_| { let k = by("Полдень").unwrap().key; same(st(|s| s.known.get(&k).map(|&i| s.all[i].row.title.to_string())), Some("Полдень".to_string()))?; same(count("Полдень"), 0) });
    p.step("меню песни: играть следующей", 1500, { let a = src.clone(); move |ui| { let id = a.get(); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().enumerate().filter(|(_, t)| good(0)(t)).nth(3).unwrap().0); ui.invoke_row_menu(id as i32, i as i32, 500.0, 300.0); same(ui.get_pop(), 2).unwrap(); ui.invoke_pop_pick(0); } }, |ui| { same(st(|s| s.queue.len()), 1)?; says(ui, "Next: {}") });
    p.step("меню песни: к артисту", 4000, { let a = src.clone(); move |ui| { let id = a.get(); let i = st(|s| s.all[id].found.tracks.as_ref().unwrap().iter().position(|t| good(0)(t) && !t.by.is_empty()).unwrap()); ui.invoke_row_menu(id as i32, i as i32, 500.0, 300.0); let i = ui.get_pop_items().iter().position(|c| c.title == crate::t("Go to artist")).unwrap(); ui.invoke_pop_pick(i as i32); } }, |ui| { same(ui.get_screen(), 2)?; want(st(|s| crate::media::kind(&s.all[s.view[0]].found.link) == crate::media::Kind::Profile), "не артист")?; let id = st(|s| s.view[0]); want(st(|s| s.all[id].row.state == 1), "не загрузился") });
    p.step("окошко закрывается по Esc", 1000, |ui| { ui.invoke_add_now(100.0, 100.0); arrow(ui, Key::Escape); }, |ui| same(ui.get_pop(), 0));
    p.step("после перезапуска всё на месте", 500, |_| {}, |_| { let l = lists::load(); st(|s| same(&l, &s.lists)) });
    p.step("испорченный файл не роняет и сохраняется рядом", 500, |_| { let f = prefs::beside(lists::FILE); let was = std::fs::read(&f).unwrap(); std::fs::write(&f, "{\"all\": [").unwrap(); assert!(lists::load().all.is_empty() && prefs::beside("playlists.broken.json").exists()); std::fs::write(&f, was).unwrap(); }, |_| Ok(()));
    p.step("тысяча песен в одном плейлисте", 3000, |_| { let l = (0..1000u64).map(|i| RawTrack { id: i, title: format!("т{i}"), link: format!("https://soundcloud.com/lab-3/big-{i}"), dur: 60_000.0, ..Default::default() }).collect(); st(|s| s.create("Много", l)); let id = id_of("Много"); st(|s| s.open_alone(id)); }, |ui| { same(ui.get_shelves().row_data(0).unwrap().tracks.row_count(), 1000)?; same(count("Много"), 1000) });
    p.step("нет ни одного плейлиста: быстрое добавление спросит", 1500, |ui| { st(|s| { s.lists.recent.clear(); }); ui.invoke_quick_add(); }, |ui| same(ui.get_pop(), 1));
}

pub(super) fn lang(p: &mut Plan) {
    p.group("Языки");
    let titles = |m: slint::ModelRc<crate::Block>| m.iter().map(|b| b.title.to_string()).collect::<Vec<_>>();
    p.step("свой плейлист с русским именем", 3000, |ui| { calm(ui); st(|s| { s.ask_account(Some(7)); s.create("Мой список", vec![]); }); }, |ui| want(ui.get_mine().row_count() >= 3, "нет"));
    for (k, code) in ["en", "ru", "en", "", "ru"].into_iter().enumerate() {
        p.step(format!("язык «{code}», раз {k}"), 5000, move |ui| { note(ui.get_home().row_count() as i32); ui.invoke_pick_lang(code.into()); }, move |ui| {
            want(!ui.get_home_busy(), "грузится")?;
            same(ui.get_lang().as_str(), code)?;
            let en = crate::lang::code() == "en";
            if !code.is_empty() { same(en, code == "en")?; }
            let h = titles(ui.get_home());
            same(h.len() as i32, noted())?;
            want(h.iter().any(|t| t == if en { "Recently Played" } else { "Недавно играло" }), format!("{h:?}"))?;
            let m = titles(ui.get_mine());
            want(m.iter().any(|t| t == if en { "Playlists" } else { "Плейлисты" }), format!("{m:?}"))?;
            want(ui.get_mine().iter().any(|b| b.items.iter().any(|c| c.title == if en { "New playlist" } else { "Новый плейлист" })), "плитка не перевелась")?;
            want(ui.get_mine().iter().any(|b| b.items.iter().any(|c| c.title == "Мой список")), "имя плейлиста пропало")?;
            same(prefs::read::<serde_json::Value>("settings.json").map(|v| v["lang"].as_str() == Some(code)), Some(true))
        });
        p.step(format!("«{code}»: сообщения"), 1000, |ui| ui.invoke_set_shuffle(), |ui| says(ui, if ui.get_shuffle() { "Shuffle is on" } else { "Playing in order" }));
        p.step(format!("«{code}»: названия фонов"), 2000, |ui| ui.set_panel(true), |ui| same(ui.get_walls().row_data(1).map(|w| w.title.to_string()), Some(crate::t("Aurora").to_string())));
        p.step(format!("«{code}»: панель закрыть"), 500, |ui| ui.set_panel(false), |_| Ok(()));
    }
    p.step("смена языка не прерывает музыку", 6000, |_| { let id = shelf(&list(80)); st(|s| s.start(id)); note(0); }, |ui| { if noted() == 0 { playing(ui)?; note(1); ui.invoke_pick_lang("en".into()); ui.invoke_pick_lang("ru".into()); return Err("ждём".into()) } playing(ui) });
    p.step("смена языка с открытым поиском", 5000, |ui| { ui.invoke_look_for("ночь".into()); note(0); }, |ui| { if noted() == 0 { want(ui.get_found_tracks().row_count() > 30, "пусто")?; note(1); ui.invoke_pick_lang("en".into()); ui.invoke_pick_lang("ru".into()); return Err("ждём".into()) } same(ui.get_screen(), 3)?; want(ui.get_found_tracks().row_count() > 30, "находки пропали") });
}

pub(super) fn forms(p: &mut Plan) {
    p.group("Размеры окна");
    let to = |w: i32, h: i32| move |ui: &App| ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32));
    p.step("играет музыка", 5000, |ui| { calm(ui); let id = shelf(&list(87)); st(|s| s.start(id)); }, playing);
    for (w, h, form) in [(1180, 780, 0), (340, 820, 1), (420, 72, 2), (150, 56, 2), (200, 200, 2), (300, 430, 2), (300, 440, 1), (719, 441, 1), (720, 440, 0), (2560, 90, 2), (180, 1400, 1), (160, 460, 1), (2560, 1440, 0), (3440, 440, 0)] {
        p.step(format!("{w}x{h}"), 1500, to(w, h), move |ui| { let (a, b) = size(ui); want((a - w as f32).abs() < 30.0 || w > 1900, format!("{a}"))?; want((b - h as f32).abs() < 30.0 || h > 1000, format!("{b}"))?; same(ui.get_form(), form)?; playing(ui) });
        for (n, act) in [("панель", (|ui| ui.set_panel(true)) as fn(&App)), ("большой плеер", |ui| { ui.set_panel(false); ui.invoke_show_sheet(true); }), ("помощник", |ui| { ui.invoke_show_sheet(false); how("ok"); ui.invoke_talk(true); }), ("куда добавить", |ui| { ui.invoke_talk(false); let (w, h) = size(ui); ui.invoke_add_now(w - 5.0, h - 5.0); }), ("поиск", |ui| { st(|s| s.unpop()); ui.invoke_look_for("ночь".into()); }), ("сборка", |ui| { ui.invoke_leave_search(); ui.invoke_arrange_start(); }), ("инструкция", |ui| { if ui.get_arranging() { ui.invoke_arrange_done(); } ui.set_guide(true); }), ("закрыть всё", |ui| { ui.set_guide(false); st(|s| s.unpop()); ui.invoke_show_sheet(false); ui.set_panel(false); ui.invoke_talk(false); })] { p.step(format!("{w}x{h}: {n}"), 900, act, |_| Ok(())); }
    }
    p.group("Кнопка размера");
    p.step("обычное 1000x700", 1500, to(1000, 700), |ui| same(ui.get_form(), 0));
    p.step("столбик", 1500, |ui| ui.invoke_fit(1), |ui| same(ui.get_form(), 1));
    p.step("полоска", 1500, |ui| ui.invoke_fit(2), |ui| same(ui.get_form(), 2));
    p.step("обычное возвращает прежний размер", 1500, |ui| ui.invoke_fit(0), |ui| { let (w, h) = size(ui); want((w - 1000.0).abs() < 4.0 && (h - 700.0).abs() < 4.0, format!("{w}x{h}")) });
    for k in 0..6 { p.step(format!("клавиша W, раз {k}"), 1500, |ui| { note(ui.get_form()); key(ui, "w"); }, |ui| same(ui.get_form(), (noted() + 1) % 3)); }
    p.step("полоска: пробел ставит на паузу", 2000, |ui| { ui.invoke_fit(2); note(0); }, |ui| { if noted() == 0 { same(ui.get_form(), 2)?; note(1); key(ui, " "); return Err("ждём".into()) } want(!ui.get_playing(), "играет") });
    p.step("полоска: мышью снова играть", 3000, |ui| { let (w, h) = size(ui); note(0); for x in 0..(w as i32 / 12) { if ui.get_playing() { break } click(ui, x as f32 * 12.0 + 6.0, h / 2.0); } }, playing);
    p.step("полоска: стоит", 1500, |ui| ui.invoke_fit(2), |ui| want(size(ui).1 < 100.0, "не сжалась"));
    p.step("полоска: быстрое добавление без плейлистов", 1500, |ui| { st(|s| { s.lists.recent.clear(); s.collected.clear(); }); ui.invoke_quick_add(); }, |ui| { same(ui.get_pop(), 0)?; same(st(|s| s.collected.len()), 1)?; same(ui.get_form(), 2) });
    p.step("обратно", 1500, |ui| ui.invoke_fit(0), |ui| same(ui.get_form(), 0));
    p.group("Столбик собирается отдельно");
    p.step("столбик стоит", 1500, |ui| ui.invoke_fit(1), |ui| want(size(ui).0 < 400.0, "не сузился"));
    p.step("своя раскладка столбика", 1500, |_| { st(|s| s.shape.set(layout::preset(1, true))); st(|s| s.layout_changed()); }, |_| st(|s| { same(&s.custom.narrow, &layout::preset(1, true))?; want(s.custom.layout != s.custom.narrow, "смешались") }));
    p.step("большое окно при этом прежнее", 1500, |ui| { ui.invoke_fit(0); note(st(|s| s.custom.layout.len()) as i32); }, |_| st(|s| same(s.shape.placed().0.len() as i32, noted())));
    p.step("поверх других окон", 500, |ui| ui.invoke_flip_top(), |ui| want(ui.get_on_top(), "нет"));
    p.step("и обратно", 500, |ui| ui.invoke_flip_top(), |ui| want(!ui.get_on_top(), "да"));
}

pub(super) fn bar(p: &mut Plan) {
    fn pictures() -> i32 { system::PICTURES.load(Relaxed) as i32 }
    p.group("Панель задач");
    p.step("играет музыка, живой фон", 5000, |ui| { calm(ui); run("scene rain; shuffle off; repeat off"); let id = shelf(&list(87)); st(|s| s.start(id)); }, |ui| { want(st(|s| s.taskbar.is_some()), "кнопок нет")?; playing(ui) });
    p.step("заголовок окна: песня и артист", 500, |_| {}, |ui| want(ui.get_heading().starts_with(ui.get_now().title.as_str()), ui.get_heading()));
    p.step("кнопка паузы под превью", 2000, |ui| system::poke(ui, 1), |ui| want(!ui.get_playing(), "играет"));
    p.step("кнопка «играть»", 2000, |ui| system::poke(ui, 1), playing);
    p.step("кнопка «дальше»", 4000, |ui| { note(ui.get_playing_track()); system::poke(ui, 2); }, |ui| { want(ui.get_playing_track() != noted(), "та же")?; playing(ui) });
    p.step("кнопка «назад»", 4000, |ui| { st(|s| s.position = 0.0); note(ui.get_playing_track()); system::poke(ui, 0); }, |ui| { want(ui.get_playing_track() != noted(), "та же")?; playing(ui) });
    let since = Rc::new(Cell::new((0, std::time::Instant::now())));
    p.step("свернули: фон отдыхает", 5000, |ui| ui.window().set_minimized(true), move |ui| { want(ui.window().is_minimized(), "не свернулось")?; let (n, t) = since.get(); if n != frames() { since.set((frames(), std::time::Instant::now())); } want(n == frames() && t.elapsed().as_millis() > 600, "ещё рисует") });
    let stamp = Rc::new(Cell::new(std::time::Instant::now()));
    let (a, b) = (stamp.clone(), stamp.clone());
    p.step("секунду ни одного лишнего кадра", 4000, move |_| { a.set(std::time::Instant::now()); note(frames()); }, move |_| { want(b.get().elapsed().as_millis() > 1000, "ждём")?; want(frames() - noted() <= 1, format!("кадров {}", frames() - noted())) });
    for (k, what) in [(3u32, "маленькое превью"), (4, "превью во весь экран")] { for n in 0..3 { p.step(format!("{what}, раз {n}"), 3000, move |ui| { note(pictures()); system::poke(ui, k); }, move |_| want(pictures() > noted(), "картинки нет")); } }
    p.step("пока смотрят, фон живой", 4000, |ui| { system::poke(ui, 3); note(frames()); }, |ui| { system::poke(ui, 3); want(frames() > noted() + 6, format!("кадров {}", frames() - noted())) });
    p.step("песня сменилась в свёрнутом окне: заголовок свежий", 4000, |ui| { note(ui.get_playing_track()); ui.invoke_next(); }, |ui| { want(ui.get_playing_track() != noted(), "та же")?; playing(ui)?; want(ui.get_heading().starts_with(ui.get_now().title.as_str()), ui.get_heading()) });
    p.step("превью после смены песни", 3000, |ui| { note(pictures()); system::poke(ui, 3); }, move |_| want(pictures() > noted(), "картинки нет"));
    p.step("доиграла сама и пошла дальше, пока окно свёрнуто", 6000, |ui| { note(ui.get_playing_track()); ui.invoke_seek(0.97); }, |ui| { want(ui.get_playing_track() != noted(), "стоит")?; playing(ui) });
    p.step("работу в фоне выключили", 3000, |ui| { ui.invoke_flip_behind(); note(0); }, |ui| { want(!ui.get_behind(), "включена")?; let t = noted(); note(t + 1); want(t > 420, "ждём") });
    p.step("теперь на превью фон не крутится", 4000, move |ui| { system::poke(ui, 3); note(frames()); }, { let s = stamp.clone(); let f = Cell::new(false); move |ui| { if !f.replace(true) { s.set(std::time::Instant::now()); } system::poke(ui, 3); want(s.get().elapsed().as_millis() > 900, "ждём")?; want(frames() - noted() <= 1, format!("кадров {}", frames() - noted())) } });
    p.step("но картинка с песней есть", 3000, |ui| { note(pictures()); system::poke(ui, 3); }, move |_| want(pictures() > noted(), "картинки нет"));
    p.step("развернули: всё движется", 4000, |ui| { ui.invoke_flip_behind(); ui.window().set_minimized(false); note(frames()); }, |ui| { want(!ui.window().is_minimized(), "свёрнуто")?; want(frames() > noted() + 10, "стоит")?; playing(ui) });
    for k in 0..6 { p.step(format!("свернуть и развернуть, раз {k}"), 2500, move |ui| ui.window().set_minimized(k % 2 == 0), move |ui| { same(ui.window().is_minimized(), k % 2 == 0)?; playing(ui) }); }
}

pub(super) fn scenes(p: &mut Plan) {
    // Насколько картинка живая и гладкая: разброс яркости и доля резких ступенек между соседними точками.
    fn look(ui: &App) -> Option<(f32, f32)> {
        let s = ui.window().take_snapshot().ok()?;
        let (w, h, px) = (s.width() as usize, s.height() as usize, s.as_slice());
        let l = |x: usize, y: usize| { let p = px[y * w + x]; (p.r as f32 * 0.3 + p.g as f32 * 0.6 + p.b as f32 * 0.1) / 255.0 };
        let all: Vec<f32> = (0..h).step_by(7).flat_map(|y| (0..w).step_by(7).map(move |x| (x, y))).map(|(x, y)| l(x, y)).collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        let spread = (all.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / all.len() as f32).sqrt();
        Some((mean, spread))
    }
    p.group("Фоны");
    p.step("пустая лента, чтобы был виден фон", 2000, |ui| { calm(ui); run("shade 0; pulse on; snow off; light off"); st(|s| { s.prefs.shade = 0.0; s.apply_look(); }); }, |_| Ok(()));
    let all: Vec<Kind> = Kind::scenes().to_vec();
    for (w, h) in [(1180, 780), (340, 820), (1920, 1080)] {
        p.step(format!("окно {w}x{h}"), 1500, move |ui| ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)), |_| Ok(()));
        for k in all.clone() {
            let word = k.word();
            let (a, b) = (word.clone(), word.clone());
            p.step(format!("{word} в {w}x{h}"), 4000, move |_| { run(&format!("scene {a}")); note(frames()); }, move |ui| { want(ui.get_has_backdrop(), "нет картинки")?; want(frames() >= noted() + enough(), format!("кадров {}", frames() - noted()))?; let (m, s) = look(ui).ok_or("нет снимка")?; want(m > 0.01 && m < 0.9 && s > 0.004, format!("яркость {m:.3}, разброс {s:.4}"))?; if w == 1180 { snap(ui, &format!("scene-{b}")); } Ok(()) });
        }
    }
    p.step("снег поверх каждого фона", 1500, |_| run("snow on"), |ui| want(ui.get_festive(), "нет"));
    for k in all.clone() { let word = k.word(); p.step(format!("снег и {word}"), 3000, move |_| { run(&format!("scene {word}")); note(frames()); }, |_| want(frames() >= noted() + enough(), "стоит")); }
    p.step("снег и без фона", 3000, |_| { run("scene none"); note(frames()); }, |ui| { snap(ui, "snow-none"); want(frames() >= noted() + enough(), "снег стоит") });
    // Один и тот же снег с разными ползунками: на нуле чисто, дальше белого только больше.
    let seen: Rc<std::cell::RefCell<Vec<f32>>> = Default::default();
    for (much, thick) in [(0.0, 0.5), (0.25, 0.5), (0.5, 0.5), (1.0, 0.5), (1.0, 1.0)] {
        let seen = seen.clone();
        p.step(format!("снег {much} и {thick}"), 4000, move |ui| { ui.invoke_set_fall(much, thick); note(frames()); }, move |ui| {
            super::exam::fell(ui, much, thick)?;
            want(frames() >= noted() + enough(), "стоит")?;
            snap(ui, &format!("snow-{much}-{thick}"));
            let m = look(ui).ok_or("нет снимка")?.0;
            seen.borrow_mut().push(m);
            Ok(())
        });
    }
    let seen2 = seen.clone();
    p.step("ползунки снега видно на экране", 500, |_| {}, move |_| { let s = seen2.borrow(); crate::log(format!("яркость со снегом: {s:?}")); want(std::env::var_os("SC_NO_GPU").is_some() || s.windows(2).all(|w| w[1] > w[0]), format!("{s:?}")) });
    p.step("снег запомнился", 3000, |ui| ui.invoke_set_fall(0.3, 0.7), |_| { let p: crate::prefs::Prefs = crate::prefs::read("settings.json").ok_or("нет файла")?; want((p.snowfall - 0.3).abs() < 0.002 && (p.snow_density - 0.7).abs() < 0.002, format!("{} {}", p.snowfall, p.snow_density)) });
    p.step("снег как обычно", 500, |ui| ui.invoke_set_fall(0.5, 0.5), |ui| super::exam::fell(ui, 0.5, 0.5));
    p.step("облегчённый режим останавливает всё", 3000, |_| { run("light on"); note(0); }, |ui| { let t = noted(); note(t + 1); if t == 60 { snap(ui, "lite"); } want(t > 100 && !ui.get_has_backdrop(), "фон остался") });
    p.step("и возвращается", 3000, |_| { run("light off; scene glow; snow off"); note(frames()); }, |ui| { want(ui.get_has_backdrop(), "нет")?; want(frames() >= noted() + enough(), "стоит") });
    p.step("быстрая смена фонов", 4000, |ui| { for _ in 0..40 { ui.invoke_next_scene(); } note(frames()); }, |_| Ok(()));
    p.step("после неё фон жив", 4000, |_| { run("scene waves"); note(frames()); }, |ui| { same(ui.get_wall_on(), 5)?; want(frames() >= noted() + enough(), "стоит") });
}

pub(super) fn minds(p: &mut Plan) {
    fn last() -> String { st(|s| s.talk.lines.iter().last().map(|l| l.text.to_string()).unwrap_or_default()) }
    fn done(ui: &App) -> Result<(), String> { want(!ui.get_helper_busy(), "занят") }
    fn round(ui: &App) -> f32 { ui.global::<crate::Look>().get_round() }
    fn calmly(ui: &App) { calm(ui); how("none"); st(|s| { s.talk.chat = None; s.talk.link = None; s.talk.lines.set_vec(vec![]); s.prefs.brain.clear(); s.prefs.models.clear(); s.prefs.brain_address.clear(); }); VAULT.lock().unwrap().clear(); }
    p.group("Помощник, приложения");
    p.step("в первый раз предлагает выбрать", 1000, |ui| { calmly(ui); ui.invoke_talk(true); }, |ui| { same(ui.get_helper_step(), 0)?; same(ui.get_brains().row_count(), 8)?; want(!ui.get_brains().iter().any(|b| b.on), "что-то уже готово") });
    for (i, name) in [(0, "Claude"), (1, "ChatGPT")] {
        p.step(format!("{name}: приложения нет"), 1000, move |ui| { how("none"); ui.invoke_helper_change(); ui.invoke_helper_pick(i); }, move |ui| { same(ui.get_helper_step(), 1)?; same(ui.get_helper_name().as_str(), name) });
        p.step(format!("{name}: «Проверить» честно говорит"), 1000, |ui| ui.invoke_helper_check(), |ui| { same(ui.get_helper_step(), 1)?; has(&ui.get_helper_note(), "Not found yet. If you have just installed the app, restart the player") });
        p.step(format!("{name}: установили"), 1000, |ui| { how("ok"); ui.invoke_helper_check(); }, |ui| same(ui.get_helper_step(), 3));
        p.step(format!("{name}: просьба выполнена"), 9000, |ui| ui.invoke_helper_ask("скругли".into()), move |ui| { done(ui)?; want(last().starts_with("Готово: скругли"), last())?; want([3.0, 11.0].contains(&round(ui)), format!("углы {}", round(ui))) });
        p.step(format!("{name}: второй вопрос"), 9000, |ui| ui.invoke_helper_ask("ещё".into()), move |ui| { done(ui)?; want(last().starts_with("Готово: ещё"), last())?; want(i == 0 || last().contains("вопросов 2"), last()) });
        p.step(format!("{name}: пустая просьба ничего не шлёт"), 300, |ui| { note(st(|s| s.talk.lines.row_count()) as i32); ui.invoke_helper_ask("   ".into()); }, |_| same(st(|s| s.talk.lines.row_count()) as i32, noted()));
        for v in ["login", "limit", "crash", "hang"].into_iter().chain(if i == 0 { vec!["door", "die", "junk"] } else { vec![] }) {
            let word: &'static str = match v { "login" => "The assistant is not signed in. Open its app, sign in and come back", "limit" => "The limit or the balance of this assistant has run out. Try again later", "hang" => "The assistant has been silent for too long. Try again", "door" => "The assistant could not reach the player. Close this window and try again", "die" => "The assistant closed without answering. Check that its app is up to date and you are signed in there", _ => "" };
            p.step(format!("{name}: случай «{v}»"), 12_000, move |ui| { how(v); st(|s| { s.talk.chat = None; s.talk.lines.set_vec(vec![]); }); ui.invoke_helper_ask("привет".into()); }, move |ui| { done(ui)?; want(st(|s| s.talk.lines.row_count()) >= 2, "молчит")?; if v == "junk" { want(last().contains("Живой"), last()) } else { has(&last(), word) } });
            p.step(format!("{name}: после «{v}» снова работает"), 9000, move |ui| { how("ok"); st(|s| s.talk.chat = None); ui.invoke_helper_ask("проверка".into()); }, move |ui| { done(ui)?; want(last().starts_with("Готово"), last()) });
        }
        p.step(format!("{name}: остановить на полпути"), 3000, |ui| { how("hang"); st(|s| s.talk.chat = None); ui.invoke_helper_ask("долго".into()); ui.invoke_helper_stop(); }, |ui| { done(ui)?; has(&last(), "Stopped") });
    }
    p.group("Помощник, ключи");
    for (i, name) in [(2, "Gemini"), (3, "OpenAI"), (4, "OpenRouter")] {
        p.step(format!("{name}: просит ключ"), 1000, move |ui| { how("ok"); ui.invoke_helper_change(); ui.invoke_helper_pick(i); }, move |ui| { same(ui.get_helper_step(), 2)?; want(ui.get_helper_wants_key() && !ui.get_helper_wants_address() && ui.get_helper_has_site(), "не те поля")?; same(st(|s| s.talk.lines.row_count()), 0) });
        p.step(format!("{name}: пустой ключ"), 500, |ui| ui.invoke_helper_connect("".into(), "  ".into()), |ui| { same(ui.get_helper_step(), 2)?; has(&ui.get_helper_note(), "Paste the key into the field") });
        p.step(format!("{name}: ключ с мусором внутри"), 500, |ui| ui.invoke_helper_connect("".into(), "аб вг\n".into()), |ui| has(&ui.get_helper_note(), "The key did not fit. Copy it again"));
        p.step(format!("{name}: неверный ключ"), 3000, |ui| ui.invoke_helper_connect("".into(), "wrong".into()), move |ui| { want(!ui.get_helper_linking(), "проверяет")?; same(ui.get_helper_step(), 2)?; has(&ui.get_helper_note(), "The key did not fit. Copy it again")?; want(VAULT.lock().unwrap().is_empty() || i > 2, "неверный ключ сохранён") });
        p.step(format!("{name}: верный ключ"), 3000, |ui| ui.invoke_helper_connect("".into(), " test-key-123 ".into()), |ui| { same(ui.get_helper_step(), 3)?; want(VAULT.lock().unwrap().values().any(|v| v == "test-key-123"), "не сохранён") });
        p.step(format!("{name}: просьба через инструменты"), 6000, |ui| ui.invoke_helper_ask("поострее".into()), |ui| { done(ui)?; same(last().as_str(), "Готово: поострее")?; same(round(ui), 6.0) });
    }
    p.step("помощнику недоступно ничего, кроме двери", 100, |_| {}, |_| { let h = HEARD.lock().unwrap(); let (_, _, v) = h.last().ok_or("пусто")?; let names: Vec<&str> = v["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect(); same(names, vec!["player_look", "player_change", "player_do", "player_undo", "player_reset"])?; want(v.to_string().contains("There is no tool read_file"), "чужой инструмент не отбит")?; want(!v.to_string().contains("test-key-123"), "ключ в разговоре") });
    p.step("ключа нет ни в одном файле плеера", 500, |_| st(|s| s.save_all()), |_| { for f in std::fs::read_dir(prefs::beside("")).unwrap().flatten() { if f.path().is_file() && f.path().extension().is_some_and(|e| e != "exe") { let b = std::fs::read(f.path()).unwrap(); want(!b.windows(12).any(|w| w == b"test-key-123"), format!("ключ в {}", f.path().display()))?; } } Ok(()) });
    p.step("после перезапуска подключается сам", 1000, |ui| { ui.invoke_talk(false); st(|s| { s.talk.link = None; s.talk.chat = None; }); ui.invoke_talk(true); }, |ui| { same(ui.get_helper_step(), 3)?; same(ui.get_helper_name().as_str(), "OpenRouter") });
    p.step("список моделей", 3000, |ui| ui.invoke_helper_models(300.0, 300.0), |ui| { same(ui.get_pop(), 5)?; same(ui.get_pop_items().row_count(), 2) });
    p.step("выбрать другую модель", 1000, |ui| ui.invoke_pop_pick(1), |ui| { same(ui.get_pop(), 0)?; same(ui.get_helper_model().as_str(), "large")?; same(st(|s| s.prefs.models.get("openrouter").cloned()).as_deref(), Some("large")) });
    for (v, en) in [("limit", "The limit or the balance of this assistant has run out. Try again later"), ("deaf", "This model cannot change settings. Choose another one"), ("tired", "The assistant is overloaded now. Try again later"), ("gone", "There is no such model or address. Check the connection"), ("junk", "The assistant answered with something unclear. Try another model"), ("loop", "The assistant got confused. Ask in other words"), ("drop", ""), ("hang", "")] {
        p.step(format!("сервис: «{v}»"), 14_000, move |ui| { how(v); st(|s| { s.talk.chat = None; s.talk.lines.set_vec(vec![]); }); ui.invoke_helper_ask("привет".into()); }, move |ui| { done(ui)?; want(st(|s| s.talk.lines.row_count()) >= 2, "молчит")?; has(&last(), en) });
        p.step(format!("сервис: после «{v}» снова работает"), 6000, |ui| { how("ok"); ui.invoke_helper_ask("снова".into()); }, |ui| { done(ui)?; want(last().contains("снова"), last()) });
    }
    p.group("Помощник, свои модели");
    p.step("Ollama: моделей ещё нет", 3000, |ui| { how("bare"); ui.invoke_helper_change(); ui.invoke_helper_pick(5); ui.invoke_helper_connect("".into(), "".into()); }, |ui| { want(!ui.get_helper_linking(), "проверяет")?; has(&ui.get_helper_note(), "Connected, but there are no models yet. Download one and try again") });
    p.step("Ollama: модель появилась, ключ не нужен", 3000, |ui| { how("ok"); ui.invoke_helper_connect("".into(), "".into()); }, |ui| { same(ui.get_helper_step(), 3)?; same(ui.get_helper_name().as_str(), "Ollama")?; want(HEARD.lock().unwrap().last().unwrap().1.is_empty(), "ключ ушёл в чужое место") });
    for bad in ["", "http://evil.com/v1", "просто слова", "ftp://x"] { p.step(format!("свой адрес «{bad}»"), 1000, move |ui| { ui.invoke_helper_change(); ui.invoke_helper_pick(7); ui.invoke_helper_connect(bad.into(), "k".into()); }, |ui| { want(ui.get_helper_wants_address() && !ui.get_helper_has_site(), "не те поля")?; has(&ui.get_helper_note(), "Check the address. It should start with https://") }); }
    p.step("свой адрес подходит", 3000, |ui| ui.invoke_helper_connect("api.example.com/v1/chat/completions".into(), "k1".into()), |ui| { same(ui.get_helper_step(), 3)?; same(st(|s| s.prefs.brain_address.clone()).as_str(), "https://api.example.com/v1") });
    p.step("передумал во время проверки", 2000, |ui| { how("hang"); ui.invoke_helper_change(); ui.invoke_helper_pick(3); st(|s| s.prefs.models.clear()); ui.invoke_helper_change(); ui.invoke_helper_pick(3); ui.invoke_helper_connect("".into(), "k2".into()); ui.invoke_helper_change(); }, |ui| { same(ui.get_helper_step(), 0)?; want(!ui.get_helper_linking(), "крутится") });
    p.step("настройки для другой программы", 500, |_| {}, |_| { let v: serde_json::Value = serde_json::from_str(&crate::helper::recipe()).map_err(|e| e.to_string())?; same(v["mcpServers"]["lullaby-sc"]["args"].clone(), json!(["--mcp"])) });
    p.step("закрыть и вернуть вид", 1000, |ui| { how("ok"); ui.invoke_talk(false); let c = custom::check(Default::default()).unwrap(); custom::write(&c).unwrap(); st(|s| s.apply_custom(c)); }, |ui| want(!ui.get_helper_open(), "открыто"));
}

fn cookie(v: &str) { *COOKIE.lock().unwrap() = v.into(); }
/// Где что стоит, пока плеер закрыт: ни одно действие не должно этого изменить.
fn still(ui: &App) -> (i32, i32, bool, bool, Option<(usize, usize)>, usize, usize, bool) { st(|s| (ui.get_screen(), ui.get_tab(), ui.get_playing(), ui.get_waiting(), s.playing, s.queue.len(), s.all.len(), s.eager.is_some())) }

/// Всё, чем можно попробовать обойти вход.
fn locked(p: &mut Plan, when: &'static str) {
    let was: Rc<RefCell<Option<(i32, i32, bool, bool, Option<(usize, usize)>, usize, usize, bool)>>> = Rc::default();
    let mut knock = |name: String, act: Box<dyn FnOnce(&App)>| {
        let (a, b) = (was.clone(), was.clone());
        let began = Rc::new(std::cell::Cell::new(std::time::Instant::now())); let t = began.clone();
        p.step(format!("{when}, без входа не работает: {name}"), 1500, move |ui| { *a.borrow_mut() = Some(still(ui)); act(ui); began.set(std::time::Instant::now()); }, move |ui| {
            want(t.get().elapsed().as_millis() > 60, "ждём")?;
            same(Some(still(ui)), *b.borrow())?;
            same((ui.get_gate(), ui.get_panel(), ui.get_sheet_open(), ui.get_helper_open(), ui.get_arranging(), ui.get_pop(), ui.get_guide()), (2, false, false, false, false, 0, false))
        });
    };
    for t in [" ", "s", "r", "m", "l", "a", "b", "f", "e", "c", "1", "2", "/", "w", "\u{8}", "\u{1b}"] { knock(format!("клавиша {t:?}"), Box::new(move |ui| { let t: slint::SharedString = t.into(); key(ui, &t); })); }
    for t in ["v", "f", "z"] { knock(format!("Ctrl+{t}"), Box::new(move |ui| hold(ui, Key::Control, t))); }
    for k in [Key::RightArrow, Key::LeftArrow, Key::F5] { knock(format!("клавиша {:?}", char::from(k)), Box::new(move |ui| arrow(ui, k))); }
    knock("пробел с клавиатуры и пульт".into(), Box::new(|ui| { ui.invoke_toggle(); ui.invoke_next(); ui.invoke_prev(); }));
    knock("свои кнопки и помощник".into(), Box::new(|_| run("play; next; search ночь; panel; sheet on; open mine")));
    knock("ссылка из буфера".into(), Box::new(|_| st(|s| s.add_text("https://soundcloud.com/lab-3/sets/list-84"))));
    knock("трек по номеру".into(), Box::new(|_| st(|s| { if let Some(id) = (0..s.all.len()).find(|&i| s.all[i].found.tracks.as_ref().is_some_and(|t| !t.is_empty())) { s.play(id, 0); s.begin(id, 0); s.enqueue(id, 0); } })));
    knock("правая кнопка по всему окну".into(), Box::new(|ui| { let (w, h) = size(ui); for x in 1..12 { for y in 1..10 { let (x, y) = (w * x as f32 / 12.0, h * y as f32 / 10.0); press(ui, x, y, slint::platform::PointerEventButton::Right); release(ui, x, y, slint::platform::PointerEventButton::Right); } } }));
    knock("щелчки по всему окну".into(), Box::new(|ui| { let (w, h) = size(ui); for x in 1..12 { for y in 1..10 { click(ui, w * x as f32 / 12.0, h * y as f32 / 10.0); } } }));
}

/// Первый запуск: входа ещё нет. SC_AS_USER здесь пустой.
pub(super) fn gate(p: &mut Plan) {
    p.group("Первый запуск без входа");
    p.step("форма открывается сама", 4000, |_| {}, |ui| want(ui.get_door() == 1 && st(|s| s.door.is_some() && !s.signed), "не открылась"));
    p.step("музыки ещё нет, ничего не загружено", 500, |_| {}, |ui| { same(ui.get_home().row_count(), 0)?; want(ui.get_user().is_empty() && !ui.get_home_busy(), "грузится") });
    locked(p, "первый запуск");
    p.step("форма готова", 1000, |_| st(|s| s.show_door()), |ui| same(ui.get_door(), 2));
    for (k, (w, h)) in [(1180.0, 780.0), (900.0, 500.0), (859.0, 700.0), (700.0, 600.0), (340.0, 820.0), (300.0, 441.0), (2400.0, 1300.0)].into_iter().enumerate() {
        p.step(format!("форма помещается в окно {w}x{h}"), 2500, move |ui| ui.window().set_size(slint::LogicalSize::new(w, h)), move |ui| {
            let (ww, hh) = size(ui); want((ww - w).abs() < 3.0 && (hh - h).abs() < 3.0, format!("окно {ww}x{hh}"))?;
            let (x, y, dw, dh) = (ui.get_door_x(), ui.get_door_y(), ui.get_door_w(), ui.get_door_h());
            want(x >= 0.0 && y >= 0.0 && x + dw <= ww + 1.0 && y + dh <= hh + 1.0, format!("карточка вылезла: {x} {y} {dw} {dh}"))?;
            want(dw >= 280.0 && dh >= 300.0, format!("форме тесно: {dw}x{dh}"))?;
            want(k == 9 || st(|s| s.door.is_some()), "форма пропала")
        });
    }
    for k in 0..2 {
        p.step(format!("полоска: формы нет, вход не проверяется зря, раз {k}"), 2500, |ui| ui.window().set_size(slint::LogicalSize::new(420.0, 72.0)), |ui| { same(ui.get_form(), 2)?; want(ui.get_gate() == 2 && ui.get_door() == 0 && st(|s| s.door.is_none()), "форма осталась") });
        p.step(format!("из полоски к форме, раз {k}"), 5000, move |ui| if k == 0 { ui.invoke_fit(0) } else { let t: slint::SharedString = Key::Return.into(); key(ui, &t) }, |ui| { want(ui.get_form() < 2, "полоска")?; want(ui.get_door() > 0 && st(|s| s.door.is_some()), "форма не открылась") });
    }
    p.step("нет интернета: так и сказано", 6000, |_| { st(|s| s.close_door()); weather(1); st(|s| s.open_door()); }, |ui| { want(ui.get_gate_lost(), "молчит")?; want(ui.get_door() == 0 && st(|s| s.door.is_none()), "форма осталась") });
    p.step("интернет вернулся, кнопка «Попробовать снова»", 4000, |ui| { weather(0); ui.invoke_gate_again(); }, |ui| want(!ui.get_gate_lost() && ui.get_door() == 1, "не открылась"));
    p.step("форма медленная, но интернет есть: ждём дальше", 4500, |_| note(0), |ui| { let n = noted(); note(n + 1); want(n > 500, "ждём")?; want(ui.get_door() == 1 && !ui.get_gate_lost(), "сдался рано") });
    p.step("вошёл: плеер открылся, музыка на месте", 6000, |_| cookie("first"), |ui| { same((ui.get_gate(), ui.get_door()), (0, 0))?; want(st(|s| s.signed && s.prefs.member) && !ui.get_user().is_empty(), "не вошёл")?; want(ui.get_home().row_count() >= 6 && ui.get_mine().row_count() >= 3 && !ui.get_home_busy(), "пусто") });
    p.step("и всё работает", 5000, |_| { let v = st(|s| s.pages[0][1].ids.clone()); st(|s| { s.open(v.clone(), 0, false); s.start(v[0]); }); }, playing);
    p.step("поиск работает", 5000, |ui| ui.invoke_look_for("ночь".into()), |ui| want(!ui.get_hunt_busy() && ui.get_found_tracks().row_count() > 30, "не ищет"));
}

pub(super) fn sign(p: &mut Plan) {
    p.group("Вход");
    p.step("музыка аккаунта на месте", 6000, |_| {}, |ui| want(!ui.get_user().is_empty() && !ui.get_home_busy(), "грузится"));
    p.step("музыка играет", 5000, |ui| { calm(ui); let id = shelf(&list(8400)); st(|s| s.start(id)); }, playing);
    p.step("выйти посреди песни: тишина, личное ушло, своё осталось", 5000, |ui| { ui.set_panel(true); cookie(""); st(|s| { s.create("Останется", vec![]); s.sign_out(); }); }, |ui| { same(ui.get_gate(), 2)?; want(!ui.get_playing() && !ui.get_waiting(), "играет")?; want(ui.get_user().is_empty() && !st(|s| s.signed), "вошёл")?; want(ui.get_mine().iter().any(|b| b.items.iter().any(|c| c.title == "Останется")), "плейлист пропал")?; same((ui.get_home_busy(), ui.get_home().row_count(), st(|s| s.account.len())), (false, 0, 0))?; want(ui.get_gate_note() == "Вы вышли из аккаунта" || ui.get_gate_note() == "You are signed out", ui.get_gate_note())?; want(ui.get_door() == 1, "форма не открылась") });
    locked(p, "после выхода");
    p.step("старый вход, который браузер ещё помнит, не годится", 3000, |_| { let old = st(|s| s.refused.clone()); want(!old.is_empty(), "забыл").unwrap(); cookie(&old); note(0); }, |ui| { let n = noted(); note(n + 1); want(n > 250, "ждём")?; same(ui.get_gate(), 2) });
    p.step("вошёл: карточка закрылась сама, музыка аккаунта на месте", 6000, |_| cookie("first"), |ui| { same((ui.get_gate(), ui.get_door()), (0, 0))?; want(!ui.get_user().is_empty() && ui.get_mine().row_count() >= 3 && ui.get_home().row_count() >= 6, "не вошёл") });
    p.step("та же песня продолжает с кнопки", 5000, |ui| ui.invoke_toggle(), playing);
    p.step("кнопка аккаунта показывает меню", 1000, |ui| ui.invoke_account(200.0, 200.0), |ui| { same(ui.get_pop(), 3)?; same(ui.get_pop_items().row_count(), 2) });
    p.step("обновить из меню", 5000, |ui| ui.invoke_pop_pick(0), |ui| { same(ui.get_pop(), 0)?; want(!ui.get_home_busy(), "грузится") });
    p.step("интернет пропал: вошедшего не выгоняет", 4000, |ui| { weather(1); ui.invoke_refresh(); note(0); }, |ui| { let n = noted(); note(n + 1); want(n > 400, "ждём")?; same(ui.get_gate(), 0)?; want(st(|s| !s.token_seen.is_empty()), "забыл вход") });
    p.step("интернет вернулся", 5000, |ui| { weather(0); ui.invoke_refresh(); }, |ui| want(!ui.get_home_busy() && !ui.get_user().is_empty() && ui.get_home().row_count() >= 6, "пусто"));
    p.group("Продление входа");
    p.step("вход устарел: продлился сам и молча", 9000, |ui| { st(|s| { s.say("-"); s.renewed = None; }); weather(3); ui.invoke_refresh(); note(0); }, |ui| { if noted() == 0 { want(st(|s| s.renew.is_some()), "не продлевает")?; same(ui.get_gate(), 0)?; note(1); weather(0); cookie("second"); return Err("ждём".into()) } want(st(|s| s.renew.is_none() && s.token_seen == "second"), "старый вход")?; same(ui.get_gate(), 0)?; want(!ui.get_user().is_empty() && !ui.get_home_busy(), "не загрузилось")?; want(crate::api::PHRASES.len() > 5 && says(ui, "SoundCloud asks you to sign in again").is_err(), "потревожил зря") });
    p.step("отказов сразу несколько: продление одно, человека не выгоняет", 9000, |_| { st(|s| { s.renewed = None; s.got_account(Err(crate::api::Fail::Login)); s.got_home(Err(crate::api::Fail::Login)); s.got_account(Err(crate::api::Fail::Login)); }); note(0); }, |ui| { same(ui.get_gate(), 0)?; if noted() == 0 { want(st(|s| s.renew.is_some()), "не продлевает")?; note(1); cookie("again"); return Err("ждём".into()) } want(st(|s| !s.renewing && s.token_seen == "again"), "не продлил") });
    p.step("не продлился: экран входа с объяснением", 12_000, |ui| { st(|s| s.renewed = None); weather(3); ui.invoke_refresh(); note(0); }, |ui| { if noted() == 0 { want(st(|s| s.renew.is_some()), "не продлевает")?; note(1); return Err("ждём".into()) } want(st(|s| s.renew.is_none()), "ещё пробует")?; same(ui.get_gate(), 2)?; same(ui.get_gate_note().as_str(), crate::lang::t("SoundCloud asks you to sign in again"))?; want(!st(|s| s.signed), "считает, что вошёл")?; want(ui.get_door() == 1, "форма не открылась") });
    p.step("вошёл заново, пояснение ушло", 6000, |_| { weather(0); cookie("third"); }, |ui| { same(ui.get_gate(), 0)?; want(ui.get_gate_note().is_empty() && !ui.get_home_busy() && ui.get_home().row_count() >= 6, "главной нет") });
    p.step("поиск со старым входом досмотрел сам", 12_000, |ui| { st(|s| s.renewed = None); weather(3); ui.invoke_look_for("ночь".into()); note(0); }, |ui| { if noted() == 0 { want(st(|s| s.renew.is_some()), "не продлевает")?; note(1); weather(0); cookie("fourth"); return Err("ждём".into()) } want(!ui.get_hunt_busy(), "ищет")?; want(ui.get_found_tracks().row_count() > 30, ui.get_hunt_note()) });
}

/// Снимки для страницы проекта: SC_EXAM=poster SC_ART=папка SC_LANG=en.
pub(super) fn poster(p: &mut Plan) {
    p.group("Снимки для страницы");
    let ru = std::env::var("SC_LANG").is_ok_and(|l| l == "ru");
    let shot = |p: &mut Plan, name: &'static str, w: u32, h: u32, act: Box<dyn Fn(&App)>| {
        p.step(format!("{name}: окно"), 1500, move |ui| ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)), move |ui| want((size(ui).0 - w as f32).abs() < 4.0, "размер"));
        let t = Rc::new(Cell::new(std::time::Instant::now())); let t2 = t.clone();
        p.step(name.to_string(), 6000, move |ui| { act(ui); t2.set(std::time::Instant::now()); }, move |ui| { let ms = t.get().elapsed().as_millis(); if ms > 2500 && !ui.get_message().is_empty() { st(|s| s.say("")); } want(ms > 3200, "ждём")?; snap(ui, name); Ok(()) });
    };
    p.step("язык", 1500, move |ui| { calm(ui); st(|s| s.pick_lang(if ru { "ru" } else { "en" })); run("snow off"); let id = shelf(&list(87)); let _ = id; }, |_| want(st(|s| s.all.iter().any(|e| e.found.tracks.as_ref().is_some_and(|l| l.len() > 12))), "треков нет"));
    p.step("свои плейлисты", 1500, move |_| { let l = st(|s| s.all.iter().filter_map(|e| e.found.tracks.clone()).find(|l| l.len() > 12)).unwrap_or_default(); for (i, n) in if ru { ["Ночь за рулем", "Утро"] } else { ["Night drive", "Morning"] }.into_iter().enumerate() { st(|s| s.create(n, l.iter().skip(i * 5 + 1).take(5).cloned().collect())); } }, |_| Ok(()));
    shot(p, "home", 1180, 780, Box::new(|ui| { run("scene glow"); let v = st(|s| s.pages[0][0].ids.clone()); st(|s| s.start(v[0])); ui.invoke_to_tab(0); st(|s| s.say("")); }));
    shot(p, "player", 1180, 780, Box::new(|ui| { run("scene vinyl"); ui.invoke_show_sheet(true); st(|s| s.say("")); }));
    shot(p, "add", 1180, 780, Box::new(|ui| { run("scene waves"); ui.invoke_show_sheet(false); ui.invoke_look_for("night".into()); }));
    shot(p, "add2", 1180, 780, Box::new(|ui| { st(|s| s.say("")); let (w, h) = size(ui); ui.invoke_add_track(ui.get_found_id(), 3, w - 60.0, h * 0.4); }));
    shot(p, "build", 1180, 780, Box::new(|ui| { st(|s| s.unpop()); run("scene dusk"); ui.invoke_to_tab(0); ui.invoke_arrange_start(); }));
    shot(p, "settings", 1180, 780, Box::new(|ui| { ui.invoke_arrange_done(); run("scene city"); st(|s| s.say("")); ui.set_panel(true); }));
    shot(p, "winter", 1180, 780, Box::new(|ui| { ui.set_panel(false); run("scene snow; snow on"); st(|s| s.say("")); }));
    shot(p, "column", 340, 820, Box::new(|_| { run("snow off; scene silk"); st(|s| s.say("")); }));
    shot(p, "strip", 420, 72, Box::new(|_| { run("scene glow"); st(|s| s.say("")); }));
}

/// Кадр: свои картинки и видео двигают, приближают, и плеер это помнит. SC_SHOTS: папка с настоящими файлами для снимков.
pub(super) fn frames_of(p: &mut Plan) {
    use crate::frame::{self, Frame, Shot};
    use slint::platform::{PointerEventButton, WindowEvent};
    p.group("Кадр");
    let dir = prefs::beside("кадры");
    std::fs::create_dir_all(&dir).unwrap();
    let put = |n: &str, w: u32, h: u32, f: fn(u32, u32) -> [u8; 3]| { let to = dir.join(n); image::RgbImage::from_fn(w, h, |x, y| image::Rgb(f(x, y))).save(&to).unwrap(); to };
    fn mess(x: u32, y: u32) -> [u8; 3] { let v = ((x / 9 * 37 + y / 9 * 61) % 97) as u8; [90 + v, 60 + v, 80 + v / 2] }
    let tall = put("с телефона.png", 600, 1100, mess);
    let bars = put("с полосами.png", 1280, 720, |x, y| if !(90..630).contains(&y) { [0, 0, 0] } else { mess(x, y) });
    let give = |f: PathBuf| move |_: &App| { let f = f.clone(); std::thread::spawn(move || crate::own::check_media(vec![f])); };
    fn shot(f: &std::path::Path) -> Shot { st(|s| s.frames.of(f)) }
    fn seen(ui: &App, f: &std::path::Path) -> frame::View { let w = ui.window().size(); frame::target((w.width as f32, w.height as f32), backdrop::picture().unwrap_or((1.0, 1.0)), &backdrop::aimed(f)) }
    fn whole(v: &frame::View) -> Result<(), String> { want(v.at.iter().all(|a| a.is_finite()) && v.at[2] > 0.0 && v.at[3] > 0.0, format!("{v:?}")) }
    let (t, b) = (tall.clone(), bars.clone());
    p.step("новая картинка сразу открывает настройку", 5000, { let g = give(tall.clone()); move |ui| { calm(ui); ui.set_panel(true); g(ui) } }, { let t = t.clone(); move |ui| { want(ui.get_framing() && ui.get_frame_auto(), "не открылась")?; want(ui.get_has_backdrop() && backdrop::picture() == Some((600.0, 1100.0)), "нет картинки")?; want(shot(&t).study.is_some(), "не изучена")?; want(seen(ui, &t).open(), "бока не дополнены")?; Ok(()) } });
    // Смотрим на сам экран: клетки картинки красноватые, а сцены в цветах обложки такими не бывают.
    let since = Rc::new(Cell::new(std::time::Instant::now()));
    let s2 = since.clone();
    p.step("картинка действительно на экране", 2500, move |_| s2.set(std::time::Instant::now()), move |ui| {
        let shot = ui.window().take_snapshot().map_err(|e| e.to_string())?;
        let c = shot.as_slice()[(shot.height() / 3 * shot.width() + shot.width() / 2) as usize];
        want(c.r > c.g.saturating_add(20) && c.r > 80, format!("{c:?}"))?;
        crate::log(format!("картинка видна через {} мс", since.get().elapsed().as_millis()));
        snap(ui, "frame-tall");
        Ok(())
    });
    p.step("мышью", 2000, |ui| { let (w, h) = size(ui); press(ui, w * 0.5, h * 0.3, PointerEventButton::Left); drag(ui, w * 0.5, h * 0.35); drag(ui, w * 0.5, h * 0.4); release(ui, w * 0.5, h * 0.4, PointerEventButton::Left); }, { let t = t.clone(); move |ui| { want(!ui.get_frame_auto(), "рука ничего не сдвинула")?; whole(&seen(ui, &t)) } });
    p.step("колесиком", 2000, |ui| { let (w, h) = size(ui); note((ui.get_frame_zoom() * 1000.0) as i32); for _ in 0..4 { ui.window().dispatch_event(WindowEvent::PointerScrolled { position: slint::LogicalPosition::new(w * 0.4, h * 0.3), delta_x: 0.0, delta_y: 60.0 }); } }, |ui| want((ui.get_frame_zoom() * 1000.0) as i32 > noted() + 100, format!("{}", ui.get_frame_zoom())));
    p.step("клавишами", 1500, |ui| { for k in [Key::LeftArrow, Key::UpArrow, Key::RightArrow, Key::DownArrow] { arrow(ui, k); } key(ui, "+"); key(ui, "-"); }, |ui| want(ui.get_framing() && !ui.get_frame_auto(), "закрылась"));
    p.step("кнопка «Целиком»", 1500, |ui| ui.invoke_frame_fit(true), { let t = t.clone(); move |ui| { want(ui.get_frame_zoom() < 0.002, "масштаб")?; want(seen(ui, &t).at[3] > 0.998, "не целиком") } });
    p.step("ползунок до упора", 1500, |ui| ui.invoke_frame_slide(1.0), { let t = t.clone(); move |ui| { want((ui.get_frame_zoom() - 1.0).abs() < 0.002, "масштаб")?; want(!seen(ui, &t).open(), "дыра") } });
    p.step("Escape возвращает как было", 1500, |ui| arrow(ui, Key::Escape), { let t = t.clone(); move |ui| { want(!ui.get_framing(), "не закрылась")?; want(shot(&t).mine.is_none(), "запомнилось лишнее") } });
    p.step("ещё раз и «Готово»", 1500, |ui| { ui.invoke_frame_start(); ui.invoke_frame_slide(0.5); ui.invoke_frame_drag(0.1, 0.2); arrow(ui, Key::Return); }, { let t = t.clone(); move |ui| { want(!ui.get_framing(), "не закрылась")?; want(shot(&t).mine.is_some_and(|m| m.zoom > 1.2), format!("{:?}", shot(&t))) } });
    p.step("кадр записан в файл", 1500, |_| {}, { let t = t.clone(); move |_| { let all: std::collections::BTreeMap<String, Shot> = prefs::read("frames.json").ok_or("нет файла")?; want(all.get(&*t.to_string_lossy()).is_some_and(|s| s.mine.is_some()), "нет записи") } });
    p.step("другой фон и обратно", 3000, { let t = t.clone(); move |_| { let was = shot(&t); run("scene waves"); let t = t.clone(); st(|s| s.set_backdrop(Kind::Picture(t.clone()))); assert!(shot(&t) == was); } }, { let t = t.clone(); move |ui| { want(backdrop::picture().is_some(), "нет картинки")?; want(backdrop::aimed(&t).mine == shot(&t).mine && shot(&t).mine.is_some(), "кадр потерялся")?; whole(&seen(ui, &t)) } });
    for (w, h) in [(340, 820), (240, 500), (1920, 1080), (420, 260), (1180, 780)] {
        let t = t.clone();
        p.step(format!("настройка в окне {w}x{h}"), 2500, move |ui| { ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)); ui.invoke_frame_start(); }, move |ui| { want((size(ui).0 - w as f32).abs() < 4.0, "размер")?; whole(&seen(ui, &t))?; snap(ui, &format!("frame-{w}")); Ok(()) });
        p.step(format!("закрыть в {w}x{h}"), 1500, |ui| ui.invoke_frame_end(false), |ui| want(!ui.get_framing(), "открыта"));
    }
    p.step("полоска закрывает настройку", 2500, |ui| { ui.invoke_frame_start(); ui.window().set_size(slint::LogicalSize::new(420.0, 72.0)); }, |ui| { same(ui.get_form(), 2)?; want(!ui.get_framing(), "осталась открытой") });
    p.step("поля обрезаны сами", 5000, { let g = give(bars.clone()); move |ui| { calm(ui); g(ui) } }, { let b = b.clone(); move |ui| { let s = shot(&b).study.ok_or("не изучена")?; want((0.11..0.16).contains(&s.top) && (0.84..0.89).contains(&s.bottom), format!("{s:?}"))?; let v = seen(ui, &b); want(v.at[1] >= s.top - 0.001 && v.at[1] + v.at[3] <= s.bottom + 0.001, format!("{v:?}"))?; want(ui.get_framing(), "не открылась")?; snap(ui, "frame-bars"); Ok(()) } });
    p.step("убрать файл во время настройки", 2000, |ui| ui.invoke_drop_own(ui.get_own_on()), { let b = b.clone(); move |ui| { want(!ui.get_framing(), "открыта")?; same(ui.get_wall_on(), 1)?; want(shot(&b) == Shot::default(), "кадр не забыт") } });
    p.step("без картинки настраивать нечего", 1000, |ui| { ui.invoke_frame_start(); st(|s| s.say("-")); run("frame auto"); }, |ui| { want(!ui.get_framing(), "открылась")?; says(ui, "Put a picture or a video in the background first") });
    for w in [1180, 340] {
        let t2 = t.clone();
        p.step(format!("кнопка в настройках, окно {w}"), 4000, move |ui| { calm(ui); ui.window().set_size(slint::LogicalSize::new(w as f32, 820.0)); let t2 = t2.clone(); st(|s| s.set_backdrop(Kind::Picture(t2))); run("snow on"); ui.set_panel(true); note(0); slint::Timer::single_shot(std::time::Duration::from_millis(900), || note(1)); }, move |ui| { want(noted() == 1 && ui.get_panel() && ui.get_busy_backdrop(), "нет настроек")?; snap(ui, &format!("panel-{w}")); Ok(()) });
    }
    p.step("закрыть настройки", 1500, |ui| { calm(ui); run("snow off"); }, |ui| want(!ui.get_panel(), "открыты"));
    // Картинка ещё едет к новому кадру, а фон уже выключили: поток фона обязан уснуть, а не слать пустые кадры.
    let going = t.clone();
    p.step("картинка ради следующего шага", 4000, move |_| st(|s| s.set_backdrop(Kind::Picture(going.clone()))), |ui| want(ui.get_has_backdrop() && backdrop::picture().is_some(), "нет картинки"));
    p.step("фон выключен на полпути", 3000, |_| { run("frame 50 50 500"); note(0); slint::Timer::single_shot(std::time::Duration::from_millis(50), || { run("scene none"); note(-1); }); }, |ui| want(noted() == -1 && !ui.get_has_backdrop(), "не выключен"));
    p.step("поток фона уснул", 4000, |_| { note(backdrop::FRAMES.load(std::sync::atomic::Ordering::Relaxed) as i32); slint::Timer::single_shot(std::time::Duration::from_millis(600), move || { let n = backdrop::FRAMES.load(std::sync::atomic::Ordering::Relaxed) as i32 - noted(); note(if n < 6 { -7 } else { n }); }); }, |_| want(noted() == -7, format!("лишних кадров {}", noted())));
    let back = t.clone();
    p.step("словами: точка и масштаб", 3000, move |_| { st(|s| s.set_backdrop(Kind::Picture(back.clone()))); run("frame 20 30 200"); }, { let t = t.clone(); move |_| same(shot(&t).mine, Some(Frame { x: 0.2, y: 0.3, zoom: 2.0 })) });
    p.step("словами: целиком", 1000, |_| run("frame whole"), { let t = t.clone(); move |_| want(shot(&t).mine.is_some_and(|m| m.zoom == 0.0), "нет") });
    p.step("словами: сам", 1000, |_| run("frame auto"), { let t = t.clone(); move |_| want(shot(&t).mine.is_none(), "нет") });
    for bad in ["frame", "frame 1 2", "frame 1 2 501", "frame -1 2 3", "frame a b c", "frame 1 2 3 4"] { p.step(format!("отказ: «{bad}»"), 500, move |_| { st(|s| s.say("-")); run(bad); }, |ui| want(ui.get_message() != "-", "промолчал")); }
    let real: Vec<PathBuf> = std::env::var_os("SC_SHOTS").and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).collect();
    for f in real {
        let name = f.file_name().unwrap().to_string_lossy().replace('.', "-");
        let t0 = Rc::new(Cell::new(std::time::Instant::now()));
        for (w, h) in [(1180, 780), (340, 820)] {
            let (f, f2, t1, t2, name) = (f.clone(), f.clone(), t0.clone(), t0.clone(), name.clone());
            p.step(format!("{name} в {w}"), 8000, move |ui| { ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32)); let f = f.clone(); if w > 1000 { std::thread::spawn(move || crate::own::check_media(vec![f])); } t1.set(std::time::Instant::now()); }, move |ui| { want(t2.get().elapsed().as_millis() > 1500, "ждём")?; want(ui.get_has_backdrop() && backdrop::picture().is_some(), "нет картинки")?; want(shot(&f2).study.is_some(), "не изучена")?; whole(&seen(ui, &f2))?; crate::log(format!("{name} {w}: {:?} {:?}", shot(&f2).study, seen(ui, &f2).at)); snap(ui, &format!("real-{name}-{w}")); Ok(()) });
        }
    }
    p.step("после кадров всё как обычно", 2000, |ui| { calm(ui); run("scene glow"); }, |ui| want(!ui.get_framing() && ui.get_has_backdrop(), "нет"));
}
