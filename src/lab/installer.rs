//! Проверка окна установщика: SC_EXAM=setup. Папки, ярлыки и реестр берутся из песочницы, этот компьютер не меняется.
use crate::{Setup, lang, log, setup::{self, Mode, Place}};
use slint::{ComponentHandle, LogicalPosition, platform::{Key, PointerEventButton, WindowEvent}};
use std::{cell::RefCell, collections::VecDeque, path::PathBuf, rc::Rc, time::{Duration, Instant}};

type Step = (&'static str, Box<dyn FnOnce(&mut Desk)>, Box<dyn Fn(&Desk) -> Result<(), String>>);
struct Desk { ui: Setup, place: Place, root: PathBuf, dir: PathBuf }

fn click(ui: &Setup, x: f32, y: f32) { let position = LogicalPosition::new(x, y); for e in [WindowEvent::PointerMoved { position }, WindowEvent::PointerPressed { position, button: PointerEventButton::Left }, WindowEvent::PointerReleased { position, button: PointerEventButton::Left }] { ui.window().dispatch_event(e); } }
fn press(ui: &Setup, k: impl Into<slint::SharedString>) { let text: slint::SharedString = k.into(); ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() }); ui.window().dispatch_event(WindowEvent::KeyReleased { text }); }
fn snap(ui: &Setup, name: &str) { if let Ok(p) = ui.window().take_snapshot() { let _ = image::save_buffer(crate::prefs::beside(&format!("{name}.png")), p.as_bytes(), p.width(), p.height(), image::ColorType::Rgba8); } }
fn want(ok: bool, why: impl ToString) -> Result<(), String> { if ok { Ok(()) } else { Err(why.to_string()) } }

impl Desk {
    fn open(&mut self, mode: Mode) {
        let ui = setup::window(mode, self.place.clone(), self.root.join("Setup.exe")).unwrap();
        ui.set_open(false);
        let _ = ui.show();
        ui.window().set_position(slint::PhysicalPosition::new(-4000, 100));
        let _ = std::mem::replace(&mut self.ui, ui).hide();
    }
}

