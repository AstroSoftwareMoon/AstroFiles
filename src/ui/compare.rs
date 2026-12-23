//! What differs between two folders, and copying it from one to the other.

use std::path::Path;

use super::glyphs as i;
use eframe::egui::*;

use super::tab::Work;
use super::theme::{Palette, bold, font, paint_text, primary_button};
use super::{Action, App};
use crate::compare::{Side, State};
use crate::i18n::{t, tf};
use crate::model::{format_size, format_time};
use crate::ops::Op;

const ROW: f32 = 34.0;

/// Where to copy an item to: right (`true`), left, or nowhere.
pub fn suggest(state: State, to_right: bool, to_left: bool) -> Option<bool> {
    match state {
        State::OnlyLeft | State::LeftNewer if to_right => Some(true),
        State::OnlyRight | State::RightNewer if to_left => Some(false),
        _ => None,
    }
}

impl App {
    pub fn compare_page(&mut self, ui: &mut Ui, index: usize) {
        let p = self.p;
        let tab = &mut self.tabs[index];
        let found = match &tab.compare {
            Some(Work::Running(task)) => {
                use std::sync::atomic::Ordering::Relaxed;
                let (files, bytes) = (task.monitor.files.load(Relaxed), task.monitor.bytes.load(Relaxed));
                return super::tools::working(ui, &p, files, bytes);
            }
            Some(Work::Done(found)) => found,
            None => return,
        };
        let choices = &mut tab.choices;
        let mut start = false;
        Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
            let copies = choices.iter().flatten().count();
            let replaced = found
                .diffs
                .iter()
                .zip(choices.iter())
                .filter(|(d, c)| c.is_some() && d.left.is_some() && d.right.is_some())
                .count();
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf("cmp.different", found.diffs.len())).font(bold(18.0)));
                ui.label(RichText::new(tf("cmp.same", found.same)).color(p.weak));
                if found.unread > 0 {
                    ui.label(RichText::new(tf("cmp.unread", found.unread)).color(p.danger));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = tf("cmp.copy_n", copies);
                    start = primary_button(ui, &p, &text, p.accent, copies > 0).clicked();
                    if replaced > 0 {
                        ui.label(RichText::new(tf("cmp.replaces", replaced)).color(p.danger));
                    }
                });
            });
            if found.diffs.is_empty() {
                ui.add_space(ui.available_height() * 0.3);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(i::CHECK).font(font(40.0)).color(p.good));
                    ui.label(RichText::new(t("cmp.equal")).color(p.weak));
                });
                return;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("cmp.direction")).color(p.weak));
                for (icon, key, right, left) in [
                    (i::ARROW_RIGHT, "cmp.to_right", true, false),
                    (i::ARROW_LEFT, "cmp.to_left", false, true),
                    (i::ARROWS_LEFT_RIGHT, "cmp.both", true, true),
                    (i::MINUS, "cmp.none", false, false),
                ] {
                    let wanted = || found.diffs.iter().map(|d| suggest(d.state, right, left));
                    let on = wanted().eq(choices.iter().copied());
                    if ui.selectable_label(on, format!("{icon}  {}", t(key))).clicked() {
                        *choices = wanted().collect();
                    }
                }
            });
            ui.add_space(8.0);
            let full = ui.available_width();
            let side = ((full - 60.0) * 0.27).min(230.0);
            let name_width = full - 2.0 * side - 60.0;
            let (head, _) = ui.allocate_exact_size(vec2(full, 24.0), Sense::hover());
            let y = head.center().y;
            // The last parts tell them apart best.
            let name = |path: &Path| {
                let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
                if parts.len() <= 3 {
                    return path.display().to_string();
                }
                format!(
                    "…{}{}",
                    std::path::MAIN_SEPARATOR,
                    parts[parts.len() - 2..].join(std::path::MAIN_SEPARATOR_STR)
                )
            };
            for (x, text, width) in [
                (head.left() + 6.0, t("col.name").to_string(), name_width),
                (head.left() + name_width, name(&found.left), side),
                (head.left() + name_width + side + 60.0, name(&found.right), side),
            ] {
                paint_text(ui, pos2(x, y), Align2::LEFT_CENTER, &text, font(12.0), p.weak, width - 12.0);
            }
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, p.border));
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, found.diffs.len(), |ui, rows| {
                for n in rows {
                    let diff = &found.diffs[n];
                    let (rect, response) = ui.allocate_exact_size(vec2(full, ROW), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4, p.hover);
                    }
                    let y = rect.center().y;
                    let is_dir = diff.left.as_ref().or(diff.right.as_ref()).is_some_and(|s| s.is_dir);
                    let icon = if is_dir { i::FOLDER_OPEN } else { i::FILE };
                    let at = pos2(rect.left() + 16.0, y);
                    ui.painter().text(at, Align2::CENTER_CENTER, icon, font(15.0), p.weak);
                    let path = diff.path.display().to_string();
                    let at = pos2(rect.left() + 32.0, y);
                    paint_text(ui, at, Align2::LEFT_CENTER, &path, font(13.0), p.text, name_width - 40.0);
                    let x = rect.left() + name_width;
                    let newer = |s: State| diff.state == s;
                    side_text(ui, &p, x, y, side, diff.left.as_ref(), newer(State::LeftNewer));
                    let right = x + side + 60.0;
                    side_text(ui, &p, right, y, side, diff.right.as_ref(), newer(State::RightNewer));
                    let (icon, color) = match choices[n] {
                        Some(true) => (i::ARROW_RIGHT, p.accent),
                        Some(false) => (i::ARROW_LEFT, p.accent),
                        None => (i::MINUS, p.weak),
                    };
                    let middle = pos2(x + side + 24.0, y);
                    let button = Rect::from_center_size(middle, vec2(34.0, 26.0));
                    ui.painter().rect(button, 4, p.raised, Stroke::new(1.0, p.border), StrokeKind::Inside);
                    ui.painter().text(middle, Align2::CENTER_CENTER, icon, font(15.0), color);
                    if response.clicked() {
                        // A file and a folder with the same name can't replace each other.
                        let clash = matches!((&diff.left, &diff.right), (Some(a), Some(b)) if a.is_dir != b.is_dir);
                        choices[n] = match choices[n] {
                            _ if clash => None,
                            None if diff.left.is_some() => Some(true),
                            None | Some(true) if diff.right.is_some() => Some(false),
                            _ => None,
                        };
                    }
                }
            });
        });
        if start {
            let pairs = found.diffs.iter().zip(choices.iter()).filter_map(|(diff, choice)| {
                let (left, right) = (found.left.join(&diff.path), found.right.join(&diff.path));
                choice.map(|to_right| if to_right { (left, right) } else { (right, left) })
            });
            self.actions.push(Action::Start(Op::Sync(pairs.collect())));
        }
    }
}

fn side_text(ui: &Ui, p: &Palette, x: f32, y: f32, width: f32, side: Option<&Side>, newer: bool) {
    let Some(side) = side else {
        ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, "—", font(12.5), p.weak);
        return;
    };
    let size = if side.is_dir { t("kind.folder").to_string() } else { format_size(side.size) };
    let text = format!("{size}  ·  {}", format_time(side.modified));
    let color = if newer { p.good } else { p.weak };
    paint_text(ui, pos2(x, y), Align2::LEFT_CENTER, &text, font(12.5), color, width - 8.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_never_replace_the_newer_one() {
        assert_eq!(suggest(State::LeftNewer, true, true), Some(true));
        assert_eq!(suggest(State::LeftNewer, false, true), None);
        assert_eq!(suggest(State::RightNewer, true, false), None);
        assert_eq!(suggest(State::OnlyRight, true, true), Some(false));
        assert_eq!(suggest(State::Unclear, true, true), None);
    }
}
