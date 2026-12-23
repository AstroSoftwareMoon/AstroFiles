//! The files of a folder as a list or a grid, and the home page.

use std::sync::Arc;

use super::glyphs as i;
use eframe::egui::{self, *};

use super::chrome::{drive_name, drop_target, free_text, menu_item};
use super::commands::Cmd;
use super::icons::Icon;
use super::tab::Page;
use super::theme::{TAG_COLORS, bold, font, paint_text, progress_bar};
use super::{Action, App, Dragged};
use crate::i18n::t;
use crate::model::{Entry, SortBy, format_size, format_time};
use crate::settings::View;

pub const COLUMNS: [(SortBy, &str); 4] = [
    (SortBy::Name, "col.name"),
    (SortBy::Modified, "col.modified"),
    (SortBy::Kind, "col.kind"),
    (SortBy::Size, "col.size"),
];

const ROW: f32 = 32.0;
const PAD: f32 = 10.0;

/// The type as shown in the list, such as "Image · PNG".
pub fn kind_text(entry: &Entry) -> String {
    let name = t(entry.kind.key());
    if entry.ext.is_empty() { name.to_string() } else { format!("{name} · {}", entry.ext.to_uppercase()) }
}

impl App {
    fn cell(&self) -> Vec2 {
        vec2(self.settings.grid_size + 12.0, self.settings.grid_size + 38.0)
    }

    /// How many items an arrow key up or down skips.
    pub fn grid_columns(&self, ctx: &Context) -> usize {
        if self.settings.view == View::List {
            return 1;
        }
        ctx.data(|d| d.get_temp(Id::unique(("columns", self.tab().id)))).unwrap_or(1)
    }

    pub fn file_page(&mut self, ui: &mut Ui, index: usize, split: bool) {
        let p = self.p;
        if split {
            // The address bar shows only the focused pane, so name both here.
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            let tab = &self.tabs[index];
            let path = if tab.page == Page::Home { tab.title() } else { tab.path.display().to_string() };
            paint_text(
                ui,
                rect.left_center() + vec2(PAD, 0.0),
                Align2::LEFT_CENTER,
                &path,
                font(12.0),
                p.weak,
                rect.width() - 2.0 * PAD,
            );
        }
        let list = self.settings.view == View::List;
        if list {
            self.header(ui, index);
        }
        let area = ui.available_rect_before_wrap();
        let background = ui.interact(area, ui.scope_id().with("background"), Sense::click_and_drag());
        self.background_menu(&background);
        let tab = &self.tabs[index];
        if tab.is_empty() {
            let busy = tab.loading || tab.search.is_some() || tab.query_changed_at.is_some();
            let (icon, text) = match &tab.error {
                Some(error) => (i::WARNING_CIRCLE, error.as_str()),
                None if busy => (i::HOURGLASS_MEDIUM, ""),
                None if !tab.query.is_empty() => (i::MAGNIFYING_GLASS, t("ui.nothing_found")),
                None => (i::FOLDER_OPEN, t("ui.empty_folder")),
            };
            // Most folders load within a frame or two, so don't flash an icon.
            if !busy {
                let at = area.center() - vec2(0.0, 30.0);
                ui.painter().text(at, Align2::CENTER_CENTER, icon, font(44.0), p.weak.gamma_multiply(0.6));
                paint_text(
                    ui,
                    at + vec2(0.0, 44.0),
                    Align2::CENTER_CENTER,
                    text,
                    font(13.5),
                    p.weak,
                    area.width() - 40.0,
                );
            }
        }
        if !list && ui.rect_contains_pointer(area) {
            let zoom = ui.input(|i| i.zoom_delta());
            if zoom != 1.0 {
                self.settings.grid_size = (self.settings.grid_size * zoom).clamp(80.0, 256.0);
            }
        }
        if list {
            self.list(ui, index, area)
        } else {
            self.grid(ui, index, area)
        }

        let tab = &mut self.tabs[index];
        if background.clicked() && !ui.input(|i| i.modifiers.command) {
            tab.selected.clear();
            tab.anchor = None;
        }
        if tab.page == Page::Folder && !tab.in_results {
            let path = tab.path.clone();
            drop_target(ui, &background, area, &path, &p, &mut self.actions);
            if ui.input(|i| !i.raw.hovered_files.is_empty()) {
                ui.painter().rect_stroke(area, 0, Stroke::new(2.0, p.accent), StrokeKind::Inside);
            }
        }
        self.show_dragged(ui.ctx());
    }