pub fn check() -> Result<(), slint::PlatformError> {
    let (root, place) = setup::sandbox("window");
    let dir = root.join("base").join("Lullaby SC");
    let ui = setup::window(Mode::Install, place.clone(), root.join("Setup.exe"))?;
    if lang::code() != "ru" { ui.invoke_turn_lang(); }
    ui.set_open(false);
    ui.show()?;
    ui.window().set_position(slint::PhysicalPosition::new(-4000, 100));
    let desk = Rc::new(RefCell::new(Desk { ui, place, root, dir }));
    let mut steps: VecDeque<Step> = VecDeque::new();
    let mut add = |n, a: Box<dyn FnOnce(&mut Desk)>, u: Box<dyn Fn(&Desk) -> Result<(), String>>| steps.push_back((n, a, u));
    add("первое окно", Box::new(|_| {}), Box::new(|d| want(!d.ui.get_removing() && !d.ui.get_again() && d.ui.get_desk() && d.ui.get_menu() && !d.ui.get_boot() && d.ui.get_folder() == d.dir.display().to_string().as_str(), d.ui.get_folder())));
    // Снимки для страницы проекта: вместо папки этого компьютера выдуманная. Перед снимком галочки успевают докраситься.
    for (name, turn) in [("1-установка", false), ("2-install", true)] {
        let t = Rc::new(std::cell::Cell::new(Instant::now())); let t2 = t.clone();
        add("снимок для страницы", Box::new(move |d| { if turn { d.ui.invoke_turn_lang(); } d.ui.set_open(true); d.ui.set_folder("C:\\Users\\You\\AppData\\Local\\Programs\\Lullaby SC".into()); t2.set(Instant::now()); }), Box::new(move |d| { want(t.get().elapsed().as_millis() > 400, "ждём")?; snap(&d.ui, name); d.ui.set_open(false); d.ui.set_folder(d.dir.display().to_string().into()); Ok(()) }));
    }
    add("снова русский", Box::new(|d| d.ui.invoke_turn_lang()), Box::new(|_| want(lang::code() == "ru", lang::code())));
    // Галочки стоят в столбик через 40 точек, первая под строкой папки.
    for k in 0..4 { let on = move |d: &Desk| [d.ui.get_desk(), d.ui.get_menu(), d.ui.get_open(), d.ui.get_boot()][k];
        add("галочка мышкой", Box::new(move |d| click(&d.ui, 180.0, 92.0 + 140.0 + 17.0 + 40.0 * k as f32)), Box::new(move |d| want(on(d) == [false, false, true, true][k], format!("галочка {k}: {}", on(d)))));
        add("галочка пробелом", Box::new(move |d| press(&d.ui, " ")), Box::new(move |d| want(on(d) == [true, true, false, false][k], format!("галочка {k}: {}", on(d)))));
    }
    add("английский", Box::new(|d| { d.ui.invoke_turn_lang(); }), Box::new(|d| want(lang::code() == "en" && d.ui.get_other_lang() == "Русский", lang::code())));
    add("обратно русский", Box::new(|d| click(&d.ui, 470.0, 56.0)), Box::new(|_| want(lang::code() == "ru", lang::code())));
    add("в эту папку нельзя", Box::new(|d| { d.ui.set_folder(d.root.join("Setup.exe").join("x").display().to_string().into()); d.ui.invoke_go(); }), Box::new(|d| want(d.ui.get_step() == 0 && !d.ui.get_trouble().is_empty(), "не сказал")));
    add("снимок беды", Box::new(|d| snap(&d.ui, "3-беда")), Box::new(|_| Ok(())));
    add("установка клавишей Enter", Box::new(|d| { d.ui.set_folder(d.dir.display().to_string().into()); d.ui.set_boot(true); let e: slint::SharedString = Key::Return.into(); d.ui.invoke_turn_lang(); d.ui.invoke_turn_lang(); d.ui.window().dispatch_event(WindowEvent::WindowActiveChanged(true)); press(&d.ui, e); }), Box::new(|d| { want(d.ui.get_step() == 2, format!("шаг {} {}", d.ui.get_step(), d.ui.get_trouble()))?; want(d.place.home().is_some() && d.place.first() == setup::Wish { dir: d.dir.clone(), desk: true, menu: true, boot: true, lang: None }, "не то поставил") }));
    add("готово", Box::new(|d| snap(&d.ui, "4-готово")), Box::new(|_| Ok(())));
    add("установщик ещё раз: обновление", Box::new(|d| { d.open(Mode::Install); snap(&d.ui, "5-обновление"); }), Box::new(|d| want(d.ui.get_again() && d.ui.get_boot() && d.ui.get_desk(), "не узнал")));
    add("удаление", Box::new(|d| { let dir = d.dir.clone(); d.open(Mode::Remove(dir)); snap(&d.ui, "6-удаление"); }), Box::new(|d| want(d.ui.get_removing() && !d.ui.get_wipe(), "сразу хочет стереть своё")));
    add("галочка «и настройки»", Box::new(|d| { click(&d.ui, 180.0, 262.0); snap(&d.ui, "7-удаление-всего"); }), Box::new(|d| want(d.ui.get_wipe(), "не ставится")));
    add("удалить", Box::new(|d| d.ui.invoke_go()), Box::new(|d| { want(d.ui.get_step() == 2, d.ui.get_trouble())?; want(!d.dir.exists() && d.place.home().is_none() && !d.root.join("profile").exists(), "что-то осталось") }));
    add("удалён", Box::new(|d| snap(&d.ui, "8-удален")), Box::new(|_| Ok(())));
    let total = steps.len();
    let (timer, mut now, mut bad) = (slint::Timer::default(), None::<(&'static str, Box<dyn Fn(&Desk) -> Result<(), String>>, Instant)>, 0);
    let d = desk.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(60), move || {
        if let Some((n, until, t)) = &now { match until(&d.borrow()) { Err(_) if t.elapsed().as_secs() < 4 => return, Err(e) => { bad += 1; log(format!("ПРОВАЛ Установщик: {n}: {e}")); } Ok(()) => {} } now = None; }
        match steps.pop_front() { Some((n, act, until)) => { act(&mut d.borrow_mut()); now = Some((n, until, Instant::now())); } None => { log(format!("ИТОГ: {} из {total}, провалов {bad}", total - bad)); let _ = slint::quit_event_loop(); } }
    });
    slint::run_event_loop_until_quit()?;
    let d = desk.borrow();
    setup::clean(&d.root, &d.place);
    Ok(())
}
