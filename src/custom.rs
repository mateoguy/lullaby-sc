//! «Сборка»: всё, что пользователь (или ИИ-помощник по его просьбе) может поменять под себя.
//! Это только данные. Код плеера, вход в аккаунт и файлы отсюда недоступны, а каждое значение проверяется до применения.
use crate::{Part, backdrop::Kind, formula::Formula, layout::{self, Spot}, prefs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE: &str = "custom.json";
const PAST: &str = "custom.history.json";
pub const SLOTS: [Part; 6] = layout::OWN;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
/// layout: обычное окно, narrow: узкое.
#[serde(default, deny_unknown_fields)]
pub struct Custom { pub theme: Theme, pub layout: Vec<Spot>, pub narrow: Vec<Spot>, pub buttons: Vec<Button>, pub keys: BTreeMap<String, String>, pub scene: Option<Scene>, pub hide: Vec<String>, pub first: Vec<String> }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Theme { pub tint: String, pub accent: String, pub follow_cover: bool, pub corners: f32, pub cards: f32, pub speed: f32 }
impl Default for Theme { fn default() -> Self { Self { tint: String::new(), accent: String::new(), follow_cover: true, corners: 10.0, cards: 1.0, speed: 1.0 } } }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Button { pub name: String, pub icon: String, pub run: Vec<String> }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Scene { pub name: String, pub light: String, pub hue: String }

// ---------- действия ----------

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Toggle, Play, Pause, Next, Prev, Collect, Add, Refresh, Arrange, Panel, Volume(f32), VolumeBy(f32), Shade(f32), Snowfall(f32), SnowDensity(f32), Frame(Option<crate::frame::Frame>), Sleep(i32),
    Shuffle(Option<bool>), Radio(Option<bool>), Light(Option<bool>), Pulse(Option<bool>), Snow(Option<bool>), Top(Option<bool>), Sheet(Option<bool>), Full(Option<bool>), Repeat(i32),
    Scene(String), Open(i32), Search(String), Start(String), Say(String), Wait(f32),
}

pub fn actions() -> String {
    format!("toggle; play; pause; next; prev; collect (heart: puts the track into the Favorites list inside the player, SoundCloud likes stay untouched); add (puts the track into the playlist used last); refresh; arrange (move the blocks); panel (settings); volume 0..100; volume +N or -N; shade 0..100 (dims the background); \
sleep 0..600 (minutes, 0 turns it off); shuffle on|off; radio on|off (similar tracks when the list ends); light on|off (light mode); pulse on|off (background follows the music); frame auto|whole or frame X Y ZOOM (which part of the background picture or video is visible: X and Y 0..100 are the point in the middle of the window, ZOOM 0 shows the whole picture, 100 fills the window, up to 500 is closer); snow on|off (winter look); snowfall 0..100 (how many snowflakes, 50 is usual); snowdensity 0..100 (how solid the snow looks, 50 is usual); top on|off (window above the others); sheet on|off (big player); full on|off (full screen); repeat off|list|one; \
scene {}; open home|mine; search words; start a soundcloud.com link; say text; wait 0..60 (seconds). on|off may be left out, then it toggles.",
        [Kind::Off].iter().chain(Kind::scenes()).chain(&[Kind::Mine]).map(|k| format!("{} ({})", k.word(), crate::lang::t(k.title()))).collect::<Vec<_>>().join(" | "))
}

