//! Языки. В коде фразы написаны по-английски, перевод лежит в `lang/<язык>/LC_MESSAGES/lullaby-sc.po`: один файл и для окна, и для сообщений.
//! Новый язык добавляется одним файлом .po и строкой в `ALL`.
use std::{collections::HashMap, sync::{OnceLock, atomic::{AtomicUsize, Ordering::Relaxed}}};

/// Код языка, как он сам себя называет, и каталог.
pub const ALL: &[(&str, &str, &str)] = &[("en", "English", ""), ("ru", "Русский", include_str!("../lang/ru/LC_MESSAGES/lullaby-sc.po"))];
static NOW: AtomicUsize = AtomicUsize::new(0);

fn books() -> &'static Vec<HashMap<String, &'static str>> {
    static B: OnceLock<Vec<HashMap<String, &'static str>>> = OnceLock::new();
    B.get_or_init(|| ALL.iter().map(|l| read(l.2).into_iter().map(|(k, v)| (k, &*v.leak())).collect()).collect())
}

/// Разбирает .po: пары msgid и msgstr, строки могут продолжаться ниже.
pub fn read(po: &str) -> Vec<(String, String)> {
    let (mut out, mut id, mut text, mut side) = (vec![], String::new(), String::new(), 0);
    let bare = |l: &str| l.trim().strip_prefix('"').and_then(|l| l.strip_suffix('"')).unwrap_or_default().replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\");
    for l in po.lines().chain(["msgid \"\""]) {
        if let Some(r) = l.strip_prefix("msgid ") {
            if side == 2 && !id.is_empty() && !text.is_empty() { out.push((std::mem::take(&mut id), std::mem::take(&mut text))); }
            (id, text, side) = (bare(r), String::new(), 1);
        } else if let Some(r) = l.strip_prefix("msgstr ") { (text, side) = (bare(r), 2); } else if l.trim_start().starts_with('"') { if side == 1 { id += &bare(l) } else { text += &bare(l) } }
    }
    out
}

/// Фраза на выбранном языке. Если перевода нет, остаётся английская.
pub fn t(en: &'static str) -> &'static str { books()[NOW.load(Relaxed)].get(en).copied().unwrap_or(en) }

/// То же, но с подстановкой: `{}` заменяются по очереди.
pub fn tf(en: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let (mut out, mut rest) = (String::new(), t(en));
    for a in args { if let Some((l, r)) = rest.split_once("{}") { out += l; out += &a.to_string(); rest = r; } }
    out + rest
}

pub fn code() -> &'static str { ALL[NOW.load(Relaxed)].0 }

/// Пустая строка: как в Windows. Русский получают и те, у кого Windows на украинском, белорусском или казахском.
pub fn choose(want: &str) {
    let system = || {
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff;
        if [0x19, 0x22, 0x23, 0x3f].contains(&id) { "ru" } else { "en" }
    };
    let want = if want.is_empty() { system() } else { want };
    NOW.store(ALL.iter().position(|l| l.0 == want).unwrap_or(0), Relaxed);
    let _ = slint::select_bundled_translation(if want == "en" { "" } else { want });
}
