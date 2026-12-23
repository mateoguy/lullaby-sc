//! Раскладка интерфейса: окно поделено на квадратные клетки, каждый блок занимает целые клетки.
//! Блоки живут по краям окна, середина всегда остаётся музыке. Наложений и дублей не бывает по построению.
use crate::{Part, lang::t};
use serde::{Deserialize, Serialize};

/// Поля окна. Бока ровно такие, чтобы края блоков стояли на одной линии с заголовками полок.
const PAD: f32 = 10.0;
const EDGE: f32 = 24.0;

pub const ALL: [Part; 27] = [
    Part::Wave, Part::Search, Part::Tabs, Part::Now, Part::Volume, Part::Time, Part::Account, Part::Play, Part::Prev, Part::Next,
    Part::Shuffle, Part::Repeat, Part::Look, Part::Add, Part::Paste, Part::Full, Part::Sleep, Part::Scene, Part::Refresh, Part::Heart,
    Part::Helper, Part::User1, Part::User2, Part::User3, Part::User4, Part::User5, Part::User6,
];

pub const OWN: [Part; 6] = [Part::User1, Part::User2, Part::User3, Part::User4, Part::User5, Part::User6];
/// Номер своей кнопки.
pub fn own(p: Part) -> Option<usize> { OWN.iter().position(|o| *o == p) }

/// Какой вид принимает плеер в окне такого размера.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    /// Обычное окно: блоки по краям, музыка в середине.
    Wide,
    /// Узкий столбик, например на втором мониторе. У него своя раскладка.
    Column,
    /// Низкая полоска или маленький квадрат: только то, что играет.
    Mini,
}
pub const LOW: f32 = 440.0;
pub const THIN: f32 = 720.0;
pub fn form(w: f32, h: f32) -> Form { if h < LOW { Form::Mini } else if w < THIN { Form::Column } else { Form::Wide } }

pub fn name(p: Part) -> &'static str {
    t(match p {
        Part::Wave => "Waveform", Part::Search => "Search", Part::Tabs => "Sections", Part::Now => "Now playing", Part::Volume => "Volume", Part::Time => "Time",
        Part::Account => "Account", Part::Play => "Play", Part::Prev => "Previous track", Part::Next => "Next track", Part::Shuffle => "Shuffle", Part::Repeat => "Repeat",
        Part::Look => "Settings", Part::Add => "Add to playlist", Part::Paste => "Paste a link", Part::Full => "Full screen", Part::Sleep => "Sleep timer", Part::Scene => "Change background", Part::Refresh => "Refresh", Part::Heart => "Favorites", Part::Helper => "Assistant",
        _ => "Your button",
    })
}