    fn background_menu(&mut self, background: &Response) {
        let mut picked = None;
        background.context_menu(|ui| {
            let groups: [&[Cmd]; 4] = [
                &[Cmd::NewFolder, Cmd::NewFile],
                &[Cmd::Paste, Cmd::Undo, Cmd::SelectAll, Cmd::Refresh],
                &[Cmd::Terminal, Cmd::Usage, Cmd::Favorite],
                &[Cmd::Properties, Cmd::MoreOptions],
            ];
            for (n, group) in groups.into_iter().enumerate() {
                if n > 0 {
                    ui.separator();
                }
                for &cmd in group {
                    picked = picked.take().or(menu_item(ui, self, cmd));
                }
            }
        });
        if background.secondary_clicked() {
            // These commands are about the folder itself.
            self.tab_mut().selected.clear();
        }
        self.actions.extend(picked);
    }

    fn item_menu(&mut self, response: &Response, index: usize, row: usize) {
        if response.secondary_clicked() {
            let tab = &mut self.tabs[index];
            if tab.get(row).is_some_and(|e| !tab.selected.contains(&e.path)) {
                tab.select_only(row);
            }
            // As in File Explorer, Shift goes straight to the complete menu.
            if cfg!(windows) && response.ctx.input(|i| i.modifiers.shift) {
                self.actions.push(Action::Run(Cmd::MoreOptions));
                return;
            }
        }
        let mut picked = None;
        response.context_menu(|ui| {
            let mut first = true;
            let groups: [&[Cmd]; 5] = [
                &[Cmd::Open, Cmd::QuickLook, Cmd::OpenInNewTab, Cmd::OpenWith, Cmd::RunAsAdmin],
                &[Cmd::Cut, Cmd::Copy, Cmd::CopyPath, Cmd::Rename, Cmd::Trash],
                &[Cmd::Unzip, Cmd::Zip, Cmd::Compress, Cmd::Convert, Cmd::Checksums, Cmd::Compare],
                &[Cmd::CopyToOther, Cmd::MoveToOther, Cmd::Favorite, Cmd::Usage],
                &[Cmd::Properties, Cmd::MoreOptions],
            ];
            let one_dir = matches!(self.tab().selection().as_slice(), [e] if e.is_dir);
            for group in groups {
                // Leave out what doesn't apply, to keep the menu short.
                let usable: Vec<Cmd> = group
                    .iter()
                    .copied()
                    .filter(|&c| self.enabled(c) && (one_dir || !matches!(c, Cmd::Favorite | Cmd::Usage)))
                    .collect();
                if usable.is_empty() {
                    continue;
                }
                if !std::mem::take(&mut first) {
                    ui.separator();
                }
                for cmd in usable {
                    picked = picked.take().or(menu_item(ui, self, cmd));
                }
            }
            ui.separator();
            picked = picked.take().or(self.tag_row(ui));
        });
        self.actions.extend(picked);
    }

