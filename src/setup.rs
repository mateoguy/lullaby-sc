//! Установщик. Отдельной программы нет: если файл называется «…Setup.exe», плеер вместо музыки показывает окно установки,
//! копирует сам себя в папку и создаёт ярлыки. Права администратора не нужны, всё происходит в учётной записи пользователя.
//! Удаление живёт здесь же и вызывается из «Параметров» Windows: `lullaby-sc.exe --uninstall`.
use crate::{Setup, helper, lang::{self, t, tf}, system};
use slint::ComponentHandle;
use std::{io, path::{Path, PathBuf}};
use windows::{core::{HSTRING, Interface, PCWSTR}, Win32::{System::{Com::*, Registry::*}, UI::Shell::*}};

const EXE: &str = "lullaby-sc.exe";
const NAME: &str = "Lullaby SC";
const PAPERS: &str = "licenses.txt";
/// Всё, что плеер складывает рядом с собой. Удаляется только по отдельной галочке.
const MINE: &[&str] = &["settings.json", "custom.json", "custom.history.json", "custom.broken.json", "frames.json", "playlists.json", "playlists.broken.json", "collected.json", "links.txt", "last.json", "now.json", "do.json", "crash.txt"];

pub enum Mode { Install, Remove(PathBuf) }

/// Куда Windows кладёт ярлыки и записи о программах. Проверки подставляют сюда свои папки.
#[derive(Clone)]
pub struct Place { pub desk: PathBuf, pub menu: PathBuf, pub base: PathBuf, pub profile: PathBuf, pub run: String, pub list: String, pub secrets: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Wish { pub dir: PathBuf, pub desk: bool, pub menu: bool, pub boot: bool, pub lang: Option<String> }

fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(Into::into)
    }
}

impl Place {
    pub fn real() -> Option<Self> {
        Some(Self {
            desk: known(&FOLDERID_Desktop)?, menu: known(&FOLDERID_Programs)?, base: known(&FOLDERID_LocalAppData)?.join("Programs"), profile: known(&FOLDERID_LocalAppData)?.join("lullaby-sc"),
            run: "Software\\Microsoft\\Windows\\CurrentVersion\\Run".into(), list: format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{NAME}"), secrets: true,
        })
    }
    fn desk_link(&self) -> PathBuf { self.desk.join(format!("{NAME}.lnk")) }
    fn menu_link(&self) -> PathBuf { self.menu.join(format!("{NAME}.lnk")) }

    /// Где плеер стоит сейчас, если стоит.
    pub fn home(&self) -> Option<PathBuf> { read_text(&self.list, "InstallLocation").map(PathBuf::from).filter(|d| d.join(EXE).is_file()) }

    /// Что предложить: новому человеку удобное, а при обновлении то, что он выбрал раньше.
    pub fn first(&self) -> Wish {
        match self.home() {
            Some(dir) => Wish { dir, desk: self.desk_link().exists(), menu: self.menu_link().exists(), boot: read_text(&self.run, NAME).is_some(), lang: None },
            None => Wish { dir: self.base.join(NAME), desk: true, menu: true, boot: false, lang: None },
        }
    }