/// К какому краю привязан блок. Благодаря этому раскладка переживает любой размер окна.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Side { Start, Middle, End }
use Side::*;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Spot { pub part: Part, pub h: Side, pub dx: i32, pub v: Side, pub dy: i32 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place { pub part: Part, pub x: i32, pub y: i32, pub w: i32 }

/// top, bottom и side: сколько строк и столбцов у краёв отдано блокам.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grid { pub w: f32, pub h: f32, pub cols: i32, pub rows: i32, pub cell: f32, pub narrow: bool, edge: f32, pub top: i32, pub bottom: i32, side: i32 }

impl Grid {
    /// Столбцов всегда нечётное число, чтобы у окна была настоящая средняя клетка.
    pub fn new(w: f32, h: f32) -> Self {
        let narrow = form(w, h) == Form::Column;
        let (top, bottom, side) = if narrow { (2, 4, 0) } else { (2, 3, 2) };
        let (cols, cell, edge) = if narrow {
            let usable = w - 16.0;
            let cols = (((usable / 38.0) as i32 - 1) / 2 * 2 + 1).max(3);
            let cell = (usable / cols as f32).min(56.0).min((h - 2.0 * PAD) / 9.5);
            (cols, cell, (w - cell * cols as f32) / 2.0)
        } else {
            let usable = (w - 2.0 * EDGE).max(1.0);
            let cols = (((usable / 48.0 - 1.0) / 2.0).round() as i32 * 2 + 1).max(15);
            (cols, usable / cols as f32, EDGE)
        };
        Self { w, h, cols, rows: (((h - 2.0 * PAD) / cell) as i32).max(top + bottom + if narrow { 1 } else { 3 }), cell, narrow, edge, top, bottom, side }
    }
    /// Ширина блока в клетках. Высота у всех одна клетка.
    pub fn width(&self, p: Part) -> i32 {
        let n = match p {
            Part::Wave => self.cols,
            Part::Tabs if self.narrow && self.cols < 7 => 2,
            Part::Search if self.narrow && self.cols < 7 => self.cols,
            Part::Volume if self.narrow && self.cols < 5 => 1,
            Part::Search | Part::Tabs => 5, Part::Now | Part::Volume => 3, Part::Time | Part::Account => 2, _ => 1,
        };
        n.min(self.cols)
    }
    /// Левый верхний угол клетки. Верх отсчитывается от верха окна, низ от низа: лишние точки уходят в середину.
    pub fn at(&self, x: i32, y: i32) -> (f32, f32) {
        (self.edge + x as f32 * self.cell, if y < self.rows / 2 { PAD + y as f32 * self.cell } else { self.h - PAD - (self.rows - y) as f32 * self.cell })
    }
    fn legal(&self, x: i32, y: i32, w: i32) -> bool {
        x >= 0 && y >= 0 && x + w <= self.cols && y < self.rows
            && (y < self.top || y >= self.rows - self.bottom || (w == 1 && (x < self.side || x >= self.cols - self.side)))
    }
    fn cells(&self, w: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
        (0..self.rows).flat_map(move |y| (0..self.cols).map(move |x| (x, y))).filter(move |&(x, y)| self.legal(x, y, w))
    }
    /// Ближайшая разрешённая клетка к точке, где держат блок (центр блока).
    pub fn nearest(&self, p: Part, cx: f32, cy: f32) -> (i32, i32) {
        let w = self.width(p);
        let half = self.cell / 2.0;
        self.cells(w).min_by(|&a, &b| {
            let d = |(x, y): (i32, i32)| { let (px, py) = self.at(x, y); (px + w as f32 * half - cx).powi(2) + (py + half - cy).powi(2) };
            d(a).total_cmp(&d(b))
        }).unwrap_or((0, 0))
    }
    pub fn free_cells(&self) -> Vec<(i32, i32)> { self.cells(1).collect() }
}

fn place(s: &Spot, g: &Grid) -> Place {
    let w = g.width(s.part);
    let x = match s.h { Start => s.dx, Middle => g.cols / 2 + s.dx, End => g.cols - w - s.dx };
    let y = match s.v { Start => s.dy, Middle => g.rows / 2 + s.dy, End => g.rows - 1 - s.dy };
    Place { part: s.part, x: x.clamp(0, (g.cols - w).max(0)), y: y.clamp(0, g.rows - 1), w }
}

pub fn anchor(p: &Place, g: &Grid) -> Spot {
    let mid = p.x as f32 + p.w as f32 / 2.0;
    let third = g.cols as f32 / 3.0;
    let (h, dx) = if p.w == g.cols || mid < third { (Start, p.x) } else if mid > 2.0 * third { (End, g.cols - p.w - p.x) } else { (Middle, p.x - g.cols / 2) };
    let (v, dy) = if p.y < g.top { (Start, p.y) } else if p.y >= g.rows - g.bottom { (End, g.rows - 1 - p.y) } else { (Middle, p.y - g.rows / 2) };
    Spot { part: p.part, h, dx, v, dy }
}

fn hit(a: &Place, x: i32, y: i32, w: i32) -> bool { a.y == y && a.x < x + w && x < a.x + a.w }

/// Раздаёт места. Тот, кого держат, садится первым, остальные остаются у себя, а кому не хватило места, отходят в ближайшее свободное.
pub fn solve(spots: &[Spot], g: &Grid, held: Option<(Part, (i32, i32))>) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if let Some((part, (x, y))) = held { out.push(Place { part, x, y, w: g.width(part) }); }
    let mut want: Vec<Place> = spots.iter().filter(|s| held.is_none_or(|h| h.0 != s.part)).map(|s| place(s, g)).collect();
    want.sort_by_key(|p| std::cmp::Reverse(p.w));
    let mut moved = vec![];
    for p in want {
        if g.legal(p.x, p.y, p.w) && !out.iter().any(|o| hit(o, p.x, p.y, p.w)) { out.push(p) } else { moved.push(p) }
    }
    for p in moved {
        let far = |&(x, y): &(i32, i32)| (x - p.x).pow(2) * 10 + (y - p.y).pow(2) * 26;
        // Если места совсем нет (крошечное окно), блок просто не показывается, но из раскладки не пропадает.
        if let Some((x, y)) = g.cells(p.w).filter(|&(x, y)| !out.iter().any(|o| hit(o, x, y, p.w))).min_by_key(far) { out.push(Place { x, y, ..p }) }
    }
    out
}

