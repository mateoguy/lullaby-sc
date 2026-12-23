//! Ненастоящий SoundCloud для проверок: тысячи действий подряд, плохая связь, битые ответы и картинки.
//! Настоящий сайт при этом не трогаем совсем. В готовую программу этот код не попадает.
use crate::api::Fail;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::{LazyLock, Mutex, OnceLock, atomic::{AtomicU8, AtomicU64, Ordering::Relaxed}}, time::Duration};

pub mod bench;
pub mod installer;
pub mod exam;
pub mod news;

pub fn on() -> bool { static ON: OnceLock<bool> = OnceLock::new(); *ON.get_or_init(|| std::env::var_os("SC_LAB").is_some()) }

/// Погода в сети: 0 ясно, 1 нет сети, 2 отказ, 3 просит войти, 4 медленно, 5 всё вперемешку, 6 пустые ответы, 7 мусор вместо данных.
pub static WEATHER: AtomicU8 = AtomicU8::new(0);
pub static ASKED: AtomicU64 = AtomicU64::new(0);

pub fn hash(s: &str) -> u64 { let h = s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); (h ^ (h >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 7 }
fn dice(n: u64) -> u64 { static S: AtomicU64 = AtomicU64::new(0x1234_5677); let v = S.fetch_add(0x9E37_79B9_7F4A_7C15, Relaxed); hash(&v.to_string()) % n }

const NAMES: &[&str] = &["Ночной поезд", "", " ", "a", "Очень длинное название, которое ни за что не поместится ни в одну строку плеера и всё равно должно выглядеть прилично, а не разваливать экран на части",
    "🔥🔥🔥", "موسيقى الليل", "Z̷a̷l̷g̷o̷ ť̴e̴x̴t̴", "две\nстроки\tи табуляция", "<b>теги</b> & \"кавычки\"", "null", "音楽の夜", "𝕱𝖆𝖓𝖈𝖞", "\u{202e}задом наперёд", "100%", "../../etc", "Обычное название", "Lo-fi beats", "Ёжик в тумане", "👨‍👩‍👧‍👦"];
/// Для снимков на страницу проекта: выдуманная музыка с нарисованными обложками из папки SC_ART вместо каверзных названий.
fn show() -> Option<&'static std::path::PathBuf> { static D: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(|| std::env::var_os("SC_ART").map(Into::into)); D.as_ref() }
const NICE: &[&str] = &["Paper Lanterns", "Low Tide", "Marlow & June", "Half Past Blue", "Northern Line", "Ola Verne", "Glasshouse", "Slow Orbit", "The Quiet Hours", "Amber Room", "Juniper Lane", "Static Garden", "Kite Season", "Harbor Lights", "Vera Moss", "Second Snow", "Copper Wires"];
fn name(k: u64) -> &'static str { if show().is_some() { return NICE[(k * 7 % NICE.len() as u64) as usize] } NAMES[(k % NAMES.len() as u64) as usize] }
fn art(k: u64) -> Value { if k % 5 == 0 && show().is_none() { Value::Null } else { json!(format!("https://i1.sndcdn.com/lab-{k}-large.jpg")) } }

pub fn length(id: u64) -> u64 { if id % 17 == 0 { 0 } else { 30_000 + id % 200 * 1000 } }

pub fn track(id: u64) -> Value {
    if show().is_some() { return json!({"kind": "track", "id": id, "title": name(id), "artwork_url": art(id), "waveform_url": format!("https://wave.sndcdn.com/lab{id}.png"), "duration": 150_000 + id % 97 * 1700, "permalink_url": format!("https://soundcloud.com/lab-{}/song-{id}", id % 50), "policy": "ALLOW", "user": {"username": name(id / 3 + 5), "permalink": format!("lab-{}", id % 50), "avatar_url": art(id / 7)}}) }
    let mut t = json!({
        "kind": "track", "id": id, "title": name(id), "artwork_url": art(id), "waveform_url": format!("https://wave.sndcdn.com/lab{id}.png"), "duration": length(id),
        "permalink_url": format!("https://soundcloud.com/lab-{}/song-{id}", id % 50), "policy": if id % 11 == 0 { "BLOCK" } else if id % 7 == 0 { "SNIP" } else { "ALLOW" },
        "user": {"username": name(id / 3), "permalink": format!("lab-{}", id % 50), "avatar_url": art(id / 7)},
    });
    if id % 13 == 0 { t["user"] = Value::Null; }
    if id % 9 == 0 { t["waveform_url"] = Value::Null; }
    if id % 37 == 0 { t["title"] = Value::Null; }
    if id % 41 == 0 { t["duration"] = json!("долго"); }
    t
}

fn size(id: u64) -> u64 { [12, 1, 0, 2, 30, 600, 5, 60][(id % 8) as usize] }

fn list(id: u64, full: bool) -> Value {
    let n = if full { size(id) } else { 2 };
    // Как на сайте: первые пять треков целиком, остальные одними номерами.
    let tracks: Vec<Value> = (0..n).map(|i| id * 1000 + i * 7 + 1).enumerate().map(|(i, t)| if i < 5 { track(t) } else { json!({"id": t, "kind": "track"}) }).collect();
    json!({"kind": if id % 4 == 0 && show().is_none() { "system-playlist" } else { "playlist" }, "id": id, "title": if id % 4 == 0 && show().is_none() { format!("Related tracks: {}", name(id)) } else { name(id).into() }, "short_description": "New!", "is_album": id % 3 == 0,
        "permalink_url": format!("https://soundcloud.com/lab-{}/sets/list-{id}", id % 50), "artwork_url": art(id), "secret_token": if id % 10 == 3 { json!("s-lab") } else { Value::Null }, "user": {"username": name(id + 5)}, "tracks": tracks})
}

fn person(id: u64) -> Value { json!({"kind": "user", "id": id, "username": if id == 7 && show().is_some() { "Ola" } else { name(id) }, "permalink_url": format!("https://soundcloud.com/lab-{id}"), "avatar_url": art(id)}) }
fn page(items: Vec<Value>) -> Value { json!({"collection": items, "next_href": Value::Null}) }

pub fn get(at: &str, params: &[(&str, &str)]) -> Result<Value, Fail> {
    ASKED.fetch_add(1, Relaxed);
    let w = match WEATHER.load(Relaxed) { 5 => [0, 0, 0, 1, 2, 4, 6, 7][dice(8) as usize], w => w };
    std::thread::sleep(Duration::from_millis(if w == 4 { 300 + dice(500) } else { dice(12) }));
    match w { 1 => return Err(Fail::Net), 2 => return Err(Fail::Blocked), 3 => return Err(Fail::Login), 6 => return Ok(json!({"collection": []})), 7 => return Ok(json!([null, 5, {"kind": "track"}, {"title": 7}, "?"])), _ => {} }
    let p = |k: &str| params.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or_default();
    let tail = |s: &str| s.rsplit('-').next().and_then(|n| n.parse::<u64>().ok());
    let parts: Vec<&str> = at.trim_start_matches('/').split('/').collect();
    let num = |i: usize| parts.get(i).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1);
    Ok(match (parts[0], parts.last().copied().unwrap_or_default()) {
        ("resolve", _) => {
            let url = p("url").trim_end_matches("/s-lab");
            let id = tail(url).ok_or(Fail::Net)?;
            if url.contains("/sets/") { list(id, true) } else if url.contains("/song-") { track(id) } else { person(id) }
        }
        ("mixed-selections", _) => page([(3u64, "More of what you like"), (12, "Recently Played"), (1, "Albums for you"), (40, "Made for you"), (0, "Пустая"), (7, "Mixed for Ёж"), (9, "Trending by genre"), (18, "Новая полка, которой плеер не знает")].iter().filter(|s| show().is_none() || s.1.is_ascii() && s.0 > 2).enumerate().map(|(s, &(n, title))| {
            let s = s as u64 + 1;
            json!({"title": title, "description": "", "items": {"collection": (0..n).map(|i| match i % 9 { 7 => person(s * 5 + i), 8 => track(s * 900 + i), 5 => json!({"kind": "реклама"}), _ => list(s * 100 + i, false) }).collect::<Vec<_>>()}})
        }).collect()),
        ("tracks", "related") => page((0..30).map(|i| track(num(1) % 5000 * 31 + i * 3 + 2)).collect()),
        ("tracks", _) => json!(p("ids").split(',').filter_map(|i| i.parse().ok()).filter(|i: &u64| i % 23 != 0).map(track).collect::<Vec<_>>()),
        ("users", "tracks") => page((0..40).map(|i| track(num(1) * 77 + i)).collect()),
        ("users", "track_likes") => page((0..120).map(|i| json!({"track": track(5000 + i)})).collect()),
        ("users", "followings") => page((0..45).map(person).collect()),
        ("users", "liked_and_owned") => page((0..30).map(|i| json!({"playlist": list(700 + i, false)})).collect()),
        ("me", "tracks") => page((0..20).map(|i| json!({"track": track(9000 + i)})).collect()),
        ("me", _) | ("users", _) => person(num(1)),
        // Выдача страницами: /search/<вид>, а продолжение по адресу /search/<вид>/<номер>/<страница>.
        ("search", _) => {
            let what = parts[1];
            let (k, at) = if parts.len() > 3 { (num(2), num(3)) } else { (hash(p("q")) % 1000, 0) };
            if p("q").contains("пусто") { page(vec![]) } else {
                let n = if what == "tracks" { 50 } else { 30 };
                // Соседние страницы на сайте частично повторяют друг друга.
                let from = (at * n).saturating_sub(at * 3);
                let items = (from..from + n).map(|i| match what { "tracks" => track(k * 60 + i), "users" => person(k + i), "albums" => list((k + i) * 3, false), _ => list((k + i) * 3 + 1, false) }).collect();
                let mut v = page(items);
                if at < 3 { v["next_href"] = json!(format!("/search/{what}/{k}/{}", at + 1)); }
                v
            }
        }
        _ => return Err(Fail::Net),
    })
}