    pub fn install(&self, w: &Wish, me: &Path) -> io::Result<()> {
        std::fs::create_dir_all(&w.dir)?;
        let exe = w.dir.join(EXE);
        closed(&exe)?;
        // Сначала новый файл целиком, потом подмена: прерванная установка не испортит старый плеер.
        let new = w.dir.join(format!("{EXE}.new"));
        let put = std::fs::read(me).and_then(|b| std::fs::write(&new, b)).and_then(|()| std::fs::rename(&new, &exe));
        if put.is_err() { let _ = std::fs::remove_file(&new); }
        put?;
        std::fs::write(w.dir.join(PAPERS), concat!(include_str!("../LICENSE"), "\n\n", include_str!("../THIRD-PARTY.md"), "\n\n", include_str!("../assets/Onest-OFL.txt")))?;
        // Язык, выбранный в установщике, достаётся и плееру. Готовые настройки не трогаем.
        if let (Some(l), false) = (&w.lang, w.dir.join("settings.json").exists()) { std::fs::write(w.dir.join("settings.json"), serde_json::json!({ "lang": l }).to_string())?; }
        for (want, at) in [(w.desk, self.desk_link()), (w.menu, self.menu_link())] { if want { link(&at, &exe).map_err(io::Error::from)? } else { drop_file(&at)? } }
        if w.boot { write_text(&self.run, NAME, &format!("\"{}\"", exe.display()))? } else { drop_value(&self.run, NAME) }
        let exe = exe.display();
        for (k, v) in [("DisplayName", NAME.to_string()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("DisplayIcon", format!("{exe}")), ("InstallLocation", w.dir.display().to_string()), ("UninstallString", format!("\"{exe}\" --uninstall"))] { write_text(&self.list, k, &v)?; }
        for (k, v) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", std::fs::metadata(w.dir.join(EXE))?.len() as u32 / 1024)] { write_number(&self.list, k, v)?; }
        Ok(())
    }

    /// Удаляет ровно то, что положил установщик, а по галочке ещё и файлы самого плеера. Чужое в папке остаётся.
    pub fn remove(&self, dir: &Path, wipe: bool) -> io::Result<()> {
        closed(&dir.join(EXE))?;
        for f in [EXE, PAPERS] { drop_file(&dir.join(f))?; }
        if wipe {
            for f in MINE { drop_file(&dir.join(f))?; }
            if self.profile.is_dir() { std::fs::remove_dir_all(&self.profile)?; }
            if self.secrets { for b in helper::BRAINS { system::keep_secret(b.id, None); } }
        }
        for l in [self.desk_link(), self.menu_link()] { drop_file(&l)?; }
        drop_value(&self.run, NAME);
        drop_key(&self.list);
        // Папка уходит, только если в ней больше ничего нет.
        let _ = std::fs::remove_dir(dir);
        Ok(())
    }
}

/// Открытую программу Windows подменить не даст. Лучше сказать об этом заранее.
fn closed(exe: &Path) -> io::Result<()> { if exe.is_file() { std::fs::OpenOptions::new().write(true).open(exe).map(drop) } else { Ok(()) } }
fn drop_file(p: &Path) -> io::Result<()> { match std::fs::remove_file(p) { Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e), _ => Ok(()) } }

/// Человек выбрал «Документы»: плеер ляжет в свою папку внутри, а не россыпью. Пустая папка или папка с плеером годится как есть.
pub fn fit(dir: PathBuf) -> PathBuf {
    let own = dir.join(EXE).is_file() || dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(NAME)) || (dir.parent().is_some() && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_none()));
    if own { dir } else { dir.join(NAME) }
}

pub fn explain(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(32) => t("Lullaby SC is open right now. Close it and try again").into(),
        Some(112) => t("There is not enough space on this disk. Choose another folder").into(),
        _ if e.kind() == io::ErrorKind::PermissionDenied => t("Windows does not allow writing to this folder. Choose another one").into(),
        _ if matches!(e.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory | io::ErrorKind::NotFound | io::ErrorKind::InvalidFilename) => t("The player cannot be put into this folder. Choose another one").into(),
        _ => tf("It did not work: {}", &[e]),
    }
}

// ---------- ярлыки и реестр ----------

fn link(at: &Path, exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
        l.SetDescription(&HSTRING::from(t("A music player for SoundCloud")))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

fn read_text(key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?; }
    Some(String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}
fn write_text(key: &str, name: &str, v: &str) -> io::Result<()> {
    let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2).ok().map_err(io::Error::from) }
}
fn write_number(key: &str, name: &str, v: u32) -> io::Result<()> { unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some((&v as *const u32).cast()), 4).ok().map_err(io::Error::from) } }
fn drop_value(key: &str, name: &str) { unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)); } }
fn drop_key(key: &str) { unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)); let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(HSTRING::from(key).as_ptr())); } }

