//! What surrounds the files: title bar with tabs, address bar, command bar,
//! navigation pane, status bar and notifications.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::glyphs::{self as i, fill};
use eframe::egui::{self, *};

use super::commands::{Cmd, Command};
use super::icons::Icon;
use super::tab::Page;
use super::theme::{Palette, TAG_COLORS, bold, font, icon_button, paint_text, progress_bar};
use super::{Action, App, Dragged};
use crate::i18n::{t, tf};
use crate::model::format_size;
use crate::platform::DriveKind;
use crate::settings::{TAGS, View};

const TITLE_HEIGHT: f32 = 40.0;

/// The window has no border of its own, so its edges are handled here.
pub fn resize_edges(ctx: &Context) {
    let (rect, maximized) = ctx.input(|i| (i.content_rect(), i.viewport().maximized.unwrap_or(false)));
    if maximized || ctx.dragged_id().is_some() {
        return;
    }
    let Some(pos) = ctx.pointer_latest_pos() else { return };
    let near = 5.0;
    let (w, e) = (pos.x < rect.left() + near, pos.x > rect.right() - near);
    let (n, s) = (pos.y < rect.top() + near, pos.y > rect.bottom() - near);
    use viewport::ResizeDirection as D;
    let (direction, cursor) = match (n, s, w, e) {
        (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (D::NorthEast, CursorIcon::ResizeNorthEast),
        (_, true, true, _) => (D::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (D::North, CursorIcon::ResizeNorth),
        (_, true, ..) => (D::South, CursorIcon::ResizeSouth),
        (_, _, true, _) => (D::West, CursorIcon::ResizeWest),
        (_, _, _, true) => (D::East, CursorIcon::ResizeEast),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// An entry of a menu, with its icon and shortcut.
pub fn menu_item(ui: &mut Ui, app: &App, cmd: Cmd) -> Option<Action> {
    let command = Command::of(cmd);
    let checked = match cmd {
        Cmd::Hidden => app.settings.show_hidden,
        Cmd::Details => app.settings.show_details,
        Cmd::Split => app.panes.len() > 1,
        Cmd::ListView => app.settings.view == View::List,
        Cmd::GridView => app.settings.view == View::Grid,
        _ => false,
    };
    let icon = if checked { i::CHECK } else { command.icon };
    let shortcut = RichText::new(command.shortcut_text()).size(12.0).color(app.p.weak);
    let button = Button::new(format!("{icon}   {}", t(command.key))).right_text(shortcut).min_size(vec2(230.0, 28.0));
    if ui.add_enabled(app.enabled(cmd), button).clicked() {
        ui.close();
        return Some(Action::Run(cmd));
    }
    None
}

impl App {
    pub fn title_bar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let frame = Frame::new().fill(p.bg);
        Panel::top("title").exact_size(TITLE_HEIGHT).frame(frame).show_separator_line(false).show(ui, |ui| {
            let bar = ui.max_rect();
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            // Behind the tabs and buttons, which take their clicks first.
            let drag = ui.interact(bar, ui.scope_id().with("drag"), Sense::click_and_drag());
            if drag.double_clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if drag.drag_started_by(PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }

            let mut x = bar.right();
            let buttons = [
                (i::X, ViewportCommand::Close),
                (if maximized { i::COPY_SIMPLE } else { i::SQUARE }, ViewportCommand::Maximized(!maximized)),
                (i::MINUS, ViewportCommand::Minimized(true)),
            ];
            for (n, (icon, command)) in buttons.into_iter().enumerate() {
                let rect = Rect::from_min_max(pos2(x - 46.0, bar.top()), pos2(x, bar.top() + 34.0));
                x -= 46.0;
                let response = ui.interact(rect, ui.scope_id().with(("window", n)), Sense::click());
                let hot = response.hovered();
                if hot {
                    let fill = if n == 0 { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { p.hover };
                    ui.painter().rect_filled(rect, 0, fill);
                }
                let color = if hot && n == 0 { Color32::WHITE } else { p.text };
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, font(13.0), color);
                if response.clicked() {
                    ui.ctx().send_viewport_cmd(command);
                }
            }

            let logo = Rect::from_center_size(pos2(bar.left() + 22.0, bar.center().y + 1.0), Vec2::splat(18.0));
            ui.painter().image(
                self.icons.logo.id(),
                logo,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            self.tab_strip(
                ui,
                Rect::from_min_max(pos2(bar.left() + 40.0, bar.top() + 6.0), pos2(x - 60.0, bar.bottom())),
            );
        });
    }

    fn tab_strip(&mut self, ui: &mut Ui, area: Rect) {
        let p = self.p;
        let n = self.tabs.len() as f32;
        let width = ((area.width() - 36.0) / n).clamp(44.0, 220.0);
        let mut left = area.left();
        let active = self.panes[self.focus];
        for tab in &self.tabs {
            let rect = Rect::from_min_size(pos2(left, area.top()), vec2(width - 2.0, area.height()));
            left += width;
            if rect.right() > area.right() {
                break;
            }
            let id = ui.scope_id().with(("tab", tab.id));
            let response = ui.interact(rect, id, Sense::click());
            let on = tab.id == active;
            let shown = self.panes.contains(&tab.id);
            let radius = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
            if on {
                ui.painter().rect_filled(rect, radius, p.raised);
            } else if shown || response.hovered() {
                ui.painter().rect_filled(rect, radius, p.hover);
            }
            let icon = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(17.0));
            match tab.page {
                Page::Home => {
                    ui.painter().text(icon.center(), Align2::CENTER_CENTER, i::HOUSE_SIMPLE, font(15.0), p.accent);
                }
                Page::Folder => self.icons.paint(ui.painter(), icon, self.icons.of_path(&tab.path), 1.0),
                _ => {
                    let glyph = match tab.page {
                        Page::Usage => i::CHART_PIE_SLICE,
                        Page::Compare => i::GIT_DIFF,
                        Page::RecycleBin => i::RECYCLE,
                        _ => i::COPY_SIMPLE,
                    };
                    ui.painter().text(icon.center(), Align2::CENTER_CENTER, glyph, font(15.0), p.accent);
                }
            }
            let show_close = width > 90.0 && (on || response.hovered());
            let title = tab.title();
            if width > 60.0 {
                let room = rect.width() - 34.0 - if show_close { 28.0 } else { 8.0 };
                let at = pos2(rect.left() + 32.0, rect.center().y);
                paint_text(ui, at, Align2::LEFT_CENTER, &title, font(12.5), if on { p.text } else { p.weak }, room);
            }
            if show_close {
                let close = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(20.0));
                let button = ui.interact(close, id.with("close"), Sense::click());
                if button.hovered() {
                    ui.painter().rect_filled(close, 4, p.border);
                }
                ui.painter().text(close.center(), Align2::CENTER_CENTER, i::X, font(11.0), p.weak);
                if button.clicked() {
                    self.actions.push(Action::CloseTab(tab.id));
                }
            }
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, &title));
            if response.middle_clicked() {
                self.actions.push(Action::CloseTab(tab.id));
            } else if response.clicked() {
                self.actions.push(Action::SelectTab(tab.id));
            }
            if tab.page == Page::Folder {
                drop_target(ui, &response, rect, &tab.path, &p, &mut self.actions);
            }
        }
        let plus = Rect::from_min_size(pos2(left + 2.0, area.top() + 1.0), vec2(30.0, 28.0));
        let response = ui.interact(plus, ui.scope_id().with("plus"), Sense::click()).on_hover_text(t("menu.new_tab"));
        if response.hovered() {
            ui.painter().rect_filled(plus, 4, p.hover);
        }
        ui.painter().text(plus.center(), Align2::CENTER_CENTER, i::PLUS, font(14.0), p.text);
        if response.clicked() {
            self.actions.push(Action::Run(Cmd::NewTab));
        }
    }

    /// The address bar, and the command bar below it.
    pub fn toolbar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let frame = Frame::new().fill(p.raised).inner_margin(Margin { left: 8, right: 8, top: 6, bottom: 6 });
        Panel::top("address").exact_size(46.0).frame(frame).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for cmd in [Cmd::Back, Cmd::Forward, Cmd::Up, Cmd::Refresh] {
                    self.tool(ui, cmd, false);
                }
                ui.add_space(6.0);
                let search = (ui.available_width() * 0.28).clamp(130.0, 280.0);
                self.address(ui, ui.available_width() - search - 8.0);
                ui.add_space(6.0);
                self.search_box(ui);
            });
        });
        let frame = Frame::new().fill(p.panel).inner_margin(Margin { left: 8, right: 8, top: 5, bottom: 5 });
        Panel::top("commands").exact_size(43.0).frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
                self.menu(
                    ui,
                    &format!("{}  {}", i::PLUS_CIRCLE, t("ui.new")),
                    &[&[Cmd::NewFolder, Cmd::NewFile], &[Cmd::NewTab]],
                );
                separator(ui, &p);
                for cmd in [Cmd::Cut, Cmd::Copy, Cmd::Paste, Cmd::Rename, Cmd::Trash] {
                    self.tool(ui, cmd, false);
                }
                separator(ui, &p);
                self.sort_menu(ui);
                self.menu(
                    ui,
                    &format!("{}  {}", i::LIST_BULLETS, t("ui.view")),
                    &[&[Cmd::ListView, Cmd::GridView], &[Cmd::Details, Cmd::Split, Cmd::Hidden, Cmd::FolderSizes]],
                );
                self.menu(
                    ui,
                    i::DOTS_THREE,
                    &[
                        &[Cmd::Undo, Cmd::SelectAll, Cmd::InvertSelection],
                        &[Cmd::Zip, Cmd::Unzip, Cmd::Checksums, Cmd::Convert, Cmd::CopyPath, Cmd::Terminal],
                        &[Cmd::GoTo, Cmd::Usage, Cmd::Duplicates, Cmd::Compare],
                        &[Cmd::Palette, Cmd::Shortcuts, Cmd::Settings, Cmd::About],
                    ],
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    self.tool(ui, Cmd::Details, self.settings.show_details);
                    self.tool(ui, Cmd::Split, self.panes.len() > 1);
                });
            });
        });
    }

    fn tool(&mut self, ui: &mut Ui, cmd: Cmd, on: bool) {
        let command = Command::of(cmd);
        let shortcut = command.shortcut_text();
        let tip = if shortcut.is_empty() { t(command.key).into() } else { format!("{} ({shortcut})", t(command.key)) };
        if icon_button(ui, &self.p, command.icon, &tip, self.enabled(cmd), on).clicked() {
            self.actions.push(Action::Run(cmd));
        }
    }

    fn menu(&mut self, ui: &mut Ui, text: &str, groups: &[&[Cmd]]) {
        let button = Button::new(RichText::new(text).size(13.5)).min_size(vec2(0.0, 32.0));
        let mut picked = None;
        containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            for (n, group) in groups.iter().enumerate() {
                if n > 0 {
                    ui.separator();
                }
                for &cmd in *group {
                    picked = picked.take().or(menu_item(ui, self, cmd));
                }
            }
        });
        self.actions.extend(picked);
    }

    fn sort_menu(&mut self, ui: &mut Ui) {
        let sort = self.settings.sort;
        let button = Button::new(format!("{}  {}", i::ARROWS_DOWN_UP, t("ui.sort"))).min_size(vec2(0.0, 32.0));
        containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            for (by, key) in super::files::COLUMNS {
                let mark = match (sort.by == by, sort.descending) {
                    (false, _) => "     ",
                    (true, false) => i::CARET_UP,
                    (true, true) => i::CARET_DOWN,
                };
                let item = Button::new(format!("{mark}   {}", t(key))).min_size(vec2(190.0, 28.0));
                if ui.add(item).clicked() {
                    self.actions.push(Action::SortBy(by));
                    ui.close();
                }
            }
        });
    }

    fn address(&mut self, ui: &mut Ui, width: f32) {
        let p = self.p;
        let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
        let fill = if p.dark { p.panel } else { Color32::WHITE };
        ui.painter().rect(rect, 4, fill, Stroke::new(1.0, p.border), StrokeKind::Inside);
        let index = self.index(self.panes[self.focus]);
        if self.tabs[index].path_edit.is_some() {
            self.edit_address(ui, rect, index);
            return;
        }
        let tab = &self.tabs[index];
        // The deepest parts matter most, so the first ones give way.
        let mut parts: Vec<(String, PathBuf)> = tab
            .path
            .ancestors()
            .filter(|a| !a.as_os_str().is_empty())
            .map(|a| {
                let name = a.file_name().map_or_else(
                    || a.display().to_string().trim_end_matches('\\').to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                (name, a.to_path_buf())
            })
            .collect();
        parts.reverse();
        let page = if matches!(tab.page, Page::Usage | Page::Duplicates) { tab.page } else { Page::Folder };
        let measure = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font(13.0), p.text).size().x + 14.0;
        let widths: Vec<f32> = parts.iter().map(|(name, _)| measure(name).min(240.0)).collect();
        let mut first = 0;
        while first + 1 < parts.len() && widths[first..].iter().map(|w| w + 14.0).sum::<f32>() > width - 60.0 {
            first += 1;
        }
        let mut x = rect.left() + 6.0;
        let home = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(28.0, 26.0));
        let home_response = ui.interact(home, response.id.with("home"), Sense::click()).on_hover_text(t("ui.home"));
        if home_response.hovered() {
            ui.painter().rect_filled(home, 4, p.hover);
        }
        ui.painter().text(home.center(), Align2::CENTER_CENTER, i::HOUSE_SIMPLE, font(15.0), p.weak);
        if home_response.clicked() {
            self.actions.push(Action::Run(Cmd::Home));
        }
        x = home.right();
        for (n, (name, path)) in parts.iter().enumerate().skip(first) {
            let caret = if n == first && first > 0 { i::DOTS_THREE } else { i::CARET_RIGHT };
            ui.painter().text(pos2(x + 7.0, rect.center().y), Align2::CENTER_CENTER, caret, font(10.0), p.weak);
            x += 14.0;
            let part =
                Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(widths[n].min(rect.right() - x - 4.0), 26.0));
            x = part.right();
            let r = ui.interact(part, response.id.with(("part", n)), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(part, 4, p.hover);
            }
            paint_text(
                ui,
                part.left_center() + vec2(7.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                font(13.0),
                p.text,
                part.width() - 8.0,
            );
            if r.clicked() {
                self.actions.push(Action::Go(page, path.clone()));
            } else if r.middle_clicked() {
                self.actions.push(Action::OpenTab(path.clone()));
            }
            drop_target(ui, &r, part, path, &p, &mut self.actions);
        }
        if matches!(tab.page, Page::Home | Page::RecycleBin) {
            paint_text(
                ui,
                pos2(x + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                &tab.title(),
                font(13.0),
                p.text,
                width,
            );
        }
        if response.on_hover_cursor(CursorIcon::Text).clicked() {
            self.actions.push(Action::Run(Cmd::EditPath));
        }
    }

    fn edit_address(&mut self, ui: &mut Ui, rect: Rect, index: usize) {
        let tab = &mut self.tabs[index];
        let Some(text) = &mut tab.path_edit else { return };
        let id = Id::unique("address edit");
        let edit = TextEdit::singleline(text)
            .id(id)
            .frame(Frame::new().inner_margin(Margin::symmetric(10, 0)))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY);
        let response = ui.put(rect.shrink(2.0), edit);
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(2.0, self.p.accent));
        if tab.focus_path_edit {
            tab.focus_path_edit = false;
            response.request_focus();
            select_text(ui.ctx(), id, 0, text.chars().count());
            return;
        }
        if response.lost_focus() {
            let entered = ui.input(|i| i.key_pressed(Key::Enter));
            let path = expand(text.trim().trim_matches('"'));
            tab.path_edit = None;
            if entered && !path.as_os_str().is_empty() {
                let is_dir = path.is_dir();
                if is_dir || path.exists() {
                    self.actions.push(Action::Open(path, is_dir));
                } else {
                    self.toast(tf("err.missing", path.display()), true);
                }
            }
        }
    }

    fn search_box(&mut self, ui: &mut Ui) {
        let p = self.p;
        let tab = self.tab();
        let hint = match tab.page {
            Page::Home => t("ui.search_pc").to_string(),
            Page::Compare => tf("ui.search_in", tab.path.file_name().unwrap_or_default().to_string_lossy()),
            _ => tf("ui.search_in", tab.title()),
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        let fill = if p.dark { p.panel } else { Color32::WHITE };
        ui.painter().rect(rect, 4, fill, Stroke::new(1.0, p.border), StrokeKind::Inside);
        let end = Rect::from_min_max(pos2(rect.right() - 32.0, rect.top()), rect.max).shrink(3.0);
        let filled = !tab.query.is_empty();
        // The magnifying glass is a part of the field too, and then clears it.
        let button = ui.interact(end, Id::unique("search button"), Sense::click());
        if button.hovered() && filled {
            ui.painter().rect_filled(end, 4, p.hover);
        }
        let icon = if filled { i::X } else { i::MAGNIFYING_GLASS };
        ui.painter().text(end.center(), Align2::CENTER_CENTER, icon, font(if filled { 13.0 } else { 15.0 }), p.weak);
        if button.clicked() && filled {
            self.tab_mut().query.clear();
            self.query_changed();
        }
        let focus = std::mem::take(&mut self.focus_search) || button.clicked();
        let tab = self.tab_mut();
        let id = Id::unique("search");
        let edit = TextEdit::singleline(&mut tab.query)
            .id(id)
            .frame(Frame::new().inner_margin(Margin::symmetric(10, 0)))
            .align(Align2::LEFT_CENTER)
            .hint_text(hint)
            .desired_width(f32::INFINITY);
        let inner = Rect::from_min_max(rect.min + vec2(1.0, 2.0), rect.max - vec2(32.0, 2.0));
        let response = ui.put(inner, edit);
        let has_text = !tab.query.is_empty();
        if focus {
            response.request_focus();
        }
        if response.has_focus() {
            ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(2.0, p.accent));
        } else if !has_text {
            response.clone().on_hover_text(t("ui.search_help"));
        }
        if response.changed() {
            self.query_changed();
        }
        if response.lost_focus() && has_text && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.tab_mut().query.clear();
            self.query_changed();
        }
        // On to the results with the keyboard.
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && self.tab().cursor.is_none() {
            self.tab_mut().step(1, false);
        }
    }

    pub fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let frame = Frame::new().fill(p.panel).inner_margin(Margin { left: 6, right: 6, top: 8, bottom: 6 });
        let panel = Panel::left("places").default_size(216.0).size_range(150.0..=360.0).resizable(true).frame(frame);
        panel.show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let home = self.tab().page == Page::Home;
                if place(ui, &p, Mark::Glyph(i::HOUSE_SIMPLE, p.accent), t("ui.home"), home, None).clicked() {
                    self.actions.push(Action::Run(Cmd::Home));
                }
                line(ui, &p);
                let places = self.icons.places.clone();
                for (path, icon, key) in &places {
                    self.place(ui, path, Some(*icon), t(key));
                }
                if !self.settings.favorites.is_empty() {
                    line(ui, &p);
                    for path in self.settings.favorites.clone() {
                        let name = path
                            .file_name()
                            .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                        let response = self.place(ui, &path, None, &name);
                        response.context_menu(|ui| {
                            if ui.button(format!("{}   {}", i::STAR, t("menu.unfavorite"))).clicked() {
                                self.actions.push(Action::Unfavorite(path.clone()));
                                ui.close();
                            }
                        });
                    }
                }
                line(ui, &p);
                for drive in self.drives.clone() {
                    let used = 1.0 - drive.free as f32 / drive.total.max(1) as f32;
                    let glyph = match drive.kind {
                        DriveKind::Fixed => i::HARD_DRIVE,
                        DriveKind::Removable => i::USB,
                        DriveKind::Network => i::GLOBE_HEMISPHERE_WEST,
                        DriveKind::Optical => i::DISC,
                    };
                    let on = self.tab().page == Page::Folder && self.tab().path == drive.path;
                    let bar = (drive.total > 0).then_some(used);
                    let response = place(ui, &p, Mark::Glyph(glyph, p.weak), &drive_name(&drive), on, bar);
                    self.place_actions(ui, &response, &drive.path);
                    if drive.total > 0 {
                        response.on_hover_text(free_text(&drive));
                    }
                }
                line(ui, &p);
                let on = self.tab().page == Page::RecycleBin;
                if place(ui, &p, Mark::Glyph(i::RECYCLE, p.weak), t("ui.recycle_bin"), on, None).clicked() {
                    self.actions.push(Action::Run(Cmd::RecycleBin));
                }
                self.tag_places(ui);
            });
        });
    }

    /// The colors that are in use, to see all that is marked with one.
    fn tag_places(&mut self, ui: &mut Ui) {
        let mut used = [false; TAG_COLORS.len()];
        for tag in self.settings.tags.values() {
            used[*tag as usize % TAG_COLORS.len()] = true;
        }
        if !used.contains(&true) {
            return;
        }
        line(ui, &self.p);
        for n in (0..used.len()).filter(|&n| used[n]) {
            let on = self.tab().query == format!("tag:{}", TAGS[n]);
            if place(ui, &self.p, Mark::Glyph(i::TAG, TAG_COLORS[n]), t(TAG_KEYS[n]), on, None).clicked() {
                self.actions.push(Action::ShowTag(n as u8));
            }
        }
    }

    fn place(&mut self, ui: &mut Ui, path: &Path, icon: Option<Icon>, name: &str) -> Response {
        let tab = self.tab();
        let on = tab.page == Page::Folder && tab.path == path;
        let icon = icon.unwrap_or_else(|| self.icons.of_path(path));
        let response = place(ui, &self.p, Mark::Icon(icon, self), name, on, None);
        self.place_actions(ui, &response, path);
        response
    }

    fn place_actions(&mut self, ui: &Ui, response: &Response, path: &Path) {
        if response.middle_clicked() || (response.clicked() && ui.input(|i| i.modifiers.command)) {
            self.actions.push(Action::OpenTab(path.to_path_buf()));
        } else if response.clicked() {
            self.actions.push(Action::Go(Page::Folder, path.to_path_buf()));
        }
        drop_target(ui, response, response.rect, path, &self.p, &mut self.actions);
    }

    pub fn status_bar(&mut self, ui: &mut Ui) {
        let p = self.p;
        let frame = Frame::new().fill(p.panel).inner_margin(Margin::symmetric(12, 0));
        Panel::bottom("status").exact_size(26.0).frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.style_mut().override_font_id = Some(font(12.0));
                let tab = self.tab();
                if !tab.shows_files() {
                    return;
                }
                ui.label(crate::i18n::items(tab.len()));
                let selection = tab.selection();
                if !selection.is_empty() {
                    ui.separator();
                    ui.label(crate::i18n::selected(selection.len()));
                    let size: u64 = selection.iter().map(|e| e.size).sum();
                    if size > 0 {
                        ui.label(format_size(size));
                    }
                }
                if let Some(search) = &tab.search {
                    ui.separator();
                    ui.add(Spinner::new().size(12.0));
                    ui.label(tf("ui.searching", search.scanned()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (view, icon, cmd) in
                        [(View::Grid, i::GRID_FOUR, Cmd::GridView), (View::List, i::LIST_BULLETS, Cmd::ListView)]
                    {
                        let on = self.settings.view == view;
                        let text = RichText::new(icon).size(14.0).color(if on { p.accent } else { p.weak });
                        let button = Button::new(text).frame(false).min_size(vec2(24.0, 20.0));
                        if ui.add(button).on_hover_text(t(Command::of(cmd).key)).clicked() {
                            self.actions.push(Action::Run(cmd));
                        }
                    }
                });
            });
        });
    }

    /// Running operations and short messages, at the lower right.
    pub fn overlays(&mut self, ctx: &Context, now: f64) {
        let p = self.p;
        self.toasts.retain(|t| t.until > now);
        if let Some(next) = self.toasts.iter().map(|t| t.until - now).reduce(f64::min) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(next + 0.01));
        }
        if self.toasts.is_empty() && self.jobs.is_empty() {
            return;
        }
        let area =
            Area::new(Id::unique("notes")).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -38.0)).order(Order::Foreground);
        area.show(ctx, |ui| {
            ui.set_width(330.0);
            let frame = Frame::window(ui.style()).inner_margin(12);
            for job in &self.jobs {
                frame.show(ui, |ui| {
                    ui.set_width(306.0);
                    let progress = &job.progress;
                    let fraction = progress.fraction();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t(job.key)).font(bold(13.0)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, &p, i::X, t("ui.cancel"), true, false).clicked() {
                                progress.cancel.store(true, Ordering::Relaxed);
                            }
                            ui.label(format!("{:.0}%", fraction * 100.0));
                        });
                    });
                    let name = progress.current.lock().unwrap().clone();
                    ui.add(Label::new(RichText::new(name).size(12.0).color(p.weak)).truncate());
                    let (rect, _) = ui.allocate_exact_size(vec2(306.0, 4.0), Sense::hover());
                    progress_bar(ui, rect, &p, fraction, p.accent);
                });
            }
            for toast in &self.toasts {
                frame.show(ui, |ui| {
                    ui.set_width(306.0);
                    ui.horizontal(|ui| {
                        let (icon, color) = if toast.is_error {
                            (fill::WARNING_CIRCLE, p.danger)
                        } else {
                            (fill::CHECK_CIRCLE, p.good)
                        };
                        ui.label(RichText::new(icon).font(super::theme::filled(17.0)).color(color));
                        ui.add(Label::new(&toast.text).wrap());
                    });
                });
            }
        });
    }
}

