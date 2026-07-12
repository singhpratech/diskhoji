//! Everything that opens on top: the pop-up beside a block, dialogs, the game.

use super::look::*;
use super::*;

impl Native {
    pub(super) fn dim(ctx: &egui::Context, id: &str) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new(id)).fixed_pos(screen.min).order(egui::Order::Middle).show(ctx, |ui| {
            // swallow every click outside the dialog
            let _ = ui.allocate_response(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        });
    }

    /// Details beside the block that was clicked.
    pub(super) fn popup(&mut self, ctx: &egui::Context, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        let Some(pop) = self.pop.clone() else { return };
        if pop.id as usize >= s.nodes.len() || !s.nodes[pop.id as usize].alive {
            self.pop = None;
            return;
        }
        let id = egui::Id::new("pop");
        let size = ctx.memory(|m| m.area_rect(id)).map_or(Vec2::new(350.0, 380.0), |r| r.size());
        let a = pop.area;
        let x = if pop.right + 16.0 + size.x < a.right() - 8.0 {
            pop.right + 16.0
        } else if pop.left - 16.0 - size.x > a.left() + 8.0 {
            pop.left - 16.0 - size.x
        } else if (pop.left + pop.right) / 2.0 < a.center().x {
            a.right() - size.x - 8.0
        } else {
            a.left() + 8.0
        };
        let y = (pop.y - 40.0).min(a.bottom() - size.y - 8.0).max(a.top() + 8.0);
        let n = &s.nodes[pop.id as usize];
        let mut shut = false;
        egui::Area::new(id).order(egui::Order::Middle).fixed_pos(Pos2::new(x, y)).show(ctx, |ui| {
            card_frame(t).inner_margin(egui::Margin::same(18.0)).show(ui, |ui| {
                ui.set_width(314.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.spacing_mut().interact_size.y = 21.0;
                let corner = ui.max_rect().right_top() + Vec2::new(-17.0, 13.0);
                let p = ui.painter().clone();
                let (r, _) = ui.allocate_exact_size(Vec2::new(272.0, 26.0), Sense::hover());
                put_left(&p, fit(&p, s.name(pop.id), bold(18.0), t.ink, 270.0), r.left(), r.center().y);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(314.0, 20.0), Sense::hover());
                let path = scan::path_of(s, if pop.id == 0 { 0 } else { n.parent });
                put_left(&p, fit(&p, &path, font(13.0), t.ink3, 312.0), r.left(), r.center().y);
                resp.on_hover_text(&path);
                ui.horizontal(|ui| {
                    ui.label(strong(fmt_bytes(n.size), 30.0, t.ink));
                    ui.label(text(format!("{} of this scan", fmt_pct(100.0 * n.size as f64 / s.nodes[0].size.max(1) as f64)), 14.0, t.ink2));
                });
                let fact = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(76.0, 21.0), Sense::hover());
                        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, k, font(14.0), t.ink3);
                        ui.label(text(v, 14.0, t.ink));
                    });
                };
                fact(ui, if n.is_dir { "Mostly" } else { "Kind" }, scan::kind_name(s.slot(pop.id)).into());
                if n.is_dir {
                    fact(ui, "Contains", n_files(n.files as u64));
                }
                fact(ui, "Changed", ago(self.now, n.mtime));
                if n.is_dir {
                    ui.add_space(4.0);
                    for c in sorted_children(s, pop.id, SortKey::Size, true).into_iter().take(3) {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(314.0, 29.0), Sense::click());
                        if resp.hovered() || resp.has_focus() {
                            ui.painter().rect_filled(r.expand2(Vec2::new(6.0, 0.0)), 6.0, t.hover);
                        }
                        let p = ui.painter();
                        p.rect_filled(Rect::from_center_size(Pos2::new(r.left() + 6.0, r.center().y), Vec2::splat(12.0)), 3.0, t.kind(s.slot(c)));
                        let z = p.layout_no_wrap(fmt_bytes(s.nodes[c as usize].size), font(14.0), t.ink2);
                        let w = z.size().x;
                        put_left(p, z, r.right() - w, r.center().y);
                        put_left(p, fit(p, s.name(c), font(14.5), t.ink, r.width() - w - 34.0), r.left() + 20.0, r.center().y);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            acts.push(Act::Select(c));
                            self.pop = Some(Pop { id: c, ..pop.clone() });
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if n.is_dir {
                        if button(ui, t, "Go inside", Btn::Go).clicked() {
                            acts.push(Act::Zoom(pop.id));
                            shut = true;
                        }
                    } else if button(ui, t, "Open", Btn::Go).clicked() {
                        acts.push(Act::Open(pop.id));
                    }
                    if button(ui, t, "Show in folder", Btn::Line).clicked() {
                        acts.push(Act::Reveal(pop.id));
                    }
                    if !scan::is_protected(s, pop.id) && button(ui, t, "Delete…", Btn::Bad).clicked() {
                        acts.push(Act::AskDelete(pop.id));
                        shut = true;
                    }
                });
                shut |= self.close_button(ui, t, corner);
            });
        });
        if shut {
            self.pop = None;
        }
    }

    pub(super) fn delete_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(targets) = self.delete_target.clone() else { return };
        let bytes: u64 = targets.iter().map(|d| d.size).sum();
        let mut confirm = None;
        let mut close = self.card(ctx, t, "delete", 520.0, |_, ui| {
            let title = if targets.len() == 1 { format!("Delete {}?", targets[0].name) } else { format!("Delete {} items?", fmt_n(targets.len() as u64)) };
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - 40.0);
                ui.add(egui::Label::new(strong(title, 21.0, t.ink)).wrap());
            });
            if targets.len() == 1 {
                let d = &targets[0];
                let more = if d.dir { format!(", {}", n_files(d.files as u64)) } else { String::new() };
                ui.add(egui::Label::new(text(format!("{}{more}, at {}", fmt_bytes(bytes), d.path), 15.0, t.ink2)).wrap());
            } else {
                ui.label(text(format!("{} in total", fmt_bytes(bytes)), 15.0, t.ink2));
                egui::ScrollArea::vertical().max_height(150.0).auto_shrink([false, true]).show_rows(ui, 21.0, targets.len(), |ui, seen| {
                    for d in &targets[seen] {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 21.0), Sense::hover());
                        let p = ui.painter();
                        let z = p.layout_no_wrap(fmt_bytes(d.size), font(13.5), t.ink2);
                        let w = z.size().x;
                        put_left(p, z, r.right() - w - 12.0, r.center().y);
                        put_left(p, fit(p, &d.path, font(13.5), t.ink3, r.width() - w - 28.0), r.left(), r.center().y);
                    }
                });
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(text("Moving to the trash is reversible, and the space is freed when you empty it. Deleting permanently frees it now and can't be undone.", 15.0, t.ink2)).wrap());
            ui.add_space(12.0);
            foot(ui, |ui| {
                if button(ui, t, "Move to trash", Btn::Go).clicked() {
                    confirm = Some(true);
                }
                if button(ui, t, "Delete permanently", Btn::Bad).clicked() {
                    confirm = Some(false);
                }
                if button(ui, t, "Cancel", Btn::Quiet).clicked() {
                    confirm = None;
                    self_close(ui);
                }
            });
        });
        close |= took_close(ctx);
        // Enter belongs to a focused button if there is one
        if !close && confirm.is_none() && ctx.memory(|m| m.focused().is_none()) && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            confirm = Some(true);
        }
        if close || confirm.is_some() {
            self.delete_target = None;
        }
        if let Some(to_trash) = confirm {
            self.do_delete(targets, to_trash);
        }
    }

    pub(super) fn props_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(p) = self.props.clone() else { return };
        let close = self.card(ctx, t, "props", 520.0, |me, ui| {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - 40.0);
                ui.add(egui::Label::new(strong(&p.name, 20.0, t.ink)).wrap());
            });
            ui.add_space(6.0);
            egui::Grid::new("props").num_columns(2).spacing([18.0, 5.0]).show(ui, |ui| {
                let mut row = |k: &str, v: String| {
                    ui.label(text(k, 14.5, t.ink3));
                    ui.add(egui::Label::new(text(v, 15.0, t.ink)).wrap());
                    ui.end_row();
                };
                row("Location", p.path.clone());
                let d = scan::ext_description(&p.ext);
                row("Kind", if p.dir { "Folder".into() } else if p.ext.is_empty() { "File without an extension".into() } else if d.is_empty() { format!(".{} file", p.ext) } else { format!("{d} (.{})", p.ext) });
                row("Size on disk", format!("{} ({} bytes)", fmt_bytes(p.size), fmt_n(p.size)));
                if p.dir {
                    row("Contains", format!("{}, {} folders", n_files(p.files as u64), fmt_n(p.subdirs as u64)));
                }
                row("Last change", if p.mtime > 0 { scan::fmt_date(p.mtime) } else { "Unknown".into() });
                row("Share", format!("{} of its folder, {} of this scan", fmt_pct(p.pct_parent), fmt_pct(p.pct_total)));
            });
            ui.add_space(12.0);
            foot(ui, |ui| {
                if button(ui, t, "Copy path", Btn::Line).clicked() {
                    me.pending_copy = Some(p.path.clone());
                }
            });
        });
        if close {
            self.props = None;
        }
    }

    pub(super) fn trash_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        if let Some(slot) = &self.trash_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            let done = slot.lock().ok().and_then(|mut g| g.take());
            if let Some(r) = done {
                self.trash_busy = None;
                match r {
                    Ok(n) => {
                        self.toast(format!("Trash emptied. {} item{} gone for good.", fmt_n(n), if n == 1 { "" } else { "s" }), false);
                        self.remeasure();
                    }
                    Err(e) => self.toast(format!("Couldn't empty the trash: {e}"), true),
                }
            }
        }
        let Some(count) = self.trash_confirm else { return };
        let mut go = false;
        let mut close = self.card(ctx, t, "trash", 440.0, |_, ui| {
            ui.label(strong(if count == 0 { "The trash is empty" } else { "Empty the trash?" }, 21.0, t.ink));
            if count > 0 {
                ui.label(text(format!("{} item{} will be removed for good. This can't be undone.", fmt_n(count), if count == 1 { "" } else { "s" }), 15.0, t.ink2));
            } else {
                ui.label(text("There is nothing in it to remove.", 15.0, t.ink2));
            }
            ui.add_space(12.0);
            foot(ui, |ui| {
                if count > 0 && button(ui, t, "Empty the trash", Btn::Bad).clicked() {
                    go = true;
                }
                if button(ui, t, if count > 0 { "Cancel" } else { "Close" }, if count > 0 { Btn::Quiet } else { Btn::Go }).clicked() {
                    self_close(ui);
                }
            });
        });
        close |= took_close(ctx);
        if close || go {
            self.trash_confirm = None;
        }
        if go {
            let slot = Arc::new(std::sync::Mutex::new(None));
            let w = slot.clone();
            std::thread::spawn(move || {
                let r = crate::empty_trash();
                if let Ok(mut g) = w.lock() {
                    *g = Some(r);
                }
            });
            self.trash_busy = Some(slot);
        }
    }

    /// What the scan could not see, and what can be done about it.
    pub(super) fn gaps_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_gaps {
            return;
        }
        let list = self.core.prog.err_paths.lock().unwrap().clone();
        let disks = self.core.prog.other_disks.lock().unwrap().clone();
        let (errors, skipped) = self.snap.as_ref().map_or((0, 0), |s| (s.errors, s.skipped));
        let mut elevate = false;
        let close = self.card(ctx, t, "gaps", 600.0, |me, ui| {
            ui.label(strong("What this scan left out", 21.0, t.ink));
            if errors > 0 {
                ui.add(egui::Label::new(text(format!("{} folder{} couldn't be read. They belong to the system or another user, so their size is missing from the total.", fmt_n(errors), if errors == 1 { "" } else { "s" }), 15.0, t.ink2)).wrap());
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(230.0).auto_shrink([false, true]).show_rows(ui, 21.0, list.len(), |ui, seen| {
                    for p in &list[seen] {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 21.0), Sense::hover());
                        put_left(ui.painter(), fit(ui.painter(), p, font(13.5), t.ink3, r.width() - 14.0), r.left(), r.center().y);
                    }
                });
                if errors as usize > list.len() {
                    ui.label(text(format!("The first {} are listed.", fmt_n(list.len() as u64)), 13.5, t.ink3));
                }
            }
            if !disks.is_empty() {
                ui.add_space(6.0);
                ui.add(egui::Label::new(text(format!("Other disks inside this folder were left out: {}. Scan them on their own, or choose Everything together.", disks.join(", ")), 15.0, t.ink2)).wrap());
            }
            if skipped > 0 {
                ui.add_space(6.0);
                ui.label(text(format!("{} items were skipped by your scan options.", fmt_n(skipped)), 15.0, t.ink2));
            }
            ui.add_space(12.0);
            foot(ui, |ui| {
                if errors > 0 && !me.elevated && button(ui, t, "Measure every folder…", Btn::Go).clicked() {
                    elevate = true;
                }
            });
        });
        if close || elevate {
            self.show_gaps = false;
        }
        if elevate {
            self.elevate_err = None;
            self.show_elevate = true;
        }
    }

    pub(super) fn about_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_about {
            return;
        }
        let update = self.update.lock().map(|g| g.clone()).unwrap_or(UpdateState::Failed);
        if matches!(update, UpdateState::Checking) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let mut check = false;
        let close = self.card(ctx, t, "about", 480.0, |me, ui| {
            let link = |ui: &mut egui::Ui, label: &str, url: &str| {
                if ui.link(text(label, 15.0, t.gilt)).on_hover_text(url).clicked() {
                    crate::open_link(url);
                }
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover());
                me.art.icon(ui.painter(), "logo", r, Color32::WHITE);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.horizontal(|ui| {
                        ui.label(strong("Diskhoji", 26.0, t.ink));
                        ui.label(text("खोजी", 22.0, t.ink3));
                    });
                    ui.label(text(concat!("Version ", env!("CARGO_PKG_VERSION")), 14.0, t.ink3));
                });
            });
            ui.add_space(6.0);
            ui.add(egui::Label::new(text("Khoji means seeker. It shows what fills your disk and helps you get the space back.", 15.5, t.ink2)).wrap());
            ui.add(egui::Label::new(text("No account and no tracking. It only goes online if you ask it to check for updates.", 15.5, t.ink2)).wrap());
            ui.add_space(8.0);
            egui::Frame::default().fill(t.well).rounding(10.0).inner_margin(14.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &update {
                    UpdateState::Idle => {
                        check |= button(ui, t, "Check for updates", Btn::Line).clicked();
                    }
                    UpdateState::Checking => {
                        ui.label(text("Checking for updates…", 15.0, t.ink2));
                    }
                    UpdateState::UpToDate => {
                        ui.label(text("You have the latest version.", 15.0, t.ink));
                    }
                    UpdateState::Failed => {
                        ui.label(text("Couldn't reach GitHub. Check your connection and try again.", 15.0, t.ink2));
                        check |= button(ui, t, "Try again", Btn::Line).clicked();
                    }
                    UpdateState::Available { ver, url } => {
                        ui.label(strong(format!("Diskhoji {} is available", ver.trim_start_matches('v')), 16.0, t.ink));
                        if button(ui, t, "Get the update", Btn::Go).clicked() {
                            crate::open_link(url);
                        }
                    }
                }
                ui.add_space(4.0);
                let mut auto = me.auto_update;
                if ui.checkbox(&mut auto, text("Check when Diskhoji starts", 14.5, t.ink2)).changed() {
                    me.auto_update = auto;
                    let _ = std::fs::create_dir_all(dirs_config());
                    let _ = std::fs::write(dirs_config().join("diskhoji-updatecheck"), if auto { "on" } else { "off" });
                    check |= auto;
                }
                ui.add(egui::Label::new(text("Off unless you turn it on. A check asks GitHub for the newest version number and sends nothing about you.", 13.5, t.ink3)).wrap());
            });
            ui.add_space(8.0);
            egui::Grid::new("credits").num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
                for (k, l, u) in [
                    ("Made by", "Prateek Singh", "https://theaivibe.org/about"),
                    ("Website", "diskhoji.org", "https://diskhoji.org"),
                    ("Source", "github.com/singhpratech/diskhoji", "https://github.com/singhpratech/diskhoji"),
                    ("Sister app", "Kevat", "https://kevat.app"),
                ] {
                    ui.label(text(k, 14.5, t.ink3));
                    link(ui, l, u);
                    ui.end_row();
                }
                ui.label(text("Licence", 14.5, t.ink3));
                ui.label(text("MIT, free and open source", 15.0, t.ink2));
                ui.end_row();
            });
        });
        if close {
            self.show_about = false;
        }
        if check {
            spawn_update_check(self.update.clone());
        }
    }

    pub(super) fn game_window(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(mut game) = self.voyage.take() else { return };
        Self::dim(ctx, "game-dim");
        let screen = ctx.screen_rect();
        let w = (screen.width() - 70.0).min((screen.height() - 130.0) * 1040.0 / 440.0).clamp(320.0, 1500.0);
        let mut close = false;
        egui::Window::new("voyage")
            .title_bar(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(card_frame(t).inner_margin(12.0))
            .show(ctx, |ui| {
                ui.set_width(w);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * 440.0 / 1040.0), Sense::hover());
                close = game.frame(ui, rect, &mut self.art);
                ui.horizontal(|ui| {
                    ui.label(text("Space or click to leap, again in the air for a second leap. ↓ or right-click to dive. R restarts, P pauses.", 14.0, t.ink2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= button(ui, t, "Close game", Btn::Line).clicked();
                    });
                });
            });
        if close {
            // the pictures go with the window; only icons stay
            self.art.keep(|n| n.starts_with("i-") || n == "logo");
            ctx.memory_mut(|m| m.stop_text_input());
        } else {
            self.voyage = Some(game);
        }
    }

    pub(super) fn elevate_dialog(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_elevate {
            return;
        }
        // how the restart is going (unix: the authorization dialog is a child)
        if let Some(child) = &mut self.elevate_child {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(st)) => {
                    self.elevate_child = None;
                    if st.success() {
                        // the new window normally retires us before this
                        std::process::exit(0);
                    }
                    #[cfg(target_os = "linux")]
                    crate::elevate::revoke_root_x_access();
                    self.elevate_err = Some(crate::elevate::describe_failure(&st));
                }
                Err(_) => {
                    self.elevate_child = None;
                    #[cfg(target_os = "linux")]
                    crate::elevate::revoke_root_x_access();
                    self.elevate_err = Some("Lost track of the restarted app. Try again.".into());
                }
            }
        }
        let waiting = self.elevate_child.is_some();
        let (mut restart, mut cancel) = (false, false);
        let mut close = self.card(ctx, t, "elevate", 470.0, |me, ui| {
            ui.label(strong("Measure every folder?", 21.0, t.ink));
            ui.add(egui::Label::new(text("Some folders belong to the system or to other users, so Diskhoji can't measure them yet. Restarted with administrator rights, it can.", 15.5, t.ink2)).wrap());
            ui.add(egui::Label::new(text(ELEVATE_HOW, 13.5, t.ink3)).wrap());
            if let Some(e) = &me.elevate_err {
                ui.add(egui::Label::new(text(e, 14.5, t.danger)).wrap());
            }
            ui.add_space(8.0);
            if waiting {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text("Waiting for you to authorize it…", 15.0, t.ink2));
                    cancel = button(ui, t, "Cancel", Btn::Line).clicked();
                });
            } else {
                if ui.checkbox(&mut me.elevate_never, text("Don't ask when Diskhoji starts", 14.5, t.ink2)).changed() {
                    let _ = std::fs::create_dir_all(dirs_config());
                    let _ = std::fs::write(dirs_config().join("diskhoji-elevate"), if me.elevate_never { "never" } else { "ask" });
                }
                ui.add_space(4.0);
                foot(ui, |ui| {
                    restart = button(ui, t, "Restart as administrator", Btn::Go).clicked();
                    if button(ui, t, "Not now", Btn::Quiet).clicked() {
                        self_close(ui);
                    }
                });
            }
        });
        close |= took_close(ctx);
        if cancel || close && waiting {
            if let Some(mut c) = self.elevate_child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            #[cfg(target_os = "linux")]
            crate::elevate::revoke_root_x_access();
        }
        if restart {
            self.elevate_err = None;
            #[cfg(unix)]
            match crate::elevate::relaunch_elevated() {
                Ok(child) => self.elevate_child = Some(child),
                Err(e) => self.elevate_err = Some(e),
            }
            #[cfg(windows)]
            match crate::elevate::relaunch_elevated() {
                Ok(()) => std::process::exit(0),
                Err(e) => self.elevate_err = Some(e),
            }
        }
        if close {
            self.show_elevate = false;
        }
    }

    pub(super) fn paint_toast(&mut self, ctx: &egui::Context, t: &Theme) {
        if let Some(p) = self.pending_copy.take() {
            ctx.copy_text(p);
            self.toast("Path copied", false);
        }
        let Some((msg, at, bad)) = self.toast.clone() else { return };
        if at.elapsed().as_secs_f32() > if bad { 7.0 } else { 4.5 } {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        egui::Area::new(egui::Id::new("toast")).anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -64.0)).order(egui::Order::Tooltip).show(ctx, |ui| {
            card_frame(t).stroke(Stroke::new(1.0_f32, if bad { t.danger } else { t.gold })).inner_margin(egui::Margin::symmetric(16.0, 10.0)).rounding(10.0).show(ui, |ui| {
                ui.set_max_width(620.0);
                ui.label(text(msg, 15.5, t.ink));
            });
        });
    }
}

/// A Cancel button inside a dialog's own closure asks the dialog to close.
fn self_close(ui: &egui::Ui) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("dialog-close"), true));
}
fn took_close(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("dialog-close")).unwrap_or(false))
}

/// The row of buttons that ends a dialog, right-aligned.
fn foot(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 38.0), egui::Layout::right_to_left(egui::Align::Center), add);
}
