//! Installs the program for the current user, and removes it again.
//!
//! The installer is the program itself: `AstroFiles-Setup.exe` has the same
//! content as `AstroFiles.exe`. Nothing needs administrator rights.

use std::io;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// A shortcut on the desktop. The one in the Start menu is always made.
    pub desktop: bool,
    /// "Open in AstroFiles" in the context menu of folders.
    pub menu: bool,
    /// The text of that entry.
    pub menu_text: &'static str,
}

/// Where the program is or would be installed.
pub fn folder() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("Programs").join("AstroFiles"))
}

pub fn program() -> Option<PathBuf> {
    Some(folder()?.join("AstroFiles.exe"))
}

/// Whether there is an installed copy, this one or another.
pub fn is_installed() -> bool {
    program().is_some_and(|p| p.is_file())
}

/// Whether this process should install, because of its name or its arguments.
pub fn wants_install(args: &[String]) -> bool {
    let name = std::env::current_exe().ok().and_then(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase()));
    args.iter().any(|a| a == "--install") || name.is_some_and(|n| n.contains("setup"))
}

pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::{fs, ptr};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW,
    };
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AstroFiles";
    const APP_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\AstroFiles.exe";
    const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    /// The context menu's entry, and what stands for the folder in its command.
    const MENUS: [(&str, &str); 3] = [
        (r"Software\Classes\Directory\shell\AstroFiles", "%1"),
        (r"Software\Classes\Directory\Background\shell\AstroFiles", "%V"),
        (r"Software\Classes\Drive\shell\AstroFiles", "%1"),
    ];

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    fn result(code: u32) -> io::Result<()> {
        if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code as i32)) }
    }

    fn set(key: &str, name: &str, value: &str) -> io::Result<()> {
        let (key, name, value) = (wide(key.as_ref()), wide(name.as_ref()), wide(value.as_ref()));
        // SAFETY: the strings are NUL-terminated, and the size is that of `value`.
        result(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        })
    }

    fn set_number(key: &str, name: &str, value: u32) -> io::Result<()> {
        let (key, name) = (wide(key.as_ref()), wide(name.as_ref()));
        // SAFETY: the strings are NUL-terminated, and a REG_DWORD has 4 bytes.
        result(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_DWORD,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            )
        })
    }

    /// Deletes a key of ours and all that's in it. That it's missing is fine.
    fn remove(key: &str) {
        debug_assert!(key.contains("AstroFiles"));
        let key = wide(key.as_ref());
        // SAFETY: the string is NUL-terminated.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    }

    fn start_menu_link() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join(r"Microsoft\Windows\Start Menu\Programs\AstroFiles.lnk"))
    }

    fn desktop_link() -> Option<PathBuf> {
        Some(dirs::desktop_dir()?.join("AstroFiles.lnk"))
    }

    fn refresh_shell() {
        // SAFETY: this event has no data.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, ptr::null(), ptr::null()) }
    }

    /// Installs this version, over another one if there is one. Returns the
    /// installed program.
    pub fn install(options: Options) -> io::Result<PathBuf> {
        let (Some(dir), Some(program)) = (folder(), program()) else {
            return Err(io::Error::other("no folder for programs"));
        };
        let this = std::env::current_exe()?;
        fs::create_dir_all(&dir)?;
        clean(&dir);
        if this != program {
            // Reading and writing leaves out the mark of a downloaded file,
            // about which Windows has asked already.
            let data = fs::read(&this)?;
            let new = dir.join(format!("AstroFiles.new-{}", std::process::id()));
            let written = fs::write(&new, &data).and_then(|()| {
                if program.exists() {
                    // A running program can't be overwritten, but it can be renamed.
                    fs::rename(&program, dir.join(format!("AstroFiles.old-{}", std::process::id())))?;
                }
                fs::rename(&new, &program)
            });
            if let Err(e) = written {
                let _ = fs::remove_file(&new);
                return Err(e);
            }
            clean(&dir);
        }
        let exe = program.display().to_string();
        let size = fs::metadata(&program)?.len();
        for (name, value) in [
            ("DisplayName", "AstroFiles"),
            ("DisplayVersion", env!("CARGO_PKG_VERSION")),
            ("Publisher", "AstroSoftwareMoon"),
            ("DisplayIcon", &exe),
            ("InstallLocation", &dir.display().to_string()),
            ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY")),
            ("UninstallString", &format!("\"{exe}\" --uninstall")),
            ("QuietUninstallString", &format!("\"{exe}\" --uninstall --silent")),
        ] {
            set(UNINSTALL, name, value)?;
        }
        set_number(UNINSTALL, "NoModify", 1)?;
        set_number(UNINSTALL, "NoRepair", 1)?;
        set_number(UNINSTALL, "EstimatedSize", (size / 1024) as u32)?;
        // So that Win+R finds `astrofiles`.
        set(APP_PATH, "", &exe)?;
        for (key, folder) in MENUS {
            if options.menu {
                set(key, "", options.menu_text)?;
                set(key, "Icon", &exe)?;
                set(&format!(r"{key}\command"), "", &format!("\"{exe}\" \"{folder}\""))?;
            } else {
                remove(key);
            }
        }
        let link = |link: Option<PathBuf>, wanted: bool| {
            let Some(link) = link else { return Ok(()) };
            if wanted {
                fs::create_dir_all(link.parent().unwrap_or(&link))?;
                crate::shell::create_shortcut(&link, &program).map_err(io::Error::other)
            } else {
                Ok(())
            }
        };
        link(start_menu_link(), true)?;
        link(desktop_link(), options.desktop)?;
        refresh_shell();
        Ok(program)
    }

    /// Deletes what other versions left while they were running.
    fn clean(dir: &Path) {
        for entry in fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("AstroFiles.old-") || name.starts_with("AstroFiles.new-") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Removes everything that `install` made, and the settings if asked to.
    pub fn uninstall(settings_too: bool) -> io::Result<()> {
        let (Some(dir), Some(program)) = (folder(), program()) else { return Ok(()) };
        // The current folder can't be deleted.
        let temp = std::env::temp_dir();
        let _ = std::env::set_current_dir(&temp);
        if program.exists() {
            // A running program can't delete itself. Moving it away can be done,
            // and Windows deletes it at the next sign-in.
            let away = temp.join(format!("AstroFiles-removed-{}.exe", std::process::id()));
            if fs::remove_file(&program).is_err() {
                let left = match fs::rename(&program, &away) {
                    Ok(()) => away,
                    // The temporary folder is on another drive.
                    Err(_) => {
                        let aside = dir.join(format!("AstroFiles.old-{}", std::process::id()));
                        fs::rename(&program, &aside)?;
                        aside
                    }
                };
                let command = format!("cmd.exe /d /c del /f /q \"{}\"", left.display());
                let _ = set(RUN_ONCE, "AstroFiles cleanup", &command);
            }
        }
        clean(&dir);
        // Only if it's empty: anything else in there isn't ours.
        let _ = fs::remove_dir(&dir);
        for link in [start_menu_link(), desktop_link()].into_iter().flatten() {
            let _ = fs::remove_file(link);
        }
        for (key, _) in MENUS {
            remove(key);
        }
        remove(APP_PATH);
        remove(UNINSTALL);
        if settings_too {
            crate::settings::Settings::delete();
        }
        refresh_shell();
        Ok(())
    }

    /// Whether the entry in the context menu of folders is there.
    pub fn has_menu() -> bool {
        use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
        let key = wide(MENUS[0].0.as_ref());
        // SAFETY: the string is NUL-terminated. No data is asked for.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                ptr::null(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            ) == 0
        }
    }

    pub fn has_desktop_link() -> bool {
        desktop_link().is_some_and(|l| l.exists())
    }

    /// Forgets the pending deletion once it's done.
    pub fn after_start() {
        let (key, name) = (wide(RUN_ONCE.as_ref()), wide(OsStr::new("AstroFiles cleanup")));
        let left = std::env::temp_dir();
        let mut any = false;
        for entry in fs::read_dir(left).into_iter().flatten().filter_map(Result::ok) {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.starts_with("AstroFiles-removed-") && file.ends_with(".exe") {
                any |= fs::remove_file(entry.path()).is_err();
            }
        }
        if !any {
            // SAFETY: the strings are NUL-terminated.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        }
        if let Some(dir) = folder() {
            clean(&dir);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn install(_: Options) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn uninstall(_: bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn has_menu() -> bool {
        false
    }

    pub fn has_desktop_link() -> bool {
        false
    }

    pub fn after_start() {}
}
