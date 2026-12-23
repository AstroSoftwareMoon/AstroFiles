//! Colors, fonts and the small widgets that everything else is made of.

use eframe::egui::{self, *};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    /// The accent as a background behind normal text.
    pub soft: Color32,
    pub danger: Color32,
    pub good: Color32,
    /// Screen pixels per point.
    pub scale: f32,
}

pub const ACCENTS: [(Color32, Color32); 7] = [
    // For dark and for light backgrounds. The first is that of Windows.
    (rgb(0x60cdff), rgb(0x005fb8)),
    (rgb(0xb4a0ff), rgb(0x6b4fcf)),
    (rgb(0x4ed8c4), rgb(0x00796b)),
    (rgb(0x7bd88f), rgb(0x107c41)),
    (rgb(0xffc83d), rgb(0x9a6700)),
    (rgb(0xff9b70), rgb(0xc43e1c)),
    (rgb(0xff99c8), rgb(0xbf2c77)),
];

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    pub fn new(dark: bool, accent: usize, scale: f32) -> Palette {
        let (on_dark, on_light) = ACCENTS[accent % ACCENTS.len()];
        let accent = if dark { on_dark } else { on_light };
        if dark {
            let panel = rgb(0x1c1c1c);
            Palette {
                dark,
                bg: rgb(0x202020),
                panel,
                raised: rgb(0x2d2d2d),
                hover: rgb(0x2f2f2f),
                border: rgb(0x383838),
                text: rgb(0xf3f3f3),
                weak: rgb(0xa6a6a6),
                accent,
                soft: panel.lerp_to_gamma(accent, 0.17),
                danger: rgb(0xff6b7a),
                good: rgb(0x4ade80),
                scale,
            }
        } else {
            Palette {
                dark,
                bg: rgb(0xf3f3f3),
                panel: rgb(0xffffff),
                raised: rgb(0xfbfbfb),
                hover: rgb(0xededed),
                border: rgb(0xe2e2e2),
                text: rgb(0x1b1b1b),
                weak: rgb(0x616161),
                accent,
                soft: Color32::WHITE.lerp_to_gamma(accent, 0.13),
                danger: rgb(0xd92d43),
                good: rgb(0x178a43),
                scale,
            }
        }
    }

    /// A thin line, always a whole number of screen pixels wide: egui draws
    /// one of 1.5 pixels, as with Windows at 150 %, too dark.
    pub fn line(&self, color: Color32) -> Stroke {
        Stroke::new((self.scale + 0.01).floor().max(1.0) / self.scale, color)
    }

    /// Text on top of the accent color.
    pub fn on_accent(&self) -> Color32 {
        if self.dark { rgb(0x101010) } else { Color32::WHITE }
    }

    pub fn apply(&self, ctx: &Context) {
        let theme = if self.dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.style_mut_of(theme, |style| {
            let v = &mut style.visuals;
            v.panel_fill = self.bg;
            v.window_fill = self.panel;
            v.window_stroke = self.line(self.border);
            v.window_corner_radius = 8.into();
            v.menu_corner_radius = 8.into();
            v.extreme_bg_color = self.raised;
            v.faint_bg_color = self.raised;
            v.override_text_color = None;
            v.hyperlink_color = self.accent;
            v.selection.bg_fill = self.accent.gamma_multiply(0.4);
            v.selection.stroke = self.line(self.accent);
            v.warn_fg_color = self.danger;
            v.error_fg_color = self.danger;
            v.slider_trailing_fill = true;
            let shadow = Color32::from_black_alpha(if self.dark { 110 } else { 40 });
            v.window_shadow = Shadow { offset: [0, 12], blur: 36, spread: 0, color: shadow };
            v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: shadow };
            let w = &mut v.widgets;
            for (state, fill, stroke) in [
                (&mut w.noninteractive, self.panel, self.border),
                (&mut w.inactive, self.raised, self.border),
                (&mut w.hovered, self.hover, self.accent.gamma_multiply(0.6)),
                (&mut w.active, self.soft, self.accent),
                (&mut w.open, self.hover, self.border),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = self.line(stroke);
                state.fg_stroke = self.line(self.text);
                state.corner_radius = 4.into();
                state.expansion = 0.0;
            }
            let s = &mut style.spacing;
            s.item_spacing = vec2(8.0, 6.0);
            s.button_padding = vec2(10.0, 5.0);
            s.interact_size.y = 28.0;
            s.menu_margin = Margin::same(6);
            s.scroll =
                style::ScrollStyle { bar_width: 8.0, floating_allocated_width: 0.0, ..style::ScrollStyle::floating() };
            style.interaction.selectable_labels = false;
            for (text, size) in [
                (TextStyle::Body, 13.5),
                (TextStyle::Button, 13.5),
                (TextStyle::Small, 11.5),
                (TextStyle::Heading, 20.0),
            ] {
                let family = if text == TextStyle::Heading { bold_family() } else { FontFamily::Proportional };
                style.text_styles.insert(text, FontId::new(size, family));
            }
            style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));
        });
    }
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn filled(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("fill".into()))
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    // Fallback fonts sit on the text's baseline, which is too high for icons.
    let icon = FontTweak { y_offset_factor: 0.1, ..Default::default() };
    for (name, bytes, tweak) in [
        ("text", &include_bytes!("../../assets/fonts/Inter-Regular.otf")[..], FontTweak::default()),
        ("bold", &include_bytes!("../../assets/fonts/Inter-SemiBold.otf")[..], FontTweak::default()),
        ("icons", &include_bytes!("../../assets/fonts/Icons.ttf")[..], icon.clone()),
        ("fill", &include_bytes!("../../assets/fonts/Icons-Fill.ttf")[..], icon),
    ] {
        fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(bytes).tweak(tweak)));
    }
    let others = fonts.families.remove(&FontFamily::Proportional).unwrap_or_default();
    let family = |first: &str, icons: &str| {
        [first, icons].into_iter().map(String::from).chain(others.iter().cloned()).collect::<Vec<_>>()
    };
    fonts.families.insert(FontFamily::Proportional, family("text", "icons"));
    fonts.families.insert(bold_family(), family("bold", "icons"));
    fonts.families.insert(FontFamily::Name("fill".into()), family("text", "fill"));
    // The look of Windows, on Windows.
    #[cfg(windows)]
    {
        let dir =
            std::env::var_os("WINDIR").map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from).join("Fonts");
        for (name, file) in [("text", "segoeui.ttf"), ("bold", "seguisb.ttf")] {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_owned(bytes)));
            }
        }
    }
    ctx.set_fonts(fonts);
}

