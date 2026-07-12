//! Colours, type and the small widgets everything else is built from.

use super::*;

pub(super) struct Theme {
    pub dark: bool,
    pub bg: Color32,
    pub well: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub ink2: Color32,
    pub ink3: Color32,
    pub gold: Color32,
    /// gold that can be read as text on this background
    pub gilt: Color32,
    pub danger: Color32,
    pub hover: Color32,
    pub sel: Color32,
    pub kinds: [Color32; 9],
    pub small: Color32,
    pub free: Color32,
    pub unknown: Color32,
    pub ages: [Color32; 6],
    pub ground: Color32,
    pub terrace: Color32,
}

pub(super) const ON_GOLD: Color32 = Color32::from_rgb(0x1b, 0x13, 0x04);

pub(super) fn theme(kind: ThemeKind) -> Theme {
    let h = |l: &[&str]| -> Vec<Color32> { l.iter().map(|c| hex(c)).collect() };
    let dark = kind == ThemeKind::Dark;
    let c = if dark {
        h(&["#0b1a24", "#081319", "#10222d", "#183040", "#234050", "#e9f1f3", "#adc1ca", "#86a0ac", "#e8b65a", "#f2c878", "#f58a7b", "#3a505d", "#14303f", "#40384f", "#0f2430", "#1d3a49"])
    } else {
        h(&["#dbe7ec", "#eaf1f4", "#f8fbfc", "#ffffff", "#c3d3da", "#0f2530", "#3a5562", "#567079", "#e0a43a", "#6f4a06", "#ad3325", "#b4c4cb", "#d6e6ee", "#cfc6da", "#d3e0e6", "#c3d3da"])
    };
    let kinds = if dark {
        h(&["#1b69b2", "#d98605", "#917fe2", "#027a58", "#dd75a3", "#61af54", "#aa4223", "#2aadce", "#5b7280"])
    } else {
        h(&["#385da8", "#906900", "#8472db", "#047552", "#c96e8a", "#529835", "#95352c", "#188fb1", "#8b9fa9"])
    };
    let ages = if dark {
        h(&["#f0c36a", "#c99a4d", "#9b7f56", "#6c6a62", "#48596a", "#31485a"])
    } else {
        h(&["#8a5a00", "#b07d22", "#c9a25c", "#b9b39a", "#a3b5bf", "#8aa3b0"])
    };
    Theme {
        dark,
        bg: c[0], well: c[1], panel: c[2], raised: c[3], line: c[4], ink: c[5], ink2: c[6], ink3: c[7], gold: c[8], gilt: c[9],
        danger: c[10], small: c[11], free: c[12], unknown: c[13], ground: c[14], terrace: c[15],
        hover: if dark { Color32::from_white_alpha(14) } else { Color32::from_rgba_unmultiplied(15, 37, 48, 14) },
        sel: c[8].gamma_multiply(if dark { 0.17 } else { 0.26 }),
        kinds: kinds.try_into().unwrap(),
        ages: ages.try_into().unwrap(),
    }
}

impl Theme {
    pub fn kind(&self, slot: u8) -> Color32 {
        match slot {
            SLOT_SMALL => self.small,
            SLOT_FREE => self.free,
            SLOT_UNKNOWN => self.unknown,
            _ => self.kinds[slot.min(8) as usize],
        }
    }
}

pub(super) fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
/// lighter above zero, darker below
pub(super) fn tone(c: Color32, f: f32) -> Color32 {
    if f > 0.0 { mix(c, Color32::WHITE, f) } else { mix(c, Color32::from_rgb(0, 8, 14), -f) }
}

pub(super) fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub(super) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub(super) fn text(s: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(s).font(font(size)).color(c)
}
pub(super) fn strong(s: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(s).font(bold(size)).color(c)
}

/// One line of text, cut with … to fit `max`.
pub(super) fn fit(p: &egui::Painter, s: &str, f: FontId, c: Color32, max: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), f, c);
    job.wrap = egui::text::TextWrapping { max_width: max.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.ctx().fonts(|f| f.layout_job(job))
}

/// Text that is never cut short: it takes as many lines as it needs.
pub(super) fn full(p: &egui::Painter, s: &str, f: FontId, c: Color32, max: f32) -> Arc<egui::Galley> {
    p.layout(s.to_owned(), f, c, max.max(24.0))
}

/// Keeps both ends of a path when it cannot fit, since those say the most.
pub(super) fn fit_path(p: &egui::Painter, s: &str, f: FontId, c: Color32, max: f32) -> Arc<egui::Galley> {
    let g = p.layout_no_wrap(s.to_owned(), f.clone(), c);
    if g.size().x <= max {
        return g;
    }
    let ch: Vec<char> = s.chars().collect();
    let keep = ((ch.len() as f32 * max / g.size().x) as usize).saturating_sub(3).max(2);
    let head = keep / 3;
    let short: String = ch[..head].iter().chain(['…'].iter()).chain(&ch[ch.len() - (keep - head)..]).collect();
    fit(p, &short, f, c, max)
}