/// «Что играет» растягивается вправо, пока рядом пусто, чтобы длинные названия были видны.
pub fn stretch(p: &Place, all: &[Place], g: &Grid) -> i32 {
    let mut w = p.w;
    if p.part == Part::Now { let most = if g.narrow { g.cols } else { 9 }; while w < most && p.x + w < g.cols && !all.iter().any(|o| hit(o, p.x + w, p.y, 1)) { w += 1; } }
    w
}

/// Сколько места остаётся музыке: x, y, ширина, высота.
pub fn stage(all: &[Place], g: &Grid) -> (f32, f32, f32, f32) {
    let side = |p: &&Place| p.y >= g.top && p.y < g.rows - g.bottom;
    let l = all.iter().filter(side).filter(|p| p.x < g.side).map(|p| p.x + 1).max().unwrap_or(0);
    let r = all.iter().filter(side).filter(|p| p.x >= g.cols - g.side).map(|p| g.cols - p.x).max().unwrap_or(0);
    let open = |p: &&Place| p.x + p.w > l && p.x < g.cols - r;
    let t = all.iter().filter(|p| p.y < g.top).filter(open).map(|p| p.y + 1).max().unwrap_or(0);
    let b = all.iter().filter(|p| p.y >= g.rows - g.bottom).filter(open).map(|p| g.rows - p.y).max().unwrap_or(0);
    let px = |n: i32, pad: f32| if n > 0 { pad + n as f32 * g.cell } else { 0.0 };
    let (l, r, t, b) = (px(l, g.edge), px(r, g.edge), px(t, PAD), px(b, PAD));
    (l, t, g.w - l - r, g.h - t - b)
}

/// Лоток для убранных блоков в середине окна: рамка и место каждого блока внутри неё.
pub fn tray(stash: &[Part], g: &Grid) -> ((f32, f32, f32, f32), Vec<(Part, f32, f32)>) {
    let pad = if g.narrow { 8.0 } else { 16.0 };
    let cols = if g.narrow { ((g.w - 2.0 * pad) / g.cell) as i32 } else { (g.cols - 4).min(13) };
    let (mut x, mut y, mut cells) = (0, 0, vec![]);
    for &p in stash {
        let w = g.width(p).min(cols);
        if x + w > cols { x = 0; y += 1; }
        cells.push((p, x, y));
        x += w;
    }
    // Для кнопок лотка снизу и подписи сверху. В тесном окне лоток занимает всю середину, лишнее ждёт окна побольше.
    let free = g.h - (g.top + g.bottom) as f32 * g.cell - 2.0 * PAD;
    let (w, h) = (cols as f32 * g.cell + 2.0 * pad, (y + 1) as f32 * g.cell + 136.0);
    let h = if g.narrow { h.min(free.max(g.cell + 136.0)) } else { h };
    let (x0, y0) = ((g.w - w) / 2.0, (g.top as f32 * g.cell + (g.h - g.bottom as f32 * g.cell) - h) / 2.0);
    ((x0, y0, w, h), cells.into_iter().filter(|c| 70.0 + (c.2 + 1) as f32 * g.cell <= h - 56.0).map(|(p, x, y)| (p, x0 + pad + x as f32 * g.cell, y0 + 70.0 + y as f32 * g.cell)).collect())
}

fn row(v: Side, dy: i32, list: &[(Part, Side, i32)]) -> Vec<Spot> { list.iter().map(|&(part, h, dx)| Spot { part, h, dx, v, dy }).collect() }

