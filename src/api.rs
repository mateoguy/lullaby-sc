//! Единственное место, которое знает, откуда берутся данные SoundCloud.
//! Сейчас это внутренний API сайта: он не документирован, может измениться в любой день, и условия сайта его не разрешают.
//! Когда появится официальный ключ, менять нужно только этот файл: интерфейс останется прежним.
//! Только чтение. Вход живёт в памяти процесса, на диск и в журнал не пишется. Капчу не обходим.
use crate::{lang::{t, tf}, media::{Kind, run}};
use serde_json::Value;
use std::sync::Mutex;

const BASE: &str = "https://api-v2.soundcloud.com";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fail { Login, Blocked, Net }

#[derive(serde::Serialize, serde::Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct RawTrack { pub id: u64, pub title: String, pub artist: String, pub by: String, pub avatar: String, pub art: String, pub link: String, pub wave: String, pub dur: f64, pub snip: bool, pub blocked: bool }

/// Плейлист, артист или трек, найденный в аккаунте или поиске.
#[derive(Clone, Default, Debug)]
pub struct Found { pub link: String, pub name: String, pub author: String, pub cover: String, pub album: bool, pub tracks: Option<Vec<RawTrack>> }

pub struct Account { pub name: String, pub sections: Vec<Section> }

/// Названия полок «Моей музыки». На экран попадают через `shown`.
pub const TRACKS: &str = "Your tracks";
pub const PLAYLISTS: &str = "Playlists";
pub const ALBUMS: &str = "Albums";
pub const PEOPLE: &str = "Following";

/// Полка на главной. Название хранится так, как его прислал сайт.
#[derive(Default, Debug)]
pub struct Section { pub title: String, pub note: String, pub items: Vec<Found> }

static CLIENT: Mutex<Option<String>> = Mutex::new(None);
static TOKEN: Mutex<Option<String>> = Mutex::new(None);

/// Отвечает ли SoundCloud вообще. Нужно экрану входа, чтобы отличить медленную форму от пропавшего интернета.
pub fn reach(done: impl FnOnce(bool) + Send + 'static) {
    std::thread::spawn(move || {
        #[cfg(feature = "lab")]
        if crate::lab::on() { return done(crate::lab::get("/me", &[]).err() != Some(Fail::Net)) }
        done(crate::media::text("https://soundcloud.com/").is_some())
    });
}

pub fn set_token(t: Option<String>) { *TOKEN.lock().unwrap() = t; }

fn client_id(fresh: bool) -> Result<String, Fail> {
    let mut slot = CLIENT.lock().unwrap();
    if let (false, Some(id)) = (fresh, slot.as_ref()) { return Ok(id.clone()) }
    let html = crate::media::text("https://soundcloud.com/").ok_or(Fail::Net)?;
    let id = html.split("\"hydratable\":\"apiClient\"").nth(1).and_then(|s| s.split("\"id\":\"").nth(1)).and_then(|s| s.split('"').next())
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_alphanumeric())).ok_or(Fail::Blocked)?;
    *slot = Some(id.to_string());
    Ok(id.to_string())
}

/// `at` — путь или готовый адрес следующей страницы. Вход отправляется только на адрес API.
fn get(at: &str, params: &[(&str, &str)]) -> Result<Value, Fail> {
    #[cfg(feature = "lab")]
    if crate::lab::on() { return crate::lab::get(at, params) }
    let url = if at.starts_with('/') { format!("{BASE}{at}") } else { at.to_string() };
    if !url.starts_with(&format!("{BASE}/")) { return Err(Fail::Net) }
    for fresh in [false, true] {
        let id = client_id(fresh)?;
        let mut req = crate::media::agent().get(&url).config().http_status_as_error(false).build();
        for (k, v) in params { req = req.query(*k, *v); }
        req = req.query("client_id", &id);
        let token = TOKEN.lock().unwrap().clone();
        if let Some(t) = &token { req = req.header("Authorization", format!("OAuth {t}")); }
        let mut res = req.call().map_err(|e| { crate::log(format!("api: {e}")); Fail::Net })?;
        match res.status().as_u16() {
            200 => { let raw = res.body_mut().with_config().limit(40 << 20).read_to_vec().map_err(|_| Fail::Net)?; return serde_json::from_slice(&raw).map_err(|_| Fail::Net) }
            401 | 403 if !fresh => continue,
            401 => return Err(Fail::Login),
            403 | 429 | 202 => return Err(Fail::Blocked),
            n => { crate::log(format!("api answered {n}")); return Err(Fail::Net) }
        }
    }
    Err(Fail::Net)
}