/// Проверяем окошко с настоящим помощником, а музыка при этом поддельная.
pub fn real() -> bool { *HELPER.lock().unwrap() == "real" }
/// Как ведёт себя ненастоящий помощник.
pub static HELPER: Mutex<String> = Mutex::new(String::new());
/// Ключи во время проверок не покидают программу.
pub static VAULT: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
/// Вход, который «видит» ненастоящий браузер.
pub static COOKIE: Mutex<String> = Mutex::new(String::new());
/// Что помощник получил в последний раз: адрес, ключ и сам запрос.
pub static HEARD: Mutex<Vec<(String, String, Value)>> = Mutex::new(vec![]);

/// Ненастоящий сервис с ключом. Говорит на языке OpenAI, как и все остальные.
pub fn brain_port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for s in l.incoming().flatten() { std::thread::spawn(move || serve(s)); });
        port
    })
}

fn serve(s: std::net::TcpStream) {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut r = BufReader::new(s);
    loop {
        let (mut first, mut key, mut len) = (String::new(), String::new(), 0);
        if r.read_line(&mut first).unwrap_or(0) == 0 { return }
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() { break }
            let l = h.to_lowercase();
            if l.starts_with("content-length:") { len = l[15..].trim().parse().unwrap_or(0) }
            if l.starts_with("authorization:") { key = h[14..].trim().trim_start_matches("Bearer ").into() }
        }
        let mut body = vec![0; len];
        if r.read_exact(&mut body).is_err() { return }
        let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
        let at = first.split(' ').nth(1).unwrap_or_default().to_string();
        HEARD.lock().unwrap().push((at.clone(), key.clone(), asked.clone()));
        let how = HELPER.lock().unwrap().clone();
        let bad = |t: &str| json!({"error": {"message": t}});
        let (code, v) = match how.as_str() {
            _ if key == "wrong" => (401, bad("Incorrect API key provided")),
            "limit" => (429, bad("Rate limit")), "deaf" => (400, bad("this model does not support tools")), "tired" => (503, Value::Null), "gone" => (404, Value::Null),
            "junk" => (200, json!([1, "?"])), "hang" => { std::thread::sleep(Duration::from_secs(12)); return } "drop" => return,
            _ if at.ends_with("/models") => (200, if how == "bare" { json!({"data": []}) } else { json!({"data": [{"id": "small", "created": 5}, {"id": "embed-1", "created": 9}, {"id": "large", "created": 3}]}) }),
            "loop" => (200, json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [{"id": "x", "type": "function", "function": {"name": "player_look", "arguments": "{}"}}]}}]})),
            _ => {
                let all = asked["messages"].as_array().cloned().unwrap_or_default();
                let words = all.iter().rfind(|m| m["role"] == "user").and_then(|m| m["content"].as_str()).unwrap_or("?").to_string();
                let used = all.iter().rev().take_while(|m| m["role"] != "user").filter(|m| m["role"] == "tool").count();
                (200, json!({"choices": [{"message": match used {
                    0 => json!({"role": "assistant", "content": null, "tool_calls": [{"id": "a", "type": "function", "function": {"name": "player_look", "arguments": ""}}, {"id": "b", "type": "function", "function": {"name": "read_file", "arguments": "{\"path\": \"C:/\"}"}}]}),
                    2 => json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c", "type": "function", "function": {"name": "player_change", "arguments": "{\"patch\": {\"theme\": {\"corners\": 6}}}"}}]}),
                    _ => json!({"role": "assistant", "content": format!("<think>так</think>**Готово**: {words}")}),
                }}]}))
            }
        };
        let text = v.to_string();
        let _ = write!(r.get_mut(), "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}", text.len());
    }
}

