//! The left side: which list to show, and the list itself.

use super::look::*;
use super::*;
use crate::insights::{Safety, STAGE_DONE, STAGE_IDLE};

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum Tab {
    Folders,
    Types,
    Largest,
    Old,
    Duplicates,
    Clean,
}

const TABS: [(Tab, &str, &str); 6] = [
    (Tab::Folders, "Folders", "i-folders"),
    (Tab::Types, "File types", "i-types"),
    (Tab::Largest, "Largest files", "i-large"),
    (Tab::Old, "Old and large", "i-old"),
    (Tab::Duplicates, "Duplicates", "i-dup"),
    (Tab::Clean, "Clean up", "i-clean"),
];

/// One line of a list. Only the ones in sight are painted, so a folder with
/// a hundred thousand files scrolls like any other.
pub(super) enum Item {
    Tree(u32, u8),
    File { id: u32, dated: bool, keep: bool },
    Kind(u8),
    Ext(usize),
    Title(String),
    Group { title: String, bytes: u64, note: String },
    Note(String),
    Delete(Vec<u32>, String, Option<Keeper>),
    More(String, &'static str),
    Button(&'static str, Do),
}

#[derive(Clone, Copy)]
pub(super) enum Do {
    FindCopies,
    StopLooking,
    EmptyTrash,
}

type Lines = Arc<egui::Galley>;

/// How much taller text is than a single line of it.
fn extra(g: &Lines) -> f32 {
    g.size().y - g.rows.first().map_or(g.size().y, |r| r.height())
}

/// The first line sits centred on `mid`, any others follow below.
fn put_top(p: &egui::Painter, g: Lines, x: f32, mid: f32) {
    let h = g.size().y - extra(&g);
    p.galley(Pos2::new(x, mid - h / 2.0), g, Color32::WHITE);
}

impl Item {
    pub fn id(&self) -> Option<u32> {
        match self {
            Item::Tree(id, _) | Item::File { id, .. } => Some(*id),
            _ => None,
        }
    }
}

impl Native {
    fn figure(&self, tab: Tab) -> String {
        let Some(s) = &self.snap else { return String::new() };
        let d = &self.core.dupes;
        match tab {
            Tab::Folders => n_files(s.files),
            Tab::Types => format!("{} kinds", s.kinds.iter().filter(|k| k.0 > 0).count()),
            Tab::Largest => format!("{} at the top", fmt_bytes(s.top)),
            Tab::Old => self.found.as_ref().map_or("Looking…".into(), |f| if f.old_bytes > 0 { fmt_bytes(f.old_bytes) } else { "None".into() }),
            Tab::Clean => self.found.as_ref().map_or("Looking…".into(), |f| if f.clean_bytes > 0 { format!("{} found", fmt_bytes(f.clean_bytes)) } else { "Nothing to do".into() }),
            Tab::Duplicates if d.busy() => "Comparing…".into(),
            Tab::Duplicates if d.stage.load(Ordering::SeqCst) == STAGE_DONE => {
                if self.wasted > 0 { format!("{} to reclaim", fmt_bytes(self.wasted)) } else { "None found".into() }
            }
            Tab::Duplicates => "Not checked yet".into(),
        }
    }

    pub(super) fn rail(&mut self, ui: &mut egui::Ui, t: &Theme) {
        // short windows get shorter entries; shorter still, and the rail scrolls
        let gap = if ui.available_height() < 390.0 { 2.0 } else { 4.0 };
        let tall = ((ui.available_height() - 36.0 - 6.0 * gap) / TABS.len() as f32).floor().clamp(42.0, 54.0);
        egui::ScrollArea::vertical().id_salt("rail").auto_shrink([false, false]).show(ui, |ui| self.rail_rows(ui, t, tall, gap));
    }

    fn rail_rows(&mut self, ui: &mut egui::Ui, t: &Theme, tall: f32, gap: f32) {
        let shut = self.prefs.shut;
        ui.spacing_mut().item_spacing.y = gap;
        let row = |ui: &mut egui::Ui, h: f32| ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
        let (r, resp) = row(ui, 36.0);
        let tip = if shut { "Show the side panel ( [ )" } else { "Hide the side panel ( [ )" };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, 9.0, t.hover);
        }
        let at = |r: Rect| Rect::from_center_size(Pos2::new(r.left() + 23.0, r.center().y), Vec2::splat(21.0));
        self.art.icon(ui.painter(), if shut { "i-unfold" } else { "i-fold" }, at(r), t.ink3);
        if !shut {
            ui.painter().text(Pos2::new(r.left() + 46.0, r.center().y), Align2::LEFT_CENTER, "Hide panel", font(14.5), t.ink3);
        }
        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.fold(!shut);
        }
        for (tab, name, icon) in TABS {
            let (r, resp) = row(ui, tall);
            let on = self.tab == tab && !shut;
            let figure = self.figure(tab);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{name}, {figure}")));
            if on || resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 9.0, if on { t.sel } else { t.hover });
            }
            self.art.icon(ui.painter(), icon, at(r), if on { t.gilt } else { t.ink2 });
            if !shut {
                let p = ui.painter();
                put_left(p, fit(p, name, bold(15.5), t.ink, r.width() - 54.0), r.left() + 46.0, r.center().y - 8.0);
                put_left(p, fit(p, &figure, font(13.0), t.ink3, r.width() - 54.0), r.left() + 46.0, r.center().y + 10.5);
            }
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = if shut { resp.on_hover_text(format!("{name}, {figure}")) } else { resp };
            if resp.clicked() {
                self.tab = tab;
                self.search.clear();
                self.stale = true;
                self.fold(false);
            }
        }
    }

    pub(super) fn fold(&mut self, shut: bool) {
        if self.prefs.shut != shut {
            self.prefs.shut = shut;
            self.pop = None;
            self.save_prefs();
        }
    }

    /// Work out the lines of the current list. Kept until something changes.
    fn build(&mut self, s: &Store) {
        let mut out = Vec::new();
        let live = |id: &u32| s.nodes[*id as usize].alive;
        let q = self.search.trim().to_string();
        if !q.is_empty() {
            let hits = scan::search(s, 0, &q, 1000);
            self.title = match hits.len() {
                0 => "Nothing found".into(),
                1000 => "1,000 largest matches".into(),
                n => format!("{} found", fmt_n(n as u64)),
            };
            self.sub = format!("Names matching “{q}”, largest first. * and ? work too.");
            out.extend(hits.into_iter().map(|id| Item::File { id, dated: false, keep: false }));
            self.rows = out;
            return;
        }
        let (title, sub) = match self.tab {
            Tab::Folders => {
                // depth first, using a stack so a deep tree cannot overflow
                let mut stack: Vec<(u32, u8)> = Vec::new();
                let push = |stack: &mut Vec<(u32, u8)>, id: u32, d: u8| {
                    stack.extend(sorted_children(s, id, self.sort.0, self.sort.1).into_iter().rev().map(|c| (c, d)));
                };
                push(&mut stack, 0, 0);
                while let Some((id, d)) = stack.pop() {
                    out.push(Item::Tree(id, d));
                    if s.nodes[id as usize].is_dir && self.open.contains(&id) {
                        push(&mut stack, id, d.saturating_add(1));
                    }
                }
                ("Folders", "Double-click a folder to open it in the chart")
            }
            Tab::Types => {
                let snap = self.snap.as_ref().unwrap();
                let mut kinds: Vec<u8> = (0..9).filter(|k| snap.kinds[*k as usize].0 > 0).collect();
                kinds.sort_by_key(|k| std::cmp::Reverse(snap.kinds[*k as usize].0));
                out.extend(kinds.into_iter().map(Item::Kind));
                let mut exts: Vec<usize> = (0..s.exts.len()).filter(|e| s.exts[*e].bytes > 0 && self.kind.map_or(true, |k| s.exts[*e].slot.min(8) == k)).collect();
                exts.sort_unstable_by_key(|e| std::cmp::Reverse(s.exts[*e].bytes));
                let of = self.kind.map_or("Extensions".into(), |k| format!("Extensions in {}", scan::kind_name(k)));
                out.push(Item::Title(of));
                out.extend(exts.into_iter().take(200).map(Item::Ext));
                ("File types", "Click a kind to spotlight it in the chart")
            }
            Tab::Largest => {
                out.extend(s.largest.iter().filter(|i| live(i)).map(|id| Item::File { id: *id, dated: false, keep: false }));
                ("Largest files", "The biggest files in this scan")
            }
            Tab::Old => {
                if let Some(f) = &self.found {
                    out.extend(f.old.iter().filter(|i| live(i)).map(|id| Item::File { id: *id, dated: true, keep: false }));
                    if out.is_empty() {
                        out.push(Item::Note("Nothing here. No file over 50 MiB has gone a year without a change.".into()));
                    }
                }
                ("Old and large", "Files over 50 MiB that nobody has changed for a year")
            }
            Tab::Duplicates => {
                self.duplicates(s, &mut out);
                ("Duplicates", "Matched by reading the whole file, not by name")
            }
            Tab::Clean => {
                if let Some(f) = &self.found {
                    for g in &f.clean {
                        let ids: Vec<u32> = g.ids.iter().copied().filter(live).collect();
                        if ids.is_empty() {
                            continue;
                        }
                        out.push(Item::Group { title: g.title.into(), bytes: g.bytes, note: g.note.into() });
                        let all = self.unrolled.contains(g.key);
                        out.extend(ids.iter().take(if all { ids.len() } else { 4 }).map(|id| Item::File { id: *id, dated: g.safety == Safety::Review, keep: false }));
                        if ids.len() > 4 {
                            out.push(Item::More(if all { "Show fewer".into() } else { format!("Show {} more", ids.len() - 4) }, g.key));
                        }
                        if g.safety == Safety::Trash {
                            out.push(Item::Button("Empty the trash…", Do::EmptyTrash));
                        } else {
                            let label = match ids.len() {
                                1 => "Delete this…".into(),
                                n if n < g.count => format!("Delete the {} largest…", fmt_n(n as u64)),
                                n => format!("Delete these {}…", fmt_n(n as u64)),
                            };
                            out.push(Item::Delete(ids, label, None));
                        }
                    }
                    if out.is_empty() {
                        out.push(Item::Note("Nothing to clean up. No caches, build output or leftovers worth your time.".into()));
                    }
                }
                ("Clean up", "Things you can probably do without. Nothing is deleted until you confirm.")
            }
        };
        self.title = title.into();
        self.sub = sub.into();
        self.rows = out;
    }

    fn duplicates(&mut self, s: &Store, out: &mut Vec<Item>) {
        let core = self.core.clone();
        let job = &core.dupes;
        let stage = job.stage.load(Ordering::SeqCst);
        self.wasted = 0;
        if stage == STAGE_IDLE {
            out.push(Item::Note("Diskhoji can compare every file over 1 MiB and show the ones that are exactly the same. It reads only files that could match.".into()));
            out.push(Item::Button("Look for duplicates", Do::FindCopies));
            return;
        }
        if job.busy() {
            let (done, total) = (job.done.load(Ordering::Relaxed), job.total.load(Ordering::Relaxed));
            out.push(Item::Note(if total > 0 { format!("Comparing contents. {} of {} read.", fmt_bytes(done.min(total)), fmt_bytes(total)) } else { "Finding files of the same size…".into() }));
            out.push(Item::Button("Stop", Do::StopLooking));
            return;
        }
        let groups = job.groups.lock().unwrap();
        for g in groups.iter() {
            let files: Vec<_> = g.files.iter().filter(|f| (f.id as usize) < s.nodes.len() && s.nodes[f.id as usize].alive).collect();
            if files.len() < 2 {
                continue;
            }
            let extra = g.size * (files.len() as u64 - 1);
            self.wasted += extra;
            if out.len() > 2400 {
                continue;
            }
            out.push(Item::Group { title: format!("{} identical files", files.len()), bytes: extra, note: "One copy is enough. The oldest one is kept.".into() });
            out.extend(files.iter().enumerate().map(|(i, f)| Item::File { id: f.id, dated: false, keep: i == 0 }));
            let label = if files.len() == 2 { "Delete the extra copy…".into() } else { format!("Delete {} extra copies…", files.len() - 1) };
            let keeper = Keeper { path: files[0].path.clone(), size: g.size, mtime: files[0].mtime };
            out.push(Item::Delete(files[1..].iter().map(|f| f.id).collect(), label, Some(keeper)));
        }
        if out.is_empty() {
            out.push(Item::Note("No duplicates. Every file over 1 MiB here is one of a kind.".into()));
        }
        let unread = job.unread.load(Ordering::Relaxed);
        if unread > 0 {
            out.push(Item::Note(format!("{} files couldn't be read, so they were not compared.", fmt_n(unread))));
        }
    }

    pub(super) fn side(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        let busy = self.tab == Tab::Duplicates && self.core.dupes.busy();
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        // once more after the search ends, to show what it found
        if self.stale || busy || self.was_busy {
            self.stale = false;
            self.was_busy = busy;
            self.build(s);
            self.rows_w = 0.0;
        }
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.label(strong(self.title.clone(), 21.0, t.ink));
            if self.tab == Tab::Folders && self.search.trim().is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.sort_picker(ui));
            }
        });
        ui.add(egui::Label::new(text(self.sub.clone(), 13.5, t.ink3)).wrap());
        ui.add_space(6.0);
        let rows = std::mem::take(&mut self.rows);
        let key = (self.tab, self.search.clone());
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if self.list_key != key {
            self.list_key = key;
            area = area.vertical_scroll_offset(0.0);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let bar = ui.spacing().scroll.allocated_width() + 2.0;
        let w = ui.available_width() - bar;
        if self.rows_w != w {
            self.rows_w = w;
            let mut y = 0.0;
            let p = ui.painter().clone();
            self.tops = rows.iter().map(|r| { let a = y; y += self.height(&p, t, s, r, w); a }).collect();
            self.tops.push(y);
        }
        let tops = std::mem::take(&mut self.tops);
        let y = tops[rows.len()];
        let tall = |i: usize| tops[i + 1] - tops[i];
        let goal = self.scroll_to.take().and_then(|id| rows.iter().position(|r| r.id() == Some(id)));
        area.show_viewport(ui, |ui, view| {
            ui.set_height(y);
            let origin = ui.max_rect().min;
            if let Some(i) = goal {
                let r = Rect::from_min_size(origin + Vec2::new(0.0, tops[i]), Vec2::new(w, tall(i)));
                if tops[i] < view.top() || tops[i + 1] > view.bottom() {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
            }
            let first = tops.partition_point(|a| *a < view.top()).saturating_sub(1);
            for (i, row) in rows.iter().enumerate().skip(first) {
                if tops[i] > view.bottom() {
                    break;
                }
                let r = Rect::from_min_size(origin + Vec2::new(0.0, tops[i]), Vec2::new(w, tall(i)));
                self.line(ui, t, s, row, r, acts);
            }
        });
        self.rows = rows;
        self.tops = tops;
    }

    /// The words of a file's row: its name, and where it lives.
    fn file_words(&self, p: &egui::Painter, t: &Theme, s: &Store, id: u32, dated: bool, keep: bool, w: f32) -> (Lines, Lines) {
        let n = &s.nodes[id as usize];
        let size = p.layout_no_wrap(fmt_bytes(n.size), font(14.5), t.ink2).size().x + 18.0;
        let tag = if keep { p.layout_no_wrap("keep".into(), bold(12.5), t.gilt).size().x + 18.0 } else { 0.0 };
        let mut folder = scan::path_of(s, n.parent);
        if let Some(rest) = s.nodes[0].alive.then(|| folder.strip_prefix(&s.root_path)).flatten() {
            folder = if rest.is_empty() { leaf(&s.root_path) } else { rest.trim_start_matches(['/', '\\']).to_string() };
        }
        let sub = if dated { format!("Changed {}, in {folder}", ago(self.now, n.mtime)) } else { folder };
        (full(p, s.name(id), font(15.0), t.ink, w - 30.0 - size - tag), full(p, &sub, font(13.0), t.ink3, w - 36.0))
    }

    /// The figure at the right of a folder row, and how wide its name may be.
    fn tree_words(&self, p: &egui::Painter, s: &Store, id: u32, depth: u8, w: f32, c: Color32) -> (Lines, f32) {
        let n = &s.nodes[id as usize];
        let what = match self.sort.0 {
            SortKey::Items => n_files(if n.is_dir { n.files as u64 } else { 1 }),
            SortKey::Date => ago(self.now, n.mtime),
            _ => fmt_bytes(n.size),
        };
        let g = p.layout_no_wrap(what, font(14.5), c);
        let room = w - 48.0 - (depth as f32 * 16.0).min(w * 0.45) - g.size().x - 18.0;
        (g, room)
    }

    fn ext_words(p: &egui::Painter, t: &Theme, x: &scan::ExtStat, w: f32) -> (Lines, Lines) {
        let name = if x.name.is_empty() { "no extension".to_string() } else { format!(".{}", x.name) };
        let d = scan::ext_description(&x.name);
        let d = if d.is_empty() { n_files(x.files) } else { format!("{d}, {}", n_files(x.files)) };
        (full(p, &name, font(15.0), t.ink, w - 130.0), full(p, &d, font(13.0), t.ink3, w - 36.0))
    }

    fn group_title(p: &egui::Painter, t: &Theme, title: &str, bytes: u64, w: f32) -> Lines {
        let size = p.layout_no_wrap(fmt_bytes(bytes), bold(15.5), t.ink).size().x;
        full(p, title, bold(16.0), t.ink, w - size - 26.0)
    }

    fn height(&self, p: &egui::Painter, t: &Theme, s: &Store, row: &Item, w: f32) -> f32 {
        match row {
            Item::Tree(id, d) => {
                // a quick sum of letter widths settles almost every name
                let f = if s.nodes[*id as usize].is_dir { bold(15.0) } else { font(15.0) };
                let name = s.name(*id);
                // widest figure there is, so this needs no layout per row
                let least = w - 48.0 - (*d as f32 * 16.0).min(w * 0.45) - 118.0;
                if p.ctx().fonts(|fonts| name.chars().map(|c| fonts.glyph_width(&f, c)).sum::<f32>()) < least {
                    return 31.0;
                }
                let (_, room) = self.tree_words(p, s, *id, *d, w, t.ink2);
                31.0 + extra(&full(p, name, f, t.ink, room))
            }
            Item::File { id, dated, keep } => {
                let (name, sub) = self.file_words(p, t, s, *id, *dated, *keep, w);
                50.0 + extra(&name) + extra(&sub)
            }
            Item::Kind(_) => 62.0,
            Item::Ext(e) => {
                let (name, sub) = Self::ext_words(p, t, &s.exts[*e], w);
                50.0 + extra(&name) + extra(&sub)
            }
            Item::Title(_) => 42.0,
            Item::Group { title, bytes, note } => 40.0 + extra(&Self::group_title(p, t, title, *bytes, w)) + full(p, note, font(13.0), t.ink3, w - 16.0).size().y,
            Item::Note(n) => 14.0 + full(p, n, font(14.5), t.ink2, w - 16.0).size().y,
            Item::Delete(..) | Item::Button(..) => 54.0,
            Item::More(..) => 30.0,
        }
    }

    fn sort_picker(&mut self, ui: &mut egui::Ui) {
        const WAYS: [(&str, (SortKey, bool)); 4] = [
            ("Largest first", (SortKey::Size, true)),
            ("By name", (SortKey::Name, false)),
            ("Most files", (SortKey::Items, true)),
            ("Newest first", (SortKey::Date, true)),
        ];
        let now = WAYS.iter().find(|w| w.1 == self.sort).map_or("Largest first", |w| w.0);
        let was = self.sort;
        egui::ComboBox::from_id_salt("sort").width(118.0).selected_text(now).show_ui(ui, |ui| {
            for (name, way) in WAYS {
                ui.selectable_value(&mut self.sort, way, name);
            }
        });
        self.stale |= was != self.sort;
    }

    /// A line that stands for a file or folder: click, menu, highlight.
    fn node_line(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, id: u32, r: Rect, acts: &mut Vec<Act>) -> bool {
        let resp = ui.interact(r, egui::Id::new(("line", s.generation, id, r.left() as i32, self.tab as u8)), Sense::click());
        let chosen = self.sel == Some(id) || self.sel_multi.contains(&id);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, chosen, s.name(id)));
        if chosen || resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r.shrink2(Vec2::new(0.0, 0.5)), 7.0, if chosen { t.sel } else { t.hover });
        }
        if resp.clicked() {
            self.pop = None;
            acts.push(if ui.input(|i| i.modifiers.command) { Act::ToggleSelect(id) } else { Act::Select(id) });
        }
        if resp.double_clicked() {
            acts.push(Act::Zoom(id));
        }
        if resp.secondary_clicked() && !self.sel_multi.contains(&id) {
            acts.push(Act::Select(id));
        }
        let many = self.sel_multi.len();
        resp.context_menu(|ui| node_menu(ui, t, s, id, many, acts));
        resp.hovered()
    }

    fn line(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, row: &Item, r: Rect, acts: &mut Vec<Act>) {
        let p = ui.painter().clone();
        let mid = r.center().y;
        let chip = |x: f32, y: f32, c: Color32| p.rect_filled(Rect::from_center_size(Pos2::new(x + 6.0, y), Vec2::splat(12.0)), 3.0, c);
        let right = |s: String, y: f32, c: Color32| -> f32 {
            let g = p.layout_no_wrap(s, font(14.5), c);
            let w = g.size().x;
            put_left(&p, g, r.right() - 8.0 - w, y);
            w + 18.0
        };
        let share = |z: u64, of: u64, c: Color32| {
            let w = (r.width() - 16.0) * (z as f32 / of.max(1) as f32).min(1.0);
            p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 8.0, r.bottom() - 3.0), Vec2::new(w, 2.0)), 1.0, c.gamma_multiply(0.8));
        };
        match row {
            Item::Tree(id, depth) => {
                let mid = r.top() + 15.5;
                let n = &s.nodes[*id as usize];
                let c = t.kind(s.slot(*id));
                let x = r.left() + 6.0 + (*depth as f32 * 16.0).min(r.width() * 0.45);
                self.node_line(ui, t, s, *id, r, acts);
                if n.is_dir && n.child_count > 0 {
                    let open = self.open.contains(id);
                    let b = Rect::from_center_size(Pos2::new(x + 9.0, mid), Vec2::splat(26.0));
                    let resp = ui.interact(b, egui::Id::new(("twist", s.generation, *id)), Sense::click());
                    let ink = if resp.hovered() { t.ink } else { t.ink3 };
                    self.art.icon(&p, if open { "i-down" } else { "i-right" }, Rect::from_center_size(b.center(), Vec2::splat(15.0)), ink);
                    if resp.clicked() {
                        if !self.open.remove(id) {
                            self.open.insert(*id);
                        }
                        self.stale = true;
                    }
                }
                chip(x + 22.0, mid, c);
                let (figure, room) = self.tree_words(&p, s, *id, *depth, r.width(), t.ink2);
                let w = figure.size().x;
                put_left(&p, figure, r.right() - 8.0 - w, mid);
                put_top(&p, full(&p, s.name(*id), if n.is_dir { bold(15.0) } else { font(15.0) }, t.ink, room), x + 42.0, mid);
                share(n.size, s.nodes[n.parent as usize].size, c);
            }
            Item::File { id, dated, keep } => {
                let n = &s.nodes[*id as usize];
                self.node_line(ui, t, s, *id, r, acts);
                chip(r.left() + 8.0, r.top() + 16.0, t.kind(s.slot(*id)));
                let w = right(fmt_bytes(n.size), r.top() + 16.0, t.ink2);
                if *keep {
                    let g = p.layout_no_wrap("keep".into(), bold(12.5), t.gilt);
                    let b = Rect::from_min_size(Pos2::new(r.right() - w - g.size().x - 14.0, r.top() + 7.0), Vec2::new(g.size().x + 12.0, 18.0));
                    p.rect_filled(b, 9.0, t.sel);
                    put_left(&p, g, b.left() + 6.0, b.center().y);
                }
                let (name, sub) = self.file_words(&p, t, s, *id, *dated, *keep, r.width());
                let down = extra(&name);
                put_top(&p, name, r.left() + 28.0, r.top() + 16.0);
                put_top(&p, sub, r.left() + 28.0, r.top() + 36.0 + down);
            }
            Item::Kind(k) => {
                let (z, files) = self.snap.as_ref().unwrap().kinds[*k as usize];
                let resp = ui.interact(r, egui::Id::new(("kind", *k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, self.kind == Some(*k), scan::kind_name(*k)));
                if self.kind == Some(*k) || resp.hovered() || resp.has_focus() {
                    p.rect_filled(r, 7.0, if self.kind == Some(*k) { t.sel } else { t.hover });
                }
                chip(r.left() + 8.0, r.top() + 19.0, t.kinds[*k as usize]);
                right(fmt_bytes(z), r.top() + 19.0, t.ink2);
                p.text(Pos2::new(r.left() + 28.0, r.top() + 19.0), Align2::LEFT_CENTER, scan::kind_name(*k), bold(15.5), t.ink);
                let total = s.nodes[0].size;
                p.text(Pos2::new(r.left() + 28.0, r.top() + 40.0), Align2::LEFT_CENTER, format!("{}, {} of this scan", n_files(files), fmt_pct(100.0 * z as f64 / total.max(1) as f64)), font(13.0), t.ink3);
                share(z, total, t.kinds[*k as usize]);
                if resp.clicked() {
                    self.spotlight(*k);
                }
            }
            Item::Ext(e) => {
                let x = &s.exts[*e];
                let resp = ui.interact(r, egui::Id::new(("ext", *e)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() || resp.has_focus() {
                    p.rect_filled(r, 7.0, t.hover);
                }
                chip(r.left() + 8.0, r.top() + 16.0, t.kind(x.slot));
                right(fmt_bytes(x.bytes), r.top() + 16.0, t.ink2);
                let (name, sub) = Self::ext_words(&p, t, x, r.width());
                let down = extra(&name);
                put_top(&p, name, r.left() + 28.0, r.top() + 16.0);
                put_top(&p, sub, r.left() + 28.0, r.top() + 36.0 + down);
                if resp.on_hover_text("Click to list them.").clicked() && !x.name.is_empty() {
                    self.search = format!("*.{}", x.name);
                    self.stale = true;
                }
            }
            Item::Title(s) => {
                p.text(Pos2::new(r.left() + 8.0, r.bottom() - 15.0), Align2::LEFT_CENTER, s, bold(15.5), t.ink2);
            }
            Item::Group { title, bytes, note } => {
                p.hline(r.left()..=r.right(), r.top() + 6.0, Stroke::new(1.0_f32, t.line));
                let y = r.top() + 24.0;
                let g = p.layout_no_wrap(fmt_bytes(*bytes), bold(15.5), t.ink);
                let w = g.size().x;
                put_left(&p, g, r.right() - 8.0 - w, y);
                let title = Self::group_title(&p, t, title, *bytes, r.width());
                let down = extra(&title);
                put_top(&p, title, r.left() + 8.0, y);
                p.galley(Pos2::new(r.left() + 8.0, r.top() + 36.0 + down), full(&p, note, font(13.0), t.ink3, r.width() - 16.0), t.ink3);
            }
            Item::Note(n) => {
                p.galley(r.min + Vec2::new(8.0, 4.0), full(&p, n, font(14.5), t.ink2, r.width() - 16.0), t.ink2);
            }
            Item::Delete(ids, label, keeper) => {
                let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(8.0, 6.0))).id_salt(("del", ids.first())));
                if button(&mut u, t, label, Btn::Bad).clicked() {
                    self.ask(ids, keeper.clone());
                }
            }
            Item::More(label, key) => {
                let resp = ui.interact(r, egui::Id::new(("more", *key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                p.text(Pos2::new(r.left() + 28.0, mid), Align2::LEFT_CENTER, label, font(14.0), if resp.hovered() { t.ink } else { t.gilt });
                if resp.clicked() {
                    if !self.unrolled.remove(key) {
                        self.unrolled.insert(key);
                    }
                    self.stale = true;
                }
            }
            Item::Button(label, what) => {
                let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(8.0, 6.0))).id_salt(*label));
                let look = if matches!(what, Do::FindCopies) { Btn::Go } else { Btn::Line };
                if button(&mut u, t, label, look).clicked() {
                    match what {
                        Do::FindCopies => { crate::start_dupes(&self.core); }
                        Do::StopLooking => self.core.dupes.cancel.store(true, Ordering::SeqCst),
                        Do::EmptyTrash => self.trash_confirm = Some(crate::trash_info().0),
                    }
                    self.stale = true;
                }
            }
        }
    }

    /// Dim every other kind in the chart, or stop doing so.
    pub(super) fn spotlight(&mut self, k: u8) {
        self.kind = if self.kind == Some(k) { None } else { Some(k) };
        self.stale = true;
    }
}
