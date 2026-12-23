//! Quick look: a large preview over everything else, opened with the space bar.
//! The arrow keys go on to other files while it's open.

use std::path::PathBuf;

use super::glyphs as i;
use eframe::egui::*;

use super::commands::Cmd;
use super::details::highlighted;
use super::files::kind_text;
use super::theme::{bold, font, icon_button, paint_text};
use super::{Action, App};
use crate::i18n::{t, tf};
use crate::model::{format_size, format_time};
use crate::preview::{LARGE, Preview};

pub struct Quick {
    /// What is shown, to start again for another file.
    path: PathBuf,
    zoom: f32,
    pan: Vec2,
}

impl Default for Quick {
    fn default() -> Self {
        Quick { path: PathBuf::new(), zoom: 1.0, pan: Vec2::ZERO }
    }
}

impl App {
    pub fn quick_look(&mut self, ctx: &Context) {
        let Some(mut quick) = self.quick.take() else { return };
        let entry = match self.tab().selection().as_slice() {
            [one] => (*one).clone(),
            // Nothing is selected any more, such as after deleting it.
            _ => return,
        };
        if quick.path != entry.path {
            quick = Quick { path: entry.path.clone(), ..Quick::default() };
        }
        let p = self.p;
        let screen = ctx.content_rect();
        let mut open = true;
        let area = Area::new(Id::unique("quick look")).order(Order::Foreground).fixed_pos(screen.min);
        area.show(ctx, |ui| {
            // Also keeps clicks from reaching what is below.
            let behind = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0, Color32::from_black_alpha(if p.dark { 150 } else { 110 }));
            let margin = (screen.size() * 0.06).min(vec2(70.0, 50.0));
            let frame = screen.shrink2(margin);
            let inside = ui.interact(frame, ui.scope_id().with("frame"), Sense::click_and_drag());
            open = !(behind.clicked() && !inside.contains_pointer());
            ui.painter().rect(frame, 8, p.panel, Stroke::new(1.0, p.border), StrokeKind::Inside);

            let head = Rect::from_min_size(frame.min, vec2(frame.width(), 48.0));
            let buttons = Rect::from_min_max(pos2(head.right() - 122.0, head.top()), head.max - vec2(8.0, 0.0));
            ui.scope_builder(UiBuilder::new().max_rect(buttons), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_button(ui, &p, i::X, "Esc", true, false).clicked() {
                        open = false;
                    }
                    if icon_button(ui, &p, i::ARROW_SQUARE_OUT, t("menu.open"), true, false).clicked() {
                        self.actions.push(Action::Run(Cmd::Open));
                        open = false;
                    }
                });
            });

            let body = Rect::from_min_max(pos2(frame.left(), head.bottom()), frame.max).shrink(14.0);
            // The small ones are likely there already, until the large one is.
            let large = self.thumbs.get(&entry, LARGE);
            let image = large.or_else(|| self.thumbs.get(&entry, 1024)).or_else(|| self.thumbs.get(&entry, 256));
            let preview = self.details.as_ref().filter(|d| d.0 == entry.path).and_then(|d| d.2.as_ref());
            let mut about = vec![kind_text(&entry)];
            if !entry.is_dir {
                about.push(format_size(entry.size));
            }
            if let Some((texture, size)) = &image {
                if size[0] > 0 {
                    about.push(format!("{} × {}", size[0], size[1]));
                }
                self.quick_image(ui, &mut quick, body, texture, *size, &inside);
            } else if let Some(Preview::Text { text, ext }) = preview {
                let mut job = highlighted(&mut self.preview_job, &p, &entry.path, text, ext);
                for section in &mut job.sections {
                    section.format.font_id.size = 13.5;
                }
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ScrollArea::both().id_salt(&entry.path).auto_shrink(false).show(ui, |ui| {
                        ui.add(Label::new(job).wrap_mode(TextWrapMode::Extend).selectable(true));
                    });
                });
            } else {
                let mut lines: Vec<(String, String)> = Vec::new();
                match preview {
                    Some(Preview::Archive(entries, count)) => {
                        about.push(tf("ui.archive_items", count));
                        lines = entries
                            .iter()
                            .map(|(n, s)| (n.clone(), if n.ends_with('/') { String::new() } else { format_size(*s) }))
                            .collect();
                    }
                    Some(Preview::Folder { folders, files }) => {
                        about.push(format!("{}: {folders}", t("ui.folders")));
                        about.push(format!("{}: {files}", t("ui.files")));
                    }
                    _ => {}
                }
                if lines.is_empty() {
                    let side = body.size().min_elem().min(200.0);
                    let at = Rect::from_center_size(body.center(), Vec2::splat(side));
                    self.icons.paint(ui.painter(), at, self.icons.of(&entry), 1.0);
                } else {
                    ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ScrollArea::vertical().id_salt(&entry.path).auto_shrink(false).show_rows(
                            ui,
                            24.0,
                            lines.len(),
                            |ui, rows| {
                                for (name, size) in &lines[rows] {
                                    let (rect, _) =
                                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                                    let width = rect.width() - 110.0;
                                    let left = rect.left_center() + vec2(6.0, 0.0);
                                    paint_text(ui, left, Align2::LEFT_CENTER, name, font(13.0), p.text, width);
                                    let right = rect.right_center() - vec2(14.0, 0.0);
                                    paint_text(ui, right, Align2::RIGHT_CENTER, size, font(12.5), p.weak, 90.0);
                                }
                            },
                        );
                    });
                }
            }
            about.push(format_time(entry.modified));
            let left = head.left_center() + vec2(18.0, 0.0);
            let room = buttons.left() - left.x;
            let name = paint_text(ui, left, Align2::LEFT_CENTER, &entry.name, bold(14.5), p.text, room * 0.6);
            let at = pos2(name.right() + 14.0, left.y + 0.5);
            let about: Vec<String> = about.into_iter().filter(|a| !a.is_empty()).collect();
            let room = buttons.left() - at.x - 8.0;
            paint_text(ui, at, Align2::LEFT_CENTER, &about.join("  ·  "), font(12.5), p.weak, room);
        });
        if open {
            self.quick = Some(quick);
        }
    }

    /// The wheel zooms on the pointer, dragging moves, and a double click goes
    /// back and forth between the whole picture and its real size.
    fn quick_image(
        &self,
        ui: &Ui,
        quick: &mut Quick,
        body: Rect,
        texture: &TextureHandle,
        original: [u32; 2],
        response: &Response,
    ) {
        let size = if original[0] > 0 {
            vec2(original[0] as f32, original[1] as f32) / ui.ctx().pixels_per_point()
        } else {
            texture.resolution_vec2() / ui.ctx().pixels_per_point()
        };
        let fit = (body.width() / size.x).min(body.height() / size.y);
        // Icons and other small pictures shouldn't be blown up.
        let base = fit.min(if size.max_elem() < 200.0 { 3.0 } else { 1.0 });
        let pointer = ui.ctx().pointer_latest_pos().filter(|pos| body.contains(*pos));
        let mut zoom = quick.zoom;
        if response.double_clicked() {
            zoom = if quick.zoom == 1.0 { (1.0 / base).max(2.0) } else { 1.0 };
        } else if pointer.is_some() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            zoom *= (wheel / 250.0).exp() * pinch;
        }
        zoom = zoom.clamp(1.0, (8.0 / base).max(8.0));
        if zoom != quick.zoom {
            // What is under the pointer stays there.
            let from = pointer.unwrap_or(body.center()) - body.center();
            quick.pan = from - (from - quick.pan) * (zoom / quick.zoom);
            quick.zoom = zoom;
        }
        if response.dragged() {
            quick.pan += response.drag_delta();
        }
        let shown = size * base * quick.zoom;
        let slack = ((shown - body.size()) / 2.0).max(Vec2::ZERO);
        quick.pan = quick.pan.clamp(-slack, slack);
        let rect = Rect::from_center_size(body.center() + quick.pan, shown);
        let painter = ui.painter().with_clip_rect(body);
        painter.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        if quick.zoom > 1.0 {
            ui.ctx().set_cursor_icon(if response.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
    }
}