    /// A row of colors to mark the selected items with.
    fn tag_row(&self, ui: &mut Ui) -> Option<Action> {
        let selected = self.tab().selected_paths();
        let current = selected.first().and_then(|p| self.settings.tags.get(p)).copied();
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.add_space(8.0);
            for (n, color) in TAG_COLORS.into_iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                let on = current == Some(n as u8);
                let radius = if response.hovered() { 8.5 } else { 7.0 };
                ui.painter().circle_filled(rect.center(), radius, color);
                if on {
                    ui.painter().circle_stroke(rect.center(), 10.5, Stroke::new(1.5, self.p.text));
                }
                response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, crate::settings::TAGS[n]));
                if response.on_hover_text(t("menu.tag")).clicked() {
                    // A second click takes it away.
                    picked = Some(Action::Tag(selected.clone(), (!on).then_some(n as u8)));
                    ui.close();
                }
            }
        });
        picked
    }

    /// The widths of the columns after the name. Narrow panes have fewer.
    fn column_widths(width: f32) -> [f32; 3] {
        [
            if width > 440.0 { 172.0 } else { 0.0 },
            if width > 620.0 { 170.0 } else { 0.0 },
            if width > 300.0 { 90.0 } else { 0.0 },
        ]
    }

    fn header(&mut self, ui: &mut Ui, index: usize) {
        let p = self.p;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        let [modified, kind, size] = Self::column_widths(rect.width());
        let name = rect.width() - modified - kind - size;
        let sort = self.settings.sort;
        let results = self.tabs[index].in_results;
        let mut x = rect.left();
        for ((by, key), width) in COLUMNS.into_iter().zip([name, modified, kind, size]) {
            let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
            x += width;
            if width == 0.0 {
                continue;
            }
            let response = ui.interact(cell, ui.scope_id().with(("column", key)), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(cell, 0, p.hover);
            }
            let key = if results && by == SortBy::Kind { "col.location" } else { key };
            let at = pos2(cell.left() + if by == SortBy::Name { PAD + 4.0 } else { 8.0 }, cell.center().y);
            let end = paint_text(ui, at, Align2::LEFT_CENTER, t(key), font(12.0), p.weak, width - 26.0);
            if sort.by == by {
                let caret = if sort.descending { i::CARET_DOWN } else { i::CARET_UP };
                ui.painter().text(pos2(end.right() + 6.0, at.y), Align2::LEFT_CENTER, caret, font(10.0), p.weak);
            }
            if response.clicked() {
                self.actions.push(Action::SortBy(by));
            }
        }
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.border));
    }

    fn list(&mut self, ui: &mut Ui, index: usize, area: Rect) {
        let p = self.p;
        let total = self.tabs[index].len();
        let origin = self.scroll_area(ui, index, area, |row| (pos2(0.0, row as f32 * ROW), vec2(area.width(), ROW)));
        let output = origin.show_viewport(ui, |ui, viewport| {
            ui.set_width(area.width());
            ui.set_height(total as f32 * ROW + 24.0);
            let top = ui.max_rect().min;
            let first = (viewport.min.y / ROW).max(0.0) as usize;
            let last = ((viewport.max.y / ROW).ceil().max(0.0) as usize).min(total);
            let widths = Self::column_widths(area.width());
            let name_width = area.width() - widths.iter().sum::<f32>();
            for row in first..last {
                let rect = Rect::from_min_size(top + vec2(0.0, row as f32 * ROW), vec2(area.width(), ROW));
                let Some((entry, response, selected)) = self.item(ui, index, row, rect.shrink2(vec2(4.0, 0.5))) else {
                    continue;
                };
                let opacity = self.opacity(&entry);
                let icon = Rect::from_center_size(pos2(rect.left() + PAD + 14.0, rect.center().y), Vec2::splat(21.0));
                match self.thumbs.get(&entry, 256).filter(|(t, _)| fits(t.resolution_vec2())) {
                    Some((texture, _)) => paint_image(ui, &texture, icon, 2, opacity),
                    None => self.icons.paint(ui.painter(), icon, self.icons.of(&entry), opacity),
                }
                let text = p.text.gamma_multiply(opacity);
                let weak = p.weak.gamma_multiply(opacity);
                let y = rect.center().y;
                let left = rect.left() + PAD + 34.0;
                let end = paint_text(
                    ui,
                    pos2(left, y),
                    Align2::LEFT_CENTER,
                    &entry.name,
                    font(13.0),
                    text,
                    name_width - PAD - 64.0,
                );
                if entry.is_link {
                    ui.painter().text(
                        pos2(end.right() + 5.0, y),
                        Align2::LEFT_CENTER,
                        i::LINK_SIMPLE,
                        font(11.0),
                        weak,
                    );
                }
                if let Some(&tag) = self.settings.tags.get(&entry.path) {
                    let x = end.right() + if entry.is_link { 28.0 } else { 12.0 };
                    ui.painter().circle_filled(pos2(x, y), 4.5, TAG_COLORS[tag as usize % 7]);
                }
                let kind = if self.tabs[index].in_results {
                    let dir = entry.path.parent().unwrap_or(&entry.path);
                    let tab = &self.tabs[index];
                    let from = if tab.page == Page::Home { &self.home } else { &tab.path };
                    let shown = dir.strip_prefix(from).unwrap_or(dir).display().to_string();
                    if shown.is_empty() { ".".to_string() } else { shown }
                } else {
                    kind_text(&entry)
                };
                let size = match self.sizes.get(&entry.path) {
                    _ if !entry.is_dir => format_size(entry.size),
                    Some((size, _)) if self.settings.folder_sizes => format_size(*size),
                    None if self.tabs[index].sizes.is_some() && !entry.is_link => "…".to_string(),
                    _ => String::new(),
                };
                let mut x = rect.left() + name_width;
                for (n, (value, width)) in [format_time(entry.modified), kind, size].iter().zip(widths).enumerate() {
                    if width > 0.0 {
                        // Sizes line up at the right, to compare them.
                        let (at, align) = if n == 2 {
                            (pos2(x + width - 14.0, y), Align2::RIGHT_CENTER)
                        } else {
                            (pos2(x + 8.0, y), Align2::LEFT_CENTER)
                        };
                        paint_text(ui, at, align, value, font(12.5), weak, width - 14.0);
                    }
                    x += width;
                }
                self.item_input(ui, index, row, &entry, &response, selected);
            }
            self.marquee(ui, index, area, |rect| {
                let from = ((rect.top() - top.y) / ROW).max(0.0) as usize;
                let to = ((rect.bottom() - top.y) / ROW).max(0.0) as usize;
                (from..(to + 1).min(total)).collect()
            });
        });
        self.after_scroll(index, output.state.clamped_offset().y, ui.ctx());
    }

    fn grid(&mut self, ui: &mut Ui, index: usize, area: Rect) {
        let p = self.p;
        let cell = self.cell();
        let total = self.tabs[index].len();
        let columns = ((area.width() - 2.0 * PAD) / cell.x).floor().max(1.0) as usize;
        ui.data_mut(|d| d.insert_temp(Id::unique(("columns", self.tabs[index].id)), columns));
        let place =
            move |row: usize| pos2(PAD + (row % columns) as f32 * cell.x, PAD + (row / columns) as f32 * cell.y);
        let origin = self.scroll_area(ui, index, area, |row| (place(row), cell));
        let output = origin.show_viewport(ui, |ui, viewport| {
            ui.set_width(area.width());
            ui.set_height(total.div_ceil(columns) as f32 * cell.y + 2.0 * PAD + 20.0);
            let top = ui.max_rect().min;
            let first = ((viewport.min.y - PAD) / cell.y).max(0.0) as usize * columns;
            let last = ((((viewport.max.y - PAD) / cell.y).ceil().max(0.0)) as usize * columns).min(total);
            for row in first..last {
                let rect = Rect::from_min_size(top + place(row).to_vec2(), cell).shrink(2.0);
                let Some((entry, response, selected)) = self.item(ui, index, row, rect) else { continue };
                let opacity = self.opacity(&entry);
                let size = self.settings.grid_size;
                let image = Rect::from_min_size(rect.min + vec2((rect.width() - size) / 2.0, 4.0), Vec2::splat(size))
                    .shrink(6.0);
                match self.thumbs.get(&entry, 256) {
                    Some((texture, _)) => paint_image(ui, &texture, image, 4, opacity),
                    None => {
                        let side = (size * 0.72).min(128.0);
                        let icon = Rect::from_center_size(image.center(), Vec2::splat(side));
                        self.icons.paint(ui.painter(), icon, self.icons.of(&entry), opacity);
                    }
                }
                if let Some(&tag) = self.settings.tags.get(&entry.path) {
                    let at = image.right_top() + vec2(-6.0, 6.0);
                    ui.painter().circle(at, 6.0, TAG_COLORS[tag as usize % 7], Stroke::new(1.5, p.panel));
                }
                let at = pos2(rect.center().x, rect.bottom() - 15.0);
                let color = p.text.gamma_multiply(opacity);
                let shown =
                    paint_text(ui, at, Align2::CENTER_CENTER, &entry.name, font(12.5), color, rect.width() - 10.0);
                if shown.width() > rect.width() - 24.0 {
                    response.clone().on_hover_text(&entry.name);
                }
                self.item_input(ui, index, row, &entry, &response, selected);
            }
            self.marquee(ui, index, area, |rect| {
                (0..total)
                    .filter(|&row| rect.intersects(Rect::from_min_size(top + place(row).to_vec2(), cell).shrink(6.0)))
                    .collect()
            });
        });
        self.after_scroll(index, output.state.clamped_offset().y, ui.ctx());
    }

    /// A scroll area that brings the cursor into view if that was asked for.
    fn scroll_area(&mut self, ui: &Ui, index: usize, area: Rect, place: impl Fn(usize) -> (Pos2, Vec2)) -> ScrollArea {
        let tab = &mut self.tabs[index];
        let key = Id::unique(("offset", tab.id, &tab.path, tab.in_results));
        // Each folder and tab has its own scroll position.
        let mut scroll = ScrollArea::vertical().id_salt(key).auto_shrink(false);
        if std::mem::take(&mut tab.scroll_to_cursor)
            && let Some(row) = tab.cursor.as_ref().and_then(|c| tab.row_of(c))
        {
            let (at, size) = place(row);
            let offset: f32 = ui.data(|d| d.get_temp(Id::unique(("scrolled", tab.id)))).unwrap_or(0.0);
            let lowest = at.y + size.y + 6.0 - area.height();
            if offset > at.y - 4.0 || offset < lowest {
                scroll =
                    scroll.vertical_scroll_offset(if offset > at.y { (at.y - 4.0).max(0.0) } else { lowest.max(0.0) });
            }
        }
        scroll
    }

    fn after_scroll(&self, index: usize, offset: f32, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::unique(("scrolled", self.tabs[index].id)), offset));
    }

    fn opacity(&self, entry: &Entry) -> f32 {
        if entry.hidden || self.cut.contains(&entry.path) { 0.5 } else { 1.0 }
    }

    /// The background of an item, and whether it's selected.
    fn item(&self, ui: &Ui, index: usize, row: usize, rect: Rect) -> Option<(Entry, Response, bool)> {
        let p = &self.p;
        let tab = &self.tabs[index];
        let entry = tab.get(row)?.clone();
        let response = ui.interact(rect, ui.scope_id().with(&entry.path), Sense::click_and_drag());
        let selected = tab.selected.contains(&entry.path);
        if selected {
            ui.painter().rect_filled(rect, 4, p.soft);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 4, p.hover);
        }
        if tab.cursor.as_ref() == Some(&entry.path) && !selected {
            ui.painter().rect_stroke(rect, 4, Stroke::new(1.0, p.border), StrokeKind::Inside);
        }
        response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &entry.name));
        Some((entry, response, selected))
    }

    fn item_input(&mut self, ui: &Ui, index: usize, row: usize, entry: &Entry, response: &Response, selected: bool) {
        let modifiers = ui.input(|i| i.modifiers);
        if response.double_clicked() {
            self.actions.push(Action::Open(entry.path.clone(), entry.is_dir));
        } else if response.middle_clicked() && entry.is_dir {
            self.actions.push(Action::OpenTab(entry.path.clone()));
        } else if response.clicked() {
            let tab = &mut self.tabs[index];
            if modifiers.shift {
                tab.extend_to(row);
            } else if modifiers.command {
                tab.toggle(row);
            } else {
                tab.select_only(row);
            }
        }
        if response.drag_started_by(PointerButton::Primary) {
            if !selected {
                self.tabs[index].select_only(row);
            }
            response.dnd_set_drag_payload(Dragged(self.tabs[index].selected_paths()));
        }
        if entry.is_dir && !selected {
            drop_target(ui, response, response.rect, &entry.path, &self.p, &mut self.actions);
        }
        self.item_menu(response, index, row);
    }

    /// Selecting by dragging a rectangle from an empty spot.
    fn marquee(&mut self, ui: &Ui, index: usize, area: Rect, hits: impl Fn(Rect) -> Vec<usize>) {
        let tab = &mut self.tabs[index];
        let (pressed, down, pos) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        let Some(pos) = pos else { return };
        let origin = ui.max_rect().min;
        if pressed && area.shrink2(vec2(12.0, 0.0)).contains(pos) && ui.ctx().dragged_id().is_none() {
            let on_item = !hits(Rect::from_min_size(pos, Vec2::ZERO)).is_empty();
            let covered = ui.ctx().layer_id_at(pos).is_some_and(|l| l != ui.layer_id());
            tab.marquee = (!on_item && !covered).then_some(pos - origin.to_vec2());
        }
        if !down {
            tab.marquee = None;
        }
        // In content coordinates, so that it stays in place when scrolling.
        let Some(start) = tab.marquee.map(|s| s + origin.to_vec2()) else { return };
        let rect = Rect::from_two_pos(start, pos);
        if rect.size().max_elem() < 4.0 {
            return;
        }
        ui.painter().rect(
            rect,
            2,
            self.p.accent.gamma_multiply(0.15),
            Stroke::new(1.0, self.p.accent),
            StrokeKind::Inside,
        );
        let selected = hits(rect).into_iter().filter_map(|r| Some(tab.get(r)?.path.clone())).collect();
        tab.selected = selected;
    }

    /// A note at the pointer with what's being dragged.
    fn show_dragged(&self, ctx: &Context) {
        let Some(dragged): Option<Arc<Dragged>> = DragAndDrop::payload(ctx) else { return };
        let Some(pos) = ctx.pointer_latest_pos() else { return };
        let copy = ctx.input(|i| i.modifiers.command);
        let name = match dragged.0.as_slice() {
            [one] => one.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            many => crate::i18n::items(many.len()),
        };
        let area = Area::new(Id::unique("dragged"))
            .order(Order::Tooltip)
            .interactable(false)
            .fixed_pos(pos + vec2(14.0, 12.0));
        area.show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(format!("{}  {name}", if copy { i::COPY } else { i::ARROW_BEND_UP_RIGHT }));
            });
        });
        ctx.request_repaint();
    }

    pub fn home_page(&mut self, ui: &mut Ui) {
        let p = self.p;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
                ui.label(RichText::new(t("ui.quick_access")).font(bold(14.0)).color(p.text));
                ui.add_space(6.0);
                let places = self.icons.places.clone();
                let mut cards: Vec<(std::path::PathBuf, Icon, String)> =
                    places.into_iter().map(|(path, icon, key)| (path, icon, t(key).to_string())).collect();
                let folder = |f: &std::path::PathBuf| {
                    let name =
                        f.file_name().map_or_else(|| f.display().to_string(), |n| n.to_string_lossy().into_owned());
                    (f.clone(), Icon::Folder, name)
                };
                cards.extend(self.settings.favorites.iter().map(folder));
                self.folder_cards(ui, &cards, 0);
                if !self.frequent.is_empty() {
                    ui.add_space(18.0);
                    ui.label(RichText::new(t("ui.frequent")).font(bold(14.0)).color(p.text));
                    ui.add_space(6.0);
                    let cards: Vec<_> = self.frequent.iter().map(folder).collect();
                    self.folder_cards(ui, &cards, 2000);
                }
                ui.add_space(18.0);
                ui.label(RichText::new(t("ui.drives")).font(bold(14.0)).color(p.text));
                ui.add_space(6.0);
                let drives = self.drives.clone();
                cards_layout(ui, drives.len(), vec2(290.0, 76.0), |ui, n, rect| {
                    let drive = &drives[n];
                    let response = card(ui, &p, rect, n + 1000);
                    self.icons.paint(
                        ui.painter(),
                        Rect::from_center_size(rect.left_center() + vec2(36.0, 0.0), Vec2::splat(46.0)),
                        Icon::Drive,
                        1.0,
                    );
                    let left = rect.left() + 70.0;
                    let width = rect.width() - 84.0;
                    paint_text(
                        ui,
                        pos2(left, rect.top() + 19.0),
                        Align2::LEFT_CENTER,
                        &drive_name(drive),
                        font(13.5),
                        p.text,
                        width,
                    );
                    if drive.total > 0 {
                        let used = 1.0 - drive.free as f32 / drive.total as f32;
                        let bar = Rect::from_min_size(pos2(left, rect.top() + 34.0), vec2(width, 6.0));
                        progress_bar(ui, bar, &p, used, if used > 0.9 { p.danger } else { p.accent });
                        paint_text(
                            ui,
                            pos2(left, rect.bottom() - 17.0),
                            Align2::LEFT_CENTER,
                            &free_text(drive),
                            font(11.5),
                            p.weak,
                            width,
                        );
                    }
                    self.card_actions(ui, &response, &drive.path);
                });
            });
        });
    }

    fn folder_cards(&mut self, ui: &mut Ui, cards: &[(std::path::PathBuf, Icon, String)], first: usize) {
        let p = self.p;
        cards_layout(ui, cards.len(), vec2(210.0, 62.0), |ui, n, rect| {
            let (path, icon, name) = &cards[n];
            let response = card(ui, &p, rect, first + n);
            self.icons.paint(
                ui.painter(),
                Rect::from_center_size(rect.left_center() + vec2(32.0, 0.0), Vec2::splat(40.0)),
                *icon,
                1.0,
            );
            let left = rect.left() + 62.0;
            paint_text(
                ui,
                pos2(left, rect.center().y - 9.0),
                Align2::LEFT_CENTER,
                name,
                font(13.5),
                p.text,
                rect.width() - 70.0,
            );
            let place = path.parent().unwrap_or(path).display().to_string();
            paint_text(
                ui,
                pos2(left, rect.center().y + 10.0),
                Align2::LEFT_CENTER,
                &place,
                font(11.5),
                p.weak,
                rect.width() - 70.0,
            );
            self.card_actions(ui, &response, path);
        });
    }

    fn card_actions(&mut self, ui: &Ui, response: &Response, path: &std::path::Path) {
        if response.middle_clicked() || (response.clicked() && ui.input(|i| i.modifiers.command)) {
            self.actions.push(Action::OpenTab(path.to_path_buf()));
        } else if response.clicked() {
            self.actions.push(Action::Go(Page::Folder, path.to_path_buf()));
        }
        drop_target(ui, response, response.rect, path, &self.p, &mut self.actions);
    }
}

