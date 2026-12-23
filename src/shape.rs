//! Сборка интерфейса руками: показывает раскладку, ведёт перетаскивание и помнит шаги для отмены.
use crate::{App, Dot, Part, Piece, layout::{self, Grid, Place, Spot}, swing::Swing};
use slint::{ComponentHandle, Model, ModelRc, VecModel, Weak};
use std::{rc::Rc, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Aim { Cell(i32, i32), Tray }

struct Grab { part: Part, held: bool, mouse: (f32, f32), slack: (f32, f32), swing: Swing, aim: Aim, land: (f32, f32), last: Instant }

pub struct Shape {
    ui: Weak<App>,
    /// Раскладки обычного и узкого окна.
    spots: [Vec<Spot>; 2],
    past: Vec<(usize, Vec<Spot>)>,
    pieces: Rc<VecModel<Piece>>,
    placed: Vec<Place>,
    arranging: bool,
    grab: Option<Grab>,
    timer: slint::Timer,
    /// Названия своих кнопок. Кнопки, которых нет, не показываются даже в лотке.
    own: Vec<String>,
}

/// Насколько ниже верхнего края блока проходит точка, за которую его держат.
const SCRUFF: f32 = 6.0;

impl Shape {
    pub fn new(ui: &App) -> Self {
        let pieces = Rc::new(VecModel::from(layout::ALL.map(|part| Piece { part, own: -1, stash: true, ..Default::default() }).to_vec()));
        ui.set_pieces(ModelRc::from(pieces.clone()));
        Self { ui: ui.as_weak(), spots: Default::default(), past: vec![], pieces, placed: vec![], arranging: false, grab: None, timer: slint::Timer::default(), own: vec![] }
    }

    /// Новая раскладка пришла из сборки.
    pub fn adopt(&mut self, spots: [Vec<Spot>; 2], own: Vec<String>) {
        if spots == self.spots && own == self.own { return }
        self.let_go();
        self.past.clear();
        (self.spots, self.own) = (spots, own);
        self.refresh();
    }

    fn exists(&self, p: Part) -> bool { layout::own(p).is_none_or(|i| i < self.own.len()) }
    #[cfg(feature = "lab")]
    pub fn placed(&self) -> (&[Place], Option<Grid>) { (&self.placed, self.ui.upgrade().map(|u| Self::grid(&u))) }

    pub fn spots(&self) -> &[Vec<Spot>; 2] { &self.spots }

    pub fn grid(ui: &App) -> Grid {
        let s = ui.window().size().to_logical(ui.window().scale_factor());
        // В маленьком окошке блоков не видно, но раскладка остаётся целой.
        if layout::form(s.width, s.height) == layout::Form::Mini { return Grid::new(s.width.max(layout::THIN), 600.0) }
        Grid::new(s.width.max(150.0), s.height)
    }

    /// Какая из двух раскладок сейчас на экране.
    fn side(&self) -> usize { self.ui.upgrade().is_some_and(|u| Self::grid(&u).narrow) as usize }

    fn change(&mut self, to: Vec<Spot>) {
        let n = self.side();
        self.past.push((n, std::mem::replace(&mut self.spots[n], to)));
        if self.past.len() > 100 { self.past.remove(0); }
    }

    fn held(&self) -> Option<&Grab> { self.grab.as_ref().filter(|g| g.held) }

    /// Пересчитывает места всех блоков. Двигает их сам интерфейс, плавно.
    pub fn refresh(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = Self::grid(&ui);
        let held = self.held().map(|h| (h.part, h.aim));
        let fixed = match held { Some((p, Aim::Cell(x, y))) => Some((p, (x, y))), _ => None };
        let mut spots = self.spots[g.narrow as usize].clone();
        if let Some((p, Aim::Tray)) = held { spots.retain(|s| s.part != p); }
        self.placed = layout::solve(&spots, &g, fixed);
        let stash: Vec<Part> = layout::ALL.into_iter().filter(|p| self.exists(*p) && !self.placed.iter().any(|x| x.part == *p) && !spots.iter().any(|s| s.part == *p)).collect();
        let (tray, inside) = layout::tray(&stash, &g);

        for (i, part) in layout::ALL.into_iter().enumerate() {
            let mut n = Piece { part, h: g.cell, stash: true, own: layout::own(part).map_or(-1, |i| i as i32), ..Default::default() };
            if let Some(p) = self.placed.iter().find(|p| p.part == part) {
                let (x, y) = g.at(p.x, p.y);
                (n.x, n.y, n.w, n.stash) = (x, y, layout::stretch(p, &self.placed, &g) as f32 * g.cell, false);
            } else if let Some(&(_, x, y)) = inside.iter().find(|p| p.0 == part) {
                (n.x, n.y, n.w) = (x, y, if g.narrow { g.width(part) } else { g.width(part).min(g.cols - 4).min(13) } as f32 * g.cell);
            } else {
                // Не поместился в крошечное окно: прячем за краем.
                (n.x, n.y, n.w) = (g.w + 10.0, 0.0, g.width(part) as f32 * g.cell);
            }
            if self.pieces.row_data(i).as_ref() != Some(&n) { self.pieces.set_row_data(i, n); }
        }

        // Пока ничего не играет, строка перемотки пустая: полки занимают и её.
        let quiet = ui.get_playing_track() < 0 && !self.arranging;
        let seen: Vec<Place> = self.placed.iter().filter(|p| !(quiet && p.part == Part::Wave)).copied().collect();
        let (x, y, w, h) = layout::stage(&seen, &g);
        let h = if quiet { h - 10.0 } else { h };
        ui.set_cell(g.cell);
        ui.set_area_x(x); ui.set_area_y(y); ui.set_area_w(w); ui.set_area_h(h);
        ui.set_tray_x(tray.0); ui.set_tray_y(tray.1); ui.set_tray_w(tray.2); ui.set_tray_h(tray.3);
        ui.set_tray_hot(matches!(held, Some((_, Aim::Tray))));
        let find = self.pieces.iter().find(|p| p.part == Part::Search && !p.stash);
        ui.set_find_on(find.is_some());
        if let Some(f) = find { ui.set_find_x(f.x); ui.set_find_y(f.y); ui.set_find_w(f.w); }
        // Отсюда вырастает обложка большого плеера.
        match self.pieces.iter().find(|p| p.part == Part::Now && !p.stash) {
            Some(n) => { ui.set_art_x(n.x + 4.0); ui.set_art_y(n.y + 4.0); ui.set_art_s(g.cell - 8.0); }
            None => { ui.set_art_x(g.w / 2.0 - 20.0); ui.set_art_y(g.h); ui.set_art_s(40.0); }
        }
        ui.set_aim_on(fixed.is_some());
        if let Some((p, (x, y))) = fixed { let (px, py) = g.at(x, y); ui.set_aim_x(px); ui.set_aim_y(py); ui.set_aim_w(g.width(p) as f32 * g.cell); }
        if self.arranging {
            let dots: Vec<Dot> = g.free_cells().into_iter().map(|(x, y)| { let (x, y) = g.at(x, y); Dot { x, y } }).collect();
            ui.set_dots(ModelRc::new(VecModel::from(dots)));
        }
    }

    pub fn arrange(&mut self, on: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        // В маленьком окошке переставлять нечего.
        let on = on && ui.get_form() < 2;
        self.let_go();
        self.arranging = on;
        ui.invoke_show_sheet(false);
        ui.set_panel(false);
        ui.set_arranging(on);
        self.refresh();
    }

    pub fn set(&mut self, spots: Vec<Spot>) {
        self.let_go();
        self.change(spots);
        self.refresh();
    }

    pub fn undo(&mut self) -> bool {
        if !self.arranging { return false }
        let Some((n, p)) = self.past.pop() else { return false };
        self.let_go();
        self.spots[n] = p;
        self.refresh();
        true
    }

    fn let_go(&mut self) {
        self.timer.stop();
        self.grab = None;
        if let Some(ui) = self.ui.upgrade() { ui.set_grab_on(false); ui.set_grab_held(false); }
    }

    pub fn down(&mut self, x: f32, y: f32) {
        self.let_go();
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(p) = self.pieces.iter().find(|p| x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h) else { return };
        let g = Self::grid(&ui);
        let w = g.width(p.part) as f32 * g.cell;
        let top = (p.x + w / 2.0, p.y + SCRUFF);
        let aim = if p.stash { Aim::Tray } else { self.aim(p.part, x, y, &g).unwrap_or(Aim::Tray) };
        self.grab = Some(Grab { part: p.part, held: true, mouse: (x, y), slack: (top.0 - x, top.1 - y), swing: Swing::new(top.0, top.1), aim, land: (0.0, 0.0), last: Instant::now() });
        ui.set_grab_part(p.part);
        ui.set_grab_name(layout::own(p.part).and_then(|i| self.own.get(i)).map_or(layout::name(p.part), String::as_str).into());
        ui.set_grab_held(true);
        self.show_grab();
        ui.set_grab_on(true);
        self.refresh();
        self.timer.start(slint::TimerMode::Repeated, Duration::from_millis(4), || { crate::with(|s| s.shape.tick()); });
    }

    /// Куда сел бы блок, если отпустить его прямо сейчас.
    fn aim(&self, part: Part, x: f32, y: f32, g: &Grid) -> Option<Aim> {
        let ui = self.ui.upgrade()?;
        let (tx, ty, tw, th) = (ui.get_tray_x(), ui.get_tray_y(), ui.get_tray_w(), ui.get_tray_h());
        // Без кнопки «Вид» не вернуться в настройки, поэтому её убрать нельзя.
        if part != Part::Look && x > tx && x < tx + tw && y > ty && y < ty + th { return Some(Aim::Tray) }
        let (cx, cy) = g.nearest(part, x, y + g.cell / 2.0 - SCRUFF);
        Some(Aim::Cell(cx, cy))
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(part) = self.held().map(|g| g.part) else { return };
        let aim = self.aim(part, x, y, &Self::grid(&ui));
        let g = self.grab.as_mut().unwrap();
        g.mouse = (x, y);
        if let Some(a) = aim.filter(|a| *a != g.aim) { g.aim = a; self.refresh(); }
    }

    /// Возвращает true, если раскладка изменилась.
    pub fn up(&mut self) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        let Some((part, aim)) = self.held().map(|g| (g.part, g.aim)) else { return false };
        let g = Self::grid(&ui);
        let next = match aim {
            Aim::Tray => self.spots[g.narrow as usize].iter().copied().filter(|s| s.part != part).collect(),
            Aim::Cell(..) => layout::commit(&self.spots[g.narrow as usize], &self.placed, &g),
        };
        let changed = next != self.spots[g.narrow as usize];
        if changed { self.change(next); }
        self.grab.as_mut().unwrap().held = false;
        ui.set_grab_held(false);
        self.refresh();
        if let (Some(p), Some(g)) = (self.pieces.iter().find(|p| p.part == part), self.grab.as_mut()) { g.land = (p.x + p.w / 2.0, p.y + SCRUFF); }
        changed
    }

    fn tick(&mut self) {
        let Some(g) = self.grab.as_mut() else { return };
        let dt = g.last.elapsed().as_secs_f32().min(0.1);
        g.last = Instant::now();
        // Где бы ни взяли, блок плавно съезжает верхним краем под курсор.
        let ease = (-dt * 11.0).exp();
        g.slack = (g.slack.0 * ease, g.slack.1 * ease);
        let to = if g.held { (g.mouse.0 + g.slack.0, g.mouse.1 + g.slack.1) } else { g.land };
        let limit = match layout::ALL.iter().position(|p| *p == g.part) { Some(0) => 0.03, Some(1..=4) => 0.16, Some(5..=6) => 0.3, _ => 0.6 };
        g.swing.step(to.0, to.1, g.held, limit, dt);
        let done = !g.held && g.swing.settled(to.0, to.1);
        if done { self.let_go() } else { self.show_grab() }
    }

    fn show_grab(&self) {
        let (Some(ui), Some(g)) = (self.ui.upgrade(), &self.grab) else { return };
        let w = self.pieces.iter().find(|p| p.part == g.part).map_or(0.0, |p| p.w);
        let big = 1.0 + 0.1 * g.swing.lift * (120.0 / w.max(120.0));
        ui.set_grab_x(g.swing.x - w / 2.0);
        ui.set_grab_y(g.swing.y - SCRUFF);
        ui.set_grab_angle(g.swing.angle.to_degrees());
        ui.set_grab_sx(big * (1.0 - 0.6 * g.swing.squash));
        ui.set_grab_sy(big * (1.0 + g.swing.squash));
    }

    /// Для самопроверки: где сейчас блок.
    pub fn spot_of(&self, part: Part) -> Option<(f32, f32, f32, f32, bool)> { self.pieces.iter().find(|p| p.part == part).map(|p| (p.x, p.y, p.w, p.h, p.stash)) }
}