/// A square button with only an icon.
pub fn icon_button(ui: &mut Ui, p: &Palette, icon: &str, tip: &str, enabled: bool, on: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(34.0, 32.0), sense);
    let color = match (enabled, on) {
        (false, _) => p.weak.gamma_multiply(0.45),
        (_, true) => p.accent,
        _ => p.text,
    };
    if on {
        ui.painter().rect_filled(rect, 4, p.soft);
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 4, p.hover);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, font(17.0), color);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
    response.on_hover_text(tip)
}

/// A button filled with `color`, for the main choice of a dialog.
pub fn primary_button(ui: &mut Ui, p: &Palette, text: &str, color: Color32, enabled: bool) -> Response {
    let text = RichText::new(text).font(bold(13.5)).color(p.on_accent());
    ui.add_enabled(enabled, Button::new(text).fill(color).stroke(Stroke::NONE).min_size(vec2(90.0, 32.0)))
}

/// One line of text that ends in "…" if it's wider than `width`.
pub fn paint_text(ui: &Ui, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let mut job = text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(0.0));
    let galley = ui.painter().layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect
}

pub fn progress_bar(ui: &Ui, rect: Rect, p: &Palette, fraction: f32, color: Color32) {
    let radius = (rect.height() / 2.0) as u8;
    ui.painter().rect_filled(rect, radius, if p.dark { p.border } else { p.hover.lerp_to_gamma(p.border, 0.7) });
    let mut filled = rect;
    filled.set_width((rect.width() * fraction.clamp(0.0, 1.0)).max(rect.height()));
    ui.painter().rect_filled(filled, radius, color);
}