/// Ненастоящий Codex: один вопрос, один ответ.
pub fn fake_codex(how: &str) {
    use std::io::Read;
    let mut asked = String::new();
    let _ = std::io::stdin().read_to_string(&mut asked);
    let last = asked.lines().rfind(|l| l.starts_with("User: ")).unwrap_or("User: ?")[6..].to_string();
    println!("{}", json!({"type": "thread.started", "thread_id": "1"}));
    match how {
        "crash" => { eprintln!("всё сломалось"); std::process::exit(3) }
        "login" => { eprintln!("ERROR: 401 Unauthorized"); std::process::exit(1) }
        "limit" => println!("{}", json!({"type": "turn.failed", "error": {"message": "You've hit your usage limit."}})),
        "hang" => std::thread::sleep(Duration::from_secs(60)),
        _ => {
            println!("{}", json!({"type": "item.started", "item": {"type": "mcp_tool_call", "server": "player"}}));
            let c = crate::custom::read().ok().flatten().unwrap_or_default();
            if let Ok(c) = crate::custom::patch(&c, &json!({"theme": {"corners": 11}})) { let _ = crate::custom::write(&c); }
            println!("{}", json!({"type": "item.completed", "item": {"type": "agent_message", "text": format!("Готово: {last}, вопросов {}", asked.matches("User: ").count())}}));
            println!("{}", json!({"type": "turn.completed", "usage": {}}));
        }
    }
}

