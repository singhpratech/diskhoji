//! The chart: a 3D city, the same city seen flat from above, rings, a grid.

use super::look::*;
use super::*;
use crate::city::{self, Block, HeightBy};
use egui::{Mesh, Shape};
use std::f32::consts::{PI, TAU};

pub(super) const YAW: f32 = 0.7;
pub(super) const PITCH: f32 = 0.47;
const GRID_MAX: usize = 2600;

pub(super) struct Arc_ {
    id: u32,
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
    depth: u8,
    /// the item directly in the shown folder that this belongs to
    top: u32,
}

pub(super) struct Cell {
    id: u32,
    rect: Rect,
    strength: f32,
    top: u32,
}

#[derive(Default)]
pub(super) struct Chart {
    /// what the shapes below were made for
    key: Option<(u64, u32, u32, View, i32, i32, u8, u32)>,
    blocks: Vec<Block>,
    arcs: Vec<Arc_>,
    cells: Vec<Cell>,
    pub files_left_out: usize,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: Vec2,
    tallest: f32,
    /// biggest items of the shown folder, for colour by folder
    ranks: HashMap<u32, u8>,
    hover: Option<usize>,
}

/// What is under the pointer.
#[derive(Clone)]
pub(super) struct Under {
    pub id: u32,
    /// merged small items and space that is not a file have their own words
    pub label: Option<(String, u64)>,
    index: usize,
}

struct Cam {
    s: f32,
    c: f32,
    sp: f32,
    cp: f32,
    k: f32,
    o: Pos2,
    /// 0 flat map, 1 fully in 3D
    t: f32,
}

impl Cam {
    fn at(&self, x: f32, y: f32, z: f32) -> Pos2 {
        Pos2::new(self.o.x + (x * self.c - y * self.s) * self.k, self.o.y + ((x * self.s + y * self.c) * self.sp - z * self.t * self.cp) * self.k)
    }
    fn faces(&self, b: &Block) -> [[Pos2; 4]; 3] {
        let (x, y, w, h) = (b.x, b.y, b.w, b.h);
        let (z0, z1) = (b.b, b.b + b.e);
        let fx = if self.s > 0.0 { x + w } else { x };
        let fy = if self.c > 0.0 { y + h } else { y };
        [
            [self.at(x, y, z1), self.at(x + w, y, z1), self.at(x + w, y + h, z1), self.at(x, y + h, z1)],
            [self.at(fx, y, z0), self.at(fx, y + h, z0), self.at(fx, y + h, z1), self.at(fx, y, z1)],
            [self.at(x, fy, z0), self.at(x + w, fy, z0), self.at(x + w, fy, z1), self.at(x, fy, z1)],
        ]
    }
}

fn inside(q: &[Pos2; 4], p: Pos2) -> bool {
    let mut c = false;
    let mut j = 3;
    for i in 0..4 {
        if (q[i].y > p.y) != (q[j].y > p.y) && p.x < (q[j].x - q[i].x) * (p.y - q[i].y) / (q[j].y - q[i].y) + q[i].x {
            c = !c;
        }
        j = i;
    }
    c
}

fn quad(m: &mut Mesh, q: &[Pos2; 4], c: [Color32; 4]) {
    let n = m.vertices.len() as u32;
    for (p, c) in q.iter().zip(c) {
        m.colored_vertex(*p, c);
    }
    m.add_triangle(n, n + 1, n + 2);
    m.add_triangle(n, n + 2, n + 3);
}

impl Native {
    pub(super) fn reset_camera(&mut self) {
        let c = &mut self.chart;
        (c.yaw, c.pitch, c.zoom, c.pan) = (YAW, PITCH, 1.0, Vec2::ZERO);
    }
    pub(super) fn invalidate_map(&mut self) {
        self.chart.key = None;
        self.chart.hover = None;
    }

