//! Мелочи Windows: мультимедийные клавиши, карточка трека, цвет заголовка, хранилище ключей и панель задач.
use crate::{App, lang::t, on_ui};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{sync::{Mutex, OnceLock}, time::{Duration, Instant}};
use windows::{Foundation::{TypedEventHandler, Uri}, Media::*, Storage::Streams::RandomAccessStreamReference, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, Security::Credentials::*, System::{Com::*, Registry::*, SystemInformation::GetLocalTime, Threading::*, WinRT::ISystemMediaTransportControlsInterop}, UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*}}, core::{BOOL, HSTRING, PCWSTR, PWSTR, Result, factory, w}};
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn hwnd(ui: &App) -> Option<HWND> {
    match ui.window().window_handle().window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)), _ => None }
}

/// Заголовок окна того же цвета, что и плеер.
pub fn paint_title(ui: &App, c: slint::Color) {
    let Some(h) = hwnd(ui) else { return };
    let color = c.red() as u32 | (c.green() as u32) << 8 | (c.blue() as u32) << 16;
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&1i32 as *const i32).cast(), 4);
        // Старые Windows 10 цвет заголовка не умеют, там просто останется тёмный.
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, (&color as *const u32).cast(), 4);
    }
}

/// Виден ли хоть кусок окна на каком-нибудь мониторе: второй экран могли отключить.
pub fn on_some_screen(x: i32, y: i32, w: u32, h: u32) -> bool {
    let r = RECT { left: x + 40, top: y + 5, right: x + (w as i32).max(120) - 40, bottom: y + 45.min(h as i32) };
    unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Новый размер мог вытолкнуть окно за край экрана: возвращаем его целиком.
pub fn keep_on_screen(ui: &App, w: i32, h: i32) {
    let Some(win) = hwnd(ui) else { return };
    unsafe {
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        if GetWindowRect(win, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return }
        let a = m.rcWork;
        // Рамка и заголовок добавляются к размеру самого содержимого.
        let (w, h) = (w + 16, h + 40);
        let (x, y) = (r.left.min(a.right - w).max(a.left), r.top.min(a.bottom - h).max(a.top));
        if !crate::lab::on() { let _ = SetWindowPos(win, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    }
}

/// Один плеер на одну папку. Пока жив этот объект, второй запуск только показывает первый.
pub struct Lock { mutex: HANDLE, show: HANDLE }
impl Drop for Lock { fn drop(&mut self) { unsafe { let _ = ReleaseMutex(self.mutex); let _ = CloseHandle(self.mutex); } } }

fn names() -> (HSTRING, HSTRING) {
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().to_lowercase();
    let id = exe.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    (format!("Local\\lullaby-sc-{id:x}").into(), format!("Local\\lullaby-sc-show-{id:x}").into())
}

/// Своё имя у каждой копии плеера: две копии в разных папках не должны мешать друг другу.
pub fn id() -> String { names().0.to_string_lossy().trim_start_matches("Local\\lullaby-sc-").to_string() }

pub fn claim() -> Option<Lock> {
    let (one, show) = names();
    unsafe {
        let show = CreateEventW(None, false, false, &show).ok()?;
        let mutex = CreateMutexW(None, false, &one).ok()?;
        let got = |ms| matches!(WaitForSingleObject(mutex, ms), WAIT_OBJECT_0 | WAIT_ABANDONED);
        // Плеер перезапускает сам себя: ждём, пока прежний закроется.
        if got(if std::env::var_os("SC_RETRY").is_some() { 8000 } else { 0 }) { return Some(Lock { mutex, show }) }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = SetEvent(show);
        // Вдруг первый как раз закрывался.
        got(800).then_some(Lock { mutex, show })
    }
}

pub fn running() -> bool { unsafe { OpenMutexW(SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000), false, &names().0).map(|h| CloseHandle(h)).is_ok() } }

pub fn listen(l: &Lock) {
    let show = l.show.0 as usize;
    std::thread::spawn(move || while unsafe { WaitForSingleObject(HANDLE(show as *mut _), INFINITE) } == WAIT_OBJECT_0 {
        on_ui(|s| if let Some(h) = s.ui.upgrade().as_ref().and_then(hwnd) { unsafe { if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } });
    });
}

fn class(h: HWND) -> String { let mut c = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut c) }.max(0) as usize; String::from_utf16_lossy(&c[..n]) }
/// Панель задач, её превью и просмотр всех окон.
fn shell(name: &str) -> bool { ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "TaskListThumbnailWnd", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "Windows.UI.Core.CoreWindow"].contains(&name) }