pub fn drive_name(drive: &crate::platform::Drive) -> String {
    let path = drive.path.display().to_string();
    let label = if drive.label.is_empty() { t("ui.local_disk") } else { &drive.label };
    format!("{label} ({})", path.trim_end_matches('\\'))
}

pub fn free_text(drive: &crate::platform::Drive) -> String {
    t("ui.free_of").replacen("{}", &format_size(drive.free), 1).replacen("{}", &format_size(drive.total), 1)
}

const TAG_KEYS: [&str; 7] = ["tag.red", "tag.orange", "tag.yellow", "tag.green", "tag.teal", "tag.blue", "tag.purple"];

enum Mark<'a> {
    Glyph(&'a str, Color32),
    Icon(Icon, &'a App),
}

/// A row of the navigation pane.
fn place(ui: &mut Ui, p: &Palette, mark: Mark, name: &str, on: bool, bar: Option<f32>) -> Response {
    let height = if bar.is_some() { 38.0 } else { 30.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if on || response.hovered() {
        ui.painter().rect_filled(rect, 4, p.hover);
    }
    if on {
        let tick = Rect::from_center_size(rect.left_center() + vec2(1.5, 0.0), vec2(3.0, 16.0));
        ui.painter().rect_filled(tick, 2, p.accent);
    }
    let middle = if bar.is_some() { rect.top() + 14.0 } else { rect.center().y };
    let icon = Rect::from_center_size(pos2(rect.left() + 21.0, middle), Vec2::splat(18.0));
    match mark {
        Mark::Glyph(glyph, color) => {
            ui.painter().text(icon.center(), Align2::CENTER_CENTER, glyph, font(17.0), color);
        }
        Mark::Icon(i, app) => app.icons.paint(ui.painter(), icon, i, 1.0),
    }
    paint_text(
        ui,
        pos2(rect.left() + 38.0, middle),
        Align2::LEFT_CENTER,
        name,
        font(13.0),
        p.text,
        rect.width() - 44.0,
    );
    if let Some(used) = bar {
        let color = if used > 0.9 { p.danger } else { p.accent };
        let bar = Rect::from_min_max(
            pos2(rect.left() + 38.0, rect.bottom() - 10.0),
            pos2(rect.right() - 12.0, rect.bottom() - 7.0),
        );
        progress_bar(ui, bar, p, used, color);
    }
    response.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, on, name));
    response
}