    fn block_colour(&self, t: &Theme, slot: u8, mtime: i64, top: u32) -> Color32 {
        if matches!(slot, SLOT_FREE | SLOT_UNKNOWN | SLOT_SMALL) {
            return t.kind(slot);
        }
        match self.prefs.color_mode {
            ColorMode::Type => t.kind(slot),
            ColorMode::Age => t.ages[age_bucket(self.now, mtime)],
            ColorMode::Folder => {
                self.chart.ranks.get(&top).map_or(t.kinds[8], |r| t.kinds[*r as usize])
            }
        }
    }

    fn relayout(&mut self, s: &Store, w: f32, h: f32) {
        let near = u8::from(self.chart.yaw.sin() >= 0.0) | u8::from(self.chart.yaw.cos() >= 0.0) << 1;
        let v = self.prefs.view;
        let flat = matches!(v, View::City | View::Map);
        let flags = self.prefs.whole_disk as u8 | (self.prefs.tall_is_big as u8) << 1;
        let key = (s.generation, self.zoom, self.changes, if v == View::Map { View::City } else { v }, w as i32, h as i32, flags, if flat { near as u32 } else { 9 });
        if self.chart.key == Some(key) {
            return;
        }
        self.chart.key = Some(key);
        self.chart.hover = None;
        self.chart.ranks = sorted_children(s, self.zoom, SortKey::Size, true).into_iter().take(8).zip(0..).collect();
        match v {
            View::City | View::Map => {
                let extras = treemap_extras(s, self.zoom, self.prefs.whole_disk, self.prefs.whole_disk);
                let by = if self.prefs.tall_is_big { HeightBy::Size } else { HeightBy::Age };
                self.chart.blocks = city::layout(s, self.zoom, (w / h) as f64, near, by, self.now, &extras);
                if !self.prefs.tall_is_big {
                    // age makes the skyline: old, untouched things tower
                    for b in self.chart.blocks.iter_mut().filter(|b| b.d != 5) {
                        b.e *= 1.5;
                    }
                }
                self.chart.tallest = self.chart.blocks.iter().fold(40.0, |m, b| m.max(b.b + b.e));
            }
            View::Rings => {
                let outer = w.min(h) / 2.0 - 14.0;
                let hole = outer * 0.27;
                let band = (outer - hole) / 4.0;
                let mut out = Vec::new();
                let mut stack = vec![(self.zoom, 0u8, -PI / 2.0, PI * 1.5, 0u32)];
                while let Some((id, d, a0, a1, top)) = stack.pop() {
                    let total = s.nodes[id as usize].size.max(1) as f32;
                    let mut a = a0;
                    for k in sorted_children(s, id, SortKey::Size, true) {
                        let span = (a1 - a0) * s.nodes[k as usize].size as f32 / total;
                        if span < 0.006 {
                            break;
                        }
                        let r0 = hole + d as f32 * band;
                        let top = if d == 0 { k } else { top };
                        out.push(Arc_ { id: k, r0, r1: r0 + band - 2.0, a0: a, a1: a + span, depth: d, top });
                        if s.nodes[k as usize].is_dir && d < 3 {
                            stack.push((k, d + 1, a, a + span, top));
                        }
                        a += span;
                    }
                }
                self.chart.arcs = out;
            }
            View::Grid => {
                let mut files: Vec<(u64, u32)> = Vec::new();
                let mut stack = vec![self.zoom];
                // the root's own totals are cheaper to read straight through
                if self.zoom == 0 {
                    stack.clear();
                    files = s.nodes.iter().enumerate().filter(|(_, n)| n.alive && !n.is_dir && n.size > 0).map(|(i, n)| (n.size, i as u32)).collect();
                }
                while let Some(id) = stack.pop() {
                    let n = &s.nodes[id as usize];
                    for c in n.first_child..n.first_child + n.child_count {
                        let k = &s.nodes[c as usize];
                        if k.alive && k.is_dir {
                            stack.push(c);
                        } else if k.alive && k.size > 0 {
                            files.push((k.size, c));
                        }
                    }
                }
                let all = files.len();
                if all > GRID_MAX {
                    files.select_nth_unstable_by(GRID_MAX, |a, b| b.cmp(a));
                    files.truncate(GRID_MAX);
                }
                files.sort_unstable_by(|a, b| b.cmp(a));
                self.chart.files_left_out = all - files.len();
                let (iw, ih) = (w - 28.0, h - 28.0);
                let mut c = 48.0f32;
                while c > 8.0 && (files.len() as f32 / (iw / c).floor().max(1.0)).ceil() * c > ih {
                    c -= 1.0;
                }
                let cols = (iw / c).floor().max(1.0) as usize;
                let ln = |z: u64| (z.max(1) as f32).ln();
                let (hi, lo) = (files.first().map_or(1.0, |f| ln(f.0)), files.last().map_or(0.0, |f| ln(f.0)));
                self.chart.cells = files
                    .iter()
                    .enumerate()
                    .map(|(i, (z, id))| {
                        let at = Pos2::new(14.0 + (i % cols) as f32 * c, 14.0 + (i / cols) as f32 * c);
                        Cell { id: *id, rect: Rect::from_min_size(at, Vec2::splat(c - 3.0)), strength: (ln(*z) - lo) / (hi - lo).max(0.01), top: self.top_of(s, *id) }
                    })
                    .collect();
            }
        }
    }

