//! Свои плейлисты. Живут рядом с плеером: SoundCloud не даёт сторонним программам менять плейлисты на сайте.
//! Песню можно положить и в плейлист из аккаунта: в плеере она встанет в его конец, а сам аккаунт не изменится.
use crate::{Choice, Found, RawTrack, State, lang::{t, tf}, log, prefs};
use slint::{ModelRc, VecModel};
use std::collections::{HashMap, HashSet};

pub const FILE: &str = "playlists.json";
const OWN: &str = "own:";
/// Больше в одном списке не бывает даже на SoundCloud.
const MOST: usize = 5000;

/// link пустой у своего плейлиста. Если он есть, то это добавка к плейлисту из аккаунта.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct List { pub key: String, pub name: String, pub link: String, pub tracks: Vec<RawTrack> }

#[derive(serde::Serialize, serde::Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Lists { pub all: Vec<List>, /// Ключи плейлистов, начиная с того, куда добавляли последним.
    pub recent: Vec<String> }

impl Lists {
    pub fn sane(mut self) -> Self {
        let mut met = HashSet::new();
        self.all.retain(|l| !l.key.is_empty() && met.insert(l.key.clone()));
        for l in &mut self.all { let mut met = HashSet::new(); l.tracks.retain(|t| !t.link.is_empty() && met.insert(t.link.clone())); l.tracks.truncate(MOST); }
        self.recent.truncate(20);
        self
    }
    pub fn at(&self, key: &str) -> Option<&List> { self.all.iter().find(|l| l.key == key) }
    /// Недавно выбранный плейлист поднимается наверх.
    fn touch(&mut self, key: &str) { self.recent.retain(|k| k != key); self.recent.insert(0, key.into()); self.recent.truncate(20); }
    fn free_key(&self, busy: impl Fn(&str) -> bool) -> String { (1..).map(|n| format!("{OWN}{n}")).find(|k| self.at(k).is_none() && !busy(k)).unwrap() }
    /// Название без повторов: «Новый плейлист», «Новый плейлист 2».
    fn free_name(&self, want: &str) -> String {
        let want: String = want.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(80).collect();
        let want = if want.is_empty() { t("New playlist").to_string() } else { want };
        let busy = |n: &str| self.all.iter().any(|l| l.link.is_empty() && l.name == n);
        if !busy(&want) { return want }
        (2..).map(|k| format!("{want} {k}")).find(|n| !busy(n)).unwrap()
    }
}

/// Что сейчас показывает всплывающее окошко.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Pop { #[default] None, /// Куда положить песню.
    Where(RawTrack), /// Действия с песней: список, номер, сама песня.
    Song(usize, RawTrack), Account, /// Имя нового плейлиста, и песня, с которой он начнётся.
    Name(Option<RawTrack>), Rename(usize), Models }

pub const KINDS: [i32; 7] = [0, 1, 2, 3, 4, 4, 5];

impl Pop { fn number(&self) -> i32 { KINDS[match self { Pop::None => 0, Pop::Where(_) => 1, Pop::Song(..) => 2, Pop::Account => 3, Pop::Name(_) => 4, Pop::Rename(_) => 5, Pop::Models => 6 }] } }

impl State {
    // ---------- окошко ----------

    pub fn pop(&mut self, what: Pop, title: &str, items: Vec<Choice>, at: (f32, f32)) {
        let Some(ui) = self.ui.upgrade().filter(|_| self.gate == 0) else { return };
        ui.set_pop_title(title.into());
        ui.set_pop_items(ModelRc::new(VecModel::from(items)));
        ui.set_pop_x(at.0);
        ui.set_pop_y(at.1);
        ui.set_pop_text(match &what { Pop::Rename(id) => self.all[*id].row.title.clone(), _ => "".into() });
        // Одинаковый вид подряд тоже должен открыться заново.
        ui.set_pop(0);
        ui.set_pop(what.number());
        self.popped = what;
    }
    pub fn unpop(&mut self) { self.popped = Pop::None; if let Some(ui) = self.ui.upgrade() { ui.set_pop(0); } }