fn line(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    ui.painter().hline(rect.shrink2(vec2(8.0, 0.0)).x_range(), rect.center().y, Stroke::new(1.0, p.border));
}

fn separator(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 32.0), Sense::hover());
    ui.painter().vline(rect.center().x, rect.shrink(6.0).y_range(), Stroke::new(1.0, p.border));
}

/// Accepts dragged files: moves them, or copies with Ctrl.
pub fn drop_target(ui: &Ui, response: &Response, rect: Rect, to: &Path, p: &Palette, actions: &mut Vec<Action>) {
    // Dropping files where they already are does nothing, so don't invite to.
    if response.dnd_hover_payload::<Dragged>().is_some_and(|d| d.0.iter().any(|f| f.parent() != Some(to) && f != to)) {
        ui.painter().rect_stroke(rect, 4, Stroke::new(2.0, p.accent), StrokeKind::Inside);
    }
    if let Some(dragged) = response.dnd_release_payload::<Dragged>() {
        let copy = ui.input(|i| i.modifiers.command);
        actions.push(Action::Drop { from: dragged.0.clone(), to: to.to_path_buf(), copy });
    }
}

/// Selects characters `from..to` of the text field `id`.
pub fn select_text(ctx: &Context, id: Id, from: usize, to: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
    TextEdit::store_state(ctx, id, state);
}

/// Resolves `~` and Windows variables such as `%APPDATA%`.
pub(super) fn expand(text: &str) -> PathBuf {
    if let Some(rest) = text.strip_prefix('~')
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    let mut out = String::new();
    for (n, part) in text.split('%').enumerate() {
        match std::env::var(part) {
            Ok(value) if n % 2 == 1 => out += &value,
            _ if n % 2 == 1 => out += &format!("%{part}%"),
            _ => out += part,
        }
    }
    // `C:` alone would mean the current folder of that drive.
    if out.len() == 2 && out.ends_with(':') {
        out.push('\\');
    }
    out.into()
}
