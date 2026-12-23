//! Everything that talks to the operating system. Windows is the target; the
//! other implementation exists for development and tests.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub path: PathBuf,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub kind: DriveKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
}

pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::ops::Progress;
    pub use crate::shell::{drag_out, native_menu, pointer_is_elsewhere, thumbnail};
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::Ordering;
    use std::{fs, io, process, ptr};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::UI::Shell::{SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const DROP_EFFECT: &str = "Preferred DropEffect";
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    /// Long paths need the `\\?\` form, which skips the 260 character limit.
    fn wide_path(path: &Path) -> Vec<u16> {
        let text = path.as_os_str();
        let plain_drive = path.to_string_lossy().as_bytes().get(1) == Some(&b':');
        if text.len() < 240 || !plain_drive {
            return wide(text);
        }
        let mut verbatim = std::ffi::OsString::from(r"\\?\");
        verbatim.push(text);
        wide(&verbatim)
    }

    pub fn is_hidden(_name: &str, meta: &fs::Metadata) -> bool {
        meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
    }

    struct CopyState<'a> {
        progress: &'a Progress,
        reported: u64,
    }

    /// The system's own copy, which keeps attributes, times and alternate streams.
    pub fn copy_file(from: &Path, to: &Path, progress: &Progress) -> io::Result<()> {
        unsafe extern "system" fn step(
            _total: i64,
            transferred: i64,
            _: i64,
            _: i64,
            _: u32,
            _: u32,
            _: HANDLE,
            _: HANDLE,
            data: *const c_void,
        ) -> u32 {
            // SAFETY: `data` is the `CopyState` below, which outlives the call and
            // is used by no one else meanwhile.
            let state = unsafe { &mut *data.cast_mut().cast::<CopyState>() };
            let now = transferred.max(0) as u64;
            state.progress.done.fetch_add(now.saturating_sub(state.reported), Ordering::Relaxed);
            state.reported = now;
            if state.progress.cancelled() { PROGRESS_CANCEL } else { PROGRESS_CONTINUE }
        }
        let (from, to) = (wide_path(from), wide_path(to));
        let mut state = CopyState { progress, reported: 0 };
        // SAFETY: both paths are NUL-terminated and live until the call returns.
        let ok = unsafe {
            CopyFileExW(
                from.as_ptr(),
                to.as_ptr(),
                Some(step),
                (&raw mut state).cast(),
                ptr::null_mut(),
                COPY_FILE_FAIL_IF_EXISTS,
            )
        };
        if ok != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn drives() -> Vec<Drive> {
        // SAFETY: takes no arguments.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8).filter(|i| mask & (1 << i) != 0).filter_map(|i| drive((b'A' + i) as char)).collect()
    }

    fn drive(letter: char) -> Option<Drive> {
        let root = format!("{letter}:\\");
        let root_w = wide(OsStr::new(&root));
        // SAFETY: `root_w` is NUL-terminated.
        let kind = match unsafe { GetDriveTypeW(root_w.as_ptr()) } {
            2 => DriveKind::Removable,
            3 | 6 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::Optical,
            _ => return None,
        };
        let (mut free, mut total) = (0, 0);
        let mut label = [0u16; 261];
        // SAFETY: the pointers are valid, and `label` has the length that's passed.
        unsafe {
            if GetDiskFreeSpaceExW(root_w.as_ptr(), &mut free, &mut total, ptr::null_mut()) == 0
                && matches!(kind, DriveKind::Optical | DriveKind::Removable)
            {
                // An empty card reader or DVD drive.
                return None;
            }
            GetVolumeInformationW(
                root_w.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
            );
        }
        let end = label.iter().position(|&c| c == 0).unwrap_or(0);
        Some(Drive { path: root.into(), label: String::from_utf16_lossy(&label[..end]), total, free, kind })
    }

    pub fn open(path: &Path) -> io::Result<()> {
        shell_verb(path, None)
    }

    pub fn show_properties(path: &Path) -> io::Result<()> {
        shell_verb(path, Some("properties"))
    }

    pub fn open_with(path: &Path) -> io::Result<()> {
        shell_verb(path, Some("openas"))
    }

    pub fn run_as_admin(path: &Path) -> io::Result<()> {
        shell_verb(path, Some("runas"))
    }

    fn shell_verb(path: &Path, verb: Option<&str>) -> io::Result<()> {
        let file = wide(path.as_os_str());
        let dir = wide(path.parent().unwrap_or(path).as_os_str());
        let verb = verb.map(|v| wide(OsStr::new(v)));
        // SAFETY: all zeros is a valid SHELLEXECUTEINFOW.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ref().map_or(ptr::null(), |v| v.as_ptr());
        info.lpFile = file.as_ptr();
        info.lpDirectory = dir.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        // SAFETY: the strings are NUL-terminated and live until the call returns.
        if unsafe { ShellExecuteExW(&mut info) } != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn open_terminal(dir: &Path) -> io::Result<()> {
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        process::Command::new("wt.exe").arg("-d").arg(dir).spawn().map(drop).or_else(|_| {
            process::Command::new("powershell.exe")
                .current_dir(dir)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn()
                .map(drop)
        })
    }

    /// Puts files on the clipboard the way File Explorer does.
    pub fn clipboard_set(paths: &[PathBuf], cut: bool) -> bool {
        use clipboard_win::{Clipboard, raw};
        let Ok(_clipboard) = Clipboard::new_attempts(10) else { return false };
        let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        if raw::empty().is_err() || raw::set_file_list(&paths).is_err() {
            return false;
        }
        let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
        raw::register_format(DROP_EFFECT)
            .is_some_and(|f| raw::set_without_clear(f.get(), &effect.to_le_bytes()).is_ok())
    }

    /// The files on the clipboard, and whether they were cut.
    pub fn clipboard_get() -> Option<(Vec<PathBuf>, bool)> {
        use clipboard_win::{Clipboard, raw};
        let _clipboard = Clipboard::new_attempts(10).ok()?;
        let mut paths = Vec::new();
        raw::get_file_list_path(&mut paths).ok()?;
        let mut effect = [0u8; 4];
        let cut = raw::register_format(DROP_EFFECT).is_some_and(|f| raw::get(f.get(), &mut effect).is_ok())
            && u32::from_le_bytes(effect) & DROPEFFECT_MOVE != 0;
        (!paths.is_empty()).then_some((paths, cut))
    }

    pub fn clipboard_clear() {
        if let Ok(_clipboard) = clipboard_win::Clipboard::new_attempts(10) {
            let _ = clipboard_win::raw::empty();
        }
    }

    pub fn locale() -> String {
        let mut name = [0u16; 85];
        // SAFETY: the buffer has the length that's passed.
        let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize])
    }

    /// Windows 11 rounds the corners of a window without a title bar only on request.
    pub fn round_corners(hwnd: isize) {
        let round = DWMWCP_ROUND;
        // SAFETY: the attribute is an i32. Windows 10 doesn't know it and returns an error.
        unsafe {
            DwmSetWindowAttribute(
                hwnd as _,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            );
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use crate::ops::{Progress, pump};
    use std::sync::Mutex;
    use std::{fs, io, process};

    static CLIPBOARD: Mutex<Option<(Vec<PathBuf>, bool)>> = Mutex::new(None);

    pub fn is_hidden(name: &str, _meta: &fs::Metadata) -> bool {
        name.starts_with('.')
    }

    pub fn copy_file(from: &Path, to: &Path, progress: &Progress) -> io::Result<()> {
        let mut source = fs::File::open(from)?;
        let mut target = fs::File::create_new(to)?;
        pump(&mut source, &mut target, progress)?;
        let meta = source.metadata()?;
        target.set_modified(meta.modified()?)?;
        target.set_permissions(meta.permissions())
    }

    pub fn drives() -> Vec<Drive> {
        let out = process::Command::new("df").args(["-B1", "--output=size,avail", "/"]).output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let mut numbers = text.split_whitespace().filter_map(|w| w.parse().ok());
        let (total, free) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        vec![Drive { path: "/".into(), label: "System".into(), total, free, kind: DriveKind::Fixed }]
    }

    pub fn open(path: &Path) -> io::Result<()> {
        open::that_detached(path)
    }

    pub fn show_properties(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn open_with(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn run_as_admin(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn open_terminal(dir: &Path) -> io::Result<()> {
        process::Command::new("x-terminal-emulator").current_dir(dir).spawn().map(drop)
    }

    pub fn clipboard_set(paths: &[PathBuf], cut: bool) -> bool {
        *CLIPBOARD.lock().unwrap() = Some((paths.to_vec(), cut));
        true
    }

    pub fn clipboard_get() -> Option<(Vec<PathBuf>, bool)> {
        CLIPBOARD.lock().unwrap().clone()
    }

    pub fn clipboard_clear() {
        *CLIPBOARD.lock().unwrap() = None;
    }

    pub fn locale() -> String {
        std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default()
    }

    pub fn round_corners(_: isize) {}

    pub fn thumbnail(_: &Path, _: u32, _: bool) -> Option<([usize; 2], Vec<u8>)> {
        None
    }

    pub fn native_menu(_: isize, _: Vec<PathBuf>, _: impl FnOnce() + Send + 'static) {}

    pub fn pointer_is_elsewhere(_: isize) -> bool {
        false
    }

    pub fn drag_out(_: isize, _: &[PathBuf]) -> bool {
        false
    }
}
