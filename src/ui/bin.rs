//! The recycle bin: puts things back where they were, or deletes them for good.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use trash::TrashItem;

use super::dialogs::Dialog;
use super::glyphs as i;
use super::icons::Icon;
use super::tab::Work;
use super::theme::{bold, font, paint_text, primary_button};
use super::{Action, App};
use crate::i18n::{t, tf};
use crate::model::{Kind, ext_of, fold, format_time};
use crate::ops::Op;
use eframe::egui::*;

const ROW: f32 = 34.0;

impl App {
    pub fn bin_page(&mut self, ui: &mut Ui, index: usize) {
        let p = self.p;
        let tab = &mut self.tabs[index];
        let items = match &tab.bin {
            Some(Work::Running(_)) => return super::tools::working(ui, &p, 0, 0),
            Some(Work::Done(Ok(items))) => items,
            Some(Work::Done(Err(e))) => {
                let at = ui.available_rect_before_wrap().center();
                paint_text(ui, at, Align2::CENTER_CENTER, e, font(13.5), p.weak, ui.available_width() - 40.0);
                return;
            }
            None => return,
        };
        let wanted = fold(tab.query.trim());
        let shown: Vec<&TrashItem> =
            items.iter().filter(|i| fold(&i.name.to_string_lossy()).contains(&wanted)).collect();
        let marked = &mut tab.marked;
        let id = |item: &TrashItem| PathBuf::from(&item.id);
        let mut action = None;
        Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("ui.recycle_bin")).font(bold(18.0)));
                ui.label(RichText::new(crate::i18n::items(shown.len())).color(p.weak));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chosen = || items.iter().filter(|i| marked.contains(&id(i))).cloned().collect::<Vec<_>>();
                    let text = format!("{}  {}", i::ARROW_U_UP_LEFT, t("bin.restore"));
                    if primary_button(ui, &p, &text, p.accent, !marked.is_empty()).clicked() {
                        action = Some(Action::Start(Op::Restore(chosen())));
                    }
                    let size = vec2(0.0, 32.0);
                    let delete = Button::new(t("menu.delete")).min_size(size);
                    if ui.add_enabled(!marked.is_empty(), delete).clicked() {
                        action = Some(Action::Dialog(Dialog::Purge(chosen())));
                    }
                    let empty = Button::new(t("bin.empty")).min_size(size);
                    if ui.add_enabled(!items.is_empty(), empty).clicked() {
                        action = Some(Action::Dialog(Dialog::Purge(items.clone())));
                    }
                });
            });
            ui.add_space(8.0);
            let full = ui.available_width();
            let (date, place) = (150.0, (full * 0.36).min(420.0));
            let name = full - date - place;
            let (head, response) = ui.allocate_exact_size(vec2(full, 26.0), Sense::click());
            let all = !shown.is_empty() && marked.len() == shown.len();
            let mark = |ui: &Ui, rect: Rect, on: bool| {
                let icon = if on { i::CHECK_SQUARE } else { i::SQUARE };
                let color = if on { p.accent } else { p.weak };
                let at = pos2(rect.left() + 14.0, rect.center().y);
                ui.painter().text(at, Align2::CENTER_CENTER, icon, font(16.0), color);
            };
            mark(ui, head, all);
            if response.clicked() {
                *marked = if all { Default::default() } else { shown.iter().map(|i| id(i)).collect() };
            }
            for (x, key) in [(32.0, "col.name"), (name, "bin.from"), (name + place, "bin.deleted")] {
                let at = pos2(head.left() + x, head.center().y);
                paint_text(ui, at, Align2::LEFT_CENTER, t(key), font(12.0), p.weak, 200.0);
            }
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, p.border));
            if items.is_empty() {
                ui.add_space(ui.available_height() * 0.3);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(i::RECYCLE).font(font(44.0)).color(p.weak.gamma_multiply(0.6)));
                    ui.label(RichText::new(t("bin.is_empty")).color(p.weak));
                });
                return;
            }
            if shown.is_empty() {
                ui.add_space(ui.available_height() * 0.3);
                ui.vertical_centered(|ui| ui.label(RichText::new(t("ui.nothing_found")).color(p.weak)));
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, shown.len(), |ui, rows| {
                for &item in &shown[rows] {
                    let (rect, response) = ui.allocate_exact_size(vec2(full, ROW), Sense::click());
                    let on = marked.contains(&id(item));
                    if on {
                        ui.painter().rect_filled(rect, 4, p.soft);
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, 4, p.hover);
                    }
                    mark(ui, rect, on);
                    let text = item.name.to_string_lossy();
                    let y = rect.center().y;
                    let icon = match ext_of(&text) {
                        ext if ext.is_empty() => Icon::Folder,
                        ext => Icon::of_kind(Kind::from_ext(&ext)),
                    };
                    let at = Rect::from_center_size(pos2(rect.left() + 42.0, y), Vec2::splat(20.0));
                    self.icons.paint(ui.painter(), at, icon, 1.0);
                    let left = rect.left();
                    let folder = item.original_parent.display().to_string();
                    let time = u64::try_from(item.time_deleted).ok();
                    let time = format_time(time.map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)));
                    for (x, text, size, color, width) in [
                        (60.0, text.as_ref(), 13.0, p.text, name - 72.0),
                        (name, &folder, 12.5, p.weak, place - 12.0),
                        (name + place, &time, 12.5, p.weak, date - 6.0),
                    ] {
                        paint_text(ui, pos2(left + x, y), Align2::LEFT_CENTER, text, font(size), color, width);
                    }
                    if response.clicked() && !marked.remove(&id(item)) {
                        marked.insert(id(item));
                    }
                }
            });
        });
        self.actions.extend(action);
    }

    pub(super) fn purge_title(items: &[TrashItem]) -> String {
        tf("bin.purge_title", items.len())
    }
}
