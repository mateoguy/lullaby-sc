//! Дверь для ИИ-помощника: `lullaby-sc.exe --mcp`. Через неё видно и можно менять только «сборку», больше отсюда ничего не достать.
//! Описание для помощника на английском: его понимает любая модель. Отвечает он на языке пользователя.
use crate::custom::{self, Custom};
use serde_json::{Value, json};
use std::io::{BufRead, Write};

pub const DO: &str = "do.json";

fn guide() -> String {
    format!("Lullaby SC, a music player for SoundCloud. Only its «build» can be changed, never the app itself; do not promise the user anything that is not listed here. The player only reads the SoundCloud account: it does not change likes, subscriptions or playlists there and does not download music.
In your answer name blocks, backgrounds and actions the way the interface does, in the user's language, not by their identifiers.
theme: tint (background color, #rrggbb or empty), accent (button color), follow_cover (true: colors come from the cover art, own colors are visible only when false), corners 0..28 (rounding), cards 0.7..1.6 (cover size), speed 0.3..3 (animation speed, higher is faster). The player corrects a tint that is too light and an accent that is too dark so that text stays readable.
layout: list of blocks {{part, h, dx, v, dy}} for a normal window; narrow: the same list for a window thinner than 720 px. The window is divided into square cells; h and v are the edge (Start, Middle, End), dx and dy are the offset in cells from it (may be negative with Middle). In a normal window blocks live in the two top rows, three bottom rows and two side columns; in a narrow one in the two top and four bottom rows; the middle belongs to the music. The player separates overlapping blocks itself. A block missing from the list lies in the tray. When changing a list, send it whole.
Blocks and their width in cells: Tabs 5 (sections), Search 5, Now 3 (what is playing, stretches itself), Volume 3, Time 2, Account 2, Wave (whole row, seeking), 1 each: Play Prev Next Shuffle Repeat Heart (favorites) Add (add to playlist) Look (settings, cannot be removed) Paste (add a link) Full Sleep Scene Refresh Helper (this chat), and User1..User6: the buttons from «buttons» in order.
buttons: up to 6 own buttons {{name, icon, run}}. To show one, add UserN to layout. icon: {} or an SVG outline on a 24x24 field (drawn as a line).
keys: own keys, for example {{\"ctrl+k\": \"volume -5\"}}.
scene: own live background {{name, light, hue}}. light is a formula of brightness 0..1 at every point, hue (may be empty) shifts the color, 1 is the full circle. Turned on by the action «scene mine». {}
hide: names of Home shelves to hide. first: names of shelves to put on top.
Actions for run, keys and player_do: {}", custom::ICONS.iter().map(|i| i.0).collect::<Vec<_>>().join(", "), crate::formula::HELP, custom::actions())
}

pub fn tools() -> Value {
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    let read = json!({"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false});
    let safe = json!({"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false});
    json!([
        {"name": "player_look", "description": "Shows the current build of the player, what is on the screen now, and the reference for all settings. Call it first.", "inputSchema": none, "annotations": read},
        {"name": "player_change", "description": "Changes the build. Send only what changes: the rest stays, null returns a field to its usual value. Send lists whole. The player checks the values and applies them at once.", "annotations": safe,
            "inputSchema": {"type": "object", "properties": {"patch": {"type": "object", "description": "Fields theme, layout, narrow, buttons, keys, scene, hide, first"}}, "required": ["patch"], "additionalProperties": false}},
        {"name": "player_do", "description": "Performs actions right now, for example [\"scene mine\", \"volume 30\"].", "annotations": safe,
            "inputSchema": {"type": "object", "properties": {"run": {"type": "array", "items": {"type": "string"}, "maxItems": 20}}, "required": ["run"], "additionalProperties": false}},
        {"name": "player_undo", "description": "Undoes the last change of the build.", "inputSchema": none, "annotations": safe},
        {"name": "player_reset", "description": "Returns the usual look of the player. The previous build stays in the history and can be returned with player_undo.", "inputSchema": none, "annotations": safe}
    ])
}

pub fn call(name: &str, args: &Value) -> Result<String, String> {
    let now = || custom::read().map(|c| c.unwrap_or_else(|| custom::check(Custom::default()).unwrap_or_default()));
    match name {
        "player_look" => {
            let state = std::fs::read_to_string(crate::prefs::beside("now.json")).unwrap_or_else(|_| "{}".into());
            let c = now().map(|c| serde_json::to_string_pretty(&c).unwrap_or_default()).unwrap_or_else(|e| format!("The build file is broken: {e}. player_reset will fix it."));
            Ok(format!("{}\n\nNow:\n{state}\n\nBuild:\n{c}", guide()))
        }
        "player_change" => { let c = custom::patch(&now().unwrap_or_default(), &args["patch"])?; custom::write(&c)?; Ok("Done, the player has already applied it".into()) }
        "player_do" => {
            let run: Vec<String> = serde_json::from_value(args["run"].clone()).map_err(|_| "run: a list of strings is needed")?;
            if run.is_empty() || run.len() > 20 { return Err("run: 1 to 20 actions".into()) }
            for a in &run { custom::act(a)?; }
            if !crate::system::running() { return Err("The player is closed now. Ask the user to open it".into()) }
            if crate::prefs::write(DO, &run) { Ok("In progress".into()) } else { Err("Could not pass it to the player".into()) }
        }
        "player_undo" => custom::undo().map(|ok| if ok { "Undone".into() } else { "Nothing to undo".into() }),
        "player_reset" => { custom::write(&custom::check(Custom::default())?)?; Ok("The usual look is back".into()) }
        _ => Err(format!("There is no tool {name}")),
    }
}

/// Один запрос на одну строку. Ответа нет только у уведомлений.
fn answer(line: &str) -> Option<Value> {
    let Ok(q) = serde_json::from_str::<Value>(line) else { return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Not JSON"}})) };
    let id = q.get("id").filter(|i| i.is_string() || i.is_number())?.clone();
    let result = match q["method"].as_str().unwrap_or_default() {
        "initialize" => json!({"protocolVersion": q["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "lullaby-sc", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Adjusts the user's music player. Start with player_look."}),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let (text, bad) = match call(q["params"]["name"].as_str().unwrap_or_default(), &q["params"]["arguments"]) { Ok(t) => (t, false), Err(e) => (e, true) };
            json!({"content": [{"type": "text", "text": text}], "isError": bad})
        }
        m => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("There is no method {m}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub fn serve() {
    let (input, mut out) = (std::io::stdin().lock(), std::io::stdout());
    for line in input.split(b'\n') {
        let Ok(line) = line else { break };
        let line = String::from_utf8_lossy(&line);
        if line.trim().is_empty() { continue }
        if let Some(a) = answer(line.trim()) { if writeln!(out, "{a}").and_then(|_| out.flush()).is_err() { break } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speaks_the_protocol() {
        let a = answer(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#).unwrap();
        assert_eq!((a["id"].as_i64(), a["result"]["protocolVersion"].as_str()), (Some(1), Some("2025-06-18")));
        assert!(answer(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert_eq!(answer("}{").unwrap()["error"]["code"], -32700);
        assert_eq!(answer(r#"{"id":"q","method":"resources/read","params":{"uri":"file:///c:/"}}"#).unwrap()["error"]["code"], -32601);
        let names: Vec<String> = tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["player_look", "player_change", "player_do", "player_undo", "player_reset"]);
    }
    #[test]
    fn nothing_outside_the_build_is_reachable() {
        for (n, a) in [("read_file", json!({"path": "links.txt"})), ("player_do", json!({"run": ["exec calc"]})), ("player_do", json!({"run": ["start file:///c:/windows"]})), ("player_do", json!({"run": []})), ("player_do", json!({"run": "next"})), ("player_change", json!({"patch": {"token": 1}})), ("player_change", json!({}))] {
            assert!(call(n, &a).is_err(), "{n} {a}");
        }
        let g = guide().to_lowercase();
        for secret in ["oauth", "token", "cookie"] { assert!(!g.contains(secret)); }
    }
}
