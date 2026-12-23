//! Видеообои Wallpaper Engine. Папку показывает сам пользователь. Файлы только читаются на месте: ничего не копируется и не меняется.
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Wallpaper { pub title: String, pub file: PathBuf, pub preview: PathBuf }

/// Что нашлось: видео и сколько обоев другого вида (их умеет рисовать только сам Wallpaper Engine).
#[derive(Default, Debug)]
pub struct Found { pub videos: Vec<Wallpaper>, pub other: usize, pub roots: Vec<PathBuf> }

const APP: &str = "steamapps/workshop/content/431960";

/// Адрес папки, как его вставляют люди: с кавычками, пробелами, `file:///` или косыми в другую сторону.
pub fn address(text: &str) -> Option<PathBuf> {
    let s = text.trim().trim_matches(['"', '\'', '«', '»', '“', '”']).trim();
    let s = s.strip_prefix("file:///").map(|r| r.replace("%20", " ")).unwrap_or_else(|| s.to_string()).replace('/', "\\");
    let p = PathBuf::from(s);
    // Показали файл внутри папки: берём саму папку.
    let p = if p.is_file() { p.parent()?.to_path_buf() } else { p };
    p.is_absolute().then_some(p)
}

/// Пользователь показал папку. Подойдёт любая: Steam, steamapps, сам Wallpaper Engine, папка обоев или одни обои.
pub fn from_folder(dir: &Path) -> Found {
    let mut roots = places(dir);
    for up in dir.ancestors().skip(1).take(5) { roots.extend(places(up)); }
    for near in ["workshop/content/431960", "content/431960", "431960", "projects/myprojects"] { roots.push(dir.join(near)); }
    if dir.join("project.json").is_file() { if let Some(up) = dir.parent() { roots.push(up.into()); } } else { roots.push(dir.into()); }
    collect(roots)
}

fn places(lib: &Path) -> Vec<PathBuf> { vec![lib.join(APP), lib.join("steamapps/common/wallpaper_engine/projects/myprojects")] }

pub fn collect(roots: Vec<PathBuf>) -> Found {
    let mut out = Found::default();
    let mut seen = std::collections::HashSet::new();
    for r in roots {
        let Ok(key) = r.canonicalize() else { continue };
        if !seen.insert(key) { continue }
        let before = out.videos.len() + out.other;
        for d in std::fs::read_dir(&r).into_iter().flatten().flatten().take(20_000) {
            match project(&d.path()) { Some(Some(w)) => if !out.videos.iter().any(|v| v.file == w.file) { out.videos.push(w) }, Some(None) => out.other += 1, None => {} }
        }
        if out.videos.len() + out.other > before { out.roots.push(r); }
    }
    out.videos.sort_by_key(|w| w.title.to_lowercase());
    out
}

/// None: это не обои. Some(None): обои, но не видео или файл пропал.
fn project(dir: &Path) -> Option<Option<Wallpaper>> {
    let raw = std::fs::read(dir.join("project.json")).ok().filter(|r| r.len() < 4 << 20)?;
    let raw = String::from_utf8_lossy(&raw);
    let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let inside = |n: &str| { let p = Path::new(n); (!n.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))).then(|| dir.join(p)) };
    if !v["type"].as_str().unwrap_or_default().eq_ignore_ascii_case("video") { return Some(None) }
    let Some(file) = v["file"].as_str().and_then(inside).filter(|f| f.is_file()) else { return Some(None) };
    let title = v["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(crate::lang::t("Untitled")).to_string();
    Some(Some(Wallpaper { title, file, preview: v["preview"].as_str().and_then(inside).unwrap_or_else(|| dir.join("preview.jpg")) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(p: &Path, s: impl AsRef<[u8]>) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, s).unwrap(); }

    #[test]
    fn finds_videos_from_any_folder() {
        let t = std::env::temp_dir().join(format!("walls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let lib = t.join("Игры на диске");
        let c = lib.join(APP);
        put(&c.join("1/project.json"), "\u{feff}{\"type\":\"Video\",\"file\":\"a b.mp4\",\"title\":\" Море \",\"preview\":\"p.gif\"}");
        put(&c.join("1/a b.mp4"), "x");
        put(&c.join("2/project.json"), r#"{"type":"scene","file":"scene.json"}"#);
        put(&c.join("3/project.json"), r#"{"type":"video","file":"..\\..\\secret.mp4","title":"x"}"#);
        put(&c.join("4/project.json"), "{ битый");
        put(&c.join("5/project.json"), r#"{"type":"video","file":"нет.mp4"}"#);
        put(&c.join("6/project.json"), [0xff, 0xfe, 0x00]);
        put(&c.join("7/project.json"), r#"{"type":5,"file":[]}"#);
        put(&c.join("просто.txt"), "x");
        put(&lib.join("steamapps/common/wallpaper_engine/projects/myprojects/m/project.json"), r#"{"type":"video","file":"m.webm"}"#);
        put(&lib.join("steamapps/common/wallpaper_engine/projects/myprojects/m/m.webm"), "x");
        for d in [lib.clone(), lib.join("steamapps"), lib.join("steamapps/common/wallpaper_engine"), c.clone(), c.join("1"), lib.join("steamapps/workshop")] {
            let f = from_folder(&d);
            assert_eq!(f.videos.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["Untitled", "Море"], "{d:?}");
            assert_eq!(f.other, 4, "{d:?}");
            assert_eq!(collect(f.roots.clone()).videos, f.videos, "по запомненным папкам находится то же самое");
        }
        for d in [t.join("нет такой"), t.join("Игры на диске/steamapps/workshop/content/431960/2/глубже")] { let _ = from_folder(&d); }
        assert!(from_folder(&t.join("пусто")).videos.is_empty());
        std::fs::remove_dir_all(&t).unwrap();
    }
    #[test]
    fn understands_pasted_addresses() {
        for t in ["C:\\Windows", " \"C:\\Windows\" ", "C:/Windows", "file:///C:/Windows", "«C:\\Windows»"] { assert_eq!(address(t), Some(PathBuf::from("C:\\Windows")), "{t}"); }
        assert_eq!(address("C:\\Windows\\explorer.exe"), Some(PathBuf::from("C:\\Windows")));
        for t in ["", "  ", "привет", "wallpaper_engine", "\"\"", "https://store.steampowered.com"] { assert_eq!(address(t), None, "{t}"); }
    }
}