pub fn preset(n: i32, narrow: bool) -> Vec<Spot> {
    use Part::*;
    let next = Part::Next;
    let wave = |dy| row(End, dy, &[(Wave, Start, 0)]);
    if narrow {
        return match n {
            // Только самое нужное.
            1 => [row(Side::Start, 0, &[(Look, End, 0)]), row(End, 2, &[(Now, Start, 0)]), wave(1), row(End, 0, &[(Prev, Middle, -1), (Play, Middle, 0), (next, Middle, 1)])].concat(),
            // Управление сверху.
            2 => [row(Side::Start, 0, &[(Now, Start, 0), (Look, End, 0)]), row(Side::Start, 1, &[(Heart, Start, 0), (Prev, Middle, -1), (Play, Middle, 0), (next, Middle, 1), (Add, End, 0)]), wave(0)].concat(),
            _ => [
                row(Side::Start, 0, &[(Tabs, Start, 0), (Look, End, 0)]), row(Side::Start, 1, &[(Search, Start, 0), (Account, End, 0)]),
                row(End, 3, &[(Now, Start, 0)]), wave(2),
                // Порядок важен: в самом узком окне место достаётся тем, кто выше.
                row(End, 1, &[(Prev, Middle, -1), (Play, Middle, 0), (next, Middle, 1)]), row(End, 0, &[(Heart, Start, 0), (Add, End, 0), (Volume, Middle, -1)]),
                row(End, 1, &[(Shuffle, Middle, -2), (Repeat, Middle, 2)]),
            ].concat(),
        }
    }
    match n {
        // Только самое нужное.
        1 => [row(Side::Start, 0, &[(Tabs, Start, 0), (Look, End, 0)]), row(End, 0, &[(Now, Start, 0), (Add, Middle, -2), (Prev, Middle, -1), (Play, Middle, 0), (next, Middle, 1), (Volume, End, 0)]), wave(1)].concat(),
        // Кнопки столбиком слева.
        2 => [
            row(Side::Start, 0, &[(Tabs, Middle, -7), (Search, Middle, -2), (Account, End, 1), (Look, End, 0)]),
            [Prev, Play, next, Heart, Add].iter().enumerate().map(|(i, &part)| Spot { part, h: Start, dx: 0, v: Middle, dy: i as i32 - 2 }).collect(),
            row(End, 0, &[(Now, Start, 0), (Shuffle, End, 6), (Repeat, End, 5), (Time, End, 3), (Volume, End, 0)]), wave(1),
        ].concat(),
        _ => [
            row(Side::Start, 0, &[(Tabs, Start, 0), (Search, Middle, -2), (Helper, End, 4), (Paste, End, 3), (Account, End, 1), (Look, End, 0)]),
            row(End, 0, &[(Now, Start, 0), (Add, Middle, -4), (Heart, Middle, -3), (Shuffle, Middle, -2), (Prev, Middle, -1), (Play, Middle, 0), (next, Middle, 1), (Repeat, Middle, 2), (Time, End, 3), (Volume, End, 0)]), wave(1),
        ].concat(),
    }
}

/// Раскладка из прошлой версии ещё не знает кнопки «В плейлист»: ставим её рядом с сердечком или с тем, что играет.
pub fn welcome_add(spots: &mut Vec<Spot>) {
    if spots.iter().any(|s| s.part == Part::Add) { return }
    let near = [Part::Heart, Part::Now, Part::Play].iter().find_map(|p| spots.iter().find(|s| s.part == *p)).copied();
    let Some(n) = near else { return };
    let taken = |dx: i32, dy: i32| spots.iter().any(|s| (s.h, s.v, s.dx, s.dy) == (n.h, n.v, dx, dy));
    // Кнопки стоят столбиком: продолжаем столбик, иначе второй ряд отнимет место у музыки.
    let column = n.part != Part::Now && (taken(n.dx, n.dy + 1) || taken(n.dx, n.dy - 1));
    let (dx, dy) = if column { (n.dx, if taken(n.dx, n.dy + 1) { n.dy - 1 } else { n.dy + 1 }) }
        else if n.part == Part::Now { (n.dx + 3, n.dy) } else if n.h == Middle { (n.dx - 1, n.dy) } else { (n.dx + 1, n.dy) };
    spots.push(Spot { part: Part::Add, dx, dy, ..n });
}

