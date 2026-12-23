//! The details pane: a preview of the selected item and its properties.

use super::glyphs as i;
use eframe::egui::{text::LayoutJob, *};

use super::commands::Cmd;
use super::files::{kind_text, paint_image};
use super::theme::{Palette, bold, font, paint_text};
use super::{Action, App};
use crate::i18n::{t, tf};
use crate::model::{format_size, format_time};
use crate::preview::Preview;

impl App {
    pub fn details_panel(&mut self, ui: &mut Ui) {
        let p = self.p;
        let frame = Frame::new().fill(p.panel).inner_margin(Margin::same(14));
        let panel = Panel::right("details").default_size(290.0).size_range(220.0..=560.0).resizable(true).frame(frame);
        panel.show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.details(ui));
        });
    }

    fn details(&mut self, ui: &mut Ui) {
        let p = self.p;
        let width = ui.available_width();
        let tab = self.tab();
        let selection = tab.selection();
        let entry = match selection.as_slice() {
            [] => {
                let name = tab.title();
                let icon = self.icons.of_path(&tab.path);
                let (rect, _) = ui.allocate_exact_size(vec2(width, 130.0), Sense::hover());
                self.icons.paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(96.0)), icon, 1.0);
                heading(ui, &name);
                ui.label(RichText::new(crate::i18n::items(tab.len())).color(p.weak));
                ui.add_space(8.0);
                ui.label(RichText::new(t("ui.select_hint")).color(p.weak));
                return;
            }
            [one] => (*one).clone(),
            many => {
                let size: u64 = many.iter().map(|e| e.size).sum();
                let icons: Vec<_> = many.iter().take(3).map(|e| self.icons.of(e)).collect();
                let (rect, _) = ui.allocate_exact_size(vec2(width, 130.0), Sense::hover());
                let shift = (icons.len() - 1) as f32 / 2.0;
                for (n, icon) in icons.into_iter().enumerate() {
                    let at = rect.center() + vec2((n as f32 - shift) * 34.0, 0.0);
                    self.icons.paint(ui.painter(), Rect::from_center_size(at, Vec2::splat(76.0)), icon, 1.0);
                }
                heading(ui, &crate::i18n::selected(many.len()));
                row(ui, &p, t("col.size"), &format_size(size));
                return;
            }
        };
        let image = self.thumbs.get(&entry, 1024);
        let preview = self.details.as_ref().filter(|d| d.0 == entry.path).and_then(|d| d.2.as_ref());
        let mut dimensions = None;
        if let Some((texture, size)) = &image {
            // Windows' own pictures come without the size of the original.
            let shape = if size[0] > 0 { vec2(size[0] as f32, size[1] as f32) } else { texture.resolution_vec2() };
            let aspect = shape.y / shape.x.max(1.0);
            let height = (width * aspect).clamp(60.0, 380.0);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            paint_image(ui, texture, rect, 4, 1.0);
            if size[0] > 0 {
                dimensions = Some(format!("{} × {}", size[0], size[1]));
            }
        } else if let Some(Preview::Text { text, ext }) = preview {
            let job = highlighted(&mut self.preview_job, &p, &entry.path, text, ext);
            Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(8).show(
                ui,
                |ui| {
                    ScrollArea::both().id_salt(&entry.path).max_height(330.0).auto_shrink([false, true]).show(
                        ui,
                        |ui| {
                            ui.add(Label::new(job).wrap_mode(TextWrapMode::Extend).selectable(true));
                        },
                    );
                },
            );
        } else {
            let (rect, _) = ui.allocate_exact_size(vec2(width, 130.0), Sense::hover());
            self.icons.paint(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(96.0)),
                self.icons.of(&entry),
                1.0,
            );
        }
        ui.add_space(6.0);
        heading(ui, &entry.name);
        ui.add_space(4.0);
        row(ui, &p, t("col.kind"), &kind_text(&entry));
        if !entry.is_dir || self.sizes.contains_key(&entry.path) {
            row(ui, &p, t("col.size"), &format_size(entry.size));
        }
        if let Some(Preview::Folder { folders, files }) = preview {
            row(ui, &p, t("ui.folders"), &folders.to_string());
            row(ui, &p, t("ui.files"), &files.to_string());
        }
        if let Some(dimensions) = dimensions {
            row(ui, &p, t("ui.dimensions"), &dimensions);
        }
        row(ui, &p, t("col.modified"), &format_time(entry.modified));
        if let Some(Preview::Archive(entries, count)) = preview {
            ui.add_space(6.0);
            ui.label(RichText::new(tf("ui.archive_items", count)).font(bold(13.0)));
            for (name, size) in entries.iter().take(100) {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
                paint_text(ui, rect.left_center(), Align2::LEFT_CENTER, name, font(12.0), p.text, width - 70.0);
                if !name.ends_with('/') {
                    paint_text(
                        ui,
                        rect.right_center(),
                        Align2::RIGHT_CENTER,
                        &format_size(*size),
                        font(12.0),
                        p.weak,
                        66.0,
                    );
                }
            }
        }
        ui.add_space(8.0);
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("{}  {}", i::ARROW_SQUARE_OUT, t("menu.open"))).clicked() {
                picked = Some(Cmd::Open);
            }
            if ui.button(format!("{}  {}", i::MAGNIFYING_GLASS_PLUS, t("menu.quick_look"))).clicked() {
                picked = Some(Cmd::QuickLook);
            }
            if ui.button(format!("{}  {}", i::INFO, t("menu.properties"))).clicked() {
                picked = Some(Cmd::Properties);
            }
        });
        self.actions.extend(picked.map(Action::Run));
    }
}