pub fn act(s: &str) -> Result<Act, String> {
    let s = s.trim();
    if s.chars().count() > 300 { return Err("The action is too long".into()) }
    let (word, rest) = s.split_once(char::is_whitespace).map_or((s, ""), |(a, b)| (a, b.trim()));
    let num = |from: f32, to: f32| rest.parse::<f32>().ok().filter(|v| v.is_finite() && (from..=to).contains(v)).ok_or(format!("{word}: a number from {from} to {to} is needed"));
    let flag = || match rest { "" => Ok(None), "on" => Ok(Some(true)), "off" => Ok(Some(false)), _ => Err(format!("{word}: on, off or nothing")) };
    let bare = |a: Act| if rest.is_empty() { Ok(a) } else { Err(format!("{word}: unexpected {rest}")) };
    match word {
        "toggle" => bare(Act::Toggle), "play" => bare(Act::Play), "pause" => bare(Act::Pause), "next" => bare(Act::Next), "prev" => bare(Act::Prev), "collect" => bare(Act::Collect), "add" => bare(Act::Add),
        "refresh" => bare(Act::Refresh), "arrange" => bare(Act::Arrange), "panel" => bare(Act::Panel),
        "volume" if rest.starts_with(['+', '-']) => Ok(Act::VolumeBy(num(-100.0, 100.0)? / 100.0)),
        "volume" => Ok(Act::Volume(num(0.0, 100.0)? / 100.0)), "shade" => Ok(Act::Shade(num(0.0, 100.0)? / 100.0)),
        "frame" => Ok(Act::Frame(match rest {
            "auto" => None, "whole" => Some(crate::frame::Frame { x: 0.5, y: 0.5, zoom: 0.0 }),
            _ => match rest.split_whitespace().map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite())).collect::<Vec<_>>()[..] {
                [Some(x), Some(y), Some(z)] if (0.0..=100.0).contains(&x) && (0.0..=100.0).contains(&y) && (0.0..=500.0).contains(&z) => Some(crate::frame::Frame { x: x / 100.0, y: y / 100.0, zoom: z / 100.0 }),
                _ => return Err("frame: auto, whole or three numbers, for example frame 50 40 130".into()),
            },
        })),
        "snowfall" => Ok(Act::Snowfall(num(0.0, 100.0)? / 100.0)), "snowdensity" => Ok(Act::SnowDensity(num(0.0, 100.0)? / 100.0)),
        "sleep" => Ok(Act::Sleep(num(0.0, 600.0)? as i32)), "wait" => Ok(Act::Wait(num(0.0, 60.0)?)),
        "shuffle" => Ok(Act::Shuffle(flag()?)), "radio" => Ok(Act::Radio(flag()?)), "light" => Ok(Act::Light(flag()?)), "pulse" => Ok(Act::Pulse(flag()?)), "snow" => Ok(Act::Snow(flag()?)), "top" => Ok(Act::Top(flag()?)), "sheet" => Ok(Act::Sheet(flag()?)), "full" => Ok(Act::Full(flag()?)),
        "repeat" => Ok(Act::Repeat(match rest { "off" => 0, "list" => 1, "one" => 2, _ => return Err("repeat: off, list or one".into()) })),
        "scene" => Kind::from_word(rest).map(|_| Act::Scene(rest.into())).ok_or_else(|| format!("scene: one of {}", [Kind::Off, Kind::Mine].iter().chain(Kind::scenes()).map(Kind::word).collect::<Vec<_>>().join(", "))),
        "open" => Ok(Act::Open(match rest { "home" => 0, "mine" => 1, _ => return Err("open: home or mine".into()) })),
        "search" | "say" if rest.is_empty() => Err(format!("{word}: text is needed")),
        "search" => Ok(Act::Search(rest.into())), "say" => Ok(Act::Say(rest.into())),
        "start" => crate::media::clean_link(rest).map(Act::Start).ok_or("start: a soundcloud.com link to a track, playlist or artist is needed".into()),
        _ => Err(format!("There is no action {word}")),
    }
}

// ---------- значки ----------