/// Раскладка из файла могла быть испорчена руками: убираем повторы и возвращаем кнопку «Вид», без неё не попасть в настройки.
pub fn clean(spots: Vec<Spot>, narrow: bool) -> Vec<Spot> {
    let mut out: Vec<Spot> = vec![];
    for s in spots { if !out.iter().any(|o| o.part == s.part) { out.push(s); } }
    if out.is_empty() { return preset(0, narrow) }
    if !out.iter().any(|o| o.part == Part::Look) { out.push(Spot { part: Part::Look, h: End, dx: 0, v: Start, dy: 0 }); }
    out
}

/// Самопроверка: никто никого не перекрывает, никого нет дважды, музыке хватает места.
#[cfg(any(test, feature = "lab"))]
pub fn sane(all: &[Place], g: &Grid) -> Result<(), String> {
    for (i, a) in all.iter().enumerate() {
        if !g.legal(a.x, a.y, a.w) { return Err(format!("{a:?} вне рамки {g:?}")) }
        for b in &all[i + 1..] { if hit(a, b.x, b.y, b.w) || a.part == b.part { return Err(format!("{a:?} на {b:?}")) } }
    }
    let (x, y, w, h) = stage(all, g);
    if w < if g.narrow { 120.0 } else { 200.0 } || h < if g.narrow { 60.0 } else { 100.0 } { return Err(format!("музыке мало места {w}x{h} {g:?}")) }
    for a in all {
        let (px, py) = g.at(a.x, a.y);
        let apart = px + a.w as f32 * g.cell <= x + 0.1 || px >= x + w - 0.1 || py + g.cell <= y + 0.1 || py >= y + h - 0.1;
        if !apart { return Err(format!("{a:?} поверх музыки {:?}", (x, y, w, h))) }
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn check(all: &[Place], g: &Grid, what: &str) { if let Err(e) = sane(all, g) { panic!("{what}: {e}") } }

    #[test]
    fn presets_fit_as_drawn() {
        for n in 0..3 { for w in [720.0, 1180.0, 1536.0, 2560.0, 3840.0] { for h in [440.0, 700.0] {
            let (g, p) = (Grid::new(w, h), preset(n, false));
            let all = solve(&p, &g, None);
            check(&all, &g, "preset");
            assert_eq!(all.len(), p.len());
            if h > 600.0 { for s in &p { assert!(all.contains(&place(s, &g)), "preset {n} at {w}: {s:?} сдвинут"); } }
        } } }
    }

    /// Узкое окно любой ширины и высоты: главное управление видно всегда.
    #[test]
    fn narrow_presets_keep_the_controls() {
        for n in 0..3 { for w in 150..720 { for h in [440, 560, 900, 1440, 2160] {
            let (g, p) = (Grid::new(w as f32, h as f32), preset(n, true));
            assert!(g.narrow && g.cell >= 37.9 && g.cell <= 56.1, "{g:?}");
            let all = solve(&p, &g, None);
            check(&all, &g, "narrow");
            for part in [Part::Play, Part::Prev, Part::Next, Part::Now, Part::Wave, Part::Look] { assert!(all.iter().any(|a| a.part == part), "{n} {w}x{h}: нет {part:?}"); }
            if n == 0 { for part in [Part::Add, Part::Heart, Part::Search, Part::Tabs, Part::Volume] { assert!(all.iter().any(|a| a.part == part), "{w}x{h}: нет {part:?}"); } }
            let (x, y, tw, th) = tray(&ALL, &g).0;
            assert!(x >= -0.1 && x + tw <= g.w + 0.1 && y >= 0.0 && y + th <= g.h, "лоток {w}x{h}: {:?}", (x, y, tw, th));
        } } }
    }

    #[test]
    fn anchors_round_trip() {
        for w in [160.0, 330.0, 700.0, 720.0, 1180.0, 1920.0] { let g = Grid::new(w, 800.0); for p in ALL { for (x, y) in g.cells(g.width(p)) {
            let a = Place { part: p, x, y, w: g.width(p) };
            assert_eq!(place(&anchor(&a, &g), &g), a);
        } } }
    }

    /// Двадцать тысяч случайных перетаскиваний в окнах случайного размера, широких и узких.
    #[test]
    fn random_drags_never_break_the_layout() {
        for narrow in [false, true] {
            let mut seed = 0x2545_F491_4F6C_DD1Du64;
            let mut rnd = |n: i32| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as i32 };
            let window = |rnd: &mut dyn FnMut(i32) -> i32| if narrow { Grid::new(150.0 + rnd(570) as f32, 440.0 + rnd(1700) as f32) } else { Grid::new(720.0 + rnd(3200) as f32, 440.0 + rnd(1600) as f32) };
            let mut spots = preset(0, narrow);
            for i in 0..10_000 {
                let g = window(&mut rnd);
                let part = ALL[rnd(ALL.len() as i32) as usize];
                if part != Part::Look && rnd(6) == 0 { spots.retain(|s| s.part != part); } else {
                    let to = g.nearest(part, rnd(g.w as i32) as f32, rnd(g.h as i32) as f32);
                    let all = solve(&spots, &g, Some((part, to)));
                    assert_eq!((all[0].part, all[0].x, all[0].y), (part, to.0, to.1), "блок сел не туда, куда показали");
                    check(&all, &g, &format!("шаг {i}"));
                    spots = commit(&spots, &all, &g);
                }
                let g = window(&mut rnd);
                check(&solve(&spots, &g, None), &g, &format!("размер {i}"));
            }
        }
    }

    #[test]
    fn broken_file_is_repaired() {
        let twice = Spot { part: Part::Play, h: Start, dx: 0, v: Start, dy: 0 };
        let c = clean(vec![twice, twice, Spot { dx: 999, dy: -7, part: Part::Next, ..twice }], false);
        assert_eq!(c.iter().filter(|s| s.part == Part::Play).count(), 1);
        assert!(c.iter().any(|s| s.part == Part::Look));
        let g = Grid::new(1180.0, 780.0);
        check(&solve(&c, &g, None), &g, "починка");
        assert_eq!(clean(vec![], true), preset(0, true));
    }

    #[test]
    fn old_layout_gets_the_add_button_once() {
        let mut l: Vec<Spot> = preset(0, false).into_iter().filter(|s| s.part != Part::Add).collect();
        welcome_add(&mut l); welcome_add(&mut l);
        assert_eq!(l.iter().filter(|s| s.part == Part::Add).count(), 1);
        assert_eq!(solve(&l, &Grid::new(1180.0, 780.0), None).len(), preset(0, false).len());
        // Кнопки сбоку столбиком: музыке остаётся столько же места, сколько было.
        let g = Grid::new(1536.0, 864.0);
        for h in [Start, End] {
            let mut col: Vec<Spot> = [Part::Prev, Part::Play, Part::Next, Part::Shuffle, Part::Repeat, Part::Heart].iter().enumerate().map(|(i, &part)| Spot { part, h, dx: 0, v: Middle, dy: i as i32 - 3 }).collect();
            col.push(Spot { part: Part::Look, h: End, dx: 0, v: Start, dy: 0 });
            let before = stage(&solve(&col, &g, None), &g);
            welcome_add(&mut col);
            let all = solve(&col, &g, None);
            check(&all, &g, "столбик");
            assert!(all.iter().any(|p| p.part == Part::Add));
            assert_eq!(stage(&all, &g), before);
        }
        let mut bare = vec![Spot { part: Part::Look, h: End, dx: 0, v: Start, dy: 0 }];
        welcome_add(&mut bare);
        assert_eq!(bare.len(), 1);
    }
}

/// Запоминает новые места. Кто не сдвинулся, сохраняет прежнюю привязку к краю.
pub fn commit(old: &[Spot], all: &[Place], g: &Grid) -> Vec<Spot> {
    let mut out: Vec<Spot> = all.iter().map(|p| old.iter().copied().find(|s| s.part == p.part && place(s, g) == *p).unwrap_or_else(|| anchor(p, g))).collect();
    // Не поместившиеся в маленьком окне остаются в раскладке.
    out.extend(old.iter().filter(|s| !all.iter().any(|p| p.part == s.part)));
    out
}