/// Окно закрыто чужим целиком и просто не в фокусе. Для игр и полноэкранного видео это значит ноль лишней работы.
pub fn watched(ui: &App) -> (bool, bool) {
    let Some(h) = hwnd(ui) else { return (false, false) };
    unsafe {
        let f = GetForegroundWindow();
        if f == h || f.is_invalid() { return (false, false) }
        let (mut a, mut b) = (RECT::default(), RECT::default());
        let name = class(f);
        let desktop = matches!(name.as_str(), "Progman" | "WorkerW") || shell(&name);
        let clear = GetWindowLongW(f, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0;
        let over = GetWindowRect(h, &mut a).is_ok() && GetWindowRect(f, &mut b).is_ok() && b.left <= a.left + 8 && b.top <= a.top + 8 && b.right >= a.right - 8 && b.bottom >= a.bottom - 8;
        (over && !desktop && !clear && !IsIconic(f).as_bool(), true)
    }
}

/// Курсор на панели задач или на превью: самое время ожить, даже если окно не видно.
pub fn peeked() -> bool { unsafe { let mut p = POINT::default(); GetCursorPos(&mut p).is_ok() && shell(&class(GetAncestor(WindowFromPoint(p), GA_ROOT))) } }

// ---------- хранилище ключей ----------

fn vault(id: &str) -> HSTRING { format!("Lullaby SC/{id}").into() }
/// Под прежним именем плеера.
fn old_vault(id: &str) -> HSTRING { format!("SC Player/{id}").into() }

/// Ключ помощника из диспетчера учётных данных Windows. В папке плеера ключей не бывает.
pub fn secret(id: &str) -> Option<String> {
    #[cfg(feature = "lab")]
    if crate::lab::on() { return crate::lab::VAULT.lock().unwrap().get(id).cloned() }
    unsafe {
        let mut c = std::ptr::null_mut();
        if CredReadW(&vault(id), CRED_TYPE_GENERIC, None, &mut c).is_err() { CredReadW(&old_vault(id), CRED_TYPE_GENERIC, None, &mut c).ok()?; }
        let b = std::slice::from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize).to_vec();
        CredFree(c.cast());
        String::from_utf8(b).ok().filter(|s| !s.is_empty())
    }
}

/// None удаляет ключ.
pub fn keep_secret(id: &str, key: Option<&str>) -> bool {
    #[cfg(feature = "lab")]
    if crate::lab::on() { let mut v = crate::lab::VAULT.lock().unwrap(); match key { Some(k) => { v.insert(id.into(), k.into()); } None => { v.remove(id); } } return true }
    let name = vault(id);
    unsafe {
        // Ключ под прежним именем больше не нужен ни новому ключу, ни после удаления.
        let before = CredDeleteW(&old_vault(id), CRED_TYPE_GENERIC, None).is_ok();
        let Some(key) = key else { return CredDeleteW(&name, CRED_TYPE_GENERIC, None).is_ok() || before };
        let mut bytes = key.as_bytes().to_vec();
        let who = w!("Lullaby SC");
        let c = CREDENTIALW { Type: CRED_TYPE_GENERIC, TargetName: PWSTR(name.as_ptr() as *mut _), CredentialBlobSize: bytes.len() as u32, CredentialBlob: bytes.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE, UserName: PWSTR(who.0 as *mut _), ..Default::default() };
        CredWriteW(&c, 0).is_ok()
    }
}

// ---------- панель задач ----------

const CREATED: PCWSTR = w!("TaskbarButtonCreated");
const FIRST: u32 = 0x5C10;
static WHEN: Mutex<Option<Instant>> = Mutex::new(None);

/// Кнопки под превью на панели задач и само превью, пока окно свёрнуто.
pub struct Taskbar { h: HWND, list: Option<ITaskbarList3>, icons: [HICON; 4], playing: bool, iconic: bool }