fn pages(at: &str, limit: &str, max: usize) -> Result<Vec<Value>, Fail> {
    let mut v = get(at, &[("limit", limit)])?;
    let mut out = vec![];
    for page in 1.. {
        if let Some(a) = v.get_mut("collection").and_then(Value::as_array_mut) { out.append(a); }
        let Some(next) = v["next_href"].as_str().map(String::from) else { break };
        if page >= max { break }
        // Если оборвалась середина длинного списка, показываем то, что уже есть.
        match get(&next, &[]) { Ok(n) => v = n, Err(_) => break }
    }
    Ok(out)
}

/// Неожиданный ответ не должен оставить плеер с вечной «загрузкой»: любой сбой превращается в обычную ошибку.
fn ask<T>(done: impl FnOnce(Result<T, Fail>) + Send + 'static, f: impl FnOnce() -> Result<T, Fail> + Send + 'static) {
    run(Box::new(move || done(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err(Fail::Net)))));
}

/// Переносы строк и лишние пробелы из чужих названий ломали бы карточки.
fn text(v: &Value) -> String { v.as_str().unwrap_or_default().split_whitespace().map(|w| w.chars().filter_map(letter).collect::<String>()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ") }

/// На SoundCloud любят названия «красивыми» буквами из математических таблиц (𝖘𝖑𝖔𝖜𝖊𝖉). В обычных шрифтах их нет,
/// и вместо букв вышли бы пустые квадраты, поэтому возвращаем обычные.
fn letter(c: char) -> Option<char> {
    let u = c as u32;
    let at = |base: char, n: u32| char::from_u32(base as u32 + n);
    let latin = |n: u32| if n < 26 { at('A', n) } else { at('a', n - 26) };
    match u {
        0x1D400..=0x1D6A3 => latin((u - 0x1D400) % 52),
        0x1D7CE..=0x1D7FF => at('0', (u - 0x1D7CE) % 10),
        0x1F130..=0x1F149 => at('A', u - 0x1F130), 0x1F150..=0x1F169 => at('A', u - 0x1F150), 0x1F170..=0x1F189 => at('A', u - 0x1F170),
        0x24B6..=0x24E9 => latin(u - 0x24B6),
        0xFF01..=0xFF5E => at('!', u - 0xFF01),
        0x210E => Some('h'), 0x212C => Some('B'), 0x2130 => Some('E'), 0x2131 => Some('F'), 0x210B..=0x210D => Some('H'), 0x2110 | 0x2111 => Some('I'), 0x2112 => Some('L'), 0x2133 => Some('M'),
        0x211B..=0x211D => Some('R'), 0x212F => Some('e'), 0x210A => Some('g'), 0x2134 => Some('o'), 0x212D | 0x2102 => Some('C'), 0x2128 | 0x2124 => Some('Z'), 0x2115 => Some('N'), 0x2119 => Some('P'), 0x211A => Some('Q'),
        // Невидимые знаки: управляющие, направление письма, личные области шрифтов.
        0..=0x1F | 0x7F..=0x9F | 0x200B | 0x200E | 0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xE000..=0xF8FF | 0xF0000.. => None,
        _ => Some(c),
    }
}
fn named(v: &Value) -> String { let name = text(v); if name.is_empty() { t("Untitled").into() } else { name } }

fn link(v: &Value) -> String {
    let base = text(&v["permalink_url"]);
    match v["secret_token"].as_str() { Some(s) if !s.is_empty() && !base.is_empty() && !base.contains(s) => format!("{base}/{s}"), _ => base }
}

fn track(v: &Value) -> Option<RawTrack> {
    let u = &v["user"];
    let art = v["artwork_url"].as_str().or(u["avatar_url"].as_str()).unwrap_or_default().to_string();
    let policy = v["policy"].as_str().unwrap_or_default();
    v["title"].is_string().then(|| RawTrack {
        id: v["id"].as_u64().unwrap_or(0),
        title: named(&v["title"]), artist: text(&u["username"]), by: text(&u["permalink"]), avatar: text(&u["avatar_url"]), art, link: link(v), wave: text(&v["waveform_url"]),
        dur: v["duration"].as_f64().unwrap_or(0.0), snip: policy == "SNIP", blocked: policy == "BLOCK",
    })
}

fn playlist(v: &Value) -> Option<Found> {
    let system = v["kind"] == "system-playlist";
    let related = system && v["title"].as_str().is_some_and(|t| t.starts_with(RELATED));
    let cover = v["artwork_url"].as_str().or(v["calculated_artwork_url"].as_str()).or_else(|| v["tracks"].as_array().and_then(|t| t.iter().find_map(|t| t["artwork_url"].as_str()))).unwrap_or_default();
    v["permalink_url"].is_string().then(|| Found { link: link(v), name: if system { shown(&text(&v["title"])) } else { text(&v["title"]) }, author: if related { t("Similar tracks").into() } else if system { shown(&text(&v["short_description"])) } else { text(&v["user"]["username"]) }, cover: cover.into(), album: v["is_album"] == true || v["set_type"] == "album", tracks: None })
}

fn person(v: &Value) -> Option<Found> {
    v["permalink_url"].is_string().then(|| Found { link: link(v), name: text(&v["username"]), cover: text(&v["avatar_url"]), ..Default::default() })
}

pub fn tracks(at: String, done: impl FnOnce(Result<Found, Fail>) + Send + 'static) { ask(done, move || fetch(&at)); }

/// Содержимое любой ссылки: плейлист, артист или один трек.
pub fn fetch(at: &str) -> Result<Found, Fail> {
    let v = get("/resolve", &[("url", at)])?;
    let mut f = match v["kind"].as_str() {
        Some("playlist" | "system-playlist") => {
            let mut f = playlist(&v).ok_or(Fail::Net)?;
            f.tracks = Some(fill(v["tracks"].as_array().map(Vec::as_slice).unwrap_or_default())?);
            f
        }
        Some("user") => {
            let mut f = person(&v).ok_or(Fail::Net)?;
            f.tracks = Some(pages(&format!("/users/{}/tracks", v["id"]), "50", 2)?.iter().filter_map(track).collect());
            f
        }
        Some("track") => {
            let t = track(&v).ok_or(Fail::Net)?;
            Found { name: t.title.clone(), author: t.artist.clone(), cover: t.art.clone(), tracks: Some(vec![t]), ..Default::default() }
        }
        _ => return Err(Fail::Net),
    };
    f.link = at.to_string();
    if f.cover.is_empty() { f.cover = f.tracks.iter().flatten().map(|t| t.art.clone()).find(|a| !a.is_empty()).unwrap_or_default(); }
    Ok(f)
}

/// В плейлисте целиком приходят только первые треки, остальные одними номерами. Дозапрашиваем их пачками и сохраняем порядок.
fn fill(list: &[Value]) -> Result<Vec<RawTrack>, Fail> {
    let missing: Vec<String> = list.iter().filter(|t| !t["title"].is_string()).filter_map(|t| t["id"].as_u64()).map(|i| i.to_string()).collect();
    let mut extra = std::collections::HashMap::new();
    for part in missing.chunks(50) {
        let got = get("/tracks", &[("ids", &part.join(","))])?;
        for t in got.as_array().into_iter().flatten() { if let Some(id) = t["id"].as_u64() { extra.insert(id, t.clone()); } }
    }
    Ok(list.iter().filter_map(|t| if t["title"].is_string() { track(t) } else { extra.get(&t["id"].as_u64()?).and_then(track) }).collect())
}

/// Адрес API нужен всем запросам, поэтому узнаём его заранее.
pub fn warm() {
    #[cfg(feature = "lab")]
    if crate::lab::on() { return }
    run(Box::new(|| { let _ = client_id(false); }));
}

/// Лайки, история, плейлисты, альбомы и подписки. `user` = None означает того, кто вошёл.
pub fn account(user: Option<u64>, done: impl FnOnce(Result<Account, Fail>) + Send + 'static) { ask(done, move || fetch_account(user)); }

fn fetch_account(user: Option<u64>) -> Result<Account, Fail> {
    let me = get(&user.map_or("/me".into(), |u| format!("/users/{u}")), &[])?;
    // Ответ без номера ещё не значит, что вход пропал: выгонять человека из-за сбоя на сайте нельзя.
    let id = me["id"].as_u64().ok_or(Fail::Blocked)?;
    let name = text(&me["username"]);
    let (likes, heard, people, lists) = std::thread::scope(|s| {
        let l = s.spawn(move || pages(&format!("/users/{id}/track_likes"), "200", 5));
        let h = s.spawn(move || if user.is_none() { pages("/me/play-history/tracks", "100", 2) } else { Ok(vec![]) });
        let f = s.spawn(move || pages(&format!("/users/{id}/followings"), "100", 2));
        // Свои и сохранённые чужие; если этот список не отдали, то хотя бы свои.
        let p = pages(&format!("/users/{id}/playlists/liked_and_owned"), "50", 10).or_else(|_| pages(&format!("/users/{id}/playlists"), "50", 10));
        (l.join().unwrap_or(Err(Fail::Net)).unwrap_or_default(), h.join().unwrap_or(Err(Fail::Net)).unwrap_or_default(), f.join().unwrap_or(Err(Fail::Net)).unwrap_or_default(), p)
    });
    let songs = |link: &str, name: &str, list: &[Value]| {
        let t: Vec<RawTrack> = list.iter().filter_map(|v| track(&v["track"])).collect();
        (!t.is_empty()).then(|| Found { link: link.into(), name: name.into(), cover: t[0].art.clone(), tracks: Some(t), ..Default::default() })
    };
    let (albums, lists): (Vec<Found>, Vec<Found>) = lists?.iter().filter_map(|v| playlist(v.get("playlist").unwrap_or(v))).partition(|f| f.album);
    let sections = [
        (TRACKS, [songs("likes", t("Liked tracks"), &likes), songs("history", t("Listening history"), &heard)].into_iter().flatten().collect()),
        (PLAYLISTS, lists), (ALBUMS, albums), (PEOPLE, people.iter().filter_map(person).collect::<Vec<_>>()),
    ].into_iter().filter(|(_, items)| !items.is_empty()).map(|(t, items)| Section { title: t.into(), note: String::new(), items }).collect();
    Ok(Account { name, sections })
}

/// Главная: те же полки, что на сайте.
pub fn home(done: impl FnOnce(Result<Vec<Section>, Fail>) + Send + 'static) { ask(done, fetch_home); }

fn fetch_home() -> Result<Vec<Section>, Fail> {
    let v = get("/mixed-selections", &[("limit", "30")])?;
    let mut out = vec![];
    for s in v["collection"].as_array().into_iter().flatten() {
        let items: Vec<Found> = s["items"]["collection"].as_array().into_iter().flatten().filter_map(|i| match i["kind"].as_str() {
            Some("playlist" | "system-playlist") => playlist(i),
            Some("user") => person(i),
            Some("track") => track(i).map(|t| Found { link: t.link.clone(), name: t.title.clone(), author: t.artist.clone(), cover: t.art.clone(), tracks: Some(vec![t]), ..Default::default() }),
            _ => None,
        }).collect();
        // SoundCloud повторяет один и тот же плейлист в «недавнем» по несколько раз.
        let mut met = std::collections::HashSet::new();
        let items: Vec<Found> = items.into_iter().filter(|f| met.insert(f.link.clone())).collect();
        if !items.is_empty() { out.push(Section { title: text(&s["title"]), note: shown(&text(&s["description"])), items }); }
    }
    Ok(out)
}

const RELATED: &str = "Related tracks: ";

/// Фразы, которыми сайт подписывает полки и подборки. Год в «итогах» меняется, поэтому он отдельно.
// НАДПИСИ
pub const PHRASES: &[&str] = &[TRACKS, PLAYLISTS, ALBUMS, PEOPLE, "More of what you like", "Recently Played", "Albums for you", "Made for you", "Curated by SoundCloud", "Play it back", "Artists to watch out for", "Trending by genre",
    "Discover with Stations", "Artist station", "Track station", "Daily Drops", "Weekly Wave", "New!", "Trending", "All Genres", "Added to the player"];
// КОНЕЦ НАДПИСЕЙ

/// Сайт отдаёт заголовки по-английски. Незнакомые остаются как есть.
pub fn shown(s: &str) -> String {
    if let Some(name) = s.strip_prefix(RELATED) { return name.to_string() }
    if let Some(name) = s.strip_prefix("Mixed for ") { return tf("Mixed for {}", &[&name]) }
    if let Some(n) = s.strip_prefix("Your Mix ") { return tf("Your Mix {}", &[&n]) }
    if s.starts_with("Relive the tracks that defined your ") { return t("Tracks that defined your year").into() }
    PHRASES.iter().find(|p| **p == s).map_or(s, |p| t(p)).to_string()
}

/// Похожие треки, чтобы музыка не обрывалась, когда список закончился.
pub fn related(id: u64, done: impl FnOnce(Result<Vec<RawTrack>, Fail>) + Send + 'static) {
    ask(done, move || pages(&format!("/tracks/{id}/related"), "30", 1).map(|l| l.iter().filter_map(track).collect()));
}

/// Страница поиска. На первой вкладке песни, на остальных карточки.
#[derive(Default, Debug)]
pub struct Hits { pub tracks: Vec<RawTrack>, pub cards: Vec<Found>, pub next: Option<String> }

/// Вкладки поиска по порядку.
pub const TABS: [&str; 4] = ["tracks", "playlists_without_albums", "albums", "users"];

pub fn search(q: String, tab: usize, next: Option<String>, done: impl FnOnce(Result<Hits, Fail>) + Send + 'static) { ask(done, move || fetch_search(&q, tab, next)); }

fn fetch_search(q: &str, tab: usize, next: Option<String>) -> Result<Hits, Fail> {
    let v = match &next { Some(n) => get(n, &[])?, None => get(&format!("/search/{}", TABS[tab]), &[("q", q), ("limit", if tab == 0 { "50" } else { "30" })])? };
    let list = v["collection"].as_array().map(Vec::as_slice).unwrap_or_default();
    let next = v["next_href"].as_str().map(String::from).filter(|n| !list.is_empty() && !n.is_empty());
    let cards = match tab { 0 => vec![], 3 => list.iter().filter_map(person).collect(), _ => list.iter().filter_map(playlist).collect() };
    Ok(Hits { tracks: if tab == 0 { list.iter().filter_map(track).collect() } else { vec![] }, cards, next })
}

/// Запасной путь: название, автор и обложка из того, что отдал виджет.
pub fn describe(at: &str, tracks: Vec<RawTrack>) -> Found {
    let owner = at.split('/').nth(3).unwrap_or_default();
    let first = tracks.iter().find(|t| t.by.eq_ignore_ascii_case(owner)).or(tracks.first()).cloned().unwrap_or_default();
    let (name, author, cover) = match crate::media::kind(at) {
        Kind::Profile => (first.artist, String::new(), first.avatar),
        Kind::Playlist => (String::new(), first.artist, tracks.first().map(|t| t.art.clone()).unwrap_or_default()),
        Kind::Track => (first.title, first.artist, first.art),
    };
    Found { link: at.into(), name, author, cover, tracks: Some(tracks), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn fancy_letters_become_plain() {
        for (a, b) in [("𝖘𝖑𝖔𝖜𝖊𝖉 𝓪𝓷𝓭 𝗿𝗲𝘃𝗲𝗿𝗯", "slowed and reverb"), ("Ｖａｐｏｒ １９８４！", "Vapor 1984!"), ("ⓃⒾⒼⒽⓉ 🅽🅾", "NIGHT NO"), ("𝟙𝟗𝟾𝟺", "1984"), (" две\nстроки\t\u{200b} ", "две строки"),
            ("🔥 Ёж 音楽 موسيقى é", "🔥 Ёж 音楽 موسيقى é"), ("𝒽ℯ𝓁𝓁ℴ ℋℰℒℒ", "hello HELL")] { assert_eq!(text(&json!(a)), b); }
        for u in 0..=0x10FFFF { if let Some(c) = char::from_u32(u) { let _ = letter(c); } }
    }

    #[test]
    fn private_links_keep_their_secret() {
        assert_eq!(link(&json!({"permalink_url": "https://soundcloud.com/a/sets/b", "secret_token": "s-x"})), "https://soundcloud.com/a/sets/b/s-x");
        assert_eq!(link(&json!({"permalink_url": "https://soundcloud.com/a/b", "secret_token": null})), "https://soundcloud.com/a/b");
    }
    #[test]
    fn token_never_leaves_the_api_host() {
        for bad in ["https://api-v2.soundcloud.com.evil.com/x", "https://evil.com/", "http://api-v2.soundcloud.com/x"] { assert_eq!(get(bad, &[]), Err(Fail::Net)); }
    }
    #[test]
    fn full_list_keeps_order() {
        let t = fill(&[json!({"title": "one", "id": 1, "user": {"username": "u"}, "policy": "BLOCK"}), json!({"title": "two", "id": 2})]).unwrap();
        assert_eq!((t[0].title.as_str(), t[0].blocked, t[1].title.as_str()), ("one", true, "two"));
    }
}