    /// Which item of the shown folder something is in.
    fn top_of(&self, s: &Store, mut id: u32) -> u32 {
        while id != 0 && s.nodes[id as usize].parent != self.zoom {
            id = s.nodes[id as usize].parent;
        }
        id
    }

    fn camera(&self, r: Rect, t: f32) -> Cam {
        let c = &self.chart;
        let g = c.blocks.first().map_or((1000.0, 700.0), |_| {
            let (mut x, mut y) = (0.0f32, 0.0f32);
            for b in c.blocks.iter().filter(|b| b.p == 0) {
                x = x.max(b.x + b.w);
                y = y.max(b.y + b.h);
            }
            (x * 2.0, y * 2.0)
        });
        let yaw = c.yaw * t;
        let ph = PI / 2.0 - (PI / 2.0 - c.pitch) * t;
        let ((s, co), (sp, cp)) = (yaw.sin_cos(), ph.sin_cos());
        let flat = (r.width() / g.0).min(r.height() / g.1);
        let wide = g.0 * co.abs() + g.1 * s.abs();
        let high = (g.0 * s.abs() + g.1 * co.abs()) * sp + (c.tallest + 60.0) * cp;
        let deep = (r.width() / wide).min(r.height() / high) * 0.97;
        let k = (flat + (deep - flat) * t) * (1.0 + (c.zoom - 1.0) * t);
        let o = r.center() + Vec2::new(c.pan.x, (c.tallest * 0.5 + 6.0) * cp * k + c.pan.y) * t;
        Cam { s, c: co, sp, cp, k, o, t }
    }

    /// Paint the chart and handle everything done to it.
    pub(super) fn chart(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if r.width() < 40.0 || r.height() < 40.0 {
            return;
        }
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 10.0, t.well);
        if s.nodes[self.zoom as usize].size == 0 {
            p.text(r.center(), Align2::CENTER_CENTER, "Nothing in here takes up space.", font(17.0), t.ink2);
            return;
        }
        let v = self.prefs.view;
        let solid = matches!(v, View::City | View::Map);
        let lean = ui.ctx().animate_value_with_time(egui::Id::new("lean"), if v == View::City { 1.0 } else { 0.0 }, 0.7);
        let tilt = if lean < 0.5 { 4.0 * lean.powi(3) } else { 1.0 - (2.0 - 2.0 * lean).powi(3) / 2.0 };
        if v == View::City {
            let (shift, scroll, pinch) = ui.input(|i| (i.modifiers.shift, i.smooth_scroll_delta.y, i.zoom_delta()));
            if resp.dragged() {
                let d = resp.drag_delta();
                if shift || resp.dragged_by(egui::PointerButton::Middle) {
                    self.chart.pan += d;
                } else {
                    self.chart.yaw = (self.chart.yaw - d.x * 0.007).rem_euclid(TAU);
                    self.chart.pitch = (self.chart.pitch + d.y * 0.006).clamp(0.3, 1.35);
                }
                self.pop = None;
            }
            if resp.hovered() && (scroll != 0.0 || pinch != 1.0) {
                self.chart.zoom = (self.chart.zoom * (scroll * 0.004).exp() * pinch).clamp(0.6, 6.0);
                self.pop = None;
            }
        }
        self.relayout(s, r.width(), r.height());
        let cam = self.camera(r, tilt);
        let pointer = if resp.hovered() && !resp.dragged() { ui.input(|i| i.pointer.hover_pos()) } else { None };
        let under = pointer.and_then(|q| self.under(s, &cam, r, q));
        self.chart.hover = under.as_ref().map(|u| u.index);