    /// Плейлисты, в которые можно добавлять: свои и те из аккаунта, что принадлежат пользователю. Недавние первыми.
    pub fn targets(&self) -> Vec<(String, String, usize)> {
        let mut out: Vec<(String, String, usize)> = vec![];
        for l in self.lists.all.iter().filter(|l| l.link.is_empty()) { if let Some(&id) = self.known.get(&l.key) { out.push((l.key.clone(), l.name.clone(), id)); } }
        let me = self.ui.upgrade().map(|u| u.get_user().to_string()).unwrap_or_default();
        for &id in self.account.iter().filter(|(t, _)| *t == crate::api::PLAYLISTS).flat_map(|(_, l)| l) {
            let f = &self.all[id].found;
            if !me.is_empty() && f.author == me { out.push((f.link.clone(), self.all[id].row.title.to_string(), id)); }
        }
        out.sort_by_key(|(k, ..)| self.lists.recent.iter().position(|r| r == k).unwrap_or(usize::MAX));
        out
    }

    fn holds(&self, key: &str, id: usize, link: &str) -> bool { self.lists.at(key).is_some_and(|l| l.tracks.iter().any(|x| x.link == link)) || self.all[id].found.tracks.as_ref().is_some_and(|l| l.iter().any(|x| x.link == link)) }

    /// Окошко «Куда добавить» рядом с кнопкой, которую нажали.
    pub fn ask_where(&mut self, song: RawTrack, at: (f32, f32)) {
        if song.link.is_empty() { return }
        let mut items = vec![Choice { title: t("New playlist").into(), icon: "M12 5v14 M5 12h14".into(), ..Default::default() }];
        for (key, name, id) in self.targets() {
            let row = &self.all[id].row;
            items.push(Choice { title: name.into(), note: row.note.clone(), art: row.thumb.clone(), has_art: row.has_thumb, on: self.holds(&key, id, &song.link), ..Default::default() });
        }
        let ids: Vec<usize> = self.targets().iter().map(|x| x.2).collect();
        for id in ids { self.thumb(id); }
        let title = song.title.clone();
        self.pop(Pop::Where(song), &title, items, at);
    }

    pub fn pop_pick(&mut self, i: usize) {
        match self.popped.clone() {
            Pop::Where(song) => {
                if i == 0 { let at = self.pop_at(); return self.pop(Pop::Name(Some(song)), t("New playlist"), vec![], at) }
                let Some((key, name, id)) = self.targets().get(i - 1).cloned() else { return };
                self.unpop();
                if self.holds(&key, id, &song.link) { self.take_out(&key, &name, &song) } else { self.put_in(&key, &name, song) }
            }
            Pop::Song(id, song) => {
                let at = self.pop_at();
                // Список действий зависит от открытого окошка, поэтому сначала выбор, потом закрытие.
                let act = self.song_acts(id).get(i).copied();
                self.unpop();
                match act {
                    Some("next") => if let Some(k) = self.index_of(id, &song.link) { self.enqueue(id, k) },
                    Some("add") => self.ask_where(song, at),
                    Some("out") => { let l = &self.all[id].found; let (key, name) = (l.link.clone(), self.all[id].row.title.to_string()); self.take_out(&key, &name, &song) }
                    Some("artist") => { let link = format!("https://soundcloud.com/{}", song.by); let id = self.insert(Found { link, name: song.artist.clone(), cover: song.avatar.clone(), ..Default::default() }); self.open_alone(id); }
                    _ => {}
                }
            }
            Pop::Account => { self.unpop(); if i == 0 { self.refresh() } else { self.sign_out() } }
            Pop::Models => { self.unpop(); self.pick_model(i) }
            _ => {}
        }
    }

    fn pop_at(&self) -> (f32, f32) { self.ui.upgrade().map_or((0.0, 0.0), |u| (u.get_pop_x(), u.get_pop_y())) }

    pub fn pop_name(&mut self, name: &str) {
        match self.popped.clone() {
            Pop::Name(song) => { self.unpop(); self.create(name, song.into_iter().collect()); }
            Pop::Rename(id) => { self.unpop(); self.rename(id, name) }
            _ => {}
        }
    }