impl Taskbar {
    pub fn new(ui: &App) -> Option<Self> {
        let h = hwnd(ui)?;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let list: Option<ITaskbarList3> = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok().filter(|l: &ITaskbarList3| l.HrInit().is_ok());
            let _ = SetWindowSubclass(h, Some(heard), 1, 0);
            let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(h).max(96)).max(16) as u32;
            let ink = if light_shell() { 0x20 } else { 0xff };
            let t = Self { h, list, icons: [Glyph::Prev, Glyph::Play, Glyph::Pause, Glyph::Next].map(|g| glyph(g, size, ink)), playing: false, iconic: false };
            t.add();
            Some(t)
        }
    }
    fn buttons(&self) -> [THUMBBUTTON; 3] {
        let [prev, play, pause, next] = self.icons;
        [(prev, t("Previous track")), if self.playing { (pause, t("Pause")) } else { (play, t("Play")) }, (next, t("Next track"))].into_iter().enumerate().map(|(i, (icon, tip))| {
            let mut b = THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: FIRST + i as u32, hIcon: icon, dwFlags: THBF_ENABLED, ..Default::default() };
            for (to, c) in b.szTip.iter_mut().take(200).zip(tip.encode_utf16()) { *to = c; }
            b
        }).collect::<Vec<_>>().try_into().unwrap()
    }
    /// Проводник мог перезапуститься: тогда кнопки ставим заново.
    pub fn add(&self) { if let Some(l) = &self.list { unsafe { let _ = l.ThumbBarAddButtons(self.h, &self.buttons()); } } }
    pub fn playing(&mut self, on: bool) { self.playing = on; self.refresh(); }
    pub fn refresh(&self) { if let Some(l) = &self.list { unsafe { let _ = l.ThumbBarUpdateButtons(self.h, &self.buttons()); } } self.stale(); }

    /// Свёрнутому окну Windows показывает застывшую картинку, поэтому на это время рисуем её сами.
    pub fn minimized(&mut self, on: bool) {
        if on == self.iconic { return }
        self.iconic = on;
        let v = BOOL::from(on);
        for a in [DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP] { unsafe { let _ = DwmSetWindowAttribute(self.h, a, (&v as *const BOOL).cast(), 4); } }
        self.stale();
    }
    /// Просит Windows взять превью заново, когда его захотят увидеть.
    pub fn stale(&self) { if self.iconic { unsafe { let _ = DwmInvalidateIconicBitmaps(self.h); } } }
    /// Смотрят ли на превью прямо сейчас.
    pub fn looked(&self) -> bool { WHEN.lock().unwrap().is_some_and(|w| w.elapsed() < Duration::from_millis(1500)) }

    /// `full`: Windows показывает окно целиком, иначе маленькое превью не больше `w` на `h`.
    pub fn picture(&self, shot: &SharedPixelBuffer<Rgba8Pixel>, w: u32, h: u32, full: bool) {
        if !self.iconic || w == 0 || h == 0 || shot.width() == 0 || shot.height() == 0 { return }
        let k = if full { 1.0 } else { (w as f32 / shot.width() as f32).min(h as f32 / shot.height() as f32).min(1.0) };
        let (w, h) = (((shot.width() as f32 * k) as u32).max(1), ((shot.height() as f32 * k) as u32).max(1));
        unsafe {
            let Some((bmp, px)) = canvas(w, h) else { return };
            shrink(shot, w, h, px);
            let r = if full { DwmSetIconicLivePreviewBitmap(self.h, bmp, None, 0) } else { DwmSetIconicThumbnail(self.h, bmp, 0) };
            #[cfg(feature = "lab")]
            if r.is_ok() { PICTURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
            if let Err(e) = r { crate::log(format!("preview: {e}")); }
            let _ = DeleteObject(bmp.into());
        }
    }
}
impl Drop for Taskbar { fn drop(&mut self) { unsafe { let _ = RemoveWindowSubclass(self.h, Some(heard), 1); for i in self.icons { let _ = DestroyIcon(i); } } } }