        if solid { self.paint_blocks(&p, t, &cam, r) } else if v == View::Rings { self.paint_rings(&p, t, s, r) } else { self.paint_grid(&p, t, s, r) }

        if resp.clicked() {
            match &under {
                Some(u) => {
                    let multi = ui.input(|i| i.modifiers.command);
                    acts.push(if multi { Act::ToggleSelect(u.id) } else { Act::Select(u.id) });
                    let at = pointer.unwrap_or(r.center());
                    self.pop = (!multi && u.label.is_none()).then(|| self.beside(&cam, r, u, at));
                }
                None => {
                    self.pop = None;
                    self.sel = None;
                    self.sel_multi.clear();
                }
            }
        }
        if resp.double_clicked() {
            self.pop = None;
            if let Some(u) = &under {
                acts.push(Act::Zoom(u.id));
            }
        }
        if resp.secondary_clicked() {
            self.menu_for = under.as_ref().map(|u| u.id);
            self.pop = None;
            if let Some(id) = self.menu_for {
                if !self.sel_multi.contains(&id) {
                    acts.push(Act::Select(id));
                }
            }
        }
        if let Some(id) = self.menu_for {
            let many = self.sel_multi.len();
            resp.context_menu(|ui| node_menu(ui, t, s, id, many, acts));
        }
        if let (Some(u), Some(q)) = (&under, pointer) {
            if self.pop.is_none() && !resp.context_menu_opened() {
                self.tip(ui.ctx(), t, s, u, q);
            }
        }
    }

    fn under(&self, s: &Store, cam: &Cam, r: Rect, q: Pos2) -> Option<Under> {
        match self.prefs.view {
            View::City | View::Map => self.chart.blocks.iter().enumerate().rev().filter(|(_, b)| b.d != 5 || b.p > 0).find_map(|(index, b)| {
                let f = cam.faces(b);
                (inside(&f[0], q) || cam.t > 0.02 && (inside(&f[1], q) || inside(&f[2], q))).then(|| Under {
                    id: b.i,
                    label: matches!(b.d, 2..=4).then(|| (b.n.clone(), b.z)),
                    index,
                })
            }),
            View::Rings => {
                let d = q - r.center();
                let (rad, mut a) = (d.length(), d.y.atan2(d.x));
                if a < -PI / 2.0 {
                    a += TAU;
                }
                let i = self.chart.arcs.iter().position(|c| rad >= c.r0 && rad < c.r1 && a >= c.a0 && a < c.a1)?;
                Some(Under { id: self.chart.arcs[i].id, label: None, index: i })
            }
            View::Grid => {
                let i = self.chart.cells.iter().position(|c| c.rect.translate(r.min.to_vec2()).contains(q))?;
                Some(Under { id: self.chart.cells[i].id, label: None, index: i })
            }
        }
        .filter(|u| (u.id as usize) < s.nodes.len())
    }

    /// Where a pop-up about a block goes: next to it, not over it.
    fn beside(&self, cam: &Cam, r: Rect, u: &Under, at: Pos2) -> Pop {
        let (mut left, mut right) = (at.x, at.x);
        if matches!(self.prefs.view, View::City | View::Map) {
            for q in cam.faces(&self.chart.blocks[u.index]).iter().flatten() {
                left = left.min(q.x);
                right = right.max(q.x);
            }
        }
        Pop { id: u.id, left, right, y: at.y, area: r }
    }

    fn off(&self, slot: u8) -> bool {
        self.kind.is_some_and(|k| slot.min(8) != k)
    }

    fn paint_blocks(&self, p: &egui::Painter, t: &Theme, cam: &Cam, r: Rect) {
        let mut m = Mesh::default();
        m.reserve_vertices(self.chart.blocks.len() * 12);
        m.reserve_triangles(self.chart.blocks.len() * 6);
        let deep = cam.t > 0.02;
        for b in &self.chart.blocks {
            let f = cam.faces(b);
            if !f.iter().flatten().any(|q| r.contains(*q)) && !inside(&f[0], r.center()) {
                continue;
            }
            if b.d == 5 {
                if b.p == 0 {
                    quad(&mut m, &f[0], [t.ground; 4]);
                    continue;
                }
                let up = b.p as f32 * if t.dark { 0.05 } else { 0.13 };
                if deep {
                    quad(&mut m, &f[1], [tone(t.terrace, if t.dark { -0.45 } else { -0.22 }); 4]);
                    quad(&mut m, &f[2], [tone(t.terrace, if t.dark { -0.3 } else { -0.1 }); 4]);
                }
                quad(&mut m, &f[0], [tone(t.terrace, up.min(0.6)); 4]);
                continue;
            }
            let c = self.block_colour(t, b.s, b.m, b.t);
            let a = if self.off(if b.d == 2 { 9 } else { b.s }) || self.kind.is_some() && b.d > 1 { 0.13 } else { 1.0 };
            let q = |f: f32| tone(c, f).gamma_multiply(a);
            if deep {
                // sides darken toward the ground, which seats the block
                quad(&mut m, &f[1], [q(-0.52), q(-0.52), q(-0.36), q(-0.36)]);
                quad(&mut m, &f[2], [q(-0.36), q(-0.36), q(-0.18), q(-0.18)]);
            }
            quad(&mut m, &f[0], [q(0.2), q(0.06), q(-0.08), q(0.06)]);
        }
        p.add(Shape::mesh(m));
        // outlines go over everything, so a chosen block shows even in a crowd
        for (i, b) in self.chart.blocks.iter().enumerate() {
            let chosen = b.d != 2 && b.p + u8::from(b.d != 5) > 0 && (self.sel == Some(b.i) || self.sel_multi.contains(&b.i));
            let hover = self.chart.hover == Some(i);
            if chosen || hover {
                let f = cam.faces(b);
                let edge = if chosen { Stroke::new(2.5_f32, t.gold) } else { Stroke::new(1.5_f32, t.ink) };
                if chosen && deep && b.d != 5 {
                    for side in &f[1..] {
                        p.add(Shape::closed_line(side.to_vec(), Stroke::new(1.5_f32, t.gold)));
                    }
                }
                p.add(Shape::closed_line(f[0].to_vec(), edge));
            }
        }
        if cam.t < 0.5 {
            let a = 1.0 - 2.0 * cam.t;
            for b in &self.chart.blocks {
                let at = cam.at(b.x, b.y, 0.0);
                let (w, h) = (b.w * cam.k, b.h * cam.k);
                if b.d == 5 && b.p == 1 && b.w > 70.0 && b.h > 48.0 && w > 60.0 {
                    let mid = at.y + city::SIGN as f32 / 2.0 * cam.k;
                    let size = fmt_bytes(b.z);
                    let z = p.layout_no_wrap(size, font(13.0), t.ink2.gamma_multiply(a));
                    let room = w > z.size().x + 90.0;
                    let name = fit(p, &b.n, bold(14.0), t.ink.gamma_multiply(a), w - if room { z.size().x + 26.0 } else { 14.0 });
                    put_left(p, name, at.x + 8.0, mid);
                    if room {
                        put_left(p, z.clone(), at.x + w - 8.0 - z.size().x, mid);
                    }
                } else if (b.d == 0 || b.d == 1) && w > 92.0 && h > 38.0 {
                    put_left(p, fit(p, &b.n, bold(13.5), Color32::WHITE.gamma_multiply(a), w - 16.0), at.x + 8.0, at.y + h - 13.0);
                } else if b.d >= 3 && b.d != 5 && w > 110.0 && h > 40.0 {
                    put_left(p, fit(p, &format!("{}, {}", b.n, fmt_bytes(b.z)), bold(14.0), t.ink2.gamma_multiply(a), w - 16.0), at.x + 8.0, at.y + 18.0);
                }
            }
        } else {
            self.signs(p, t, cam, r, 2.0 * cam.t - 1.0);
        }
    }

    /// Names of the biggest districts, on stalks above their tallest roofs.
    fn signs(&self, p: &egui::Painter, t: &Theme, cam: &Cam, r: Rect, a: f32) {
        let mut big: Vec<&Block> = self.chart.blocks.iter().filter(|b| b.d == 5 && b.p == 1 || b.p == 0 && matches!(b.d, 0 | 1 | 3 | 4)).collect();
        big.sort_by_key(|b| std::cmp::Reverse(b.z));
        let mut taken: Vec<Rect> = Vec::new();
        for b in big.into_iter().take(10) {
            let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
            let top = self.chart.blocks.iter().filter(|q| q.d != 5 && q.x <= cx + 22.0 && q.x + q.w >= cx - 22.0 && q.y <= cy + 22.0 && q.y + q.h >= cy - 22.0).fold(b.b + b.e, |m, q| m.max(q.b + q.e));
            let foot = cam.at(cx, cy, top);
            let name = fit(p, &b.n, bold(14.0), t.ink.gamma_multiply(a), 220.0);
            let size = p.layout_no_wrap(fmt_bytes(b.z), font(13.0), t.ink2.gamma_multiply(a));
            let w = name.size().x + size.size().x + 27.0;
            let x = (foot.x - w / 2.0).clamp(r.left() + 4.0, (r.right() - w - 4.0).max(r.left() + 4.0));
            let y = (foot.y - 40.0).max(r.top() + 4.0);
            let sign = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 27.0));
            // keep clear of the Reset view button in the corner too
            let corner = Rect::from_min_max(Pos2::new(r.right() - 130.0, r.top()), Pos2::new(r.right(), r.top() + 54.0));
            if !r.contains(foot) || corner.intersects(sign) || taken.iter().any(|q| q.expand(4.0).intersects(sign)) {
                continue;
            }
            taken.push(sign);
            p.line_segment([foot, Pos2::new(foot.x, sign.bottom())], Stroke::new(1.0_f32, t.ink2.gamma_multiply(a)));
            p.rect(sign, 7.0, t.raised.gamma_multiply(a), Stroke::new(1.0_f32, t.line.gamma_multiply(a)));
            let nw = put_left(p, name, x + 9.0, sign.center().y);
            put_left(p, size, x + 18.0 + nw, sign.center().y);
        }
    }

    fn paint_rings(&self, p: &egui::Painter, t: &Theme, s: &Store, r: Rect) {
        let o = r.center();
        let on = |a: f32, rad: f32| o + Vec2::angled(a) * rad;
        let mut m = Mesh::default();
        for c in &self.chart.arcs {
            let n = &s.nodes[c.id as usize];
            let slot = s.slot(c.id);
            let base = self.block_colour(t, slot, n.mtime, c.top);
            let base = tone(base, if n.is_dir { -0.2 } else { 0.05 } + c.depth as f32 * 0.05).gamma_multiply(if self.off(slot) { 0.13 } else { 1.0 });
            let gap = ((c.a1 - c.a0) * 0.1).min(0.004);
            let (a0, a1) = (c.a0 + gap, c.a1 - gap);
            let steps = (((a1 - a0) * c.r1 / 5.0).ceil() as u32).clamp(1, 200);
            let first = m.vertices.len() as u32;
            for k in 0..=steps {
                let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                m.colored_vertex(on(a, c.r0), tone(base, 0.0));
                m.colored_vertex(on(a, c.r1), base);
                if k > 0 {
                    let q = first + k * 2;
                    m.add_triangle(q - 2, q - 1, q);
                    m.add_triangle(q - 1, q + 1, q);
                }
            }
        }
        p.add(Shape::mesh(m));
        for (i, c) in self.chart.arcs.iter().enumerate() {
            let chosen = self.sel == Some(c.id) || self.sel_multi.contains(&c.id);
            if chosen || self.chart.hover == Some(i) {
                let n = 40;
                let line = |rad: f32| (0..=n).map(move |k| c.a0 + (c.a1 - c.a0) * k as f32 / n as f32).map(move |a| on(a, rad));
                p.add(Shape::closed_line(line(c.r1).chain(line(c.r0).rev()).collect(), Stroke::new(2.5_f32, if chosen { t.gold } else { t.ink })));
            }
            let (a, rad) = ((c.a0 + c.a1) / 2.0, (c.r0 + c.r1) / 2.0);
            let room = ((c.a1 - c.a0) * rad).min(c.r1 - c.r0) - 8.0;
            if (c.a1 - c.a0) * rad > 64.0 && room > 40.0 {
                let g = fit(p, s.name(c.id), bold(13.5), Color32::WHITE, room);
                put_left(p, g.clone(), on(a, rad).x - g.size().x / 2.0, on(a, rad).y);
            }
        }
        let hole = (r.width().min(r.height()) / 2.0 - 14.0) * 0.27;
        let name = if self.zoom == 0 { leaf(&s.root_path) } else { s.name(self.zoom).to_string() };
        let g = fit(p, &name, bold(18.0), t.ink, hole * 1.7);
        put_left(p, g.clone(), o.x - g.size().x / 2.0, o.y - 11.0);
        p.text(o + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, fmt_bytes(s.nodes[self.zoom as usize].size), font(15.0), t.ink2);
    }

    fn paint_grid(&self, p: &egui::Painter, t: &Theme, s: &Store, r: Rect) {
        for (i, c) in self.chart.cells.iter().enumerate() {
            let n = &s.nodes[c.id as usize];
            let slot = s.slot(c.id);
            let col = self.block_colour(t, slot, n.mtime, c.top);
            let q = c.rect.translate(r.min.to_vec2());
            let round = (q.width() * 0.18).min(5.0);
            p.rect_filled(q, round, mix(t.well, col, if self.off(slot) { 0.1 } else { 0.25 + 0.75 * c.strength }));
            let chosen = self.sel == Some(c.id) || self.sel_multi.contains(&c.id);
            if chosen || self.chart.hover == Some(i) {
                p.rect_stroke(q, round, Stroke::new(2.0_f32, if chosen { t.gold } else { t.ink }));
            }
        }
    }

    fn tip(&self, ctx: &egui::Context, t: &Theme, s: &Store, u: &Under, q: Pos2) {
        let n = &s.nodes[u.id as usize];
        let (name, size) = u.label.clone().unwrap_or_else(|| (s.name(u.id).to_string(), n.size));
        let more = match &u.label {
            Some((l, _)) if !l.ends_with("items") => String::new(),
            Some(_) => format!(", in {}", if u.id == 0 { leaf(&s.root_path) } else { s.name(u.id).to_string() }),
            None if n.is_dir => format!(", {}", n_files(n.files as u64)),
            None => format!(", {}", scan::kind_name(s.slot(u.id))),
        };
        let screen = ctx.screen_rect();
        let right = q.x > screen.right() - 320.0;
        let low = q.y > screen.bottom() - 130.0;
        egui::Area::new(egui::Id::new("tip"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .pivot(match (right, low) {
                (false, false) => Align2::LEFT_TOP,
                (true, false) => Align2::RIGHT_TOP,
                (false, true) => Align2::LEFT_BOTTOM,
                (true, true) => Align2::RIGHT_BOTTOM,
            })
            .fixed_pos(q + Vec2::new(if right { -14.0 } else { 16.0 }, if low { -12.0 } else { 18.0 }))
            .show(ctx, |ui| {
                card_frame(t).inner_margin(egui::Margin::symmetric(12.0, 8.0)).rounding(9.0).show(ui, |ui| {
                    ui.set_max_width(290.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(strong(name, 15.0, t.ink));
                    ui.label(text(format!("{}{more}", fmt_bytes(size)), 14.0, t.ink2));
                    if u.label.is_none() {
                        ui.label(text(format!("Changed {}", ago(self.now, n.mtime)), 14.0, t.ink2));
                    }
                });
            });
    }
}