// ---------- запуск ----------

pub fn asked() -> Option<Mode> {
    let me = std::env::current_exe().ok()?;
    let args: Vec<_> = std::env::args_os().collect();
    if let Some(dir) = args.iter().skip_while(|a| *a != "--uninstall-from").nth(1) { return Some(Mode::Remove(dir.into())) }
    if args.iter().any(|a| a == "--uninstall") { return Some(Mode::Remove(me.parent()?.into())) }
    is_setup(&me).then_some(Mode::Install)
}
/// Браузер мог дописать к имени «(1)», поэтому хватает слова setup в любом месте.
fn is_setup(exe: &Path) -> bool { exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup")) }

pub fn run(mode: Mode) -> Result<(), slint::PlatformError> {
    let Ok(me) = std::env::current_exe() else { return Ok(()) };
    // Программа не может удалить сама себя, поэтому окно удаления открывает её копия из временной папки.
    if let Mode::Remove(dir) = &mode {
        if me.parent() == Some(dir) {
            let copy = std::env::temp_dir().join(format!("lullaby-sc-remove-{}.exe", std::process::id()));
            if std::fs::copy(&me, &copy).is_ok() && std::process::Command::new(&copy).arg("--uninstall-from").arg(dir).current_dir(std::env::temp_dir()).spawn().is_ok() { return Ok(()) }
        }
    }
    let Some(place) = Place::real() else { return Ok(()) };
    let leaving = matches!(mode, Mode::Remove(_));
    lang::choose("");
    let ui = window(mode, place, me.clone())?;
    ui.run()?;
    if leaving && me.starts_with(std::env::temp_dir()) { forget(&me); }
    Ok(())
}

/// Временная копия стирает себя, когда закроется.
fn forget(me: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd").raw_arg("/d /c \"ping -n 3 127.0.0.1 >nul & del /q \"%LULLABY_COPY%\"\"").env("LULLABY_COPY", me).creation_flags(0x0800_0000).spawn();
}

/// Само окно. Проверки открывают его со своими папками.
pub fn window(mode: Mode, place: Place, me: PathBuf) -> Result<Setup, slint::PlatformError> {
    let ui = Setup::new()?;
    // Выбор языка действует на уже созданное окно.
    lang::choose(lang::code());
    let first = place.first();
    let gone = if let Mode::Remove(d) = &mode { Some(d.clone()) } else { None };
    ui.set_removing(gone.is_some());
    ui.set_again(place.home().is_some());
    ui.set_folder(first.dir.display().to_string().into());
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_other_lang(other().1.into());
    (ui.set_desk(first.desk), ui.set_menu(first.menu), ui.set_boot(first.boot));

    let picked = std::rc::Rc::new(std::cell::Cell::new(false));
    let (weak, p) = (ui.as_weak(), picked.clone());
    ui.on_turn_lang(move || if let Some(ui) = weak.upgrade() { p.set(true); ui.set_trouble("".into()); lang::choose(other().0); ui.set_other_lang(other().1.into()); });

    let weak = ui.as_weak();
    ui.on_browse(move || {
        let Some(ui) = weak.upgrade() else { return };
        let (weak, now) = (weak.clone(), PathBuf::from(ui.get_folder().as_str()));
        std::thread::spawn(move || {
            let from = now.ancestors().find(|d| d.is_dir()).map(PathBuf::from).unwrap_or_default();
            if let Some(d) = rfd::FileDialog::new().set_title(t("Choose a folder for the player")).set_directory(from).pick_folder() {
                let _ = weak.upgrade_in_event_loop(move |ui| { ui.set_folder(fit(d).display().to_string().into()); ui.set_trouble("".into()); });
            }
        });
    });

    let weak = ui.as_weak();
    ui.on_go(move || {
        let Some(ui) = weak.upgrade().filter(|u| u.get_step() == 0) else { return };
        ui.set_trouble("".into());
        ui.set_step(1);
        let wish = Wish { dir: ui.get_folder().as_str().into(), desk: ui.get_desk(), menu: ui.get_menu(), boot: ui.get_boot(), lang: picked.get().then(|| lang::code().into()) };
        let (weak, place, me, gone, wipe) = (weak.clone(), place.clone(), me.clone(), gone.clone(), ui.get_wipe());
        std::thread::spawn(move || {
            let r = match &gone { Some(d) => place.remove(d, wipe), None => place.install(&wish, &me) };
            let _ = weak.upgrade_in_event_loop(move |ui| match r {
                Err(e) => { ui.set_trouble(explain(&e).into()); ui.set_step(0); }
                Ok(()) => { ui.set_step(2); if gone.is_none() && ui.get_open() { ui.invoke_run(); } }
            });
        });
    });

    let weak = ui.as_weak();
    ui.on_run(move || {
        let Some(ui) = weak.upgrade() else { return };
        let dir = PathBuf::from(ui.get_folder().as_str());
        match std::process::Command::new(dir.join(EXE)).current_dir(&dir).spawn() { Ok(_) => ui.invoke_leave(), Err(e) => ui.set_trouble(explain(&e).into()) }
    });
    ui.on_leave(|| { let _ = slint::quit_event_loop(); });
    Ok(ui)
}

