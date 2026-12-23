//! Every command, with its text, icon and shortcut. The menus, the command
//! palette and the keyboard all use this table.

use super::glyphs as i;
use eframe::egui::{InputState, Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Open,
    OpenInNewTab,
    OpenWith,
    RunAsAdmin,
    Cut,
    Copy,
    Paste,
    CopyPath,
    Rename,
    Trash,
    Delete,
    Undo,
    NewFolder,
    NewFile,
    Zip,
    Unzip,
    SelectAll,
    InvertSelection,
    Favorite,
    Terminal,
    Properties,
    Back,
    Forward,
    Up,
    Home,
    Refresh,
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PreviousTab,
    Split,
    SwitchPane,
    CopyToOther,
    MoveToOther,
    EditPath,
    Search,
    ListView,
    GridView,
    Hidden,
    Details,
    Usage,
    Duplicates,
    Theme,
    Settings,
    Shortcuts,
    Palette,
    About,
    QuickLook,
    GoTo,
    MoreOptions,
    Compress,
    Checksums,
    Convert,
    FolderSizes,
    Compare,
    RecycleBin,
}

pub struct Command {
    pub cmd: Cmd,
    pub key: &'static str,
    pub icon: &'static str,
    pub shortcut: Option<(Modifiers, Key)>,
}

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::COMMAND;
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

const fn c(cmd: Cmd, key: &'static str, icon: &'static str) -> Command {
    Command { cmd, key, icon, shortcut: None }
}

const fn k(cmd: Cmd, key: &'static str, icon: &'static str, m: Modifiers, k: Key) -> Command {
    Command { cmd, key, icon, shortcut: Some((m, k)) }
}

pub const COMMANDS: &[Command] = &[
    k(Cmd::Open, "menu.open", i::ARROW_SQUARE_OUT, NONE, Key::Enter),
    k(Cmd::QuickLook, "menu.quick_look", i::MAGNIFYING_GLASS_PLUS, NONE, Key::Space),
    k(Cmd::GoTo, "menu.go_to", i::LIGHTNING, CTRL, Key::P),
    k(Cmd::OpenInNewTab, "menu.open_new_tab", i::BROWSER, CTRL, Key::Enter),
    c(Cmd::OpenWith, "menu.open_with", i::APP_WINDOW),
    c(Cmd::RunAsAdmin, "menu.run_admin", i::SHIELD_CHECK),
    k(Cmd::Cut, "menu.cut", i::SCISSORS, CTRL, Key::X),
    k(Cmd::Copy, "menu.copy", i::COPY, CTRL, Key::C),
    k(Cmd::Paste, "menu.paste", i::CLIPBOARD_TEXT, CTRL, Key::V),
    k(Cmd::CopyPath, "menu.copy_path", i::LINK_SIMPLE, CTRL_SHIFT, Key::C),
    k(Cmd::Rename, "menu.rename", i::PENCIL_SIMPLE, NONE, Key::F2),
    k(Cmd::Trash, "menu.trash", i::TRASH, NONE, Key::Delete),
    k(Cmd::Delete, "menu.delete", i::TRASH_SIMPLE, SHIFT, Key::Delete),
    k(Cmd::Undo, "menu.undo", i::ARROW_COUNTER_CLOCKWISE, CTRL, Key::Z),
    k(Cmd::NewFolder, "menu.new_folder", i::FOLDER_PLUS, CTRL_SHIFT, Key::N),
    k(Cmd::NewFile, "menu.new_file", i::FILE_PLUS, CTRL, Key::N),
    c(Cmd::Zip, "menu.zip", i::FILE_ZIP),
    c(Cmd::Compress, "menu.compress", i::LOCK_KEY),
    c(Cmd::Unzip, "menu.unzip", i::PACKAGE),
    k(Cmd::SelectAll, "menu.select_all", i::SELECTION_ALL, CTRL, Key::A),
    k(Cmd::InvertSelection, "menu.invert", i::SELECTION_INVERSE, CTRL, Key::I),
    k(Cmd::Favorite, "menu.favorite", i::STAR, CTRL, Key::B),
    k(Cmd::Terminal, "menu.terminal", i::TERMINAL_WINDOW, CTRL, Key::Backtick),
    c(Cmd::Checksums, "menu.checksums", i::FINGERPRINT),
    c(Cmd::Convert, "menu.convert", i::IMAGES),
    k(Cmd::MoreOptions, "menu.more_options", i::WINDOWS_LOGO, SHIFT, Key::F10),
    k(Cmd::Properties, "menu.properties", i::INFO, ALT, Key::Enter),
    k(Cmd::Back, "menu.back", i::ARROW_LEFT, ALT, Key::ArrowLeft),
    k(Cmd::Forward, "menu.forward", i::ARROW_RIGHT, ALT, Key::ArrowRight),
    k(Cmd::Up, "menu.up", i::ARROW_UP, ALT, Key::ArrowUp),
    k(Cmd::Home, "ui.home", i::HOUSE_SIMPLE, ALT, Key::Home),
    k(Cmd::Refresh, "menu.refresh", i::ARROW_CLOCKWISE, NONE, Key::F5),
    k(Cmd::NewTab, "menu.new_tab", i::PLUS, CTRL, Key::T),
    k(Cmd::CloseTab, "menu.close_tab", i::X, CTRL, Key::W),
    k(Cmd::ReopenTab, "menu.reopen_tab", i::CLOCK_COUNTER_CLOCKWISE, CTRL_SHIFT, Key::T),
    k(Cmd::NextTab, "menu.next_tab", i::CARET_RIGHT, CTRL, Key::Tab),
    k(Cmd::PreviousTab, "menu.previous_tab", i::CARET_LEFT, CTRL_SHIFT, Key::Tab),
    k(Cmd::Split, "menu.split", i::SQUARE_SPLIT_HORIZONTAL, CTRL, Key::D),
    k(Cmd::SwitchPane, "menu.switch_pane", i::ARROWS_LEFT_RIGHT, NONE, Key::F6),
    k(Cmd::CopyToOther, "menu.copy_other", i::ARROW_SQUARE_RIGHT, CTRL_SHIFT, Key::ArrowRight),
    k(Cmd::MoveToOther, "menu.move_other", i::ARROW_FAT_LINES_RIGHT, CTRL_SHIFT, Key::ArrowLeft),
    k(Cmd::EditPath, "menu.edit_path", i::CURSOR_TEXT, CTRL, Key::L),
    k(Cmd::Search, "ui.search", i::MAGNIFYING_GLASS, CTRL, Key::F),
    k(Cmd::ListView, "menu.list", i::LIST_BULLETS, CTRL, Key::Num1),
    k(Cmd::GridView, "menu.grid", i::GRID_FOUR, CTRL, Key::Num2),
    k(Cmd::Hidden, "menu.hidden", i::EYE, CTRL, Key::H),
    k(Cmd::Details, "menu.details", i::SIDEBAR_SIMPLE, ALT, Key::P),
    c(Cmd::FolderSizes, "menu.folder_sizes", i::RULER),
    c(Cmd::Compare, "tool.compare", i::GIT_DIFF),
    c(Cmd::RecycleBin, "ui.recycle_bin", i::RECYCLE),
    k(Cmd::Usage, "tool.usage", i::CHART_PIE_SLICE, CTRL, Key::U),
    c(Cmd::Duplicates, "tool.duplicates", i::COPY_SIMPLE),
    c(Cmd::Theme, "menu.theme", i::MOON_STARS),
    k(Cmd::Settings, "set.title", i::GEAR_SIX, CTRL, Key::Comma),
    k(Cmd::Shortcuts, "key.title", i::KEYBOARD, NONE, Key::F1),
    k(Cmd::Palette, "menu.palette", i::COMMAND, CTRL, Key::K),
    c(Cmd::About, "ui.about", i::PLANET),
];