/// Сообщения панели задач. Здесь ничего не рисуем: окно может быть занято, поэтому всё уходит в очередь.
unsafe extern "system" fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    static MADE: OnceLock<u32> = OnceLock::new();
    let (lo, hi) = ((lp.0 & 0xffff) as u32, (lp.0 >> 16 & 0xffff) as u32);
    match m {
        WM_COMMAND if (wp.0 >> 16) as u32 == THBN_CLICKED => {
            let run = match (wp.0 as u32 & 0xffff).wrapping_sub(FIRST) { 0 => "prev", 1 => "toggle", 2 => "next", _ => return unsafe { DefSubclassProc(h, m, wp, lp) } };
            on_ui(move |s| s.run(&[run.to_string()]));
            return LRESULT(0);
        }
        WM_DWMSENDICONICTHUMBNAIL => { *WHEN.lock().unwrap() = Some(Instant::now()); on_ui(move |s| s.preview(hi, lo, false)); return LRESULT(0) }
        WM_DWMSENDICONICLIVEPREVIEWBITMAP => { *WHEN.lock().unwrap() = Some(Instant::now()); on_ui(|s| s.preview(1, 1, true)); return LRESULT(0) }
        _ if m == *MADE.get_or_init(|| unsafe { RegisterWindowMessageW(CREATED) }) => on_ui(|s| if let Some(t) = &s.taskbar { t.add(); }),
        _ => {}
    }
    unsafe { DefSubclassProc(h, m, wp, lp) }
}

/// Делает вид, что нажали кнопку под превью (0, 1, 2) или навели курсор на панель задач (3, 4).
#[cfg(feature = "lab")]
pub fn poke(ui: &App, n: u32) {
    let Some(h) = hwnd(ui) else { return };
    let size = LPARAM((200 << 16 | 130) as isize);
    unsafe { let _ = match n { 3 => PostMessageW(Some(h), WM_DWMSENDICONICTHUMBNAIL, WPARAM(0), size), 4 => PostMessageW(Some(h), WM_DWMSENDICONICLIVEPREVIEWBITMAP, WPARAM(0), LPARAM(0)), n => PostMessageW(Some(h), WM_COMMAND, WPARAM(((THBN_CLICKED as usize) << 16) | (FIRST + n) as usize), LPARAM(0)) }; }
}
#[cfg(feature = "lab")]
pub static PICTURES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Пустая картинка Windows и её пиксели (BGRA).
unsafe fn canvas<'a>(w: u32, h: u32) -> Option<(HBITMAP, &'a mut [u32])> { unsafe {
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let b = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    (!bits.is_null()).then(|| (b, std::slice::from_raw_parts_mut(bits.cast(), (w * h) as usize)))
} }

/// Уменьшает снимок, усредняя пиксели: так мелкий текст не рассыпается.
fn shrink(shot: &SharedPixelBuffer<Rgba8Pixel>, w: u32, h: u32, out: &mut [u32]) {
    let (sw, sh, px) = (shot.width(), shot.height(), shot.as_slice());
    for y in 0..h {
        let (y0, y1) = (y * sh / h, ((y + 1) * sh / h).max(y * sh / h + 1));
        for x in 0..w {
            let (x0, x1) = (x * sw / w, ((x + 1) * sw / w).max(x * sw / w + 1));
            // Больше шестнадцати точек на пиксель глазу уже не нужно.
            let (sx, sy) = (((x1 - x0) / 4).max(1), ((y1 - y0) / 4).max(1));
            let (mut c, mut n) = ([0u32; 3], 0);
            for yy in (y0..y1).step_by(sy as usize) { for xx in (x0..x1).step_by(sx as usize) { let p = px[(yy * sw + xx) as usize]; c[0] += p.r as u32; c[1] += p.g as u32; c[2] += p.b as u32; n += 1; } }
            out[(y * w + x) as usize] = 0xff00_0000 | (c[0] / n) << 16 | (c[1] / n) << 8 | c[2] / n;
        }
    }
}

#[derive(Clone, Copy)]
enum Glyph { Prev, Play, Pause, Next }

