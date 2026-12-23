//! Disk usage as a treemap, and the list of duplicate files.

use std::path::PathBuf;

use super::glyphs as i;
use eframe::egui::*;

use super::tab::{Page, Work};
use super::theme::{ACCENTS, Palette, bold, font, paint_text, primary_button, progress_bar};
use super::{Action, App};
use crate::analyze::{Node, treemap};
use crate::i18n::{t, tf};
use crate::model::{format_size, format_time};
use crate::ops::Op;

pub(super) fn working(ui: &mut Ui, p: &Palette, files: u64, bytes: u64) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.35);
        ui.add(Spinner::new().size(34.0).color(p.accent));
        ui.add_space(8.0);
        if files > 0 {
            ui.label(RichText::new(tf("tool.scanned", files)).color(p.weak));
            ui.label(RichText::new(format_size(bytes)).color(p.weak));
        }
    });
}

impl App {
    pub fn usage_page(&mut self, ui: &mut Ui, index: usize) {
        let p = self.p;
        let node = match &self.tabs[index].usage {
            Some(Work::Running(task)) => {
                use std::sync::atomic::Ordering::Relaxed;
                return working(ui, &p, task.monitor.files.load(Relaxed), task.monitor.bytes.load(Relaxed));
            }
            Some(Work::Done(node)) => node,
            None => return,
        };
        let area = ui.available_rect_before_wrap().shrink(14.0);
        let head = pos2(area.left(), area.top() + 10.0);
        let title = paint_text(ui, head, Align2::LEFT_CENTER, &format_size(node.size), bold(20.0), p.text, 200.0);
        let about = format!("{}  ·  {}", tf("tool.scanned", node.files), node.path.display());
        paint_text(
            ui,
            pos2(title.right() + 14.0, head.y + 2.0),
            Align2::LEFT_CENTER,
            &about,
            font(12.5),
            p.weak,
            area.right() - title.right() - 20.0,
        );
        let body = Rect::from_min_max(area.min + vec2(0.0, 34.0), area.max);
        let list_width = if body.width() > 640.0 { 270.0 } else { 0.0 };
        let map =
            Rect::from_min_max(body.min, body.max - vec2(if list_width > 0.0 { list_width + 14.0 } else { 0.0 }, 0.0));

        let children: Vec<&Node> = node.children.iter().filter(|c| c.size > 0).collect();
        let sizes: Vec<u64> = children.iter().map(|c| c.size).collect();
        let rects = treemap(&sizes, [map.left(), map.top(), map.width(), map.height()]);
        let mut chosen = None;
        for (n, (child, r)) in children.iter().zip(&rects).enumerate() {
            let rect = Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3])).shrink(1.0);
            if rect.width() < 3.0 || rect.height() < 3.0 {
                continue;
            }
            let base = color(&p, n);
            let response = ui.interact(rect, ui.scope_id().with(&child.path), Sense::click());
            let fill = if response.hovered() { 0.52 } else { 0.38 };
            ui.painter().rect_filled(rect, 3, p.panel.lerp_to_gamma(base, fill));
            let labeled = rect.width() > 54.0 && rect.height() > 24.0;
            let inner =
                Rect::from_min_max(rect.min + vec2(3.0, if labeled { 22.0 } else { 3.0 }), rect.max - vec2(3.0, 3.0));
            if child.is_dir && inner.width() > 24.0 && inner.height() > 24.0 {
                let parts: Vec<&Node> = child.children.iter().filter(|c| c.size > 0).collect();
                let sizes: Vec<u64> = parts.iter().map(|c| c.size).collect();
                // The part list may be cut short, so scale to what it covers.
                for (part, r) in
                    parts.iter().zip(treemap(&sizes, [inner.left(), inner.top(), inner.width(), inner.height()]))
                {
                    let rect = Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3])).shrink(0.5);
                    if rect.width() < 2.0 || rect.height() < 2.0 {
                        continue;
                    }
                    ui.painter().rect_filled(rect, 2, p.panel.lerp_to_gamma(base, fill + 0.16));
                    if rect.width() > 60.0 && rect.height() > 18.0 {
                        let at = rect.min + vec2(5.0, 9.0);
                        paint_text(ui, at, Align2::LEFT_CENTER, &part.name, font(11.0), p.text, rect.width() - 8.0);
                    }
                }
            }
            if labeled {
                let at = rect.min + vec2(7.0, 12.0);
                let end = paint_text(ui, at, Align2::LEFT_CENTER, &child.name, bold(12.0), p.text, rect.width() - 12.0);
                let room = rect.right() - end.right() - 12.0;
                if room > 44.0 {
                    paint_text(
                        ui,
                        pos2(end.right() + 7.0, at.y),
                        Align2::LEFT_CENTER,
                        &format_size(child.size),
                        font(11.5),
                        p.text,
                        room,
                    );
                }
            }
            if response.clicked() {
                chosen = Some((child.path.clone(), child.is_dir));
            }
            response.on_hover_text(format!("{}\n{}", child.path.display(), format_size(child.size)));
        }
        if list_width > 0.0 {
            let list = Rect::from_min_max(pos2(body.right() - list_width, body.top()), body.max);
            ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ScrollArea::vertical().auto_shrink(false).show_rows(ui, 40.0, children.len(), |ui, rows| {
                    for n in rows {
                        let child = children[n];
                        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 4, p.hover);
                        }
                        let share = child.size as f32 / node.size.max(1) as f32;
                        let y = rect.top() + 14.0;
                        let size = format!("{}   {:.1}%", format_size(child.size), share * 100.0);
                        let end = paint_text(
                            ui,
                            pos2(rect.right() - 8.0, y),
                            Align2::RIGHT_CENTER,
                            &size,
                            font(12.0),
                            p.weak,
                            130.0,
                        );
                        paint_text(
                            ui,
                            pos2(rect.left() + 8.0, y),
                            Align2::LEFT_CENTER,
                            &child.name,
                            font(12.5),
                            p.text,
                            end.left() - rect.left() - 16.0,
                        );
                        let bar = Rect::from_min_size(
                            pos2(rect.left() + 8.0, rect.bottom() - 11.0),
                            vec2(rect.width() - 16.0, 4.0),
                        );
                        progress_bar(ui, bar, &p, share, color(&p, n));
                        if response.clicked() {
                            chosen = Some((child.path.clone(), child.is_dir));
                        }
                    }
                });
            });
        }
        if let Some((path, is_dir)) = chosen {
            if is_dir {
                self.actions.push(Action::Go(Page::Usage, path));
            } else {
                // Show the file in its folder.
                let folder = path.parent().unwrap_or(&path).to_path_buf();
                self.reveal(folder, path);
            }
        }
    }

    pub(super) fn reveal(&mut self, folder: PathBuf, path: PathBuf) {
        let id = self.open_tab(Some(folder));
        self.show_tab(id);
        let i = self.index(id);
        self.tabs[i].select_when_loaded = vec![path];
    }

    pub fn duplicates_page(&mut self, ui: &mut Ui, index: usize) {
        let p = self.p;
        let tab = &mut self.tabs[index];
        let groups = match &tab.duplicates {
            Some(Work::Running(task)) => {
                use std::sync::atomic::Ordering::Relaxed;
                return working(ui, &p, task.monitor.files.load(Relaxed), task.monitor.bytes.load(Relaxed));
            }
            Some(Work::Done(groups)) => groups,
            None => return,
        };
        if groups.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.label(RichText::new(i::CHECK_CIRCLE).size(44.0).color(p.good));
                ui.label(RichText::new(t("tool.no_duplicates")).color(p.weak));
            });
            return;
        }
        let marked = &mut tab.marked;
        let mut start = false;
        let mut show = None;
        Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
            let wasted: u64 = groups.iter().map(|g| g.wasted()).sum();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format_size(wasted)).font(bold(20.0)));
                ui.label(RichText::new(t("tool.wasted")).color(p.weak));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let freed: u64 = groups
                        .iter()
                        .map(|g| g.size * g.paths.iter().filter(|(p, _)| marked.contains(p)).count() as u64)
                        .sum();
                    let text = format!("{}  {} ({})", i::TRASH, t("menu.trash"), format_size(freed));
                    start = primary_button(ui, &p, &text, p.accent, !marked.is_empty()).clicked();
                    if ui.button(t("tool.mark_copies")).on_hover_text(t("tool.mark_copies_help")).clicked() {
                        *marked = groups.iter().flat_map(|g| g.paths[1..].iter().map(|(p, _)| p.clone())).collect();
                    }
                    if !marked.is_empty() && ui.button(t("tool.unmark")).clicked() {
                        marked.clear();
                    }
                });
            });
            ui.add_space(8.0);
            // One flat list of rows, so that thousands of groups stay fast.
            let rows: Vec<(usize, Option<usize>)> = groups
                .iter()
                .enumerate()
                .flat_map(|(g, group)| {
                    std::iter::once((g, None)).chain((0..group.paths.len()).map(move |f| (g, Some(f))))
                })
                .collect();
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 28.0, rows.len(), |ui, range| {
                for &(g, file) in &rows[range] {
                    let group = &groups[g];
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    let y = rect.center().y;
                    let Some(file) = file else {
                        ui.painter().hline(rect.x_range(), rect.top() + 2.0, Stroke::new(1.0, p.border));
                        let title = format!("{} × {}", group.paths.len(), format_size(group.size));
                        paint_text(
                            ui,
                            pos2(rect.left() + 4.0, y + 2.0),
                            Align2::LEFT_CENTER,
                            &title,
                            bold(12.5),
                            p.text,
                            rect.width(),
                        );
                        continue;
                    };
                    let (path, time) = &group.paths[file];
                    let on = marked.contains(path);
                    // At least one copy of each file has to stay.
                    let last = !on && group.paths.iter().filter(|(p, _)| !marked.contains(p)).count() == 1;
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4, p.hover);
                    }
                    let icon = if on {
                        i::CHECK_SQUARE
                    } else if last {
                        i::LOCK_SIMPLE
                    } else {
                        i::SQUARE
                    };
                    let tint = if on { p.accent } else { p.weak };
                    ui.painter().text(pos2(rect.left() + 18.0, y), Align2::CENTER_CENTER, icon, font(16.0), tint);
                    let end = paint_text(
                        ui,
                        pos2(rect.right() - 8.0, y),
                        Align2::RIGHT_CENTER,
                        &format_time(*time),
                        font(12.0),
                        p.weak,
                        140.0,
                    );
                    let color = if on { p.weak } else { p.text };
                    let room = end.left() - rect.left() - 46.0;
                    paint_text(
                        ui,
                        pos2(rect.left() + 34.0, y),
                        Align2::LEFT_CENTER,
                        &path.display().to_string(),
                        font(12.5),
                        color,
                        room,
                    );
                    if response.double_clicked() {
                        show = Some(path.clone());
                    } else if response.clicked() && !last && !marked.remove(path) {
                        marked.insert(path.clone());
                    }
                    if last {
                        response.on_hover_text(t("tool.keep_one"));
                    }
                }
            });
        });
        if start {
            let paths: Vec<PathBuf> = marked.iter().cloned().collect();
            if self.settings.confirm_trash {
                self.actions.push(Action::Dialog(super::dialogs::Dialog::Delete { paths, forever: false }));
            } else {
                self.actions.push(Action::Start(Op::Trash(paths)));
            }
        }
        if let Some(path) = show
            && let Some(folder) = path.parent().map(|p| p.to_path_buf())
        {
            self.reveal(folder, path);
        }
    }
}

fn color(p: &Palette, n: usize) -> Color32 {
    let (on_dark, on_light) = ACCENTS[n % ACCENTS.len()];
    if p.dark { on_dark } else { on_light }
}