pub const ICONS: &[(&str, &str)] = &[
    ("star", "M12 3l2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.3 6.4 20.2l1.1-6.2L3 9.6l6.2-.9z"), ("moon", "M20 14.5A8.5 8.5 0 1 1 9.5 4a6.8 6.8 0 0 0 10.5 10.5z"),
    ("sun", "M16 12a4 4 0 1 1-8 0a4 4 0 1 1 8 0z M12 2v3 M12 19v3 M2 12h3 M19 12h3 M5 5l2 2 M17 17l2 2 M5 19l2-2 M17 7l2-2"), ("bolt", "M13 2L4 14h7l-1 8 9-12h-7z"),
    ("fire", "M12 3c1 4 6 6 6 11a6 6 0 0 1-12 0c0-2 1-3.500 2-4.500c.500 1.500 1.500 2 2 2c0-3 0-6 2-8.500z"), ("drop", "M12 3c4 5 6 8 6 11a6 6 0 0 1-12 0c0-3 2-6 6-11z"),
    ("note", "M9 18V5l11-2v13 M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M20 16a3 3 0 1 1-6 0a3 3 0 1 1 6 0z"), ("headphones", "M4 15v-3a8 8 0 0 1 16 0v3 M4 14h3v6H5a1 1 0 0 1-1-1z M20 14h-3v6h2a1 1 0 0 0 1-1z"),
    ("leaf", "M5 19C4 10 10 4 20 4c0 10-6 16-15 15z M5 19l8-8"), ("eye", "M2 12c3-5 6.500-7 10-7s7 2 10 7c-3 5-6.500 7-10 7s-7-2-10-7z M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z"),
    ("game", "M7 7h10a5 5 0 0 1 5 5v1a4 4 0 0 1-7 2.500H9A4 4 0 0 1 2 13v-1a5 5 0 0 1 5-5z M7 10v4 M5 12h4 M16 11h.01 M18 13h.01"), ("bed", "M3 18V7 M3 14h18v4 M21 14v-1a3 3 0 0 0-3-3h-7v4"),
    ("rocket", "M12 2c4 3 5 7 5 11l-2 3H9l-2-3c0-4 1-8 5-11z M9 16l-2 5 5-3 5 3-2-5 M12 9h.01"), ("clock", "M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0z M12 7v5l3 2"),
    ("home", "M4 11l8-7 8 7v9H4z M10 20v-6h4v6"), ("list", "M8 6h13 M8 12h13 M8 18h13 M3 6h.01 M3 12h.01 M3 18h.01"), ("gift", "M4 12h16v9H4z M3 8h18v4H3z M12 8v13 M12 8c-2-5-7-4-5 0 M12 8c2-5 7-4 5 0"), ("wave", "M3 12c2-6 4-6 6 0s4 6 6 0 4-6 6 0"),
];

pub fn icon(s: &str) -> Option<&str> {
    if let Some(i) = ICONS.iter().find(|i| i.0 == s) { return Some(i.1) }
    // Своя картинка: только команды контура на поле 24 на 24.
    let good = s.len() <= 600 && s.starts_with(['M', 'm']) && s.bytes().filter(u8::is_ascii_digit).count() >= 4 && s.bytes().all(|b| b.is_ascii_digit() || b" .,-MmLlHhVvCcSsQqTtAaZz".contains(&b));
    good.then_some(s).filter(|s| outline(s))
}

/// Проверяет, что у каждой команды контура правильное количество чисел.
fn outline(s: &str) -> bool {
    let (mut need, mut have, mut num, mut dot) = (0usize, 0usize, false, false);
    let done = |need: usize, have: usize| if need == 0 { have == 0 } else { have > 0 && have % need == 0 };
    let mut first = true;
    for b in s.bytes() {
        match b {
            b'0'..=b'9' => { if !num { num = true; dot = false; have += 1; } }
            b'.' => { if !num || dot { have += 1; } num = true; dot = true; }
            b' ' | b',' => num = false,
            b'-' => num = false,
            c => {
                if !first && !done(need, have) { return false }
                first = false; num = false; have = 0;
                need = match c.to_ascii_uppercase() { b'M' | b'L' | b'T' => 2, b'H' | b'V' => 1, b'C' => 6, b'S' | b'Q' => 4, b'A' => 7, _ => 0 };
            }
        }
    }
    done(need, have) && !s.contains("--") && !s.ends_with(['-', '.']) && !s.contains("-.-") && !s.contains(". ") && !s.contains("- ")
}