/// Значок кнопки рисуем сами: лишние файлы не нужны, а края гладкие на любом экране.
unsafe fn glyph(g: Glyph, size: u32, ink: u32) -> HICON { unsafe {
    let inside = |x: f32, y: f32| {
        let tri = |x: f32| (7.0..=20.0).contains(&x) && (y - 12.0).abs() <= 8.0 * (20.0 - x) / 13.0;
        let bar = |x: f32, a: f32, b: f32| x >= a && x <= b && (4.0..=20.0).contains(&y);
        match g { Glyph::Play => tri(x), Glyph::Pause => bar(x, 6.0, 10.0) || bar(x, 14.0, 18.0), Glyph::Next => tri(x + 2.0) || bar(x, 18.0, 20.0), Glyph::Prev => tri(26.0 - x) || bar(x, 4.0, 6.0) }
    };
    let Some((color, px)) = canvas(size, size) else { return HICON::default() };
    for (i, p) in px.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % size) as f32, (i as u32 / size) as f32);
        let n = (0..16).filter(|k| inside((x + (*k % 4) as f32 / 4.0 + 0.125) * 24.0 / size as f32, (y + (*k / 4) as f32 / 4.0 + 0.125) * 24.0 / size as f32)).count() as u32;
        let (a, c) = (n * 255 / 16, ink * n / 16);
        *p = a << 24 | c << 16 | c << 8 | c;
    }
    let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
    let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color }).unwrap_or_default();
    let _ = (DeleteObject(mask.into()), DeleteObject(color.into()));
    icon
} }

/// На светлой панели задач белые значки не видны.
fn light_shell() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut n)).is_ok() && v == 1 }
}

/// Идёт ли сейчас новогодняя пора.
pub fn holidays() -> bool { let d = unsafe { GetLocalTime() }; matches!((d.wMonth, d.wDay), (12, 15..) | (1, ..=14)) }

pub fn open(url: &str) {
    if !url.starts_with("https://") || crate::lab::on() { return }
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL); }
}

pub struct Controls(SystemMediaTransportControls);

impl Controls {
    pub fn new(ui: &App) -> Result<Self> {
        let h = hwnd(ui).ok_or(windows::core::Error::empty())?;
        let door: ISystemMediaTransportControlsInterop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let c: SystemMediaTransportControls = unsafe { door.GetForWindow(h)? };
        c.SetIsEnabled(true)?;
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.SetIsNextEnabled(true)?;
        c.SetIsPreviousEnabled(true)?;
        c.ButtonPressed(&TypedEventHandler::new(|_, a: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            if let Some(a) = a.as_ref() {
                let run = match a.Button()? { SystemMediaTransportControlsButton::Play => "play", SystemMediaTransportControlsButton::Pause => "pause", SystemMediaTransportControlsButton::Next => "next", SystemMediaTransportControlsButton::Previous => "prev", _ => return Ok(()) };
                on_ui(move |s| s.run(&[run.to_string()]));
            }
            Ok(())
        }))?;
        Ok(Self(c))
    }
    pub fn track(&self, title: &str, artist: &str, art: &str) {
        let _ = (|| -> Result<()> {
            let d = self.0.DisplayUpdater()?;
            d.SetType(MediaPlaybackType::Music)?;
            let m = d.MusicProperties()?;
            m.SetTitle(&HSTRING::from(title))?;
            m.SetArtist(&HSTRING::from(artist))?;
            if art.starts_with("https://") { d.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(art))?)?)?; }
            d.Update()
        })();
    }
    pub fn playing(&self, on: bool) { let _ = self.0.SetPlaybackStatus(if on { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_keeps_colors_and_fits() {
        let mut shot = SharedPixelBuffer::<Rgba8Pixel>::new(400, 200);
        for (i, p) in shot.make_mut_slice().iter_mut().enumerate() { *p = if i % 400 < 200 { Rgba8Pixel { r: 200, g: 100, b: 50, a: 255 } } else { Rgba8Pixel { r: 0, g: 0, b: 255, a: 0 } }; }
        for (w, h) in [(100u32, 50u32), (1, 1), (399, 199), (400, 200), (7, 3)] {
            let mut out = vec![0; (w * h) as usize];
            shrink(&shot, w, h, &mut out);
            assert!(out.iter().all(|p| p >> 24 == 255), "превью не должно просвечивать");
            if w > 7 { assert_eq!((out[0], out[w as usize - 1]), (0xffc86432, 0xff0000ff)); }
        }
    }
    #[test]
    fn glyphs_are_drawn() { for g in [Glyph::Prev, Glyph::Play, Glyph::Pause, Glyph::Next] { for size in [16, 20, 24, 32, 48] { unsafe { let i = glyph(g, size, 255); assert!(!i.is_invalid()); let _ = DestroyIcon(i); } } } }
}