/// Paths in a dialog, each shown whole, with an optional size at the right.
pub(super) fn path_list(ui: &mut egui::Ui, t: &Theme, tall: f32, items: &[(&str, Option<u64>)]) {
    let area = egui::ScrollArea::vertical().max_height(tall).auto_shrink([false, true]);
    let line = |ui: &mut egui::Ui, (path, size): &(&str, Option<u64>), whole: bool| {
        let w = ui.available_width() - 4.0;
        let p = ui.painter().clone();
        let z = size.map(|z| p.layout_no_wrap(fmt_bytes(z), font(13.5), t.ink2));
        let room = w - z.as_ref().map_or(0.0, |z| z.size().x + 16.0);
        let g = if whole { full(&p, path, font(13.5), t.ink3, room) } else { fit_path(&p, path, font(13.5), t.ink3, room) };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, g.size().y.max(21.0)), Sense::hover());
        p.galley(r.min, g, t.ink3);
        if let Some(z) = z {
            p.galley(Pos2::new(r.right() - z.size().x, r.top()), z, t.ink2);
        }
        if !whole {
            resp.on_hover_text(*path);
        }
    };
    // thousands of paths get one line each, so only those in sight are drawn
    if items.len() > 500 {
        area.show_rows(ui, 21.0, items.len(), |ui, seen| items[seen].iter().for_each(|i| line(ui, i, false)));
    } else {
        area.show(ui, |ui| items.iter().for_each(|i| line(ui, i, true)));
    }
}