/// The path and the theme that a colored text is for.
pub(super) type TextCache = Option<(std::path::PathBuf, bool, LayoutJob)>;

/// The colored text of a preview, which is kept as long as it's shown.
pub(super) fn highlighted(
    cache: &mut TextCache,
    p: &Palette,
    path: &std::path::Path,
    text: &str,
    ext: &str,
) -> LayoutJob {
    if let Some((_, _, job)) = cache.as_ref().filter(|j| j.0 == path && j.1 == p.dark) {
        return job.clone();
    }
    let job = highlight(text, ext, p);
    *cache = Some((path.to_path_buf(), p.dark, job.clone()));
    job
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).font(bold(15.0))).wrap());
}

fn row(ui: &mut Ui, p: &Palette, name: &str, value: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let end = paint_text(ui, rect.left_center(), Align2::LEFT_CENTER, name, font(12.5), p.weak, width * 0.45);
    paint_text(
        ui,
        rect.right_center(),
        Align2::RIGHT_CENTER,
        value,
        font(12.5),
        p.text,
        rect.right() - end.right() - 10.0,
    );
}

/// Colors comments, strings, numbers and common keywords. It doesn't parse
/// anything, which is enough for a preview.
fn highlight(text: &str, ext: &str, p: &Palette) -> LayoutJob {
    const KEYWORDS: &[&str] = &[
        "and",
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "def",
        "default",
        "do",
        "elif",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "False",
        "final",
        "finally",
        "fn",
        "for",
        "from",
        "func",
        "function",
        "if",
        "impl",
        "import",
        "in",
        "interface",
        "is",
        "let",
        "loop",
        "match",
        "mod",
        "mut",
        "namespace",
        "new",
        "None",
        "not",
        "null",
        "or",
        "package",
        "pass",
        "private",
        "protected",
        "pub",
        "public",
        "return",
        "self",
        "static",
        "struct",
        "super",
        "switch",
        "this",
        "throw",
        "trait",
        "true",
        "True",
        "try",
        "type",
        "use",
        "using",
        "var",
        "void",
        "where",
        "while",
        "with",
        "yield",
    ];
    // Laying out more than this would be slow, and no one reads it here.
    let end = text.char_indices().nth(12_000).map_or(text.len(), |(n, _)| n);
    let text = &text[..end];
    let format = |color| text::TextFormat::simple(FontId::monospace(11.5), color);
    let mut job = LayoutJob::default();
    if crate::model::Kind::from_ext(ext) != crate::model::Kind::Code {
        job.append(text, 0.0, format(p.text));
        return job;
    }
    let color = |dark: u32, light: u32| {
        let c = if p.dark { dark } else { light };
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    };
    let (comment, string) = (color(0x6a9955, 0x3a7d2c), color(0xce9178, 0xa31515));
    let (number, keyword) = (color(0xb5cea8, 0x098658), color(0x569cd6, 0x0000c8));
    let line_comment = match ext {
        "py" | "rb" | "sh" | "yaml" | "yml" | "toml" | "ps1" => "#",
        "sql" | "lua" => "--",
        "json" | "html" | "xml" | "css" | "bat" | "cmd" => "\u{0}",
        _ => "//",
    };
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let word = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
        let (len, color) = if rest.starts_with(line_comment) {
            (rest.find('\n').unwrap_or(rest.len()), comment)
        } else if rest.starts_with("/*") {
            (rest.find("*/").map_or(rest.len(), |n| n + 2), comment)
        } else if rest.starts_with("<!--") {
            (rest.find("-->").map_or(rest.len(), |n| n + 3), comment)
        } else if c == '"' || c == '\'' {
            let mut escaped = false;
            let end = rest.char_indices().skip(1).find(|&(_, d)| {
                let stop = (d == c && !escaped) || d == '\n';
                escaped = d == '\\' && !escaped;
                stop
            });
            // A lone quote is an apostrophe or a lifetime.
            match end {
                Some((n, d)) if d == c => (n + 1, string),
                _ => (1, p.text),
            }
        } else if c.is_ascii_digit() {
            (word(rest), number)
        } else if c.is_alphabetic() || c == '_' {
            let n = word(rest);
            (n, if KEYWORDS.contains(&&rest[..n]) { keyword } else { p.text })
        } else {
            let n = rest
                .char_indices()
                .skip(1)
                .find(|&(n, d)| d.is_alphanumeric() || "_\"'/<#-".contains(d) || rest[n..].starts_with(line_comment))
                .map_or(rest.len(), |(n, _)| n);
            (n, p.text)
        };
        job.append(&rest[..len], 0.0, format(color));
        rest = &rest[len..];
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlighting_keeps_the_text() {
        let p = Palette::new(true, 0);
        for source in ["let a = 'x'; // ñ\n\"open", "/* never closed", "don't «é» 0x1f", "", "a\\\"b\" 'c\\'d' <!-- x"]
        {
            for ext in ["rs", "py", "txt", "html"] {
                assert_eq!(highlight(source, ext, &p).text, source);
            }
        }
        assert!(highlight("if x", "rs", &p).sections.len() > 1);
    }
}