    fn song_acts(&self, id: usize) -> Vec<&'static str> {
        let link = &self.all[id].found.link;
        let mut a = vec!["next", "add"];
        // Убрать можно только то, что лежит в самом плеере.
        let inside = match &self.popped { Pop::Song(_, s) => self.lists.at(link).is_some_and(|l| l.tracks.iter().any(|x| x.link == s.link)) || link == crate::COLLECTED, _ => false };
        if inside { a.push("out"); }
        if matches!(&self.popped, Pop::Song(_, s) if !s.by.is_empty()) { a.push("artist"); }
        a
    }

    /// Правая кнопка на песне.
    pub fn song_menu(&mut self, id: usize, i: usize, at: (f32, f32)) {
        let Some(song) = self.track(id, i).filter(|s| !s.blocked).cloned() else { return };
        if self.gate == 0 { self.popped = Pop::Song(id, song.clone()); }
        let line = |a: &str| match a {
            "next" => (t("Play next"), "M4 6h11 M4 12h7 M4 18h7 M15 11l6 4-6 4z"),
            "add" => (t("Add to playlist"), "M12 5v14 M5 12h14"),
            "out" => (t("Remove from this playlist"), "M5 12h14"),
            _ => (t("Go to artist"), "M16 8a4 4 0 1 1-8 0a4 4 0 1 1 8 0z M4 21c0-4 3.500-6.500 8-6.500s8 2.500 8 6.500"),
        };
        let items = self.song_acts(id).into_iter().map(line).map(|(title, icon)| Choice { title: title.into(), icon: icon.into(), ..Default::default() }).collect();
        self.pop(Pop::Song(id, song.clone()), &song.title, items, at);
    }

    pub fn account_menu(&mut self, at: (f32, f32)) {
        let Some(ui) = self.ui.upgrade() else { return };
        let line = |title: &'static str, icon: &str| Choice { title: title.into(), icon: icon.into(), ..Default::default() };
        let items = vec![line(t("Refresh"), "M20 5v5h-5 M19.5 10A8 8 0 1 0 20 14"), line(t("Sign out"), "M14 4h5v16h-5 M4 12h11 M11 8l4 4-4 4")];
        self.pop(Pop::Account, &ui.get_user(), items, at);
    }

    // ---------- изменения ----------

    fn index_of(&self, id: usize, link: &str) -> Option<usize> { self.all[id].found.tracks.as_ref()?.iter().position(|x| x.link == link) }

    pub fn save_lists(&mut self) { if !prefs::write(FILE, &self.lists) { self.say(t("Could not save the playlists. Check the free space on the disk")) } }

    /// Кладёт песню в плейлист. Один и тот же трек дважды не попадает.
    pub fn put_in(&mut self, key: &str, name: &str, song: RawTrack) {
        let id = self.known.get(key).copied();
        if id.is_some_and(|id| self.holds(key, id, &song.link)) { return self.say(&tf("Already in the playlist: {}", &[&name])) }
        if self.lists.at(key).is_none() { self.lists.all.push(List { key: key.into(), name: name.into(), link: if key.starts_with(OWN) { String::new() } else { key.into() }, tracks: vec![] }); }
        let l = self.lists.all.iter_mut().find(|l| l.key == key).unwrap();
        if l.tracks.len() >= MOST { return self.say(t("This playlist is full. Create a new one")) }
        l.tracks.push(song.clone());
        self.lists.touch(key);
        self.save_lists();
        if let Some(id) = id { if let Some(mut all) = self.all[id].found.tracks.clone() { all.push(song.clone()); self.relist(id, all); } }
        self.last_put = Some(song);
        self.say_with(&tf("Added to the playlist: {}", &[&name]), t("Change"));
    }

    fn take_out(&mut self, key: &str, name: &str, song: &RawTrack) {
        if key == crate::COLLECTED { return self.collect_track(song.clone()) }
        let mine = self.lists.all.iter_mut().find(|l| l.key == key).filter(|l| l.tracks.iter().any(|x| x.link == song.link));
        // Песня пришла из самого аккаунта, отсюда её не убрать.
        let Some(l) = mine else { return self.say(&tf("Already in the playlist: {}", &[&name])) };
        l.tracks.retain(|x| x.link != song.link);
        self.lists.all.retain(|l| l.link.is_empty() || !l.tracks.is_empty());
        self.save_lists();
        if let Some(&id) = self.known.get(key) { if let Some(all) = self.all[id].found.tracks.clone() { self.relist(id, all.into_iter().filter(|x| x.link != song.link).collect()); } }
        self.say(&tf("Removed from the playlist: {}", &[&name]));
    }

    /// Песня, которая играет, одним нажатием летит в плейлист, куда добавляли последним. Если такого ещё нет, спросим.
    pub fn quick_add(&mut self) {
        let Some(song) = self.current() else { return self.say(t("Turn on a track first")) };
        let last = self.lists.recent.first().and_then(|k| self.targets().into_iter().find(|x| x.0 == *k));
        match last {
            Some((key, name, _)) => self.put_in(&key, &name, song),
            // В полоске окошку не развернуться: песня ложится в «Избранное».
            None if self.middle().1 < 100.0 => if self.collected.iter().any(|c| c.link == song.link) { self.say(t("Already in Favorites")) } else { self.collect_track(song) },
            None => { let at = self.middle(); self.ask_where(song, at) }
        }
    }

    pub fn current(&self) -> Option<RawTrack> { self.playing.and_then(|(id, i)| self.track(id, i)).cloned() }

    pub fn create(&mut self, name: &str, tracks: Vec<RawTrack>) {
        let (key, name) = (self.lists.free_key(|k| self.known.contains_key(k)), self.lists.free_name(name));
        self.lists.all.insert(0, List { key: key.clone(), name: name.clone(), link: String::new(), tracks });
        self.lists.touch(&key);
        self.save_lists();
        self.show_lists();
        self.rebuild_mine();
        self.say(&tf("Playlist created: {}", &[&name]));
    }

    fn rename(&mut self, id: usize, name: &str) {
        let key = self.all[id].found.link.clone();
        if name.trim().is_empty() || self.all[id].row.title.as_str() == name.trim() { return }
        let name = self.lists.free_name(name);
        let Some(l) = self.lists.all.iter_mut().find(|l| l.key == key) else { return };
        l.name = name.clone();
        self.save_lists();
        self.all[id].found.name = name.clone();
        self.edit(id, |s| s.title = name.as_str().into());
        self.say(&tf("New name: {}", &[&name]));
    }

    /// Удалённый плейлист можно вернуть кнопкой прямо в сообщении.
    pub fn delete_list(&mut self, id: usize) {
        let key = self.all[id].found.link.clone();
        let Some(at) = self.lists.all.iter().position(|l| l.key == key) else { return };
        let gone = self.lists.all.remove(at);
        let name = gone.name.clone();
        self.deleted = Some((at, gone));
        self.save_lists();
        self.leave(id);
        self.rebuild_mine();
        self.say_with(&tf("Playlist deleted: {}", &[&name]), t("Undo"));
    }

    fn undelete(&mut self) {
        let Some((at, l)) = self.deleted.take() else { return };
        let at = at.min(self.lists.all.len());
        if self.lists.at(&l.key).is_none() { self.lists.all.insert(at, l); }
        self.save_lists();
        self.show_lists();
        self.rebuild_mine();
        self.say(t("The playlist is back"));
    }

    /// Кнопка в сообщении: вернуть удалённое или положить песню в другой плейлист.
    pub fn message_action(&mut self) {
        if self.deleted.is_some() { return self.undelete() }
        let Some(song) = self.last_put.take() else { return };
        if self.middle().1 < 100.0 { if let Some(ui) = self.ui.upgrade() { ui.invoke_fit(0); } }
        let (x, y) = self.middle();
        self.ask_where(song, (x, 2.0 * y - 180.0));
    }

    /// Свои плейлисты как обложки.
    pub fn show_lists(&mut self) {
        // Самый новый плейлист стоит первым.
        for l in self.lists.all.clone().into_iter().filter(|l| l.link.is_empty()) {
            let cover = l.tracks.iter().map(|x| x.art.clone()).find(|a| !a.is_empty()).unwrap_or_default();
            if self.known.contains_key(&l.key) { continue }
            let id = self.insert(Found { link: l.key, name: l.name, cover, tracks: Some(l.tracks), ..Default::default() });
            self.edit(id, |s| s.own = true);
        }
    }

    /// Песни из аккаунта плюс то, что добавлено в плеере.
    pub fn merged(&self, link: &str, mut tracks: Vec<RawTrack>) -> Vec<RawTrack> {
        let Some(l) = self.lists.all.iter().find(|l| !l.link.is_empty() && l.link == link) else { return tracks };
        let had: HashSet<String> = tracks.iter().map(|x| x.link.clone()).collect();
        tracks.extend(l.tracks.iter().filter(|x| !had.contains(&x.link)).cloned());
        tracks
    }

    /// Список изменился, но музыка продолжается: играющее, очередь и порядок переезжают на новые номера.
    pub fn relist(&mut self, id: usize, tracks: Vec<RawTrack>) {
        let old: Vec<String> = self.all[id].found.tracks.iter().flatten().map(|x| x.link.clone()).collect();
        let spot = self.playing.filter(|p| p.0 == id).map(|p| p.1);
        let song = spot.and_then(|i| self.track(id, i)).cloned();
        let place: HashMap<&str, usize> = tracks.iter().enumerate().map(|(i, x)| (x.link.as_str(), i)).collect();
        // Одна и та же песня может стоять в списке дважды: сначала верим номеру, потом ссылке.
        let to = |i: usize| old.get(i).and_then(|l| if tracks.get(i).is_some_and(|t| t.link == *l) { Some(i) } else { place.get(l.as_str()).copied() });
        self.queue = self.queue.iter().filter_map(|&(q, i)| if q == id { to(i).map(|i| (q, i)) } else { Some((q, i)) }).collect();
        self.eager = self.eager.and_then(|(q, i)| if q == id { to(i).map(|i| (q, i)) } else { Some((q, i)) });
        let mut first = None;
        if let Some(d) = self.deck.as_mut().filter(|d| d.id == id) {
            let stood = d.order.get(d.at).copied();
            // Если убрали ту песню, на которой стоим, продолжим со следующей за ней.
            let (mut order, mut met, mut before) = (vec![], HashSet::new(), 0);
            for (k, &i) in d.order.iter().enumerate() { if let Some(n) = to(i) { if met.insert(n) { order.push(n); if k <= d.at { before = order.len(); } } } }
            order.extend((0..tracks.len()).filter(|i| !met.contains(i)));
            d.at = before.saturating_sub(1);
            if before == 0 && stood.is_some_and(|s| to(s).is_none()) { first = order.first().copied(); }
            d.order = order;
            if d.order.is_empty() { self.deck = None; }
        }
        let now = spot.and_then(&to);
        drop(place);
        let cover = tracks.iter().map(|x| x.art.clone()).find(|a| !a.is_empty()).unwrap_or_default();
        self.fill(id, tracks);
        if self.all[id].found.cover.is_empty() && !cover.is_empty() { self.all[id].found.cover = cover; if self.on_screen(id) { self.thumb(id); } }
        if let Some(song) = song {
            // Песню убрали из списка прямо во время игры: она доиграет сама по себе.
            let at = match now { Some(i) => (id, i), None => (self.insert(Found { link: "alone:".into(), name: song.title.clone(), cover: song.art.clone(), tracks: Some(vec![song]), ..Default::default() }), 0) };
            self.playing = Some(at);
            if let Some(ui) = self.ui.upgrade() { ui.set_playing_shelf(at.0 as i32); ui.set_playing_track(at.1 as i32); }
            if let Some(i) = first.filter(|_| now.is_none()) { self.queue.push_front((id, i)); }
            self.look_ahead();
            self.ready_next();
        }
    }

    /// Плитка «Новый плейлист» в «Моей музыке».
    pub fn plus_card(&mut self) -> usize {
        if let Some(id) = self.plus { return id }
        let id = self.insert(Found { link: "new:".into(), name: t("New playlist").into(), tracks: Some(vec![]), ..Default::default() });
        self.edit(id, |s| { s.plus = true; s.note = "".into(); });
        self.plus = Some(id);
        id
    }
}