// ---------- клавиши ----------

const TAKEN: &[&str] = &["escape", "tab", "enter", "space", "up", "down", "left", "right", "ctrl+up", "ctrl+down", "ctrl+left", "ctrl+right", "e"];

/// Имя клавиши не зависит от раскладки: русская «й» и латинская «q» одна и та же кнопка.
pub fn key_name(text: &str, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    let c = text.chars().next().filter(|_| text.chars().count() == 1)?;
    let base = if ('\u{F704}'..='\u{F70F}').contains(&c) { format!("f{}", c as u32 - 0xF703) } else {
        let c = c.to_lowercase().next()?;
        const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю";
        const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.";
        let c = RU.chars().position(|r| r == c).and_then(|i| EN.chars().nth(i)).unwrap_or(c);
        if !(c.is_ascii_alphanumeric() || "[];',.".contains(c)) { return None }
        c.to_string()
    };
    Some(format!("{}{}{}{base}", if ctrl { "ctrl+" } else { "" }, if alt { "alt+" } else { "" }, if shift { "shift+" } else { "" }))
}

fn key(s: &str) -> Result<String, String> {
    let s = s.to_lowercase().replace(' ', "");
    let mut parts: Vec<&str> = s.split('+').collect();
    let base = parts.pop().unwrap_or_default();
    let plain = base.chars().count() == 1 && key_name(base, false, false, false).is_some();
    let f = base.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (1..=12).contains(&n));
    if !(plain || f) || parts.iter().any(|p| !["ctrl", "alt", "shift"].contains(p)) { return Err(format!("Key {s}: write it like k, ctrl+k, alt+shift+k or f7")) }
    let has = |m| parts.contains(&m);
    let name = if plain { key_name(base, has("ctrl"), has("alt"), has("shift")).unwrap_or_default() } else { format!("{}{}{}{base}", if has("ctrl") { "ctrl+" } else { "" }, if has("alt") { "alt+" } else { "" }, if has("shift") { "shift+" } else { "" }) };
    if TAKEN.contains(&name.as_str()) { return Err(format!("The player itself needs the key {name}")) }
    Ok(name)
}

// ---------- проверка ----------