/// The command whose shortcut was pressed.
///
/// egui lets extra modifiers through, so Shift+Delete also counts as Delete.
/// Trying the longest shortcuts first gives the right one.
pub fn pressed(input: &mut InputState) -> Option<Cmd> {
    let mut commands: Vec<_> = COMMANDS.iter().filter_map(|c| Some((c.cmd, c.shortcut?))).collect();
    commands.sort_by_key(|(_, (m, _))| std::cmp::Reverse([m.command, m.alt, m.shift].iter().filter(|on| **on).count()));
    commands.into_iter().find(|(_, (m, key))| input.consume_key(*m, *key)).map(|(cmd, _)| cmd)
}

impl Command {
    pub fn of(cmd: Cmd) -> &'static Command {
        COMMANDS.iter().find(|c| c.cmd == cmd).expect("every command is in the table")
    }

    pub fn shortcut_text(&self) -> String {
        let Some((m, key)) = self.shortcut else { return String::new() };
        let mut text = String::new();
        for (on, name) in [(m.command, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
            if on {
                text += name;
            }
        }
        text += match key {
            Key::ArrowLeft => "←",
            Key::ArrowRight => "→",
            Key::ArrowUp => "↑",
            Key::Comma => ",",
            Key::Backtick => "`",
            Key::Delete => "Del",
            _ => key.name(),
        };
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_runs_its_own_command() {
        use eframe::egui::{Context, Event, RawInput};
        for command in COMMANDS {
            let Some((m, key)) = command.shortcut else { continue };
            // Windows reports the Ctrl key as both `ctrl` and `command`.
            let modifiers = Modifiers { ctrl: m.command, ..m };
            let event = Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            let ctx = Context::default();
            let mut found = None;
            let input = RawInput { events: vec![Event::ModifiersChanged(modifiers), event], ..Default::default() };
            ctx.run_ui(input, |ui| found = ui.input_mut(pressed)).textures_delta.clear();
            assert_eq!(found, Some(command.cmd));
        }
    }

    #[test]
    fn shortcuts_are_unique() {
        for (n, a) in COMMANDS.iter().enumerate() {
            for b in &COMMANDS[n + 1..] {
                assert_ne!(a.cmd, b.cmd);
                assert!(a.shortcut.is_none() || a.shortcut != b.shortcut, "{:?} and {:?}", a.cmd, b.cmd);
            }
        }
        assert_eq!(Command::of(Cmd::NewFolder).shortcut_text(), "Ctrl+Shift+N");
    }
}
