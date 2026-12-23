//! The window that installs the program or removes it.

use std::path::PathBuf;

use eframe::egui::*;

use super::glyphs as i;
use super::icons::decode;
use super::theme::{self, Palette, bold, primary_button};
use crate::i18n::{self, t};
use crate::setup::{self, Options};

enum Stage {
    Ask,
    Done(Option<PathBuf>),
    Failed(String),
}

pub struct Setup {
    removing: bool,
    /// An installed version gets replaced.
    update: bool,
    desktop: bool,
    menu: bool,
    settings_too: bool,
    stage: Stage,
    logo: TextureHandle,
    ready: bool,
}

pub const SIZE: [f32; 2] = [460.0, 430.0];

impl Setup {
    pub fn new(cc: &eframe::CreationContext<'_>, language: Option<&str>, removing: bool) -> Setup {
        theme::install_fonts(&cc.egui_ctx);
        i18n::set_language(language);
        let update = setup::is_installed();
        Setup {
            removing,
            update,
            // An update keeps what was chosen before.
            desktop: !update || setup::has_desktop_link(),
            menu: !update || setup::has_menu(),
            settings_too: false,
            stage: Stage::Ask,
            logo: cc.egui_ctx.load_texture(
                "logo",
                decode(include_bytes!("../../assets/logo.png")),
                TextureOptions::LINEAR,
            ),
            ready: false,
        }
    }

    fn work(&mut self) {
        let result = if self.removing {
            setup::uninstall(self.settings_too).map(|()| None)
        } else {
            let options = Options { desktop: self.desktop, menu: self.menu, menu_text: t("setup.open_in") };
            setup::install(options).map(Some)
        };
        self.stage = match result {
            Ok(program) => Stage::Done(program),
            Err(e) => Stage::Failed(e.to_string()),
        };
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::new(ctx.theme() == eframe::egui::Theme::Dark, 0);
        if !std::mem::replace(&mut self.ready, true) || ctx.input(|i| i.raw.system_theme.is_some()) {
            p.apply(&ctx);
        }
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let frame = Frame::new().fill(p.panel).inner_margin(Margin::symmetric(34, 26));
        CentralPanel::default().frame(frame).show(ui, |ui| {
            let title = match (&self.stage, self.removing, self.update) {
                (Stage::Failed(_), ..) => "setup.failed",
                (Stage::Done(_), true, _) => "setup.removed",
                (Stage::Done(_), ..) => "setup.ready",
                (_, true, _) => "setup.remove_title",
                (_, _, true) => "setup.update_title",
                _ => "setup.title",
            };
            ui.vertical_centered(|ui| {
                ui.image((self.logo.id(), Vec2::splat(92.0)));
                ui.add_space(6.0);
                ui.label(RichText::new(t(title)).font(bold(20.0)));
                ui.label(RichText::new(concat!("AstroFiles ", env!("CARGO_PKG_VERSION"))).color(p.weak));
            });
            ui.add_space(18.0);
            match &self.stage {
                Stage::Ask if self.removing => {
                    ui.checkbox(&mut self.settings_too, t("setup.settings_too"));
                    ui.add_space(6.0);
                    ui.add(Label::new(RichText::new(t("setup.files_stay")).color(p.weak)).wrap());
                }
                Stage::Ask => {
                    ui.checkbox(&mut self.desktop, t("setup.desktop"));
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.menu, t("setup.menu"));
                    ui.add_space(8.0);
                    ui.add(Label::new(RichText::new(t("setup.for_you")).size(12.5).color(p.weak)).wrap());
                }
                Stage::Failed(e) => {
                    ui.add(Label::new(RichText::new(e).color(p.danger)).wrap());
                }
                Stage::Done(_) => {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(i::CHECK).font(theme::font(34.0)).color(p.good));
                        if !self.removing {
                            ui.label(RichText::new(t("setup.where")).color(p.weak));
                        }
                    });
                }
            }
            let (text, color) = match (&self.stage, self.removing, self.update) {
                (Stage::Failed(_), ..) => ("setup.again", p.accent),
                (Stage::Done(None), ..) => ("ui.ok", p.accent),
                (Stage::Done(Some(_)), ..) => ("setup.start", p.accent),
                (_, true, _) => ("setup.remove", p.danger),
                (_, _, true) => ("setup.update", p.accent),
                _ => ("setup.install", p.accent),
            };
            let row = Rect::from_min_max(pos2(ui.max_rect().left(), ui.max_rect().bottom() - 34.0), ui.max_rect().max);
            let mut go = false;
            ui.scope_builder(UiBuilder::new().max_rect(row), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    go = primary_button(ui, &p, t(text), color, true).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Enter));
                    if !matches!(self.stage, Stage::Done(None)) {
                        let button = Button::new(t(if matches!(self.stage, Stage::Done(_)) {
                            "setup.close"
                        } else {
                            "ui.cancel"
                        }));
                        close |= ui.add(button.min_size(vec2(90.0, 32.0))).clicked();
                    }
                });
            });
            if go {
                match &self.stage {
                    Stage::Done(program) => {
                        if let Some(program) = program {
                            let _ = std::process::Command::new(program).spawn();
                        }
                        close = true;
                    }
                    _ => self.work(),
                }
            }
        });
        if close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