pub(super) fn put_left(p: &egui::Painter, g: Arc<egui::Galley>, x: f32, mid: f32) -> f32 {
    let w = g.size().x;
    p.galley(Pos2::new(x, mid - g.size().y / 2.0), g, Color32::WHITE);
    w
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Btn {
    Quiet,
    Line,
    Go,
    Bad,
}

pub(super) fn button(ui: &mut egui::Ui, t: &Theme, label: &str, kind: Btn) -> egui::Response {
    let (ink, fill, edge) = match kind {
        Btn::Quiet => (t.ink2, Color32::TRANSPARENT, Stroke::NONE),
        Btn::Line => (t.ink2, Color32::TRANSPARENT, Stroke::new(1.0_f32, t.line)),
        Btn::Go => (ON_GOLD, t.gold, Stroke::NONE),
        Btn::Bad => (t.danger, Color32::TRANSPARENT, Stroke::new(1.0_f32, t.line)),
    };
    let f = if kind == Btn::Go { bold(15.5) } else { font(15.5) };
    let g = ui.painter().layout_no_wrap(label.to_owned(), f, ink);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 28.0, 36.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let on = resp.hovered() || resp.has_focus();
    let fill = if on { if kind == Btn::Go { tone(fill, 0.12) } else { t.hover } } else { fill };
    ui.painter().rect(r, 8.0, fill, if resp.has_focus() { Stroke::new(2.0_f32, t.gold) } else { edge });
    ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl Native {
    /// Icon and optional label. `glow` draws attention with a golden halo.
    pub(super) fn icon_button(&mut self, ui: &mut egui::Ui, t: &Theme, icon: &str, label: &str, tip: &str, glow: bool) -> egui::Response {
        let ink = if glow { t.gilt } else { t.ink2 };
        let g = ui.painter().layout_no_wrap(label.to_owned(), if glow { bold(15.5) } else { font(15.5) }, ink);
        let w = if label.is_empty() { 40.0 } else { g.size().x + 48.0 };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if label.is_empty() { tip } else { label }));
        let p = ui.painter();
        if glow {
            // breathes for a while after the screen appears, then holds
            // steady so an idle window costs nothing
            let age = self.shown_at.elapsed().as_secs_f32();
            let beat = if age < 14.0 {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
                0.5 - 0.5 * (age * 2.4 + r.left() * 0.02).cos()
            } else {
                0.45
            };
            let halo = egui::epaint::Shadow { offset: Vec2::ZERO, blur: 8.0 + 12.0 * beat, spread: 1.0 + 2.0 * beat, color: t.gold.gamma_multiply(0.3 + 0.35 * beat) };
            p.add(halo.as_shape(r.shrink(1.0), 18.0));
            p.rect_filled(r, 18.0, mix(t.panel, t.gold, if resp.hovered() { 0.4 } else { 0.24 }));
        } else if resp.hovered() {
            p.rect_filled(r, 8.0, t.hover);
        }
        if resp.has_focus() {
            p.rect_stroke(r, if glow { 18.0 } else { 8.0 }, Stroke::new(2.0_f32, t.gold));
        }
        let at = Rect::from_center_size(Pos2::new(r.left() + 20.0, r.center().y), Vec2::splat(20.0));
        self.art.icon(p, icon, at, ink);
        p.galley(Pos2::new(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, ink);
        resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    pub(super) fn close_button(&mut self, ui: &mut egui::Ui, t: &Theme, at: Pos2) -> bool {
        let r = Rect::from_center_size(at, Vec2::splat(34.0));
        let resp = ui.interact(r, ui.id().with("close"), Sense::click()).on_hover_text("Close (Esc)");
        ui.painter().circle_filled(at, 17.0, if resp.hovered() { t.sel } else { t.hover });
        self.art.icon(ui.painter(), "i-close", r.shrink(7.0), t.ink2);
        resp.clicked()
    }

    /// A dialog over a dimmed window. Returns true when it should close.
    pub(super) fn card(&mut self, ctx: &egui::Context, t: &Theme, id: &str, width: f32, add: impl FnOnce(&mut Self, &mut egui::Ui)) -> bool {
        Self::dim(ctx, &format!("{id}-dim"));
        let mut close = false;
        egui::Window::new(id)
            .title_bar(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(card_frame(t))
            .show(ctx, |ui| {
                let w = width.min(ctx.screen_rect().width() - 80.0);
                ui.set_width(w);
                let corner = ui.max_rect().right_top() + Vec2::new(-17.0, 15.0);
                add(self, ui);
                close = self.close_button(ui, t, corner);
            });
        close || ctx.input(|i| i.key_pressed(egui::Key::Escape))
    }
}

pub(super) fn card_frame(t: &Theme) -> egui::Frame {
    egui::Frame::default()
        .fill(t.raised)
        .stroke(Stroke::new(1.0_f32, t.line))
        .rounding(14.0)
        .inner_margin(egui::Margin::same(22.0))
        .shadow(egui::epaint::Shadow { offset: Vec2::new(0.0, 14.0), blur: 44.0, spread: 0.0, color: Color32::from_black_alpha(90) })
}

pub(super) fn apply_style(ctx: &egui::Context, kind: ThemeKind) {
    let t = theme(kind);
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Heading, bold(22.0)),
        (TextStyle::Body, font(15.5)),
        (TextStyle::Monospace, FontId::monospace(14.0)),
        (TextStyle::Button, font(15.5)),
        (TextStyle::Small, font(13.5)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.icon_width = 18.0;
    style.spacing.menu_margin = egui::Margin::same(8.0);
    // always in sight when there is more to see, with room of its own
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 11.0,
        floating_width: 9.0,
        floating_allocated_width: 14.0,
        handle_min_length: 36.0,
        dormant_background_opacity: 1.0,
        active_background_opacity: 1.0,
        interact_background_opacity: 1.0,
        dormant_handle_opacity: 0.55,
        active_handle_opacity: 0.7,
        interact_handle_opacity: 0.9,
        ..egui::style::ScrollStyle::floating()
    };
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = t.panel;
    v.window_fill = t.raised;
    v.extreme_bg_color = t.well;
    v.faint_bg_color = t.hover;
    v.override_text_color = Some(t.ink);
    v.selection.bg_fill = t.gold.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, t.ink);
    v.hyperlink_color = t.gilt;
    v.menu_rounding = Rounding::same(10.0);
    v.popup_shadow.color = Color32::from_black_alpha(70);
    v.window_stroke = Stroke::new(1.0_f32, t.line);
    let w = &mut v.widgets;
    for (s, fill, edge, ink) in [
        (&mut w.noninteractive, t.raised, t.line, t.ink2),
        (&mut w.inactive, t.well, t.line, t.ink2),
        (&mut w.hovered, t.well, t.gold, t.ink),
        (&mut w.active, t.sel, t.gold, t.ink),
        (&mut w.open, t.well, t.gold, t.ink),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0_f32, edge);
        s.fg_stroke = Stroke::new(1.3_f32, ink);
        s.rounding = Rounding::same(6.0);
    }
    style.visuals = v;
    ctx.set_style(style);
}

/// Mukta for the interface; the bundled fallbacks fill in whatever scripts
/// and symbols turn up in file names.
pub(super) fn fonts() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    let tweak = egui::FontTweak { y_offset_factor: -0.02, ..Default::default() };
    f.font_data.insert("mukta".into(), egui::FontData::from_static(include_bytes!("../../assets/Mukta-Regular.ttf")).tweak(tweak));
    f.font_data.insert("mukta-bold".into(), egui::FontData::from_static(include_bytes!("../../assets/Mukta-SemiBold.ttf")).tweak(tweak));
    f.font_data.insert("dejavu".into(), egui::FontData::from_static(include_bytes!("../../assets/DejaVuSans.ttf")));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        f.families.entry(fam).or_default().push("dejavu".into());
    }
    let rest = f.families[&FontFamily::Proportional].clone();
    let with = |first: &str| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with("mukta"));
    f.families.insert(FontFamily::Name("bold".into()), with("mukta-bold"));
    f
}