pub fn color(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Возвращает исправленную сборку или понятный список того, что не так.
pub fn check(mut c: Custom) -> Result<Custom, String> {
    let mut bad: Vec<String> = vec![];
    let t = &mut c.theme;
    for (n, v) in [("tint", &t.tint), ("accent", &t.accent)] { if !v.is_empty() && color(v).is_none() { bad.push(format!("theme.{n}: a color like #3a2b5c or an empty string")); } }
    for (n, v, a, b) in [("corners", &mut t.corners, 0.0, 28.0), ("cards", &mut t.cards, 0.7, 1.6), ("speed", &mut t.speed, 0.3, 3.0)] { if !v.is_finite() || *v < a || *v > b { bad.push(format!("theme.{n}: a number from {a} to {b}")); } }
    if c.buttons.len() > SLOTS.len() { bad.push(format!("buttons: {} at most", SLOTS.len())); }
    for (i, b) in c.buttons.iter().enumerate() {
        let n = b.name.trim().chars().count();
        if n == 0 || n > 40 || b.name.chars().any(char::is_control) { bad.push(format!("buttons[{i}].name: 1 to 40 characters")); }
        if icon(&b.icon).is_none() { bad.push(format!("buttons[{i}].icon: one of {} or an SVG outline on a 24x24 field", ICONS.iter().map(|i| i.0).collect::<Vec<_>>().join(", "))); }
        if b.run.is_empty() || b.run.len() > 20 { bad.push(format!("buttons[{i}].run: 1 to 20 actions")); }
        for a in &b.run { if let Err(e) = act(a) { bad.push(format!("buttons[{i}].run: {e}")); } }
    }
    if c.keys.len() > 60 { bad.push("keys: 60 at most".into()); }
    let mut keys = BTreeMap::new();
    for (k, a) in &c.keys {
        match key(k) { Ok(k) => { keys.insert(k, a.trim().to_string()); } Err(e) => bad.push(format!("keys: {e}")) }
        if let Err(e) = act(a) { bad.push(format!("keys.{k}: {e}")); }
    }
    c.keys = keys;
    if let Some(s) = &c.scene {
        if s.name.chars().count() > 40 { bad.push("scene.name: 40 characters at most".into()); }
        if let Err(e) = Formula::parse(&s.light) { bad.push(format!("scene.light: {e}")); }
        if !s.hue.is_empty() { if let Err(e) = Formula::parse(&s.hue) { bad.push(format!("scene.hue: {e}")); } }
    }
    for (n, l) in [("hide", &c.hide), ("first", &c.first)] { if l.len() > 60 || l.iter().any(|s| s.chars().count() > 120) { bad.push(format!("{n}: a list of shelf names, 60 at most")); } }
    if !bad.is_empty() { bad.truncate(12); return Err(bad.join("\n")) }
    let n = c.buttons.len();
    for (l, narrow) in [(&mut c.layout, false), (&mut c.narrow, true)] {
        for s in l.iter_mut() { s.dx = s.dx.clamp(-200, 200); s.dy = s.dy.clamp(-200, 200); }
        l.retain(|s| SLOTS.iter().position(|p| *p == s.part).is_none_or(|i| i < n));
        *l = layout::clean(std::mem::take(l), narrow);
    }
    Ok(c)
}

/// Прошлые версии звали помощника по имени.
fn adapt(mut v: serde_json::Value) -> serde_json::Value {
    let fix = |v: &mut serde_json::Value| for s in v["layout"].as_array_mut().into_iter().flatten() { if s["part"] == "Claude" { s["part"] = "Helper".into(); } };
    match &mut v { serde_json::Value::Array(l) => l.iter_mut().filter(|v| v.is_object()).for_each(fix), v if v.is_object() && v.get("layout").is_some() => fix(v), _ => {} }
    v
}

fn past() -> Vec<Custom> { prefs::read::<serde_json::Value>(PAST).and_then(|v| serde_json::from_value(adapt(v)).ok()).unwrap_or_default() }

pub fn read() -> Result<Option<Custom>, String> {
    let Ok(s) = std::fs::read_to_string(prefs::beside(FILE)) else { return Ok(None) };
    if s.len() > 1 << 20 { return Err("the file is too big".into()) }
    let s = s.trim_start_matches('\u{feff}').trim_start();
    // Пустой список serde молча посчитал бы пустой сборкой.
    if !s.starts_with('{') { return Err("an object in curly braces is expected".into()) }
    let v = serde_json::from_str(s).map_err(|e| format!("line {}: {e}", e.line()))?;
    check(serde_json::from_value(adapt(v)).map_err(|e| e.to_string())?).map(Some)
}

/// Записывает новую сборку, а прежнюю кладёт в историю.
pub fn write(new: &Custom) -> Result<(), String> {
    let old = read().ok().flatten();
    if old.as_ref() == Some(new) { return Ok(()) }
    let mut past = past();
    past.push(old.unwrap_or_else(|| check(Custom::default()).unwrap_or_default()));
    if past.len() > 60 { past.drain(..past.len() - 60); }
    if prefs::write(PAST, &past) && prefs::write(FILE, new) { Ok(()) } else { Err("the file cannot be saved".into()) }
}

pub fn undo() -> Result<bool, String> {
    let mut past = past();
    let Some(last) = past.pop() else { return Ok(false) };
    if prefs::write(FILE, &check(last).unwrap_or_default()) && prefs::write(PAST, &past) { Ok(true) } else { Err("the file cannot be saved".into()) }
}

/// Накладывает частичную правку: null удаляет поле, всё неупомянутое остаётся.
pub fn patch(c: &Custom, p: &serde_json::Value) -> Result<Custom, String> {
    if !p.is_object() { return Err("An object with theme, layout, narrow, buttons, keys, scene, hide, first is needed".into()) }
    fn merge(a: &mut serde_json::Value, p: &serde_json::Value, deep: usize) {
        let (Some(p), true) = (p.as_object(), deep < 8) else { *a = p.clone(); return };
        if !a.is_object() { *a = serde_json::json!({}); }
        let a = a.as_object_mut().unwrap();
        for (k, v) in p { if v.is_null() { a.remove(k); } else { merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v, deep + 1); } }
    }
    let mut v = serde_json::to_value(c).map_err(|e| e.to_string())?;
    merge(&mut v, p, 0);
    check(serde_json::from_value(v).map_err(|e| format!("Not allowed: {e}"))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_builtin_icon_is_a_valid_outline() { for (n, p) in ICONS { assert!(outline(p), "{n}"); assert_eq!(icon(n), Some(*p)); } }

    #[test]
    fn bad_values_are_named() {
        let c = Custom::default();
        for (p, word) in [
            (json!({"theme": {"tint": "red"}}), "tint"), (json!({"theme": {"corners": 900}}), "corners"), (json!({"theme": {"speed": null, "cards": 0}}), "cards"), (json!({"core": 1}), "core"), (json!([1]), "object"),
            (json!({"buttons": [{"name": "", "icon": "star", "run": ["next"]}]}), "name"), (json!({"buttons": [{"name": "a", "icon": "<svg>", "run": ["next"]}]}), "icon"), (json!({"buttons": [{"name": "a", "icon": "star", "run": ["rm -rf"]}]}), "rm"),
            (json!({"buttons": [{"name": "a", "icon": "star", "run": ["start file:///c:/x.exe"]}]}), "start"), (json!({"keys": {"escape": "next"}}), "escape"), (json!({"keys": {"space": "next"}}), "space"), (json!({"keys": {"k": "format c:"}}), "format"),
            (json!({"scene": {"light": "x+"}}), "light"), (json!({"layout": [{"part": "Core", "h": "Start", "dx": 0, "v": "Start", "dy": 0}]}), "Core"),
        ] { let e = patch(&c, &p).unwrap_err(); assert!(e.contains(word), "{p} -> {e}"); }
    }

    #[test]
    fn good_change_keeps_the_rest() {
        let a = patch(&Custom::default(), &json!({"theme": {"accent": "#ff8800"}, "keys": {"Ctrl + К": "volume -5"}, "buttons": [{"name": "Ночь", "icon": "moon", "run": ["volume 15", "sleep 30", "scene embers"]}]})).unwrap();
        assert_eq!((a.theme.corners, a.keys.get("ctrl+r").map(String::as_str), a.layout.is_empty()), (10.0, Some("volume -5"), false));
        let b = patch(&a, &json!({"theme": {"corners": 0}})).unwrap();
        assert_eq!((b.theme.accent.as_str(), b.theme.corners, b.buttons.len()), ("#ff8800", 0.0, 1));
        assert!(patch(&b, &json!({"buttons": null})).unwrap().buttons.is_empty());
    }

    #[test]
    fn old_name_of_the_helper_is_understood() {
        let v = adapt(json!({"layout": [{"part": "Claude", "h": "Start", "dx": 0, "v": "Start", "dy": 0}], "buttons": [{"name": "Claude", "icon": "star", "run": ["next"]}]}));
        let c: Custom = serde_json::from_value(v).unwrap();
        assert_eq!((c.layout[0].part, c.buttons[0].name.as_str()), (Part::Helper, "Claude"));
        assert_eq!(adapt(json!([5, {"layout": 7}, null])), json!([5, {"layout": 7}, null]));
        assert_eq!(adapt(json!({"theme": {}})), json!({"theme": {}}));
    }

    /// Тридцать тысяч случайных правок: проверка либо отказывает словами, либо отдаёт сборку, с которой плеер точно запустится.
    #[test]
    fn random_patches_never_break_the_player() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        let parts = ["Play", "Look", "User1", "User6", "Wave", "Search", "Nope", "play"];
        let texts = ["", "next", "volume 9999", "volume -5", "#fff", "#12ab9f", "star", "M4 4l5 5", "M 1", "sin(x*9+t)", "x*y", "((", "\u{0}", "🙂", "start https://soundcloud.com/a/b", "ctrl+k", "Главная"];
        let (mut ok, mut c) = (0, Custom::default());
        for i in 0..30_000 {
            let v = |rnd: &mut dyn FnMut(usize) -> usize| -> serde_json::Value { match rnd(7) { 0 => json!(null), 1 => json!(rnd(3000) as f64 / 10.0 - 50.0), 2 => json!(rnd(2) == 1), 3 => json!([]), 4 => json!(1e300), _ => json!(texts[rnd(texts.len())]) } };
            let p = match rnd(8) {
                0 => json!({"theme": {"tint": v(&mut rnd), "accent": v(&mut rnd)}}), 1 => json!({"theme": {(["corners", "cards", "speed", "follow_cover", "x"][rnd(5)]): v(&mut rnd)}}),
                2 => json!({"layout": (0..rnd(9)).map(|_| { let most = parts.len() - 2 * (rnd(3) > 0) as usize; json!({"part": parts[rnd(most)], "h": (["Start", "Middle", "End"][rnd(3)]), "dx": rnd(4000) as i64 - 2000, "v": (["Start", "Middle", "End"][rnd(3)]), "dy": rnd(40) as i64 - 20}) }).collect::<Vec<_>>()}),
                3 => json!({"buttons": (0..rnd(8)).map(|_| json!({"name": texts[rnd(texts.len())], "icon": texts[rnd(texts.len())], "run": [texts[rnd(texts.len())]]})).collect::<Vec<_>>()}),
                4 => json!({"keys": {(["k", "ctrl+f5", "escape", "", "й", "ctrl+", "f13"][rnd(7)]): texts[rnd(texts.len())]}}), 5 => json!({"scene": {"light": texts[rnd(texts.len())], "hue": texts[rnd(texts.len())]}}),
                6 => json!({"hide": [v(&mut rnd)], "first": v(&mut rnd)}), _ => json!({(["theme", "layout", "buttons", "keys", "scene", "hide", "core"][rnd(7)]): v(&mut rnd)}),
            };
            match patch(&c, &p) {
                Err(e) => assert!(!e.is_empty()),
                Ok(n) => {
                    ok += 1;
                    assert!(n.layout.iter().any(|s| s.part == Part::Look), "{i}: пропала кнопка «Вид»");
                    let g = layout::Grid::new(720.0 + rnd(2000) as f32, 440.0 + rnd(900) as f32);
                    layout::tests::check(&layout::solve(&n.layout, &g, None), &g, &format!("правка {i}"));
                    let g = layout::Grid::new(150.0 + rnd(570) as f32, 440.0 + rnd(900) as f32);
                    layout::tests::check(&layout::solve(&n.narrow, &g, None), &g, &format!("узкая правка {i}"));
                    assert_eq!(check(n.clone()).unwrap(), n, "{i}: повторная проверка меняет сборку");
                    let back: Custom = serde_json::from_str(&serde_json::to_string(&n).unwrap()).unwrap();
                    assert_eq!(back, n);
                    c = if rnd(20) == 0 { Custom::default() } else { n };
                }
            }
        }
        assert!(ok > 5000, "{ok}");
    }
}