/// Файл мог испортиться: откладываем его в сторону, чтобы песни не пропали, и начинаем с чистого.
pub fn load() -> Lists {
    let path = prefs::beside(FILE);
    let Ok(raw) = std::fs::read(&path) else { return Lists::default() };
    match serde_json::from_slice::<Lists>(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)) {
        Ok(l) => l.sane(),
        Err(e) => { log(format!("playlists: {e}")); let _ = std::fs::copy(&path, prefs::beside("playlists.broken.json")); Lists::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(n: u64) -> RawTrack { RawTrack { id: n, title: format!("t{n}"), link: format!("https://soundcloud.com/a/{n}"), ..Default::default() } }
    #[test]
    fn hand_edited_file_is_repaired() {
        let l: Lists = serde_json::from_str(r#"{"all": [{"key": "own:1", "name": "A"}, {"key": "own:1"}, {"key": ""}, {"key": "own:2", "tracks": [{"link": "x"}, {"link": "x"}, {"link": ""}]}], "extra": 5}"#).unwrap();
        let l = l.sane();
        assert_eq!((l.all.len(), l.at("own:2").unwrap().tracks.len(), l.free_key(|k| k == "own:3").as_str()), (2, 1, "own:4"));
        assert_eq!(l.clone().sane(), l);
    }
    #[test]
    fn names_never_repeat() {
        let mut l = Lists::default();
        for want in ["Ночь", "Ночь 2", "Ночь 3"] { let n = l.free_name("  Ночь \n"); assert_eq!(n, want); l.all.push(List { key: l.free_key(|_| false), name: n, ..Default::default() }); }
        assert_eq!(l.free_name(" \t "), "New playlist");
        assert_eq!(l.free_name(&"я".repeat(500)).chars().count(), 80);
    }
    #[test]
    fn recent_goes_first() {
        let mut l = Lists::default();
        for k in ["a", "b", "a", "c"] { l.touch(k); }
        assert_eq!(l.recent, ["c", "a", "b"]);
        let _ = song(1);
    }
}
