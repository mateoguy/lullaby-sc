//! Настройки рядом с программой.
use crate::{backdrop::Kind, layout::Spot};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub volume: f32, pub backdrop: Kind, pub shade: f32, pub shuffle: bool, pub repeat: i32, pub radio: bool, pub light: bool, pub pulse: bool,
    /// Свои картинки и видео для фона.
    pub media: Vec<PathBuf>,
    /// Папки, где нашлись обои Wallpaper Engine. Пусто: не подключён.
    pub engine: Vec<PathBuf>,
    pub window: Option<(i32, i32, u32, u32)>, pub maximized: bool,
    /// Пусто: как в Windows.
    pub lang: String,
    /// Снег и ёлка: None значит «сами под Новый год».
    pub snow: Option<bool>,
    /// Сколько снежинок и насколько они плотные.
    pub snowfall: f32, pub snow_density: f32,
    /// Поверх других окон; жить ли в фоне, когда окно свёрнуто.
    pub on_top: bool, pub behind: bool,
    /// Табличку про Wallpaper Engine уже показали.
    pub guided: bool,
    /// Каким новым кнопкам раскладку уже научили.
    pub known: u32,
    /// В прошлый раз вход был: экран входа при запуске не мелькает.
    pub member: bool,
    /// Помощник: кто выбран, адрес своего сервиса и модель каждого. Ключей здесь нет, они в хранилище Windows.
    pub brain: String, pub brain_address: String, pub models: BTreeMap<String, String>,
    /// Раскладка из прошлой версии, теперь она живёт в сборке.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layout: Vec<Spot>,
}

impl Default for Prefs {
    fn default() -> Self { Self { volume: 0.45, backdrop: Kind::Glow, shade: 0.35, shuffle: false, repeat: 0, radio: true, light: false, pulse: true, media: vec![], engine: vec![], window: None, maximized: false, lang: String::new(), snow: None, snowfall: 0.5, snow_density: 0.5, on_top: false, behind: true, guided: false, known: 0, member: false, brain: String::new(), brain_address: String::new(), models: BTreeMap::new(), layout: vec![] } }
}

impl Prefs {
    /// Файл могли править руками: возвращаем числа в границы.
    pub fn sane(mut self) -> Self {
        let fix = |v: f32, d: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
        (self.volume, self.shade, self.repeat) = (fix(self.volume, 0.45), fix(self.shade, 0.35), self.repeat.clamp(0, 2));
        (self.snowfall, self.snow_density) = (fix(self.snowfall, 0.5), fix(self.snow_density, 0.5));
        self.media.truncate(200);
        self
    }
}

/// Файл рядом с программой.
pub fn beside(name: &str) -> PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).unwrap_or_else(|| name.into()) }

pub fn read<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> { serde_json::from_str(std::fs::read_to_string(beside(name)).ok()?.trim_start_matches('\u{feff}')).ok() }

/// Сначала пишем рядом, потом подменяем: если свет погаснет посреди записи, старый файл останется целым.
pub fn write<T: serde::Serialize>(name: &str, value: &T) -> bool {
    let (to, new) = (beside(name), beside(&format!("{name}.{}.new", std::process::id())));
    let ok = serde_json::to_string_pretty(value).ok().and_then(|s| std::fs::write(&new, s).ok()).is_some()
        // Файл на миг может держать антивирус или другой процесс.
        && (0..5).any(|i| { if i > 0 { std::thread::sleep(std::time::Duration::from_millis(20)); } std::fs::rename(&new, &to).is_ok() });
    if !ok { let _ = std::fs::remove_file(&new); }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hand_edited_settings_are_repaired() {
        let p: Prefs = serde_json::from_str(r#"{"volume": 55, "shade": -3, "repeat": 9, "unknown": 1}"#).unwrap();
        let p = p.sane();
        assert_eq!((p.volume, p.shade, p.repeat, p.radio), (1.0, 0.0, 2, true));
        assert!(serde_json::from_str::<Prefs>("[]").unwrap() == Prefs::default(), "пустой список читается как обычные настройки");
        for bad in ["", "{", "{\"volume\":\"loud\"}"] { assert!(serde_json::from_str::<Prefs>(bad).is_err()); }
    }
}