/// Соседний язык: код и как он сам себя называет.
fn other() -> (&'static str, &'static str) { let l = lang::ALL.iter().find(|l| l.0 != lang::code()).unwrap_or(&lang::ALL[0]); (l.0, l.1) }

/// Своя песочница: ни рабочий стол, ни список программ этого компьютера не участвуют.
#[cfg(any(test, feature = "lab"))]
pub fn sandbox(name: &str) -> (PathBuf, Place) {
    let root = std::env::temp_dir().join(format!("lullaby-setup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["Рабочий стол", "menu", "base", "profile/EBWebView"] { std::fs::create_dir_all(root.join(d)).unwrap(); }
    std::fs::write(root.join("Setup.exe"), b"player one").unwrap();
    std::fs::write(root.join("profile/EBWebView/Cookies"), "x").unwrap();
    let reg = format!("Software\\lullaby-sc-check-{name}-{}", std::process::id());
    let p = Place { desk: root.join("Рабочий стол"), menu: root.join("menu"), base: root.join("base"), profile: root.join("profile"), run: format!("{reg}\\Run"), list: format!("{reg}\\List"), secrets: false };
    (root, p)
}
#[cfg(any(test, feature = "lab"))]
pub fn clean(root: &Path, p: &Place) { drop_key(p.list.rsplit_once('\\').unwrap().0); let _ = std::fs::remove_dir_all(root); }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs;

    #[test]
    fn installs_updates_and_leaves_no_trace() {
        let (root, p) = sandbox("all");
        let me = root.join("Setup.exe");
        let w = p.first();
        assert_eq!((w.desk, w.menu, w.boot, p.home()), (true, true, false, None));
        p.install(&Wish { lang: Some("en".into()), ..w.clone() }, &me).unwrap();
        let dir = root.join("base").join(NAME);
        assert_eq!(p.home().as_ref(), Some(&dir));
        assert_eq!(std::fs::read(dir.join(EXE)).unwrap(), b"player one");
        assert!(p.desk_link().is_file() && p.menu_link().is_file() && read_text(&p.run, NAME).is_none());
        assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), r#"{"lang":"en"}"#);
        assert!(serde_json::from_str::<prefs::Prefs>(r#"{"lang":"en"}"#).unwrap().lang == "en");
        assert_eq!(read_text(&p.list, "UninstallString").unwrap(), format!("\"{}\" --uninstall", dir.join(EXE).display()));

        // Обновление: настройки человека и его выбор на месте, снятая галочка убирает ярлык.
        std::fs::write(dir.join("settings.json"), "мои").unwrap();
        std::fs::write(dir.join("playlists.json"), "мои").unwrap();
        std::fs::write(&me, b"player two").unwrap();
        std::fs::remove_file(p.menu_link()).unwrap();
        let w = p.first();
        assert_eq!((w.desk, w.menu, w.boot), (true, false, false));
        p.install(&Wish { desk: false, boot: true, lang: Some("ru".into()), ..w }, &me).unwrap();
        assert_eq!(std::fs::read(dir.join(EXE)).unwrap(), b"player two");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), "мои");
        assert!(!p.desk_link().exists() && !p.menu_link().exists());
        assert_eq!(read_text(&p.run, NAME).unwrap(), format!("\"{}\"", dir.join(EXE).display()));

        // Удаление без галочки оставляет своё, с галочкой убирает всё, но чужой файл не трогает никогда.
        p.remove(&dir, false).unwrap();
        assert!(p.home().is_none() && !dir.join(EXE).exists() && !dir.join(PAPERS).exists() && read_text(&p.run, NAME).is_none() && read_text(&p.list, "DisplayName").is_none());
        assert!(dir.join("playlists.json").exists() && root.join("profile/EBWebView/Cookies").exists());
        p.install(&p.first(), &me).unwrap();
        std::fs::write(dir.join("чужое.txt"), "x").unwrap();
        p.remove(&dir, true).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>(), ["чужое.txt"]);
        assert!(!root.join("profile").exists());
        std::fs::remove_file(dir.join("чужое.txt")).unwrap();
        p.install(&p.first(), &me).unwrap();
        p.remove(&dir, true).unwrap();
        assert!(!dir.exists());
        clean(&root, &p);
    }

    #[test]
    fn an_open_player_is_not_broken() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, p) = sandbox("busy");
        p.install(&p.first(), &root.join("Setup.exe")).unwrap();
        let exe = root.join("base").join(NAME).join(EXE);
        // Так Windows держит файл запущенной программы: читать можно, писать нельзя.
        let hold = std::fs::OpenOptions::new().read(true).share_mode(1).open(&exe).unwrap();
        std::fs::write(root.join("Setup.exe"), b"player two").unwrap();
        for e in [p.install(&p.first(), &root.join("Setup.exe")).unwrap_err(), p.remove(exe.parent().unwrap(), true).unwrap_err()] { assert_eq!(e.raw_os_error(), Some(32), "{e}"); }
        drop(hold);
        assert_eq!(std::fs::read(&exe).unwrap(), b"player one");
        assert!(p.home().is_some() && p.desk_link().exists() && root.join("profile").exists());
        clean(&root, &p);
    }

    #[test]
    fn picks_a_folder_of_its_own() {
        let (root, p) = sandbox("fit");
        assert_eq!(fit(root.clone()), root.join(NAME));
        assert_eq!(fit(root.join("base")), root.join("base"), "пустая папка годится как есть");
        assert_eq!(fit(root.join("x").join("lullaby sc")), root.join("x").join("lullaby sc"));
        assert_eq!(fit("C:\\".into()), PathBuf::from("C:\\").join(NAME));
        clean(&root, &p);
    }

    #[test]
    fn only_a_file_named_setup_installs() {
        for n in ["Lullaby-SC-Setup.exe", "Lullaby-SC-Setup (1).exe", "lullaby-sc-0.1.0-SETUP.exe"] { assert!(is_setup(Path::new(n)), "{n}"); }
        for n in ["lullaby-sc.exe", "setup/lullaby-sc.exe", "плеер.exe"] { assert!(!is_setup(Path::new(n)), "{n}"); }
    }
}