pub fn fake_claude(how: &str) {
    use std::io::{BufRead, Write};
    let say = |v: Value| { println!("{v}"); let _ = std::io::stdout().flush(); };
    let init = |status: &str| say(json!({"type": "system", "subtype": "init", "mcp_servers": [{"name": "player", "status": status}]}));
    let text = |t: &str| say(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}}));
    if how == "crash" { eprintln!("всё сломалось"); std::process::exit(3) }
    for (i, line) in std::io::stdin().lock().lines().map_while(Result::ok).enumerate() {
        let asked: Value = serde_json::from_str(&line).unwrap_or_default();
        let asked = asked["message"]["content"][0]["text"].as_str().unwrap_or("?").to_string();
        match how {
            "login" => { init("connected"); say(json!({"type": "result", "is_error": true, "result": "Invalid API key · Please run /login"})) }
            "limit" => { init("connected"); say(json!({"type": "result", "is_error": true, "result": "You've hit your usage limit"})) }
            "door" => init("failed"),
            "hang" => std::thread::sleep(Duration::from_secs(60)),
            "die" => { init("connected"); text("Сейчас"); std::process::exit(1) }
            "junk" => { println!("не json"); println!("{{}}"); println!("[1,2]"); println!("{}", "я".repeat(100_000)); text("Живой"); say(json!({"type": "result", "is_error": false})) }
            _ => {
                init("pending");
                say(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "mcp__player__player_change"}]}}));
                let c = crate::custom::read().ok().flatten().unwrap_or_default();
                if let Ok(c) = crate::custom::patch(&c, &json!({"theme": {"corners": 3 + i}})) { let _ = crate::custom::write(&c); }
                text(&format!("Готово: {asked}"));
                say(json!({"type": "result", "is_error": false, "result": "ok"}));
            }
        }
    }
}

/// Картинки: обычные, крошечные, битые и такие, которых нет.
pub fn image(url: &str) -> Option<Vec<u8>> {
    let k = hash(url);
    if let Some(d) = show().filter(|_| !url.contains("wave.")) { return std::fs::read(d.join(format!("{}.png", k % 16))).ok() }
    std::thread::sleep(Duration::from_millis(k % 9));
    if matches!(WEATHER.load(Relaxed), 1 | 2) { return None }
    if url.contains("wave.sndcdn") {
        return Some(match if show().is_some() { 9 } else { k % 10 } { 0 => b"{".to_vec(), 1 => br#"{"height":0,"samples":[]}"#.to_vec(), 2 => br#"{"height":140,"samples":["a",null]}"#.to_vec(), _ => json!({"height": 140, "samples": (0..1800u64).map(|i| hash(&(k + i / 9).to_string()) % 140).collect::<Vec<_>>()}).to_string().into_bytes() });
    }
    let (w, h) = match k % 30 { 0 => return None, 1 => return Some(vec![0xff, 0xd8, 0xff, 1, 2, 3]), 2 => return Some(vec![]), 3 => (1, 1), 4 => (400, 9), _ => (96, 96) };
    let (r, g, b) = (k as u8, (k >> 8) as u8, (k >> 16) as u8);
    let img = image::RgbImage::from_fn(w, h, |x, y| { let v = ((x * 2 + y * 3) % 255) as u8; image::Rgb([r ^ (v / 3), g.wrapping_add(v / 2), b.wrapping_add(v / 4)]) });
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Настоящая страница звука, но вместо виджета SoundCloud в ней ненастоящий, который живёт в ускоренном времени.
pub fn engine() -> Vec<u8> {
    include_str!("../../assets/engine.html")
        .replace("<script src=\"https://w.soundcloud.com/player/api.js\"></script>", concat!("<script>", include_str!("../../assets/lab/widget.js"), "</script>"))
        .replace("https://w.soundcloud.com/player/?url=", "about:blank#").into_bytes()
}