fn card(ui: &Ui, p: &super::Palette, rect: Rect, n: usize) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("card", n)), Sense::click());
    ui.painter().rect_filled(rect, 6, if response.hovered() { p.hover } else { Color32::TRANSPARENT });
    response
}

/// Places `n` cards of at least `size` in rows that fill the width.
fn cards_layout(ui: &mut Ui, n: usize, size: Vec2, mut draw: impl FnMut(&mut Ui, usize, Rect)) {
    let gap = 6.0;
    let width = ui.available_width();
    let columns = ((width + gap) / (size.x + gap)).floor().max(1.0);
    let card = vec2(((width + gap) / columns - gap).min(size.x * 1.5), size.y);
    let rows = n.div_ceil(columns as usize) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(width, (rows * (size.y + gap) - gap).max(0.0)), Sense::hover());
    for k in 0..n {
        let at = vec2((k % columns as usize) as f32 * (card.x + gap), (k / columns as usize) as f32 * (size.y + gap));
        draw(ui, k, Rect::from_min_size(area.min + at, card));
    }
}

/// Very long images would be a thin line at the size of the list's icons.
fn fits(size: Vec2) -> bool {
    size.max_elem() < size.min_elem() * 6.0
}

/// Paints an image centered in `rect`, with its own proportions.
pub fn paint_image(ui: &Ui, texture: &TextureHandle, rect: Rect, radius: u8, opacity: f32) {
    let size = texture.resolution_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y).min(1.5);
    let place = Rect::from_center_size(rect.center(), size * scale);
    egui::Image::new((texture.id(), size))
        .corner_radius(radius)
        .tint(Color32::WHITE.gamma_multiply(opacity))
        .paint_at(ui, place);
}
