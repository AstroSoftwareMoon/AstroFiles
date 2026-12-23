//! What Windows does through COM: thumbnails of any kind of file, the complete
//! context menu, dragging files to other programs, and shortcuts.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP,
    ReleaseDC,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IDataObject, IPersistFile};
use windows::Win32::System::Ole::{
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, OleFlushClipboard, OleInitialize, OleUninitialize,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, BHID_SFUIObject, CMF_EXTENDEDVERBS, CMF_NORMAL, CMINVOKECOMMANDINFO, DefSubclassProc,
    IContextMenu, IContextMenu2, IContextMenu3, IShellItemArray, IShellItemImageFactory, IShellLinkW,
    SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName, SIIGBF_ICONONLY,
    SIIGBF_THUMBNAILONLY, SetWindowSubclass, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, DispatchMessageW, GA_ROOT, GetAncestor, GetCursorPos,
    GetForegroundWindow, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNORMAL, SetForegroundWindow, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage, WINDOW_EX_STYLE, WM_DRAWITEM, WM_INITMENUPOPUP,
    WM_MEASUREITEM, WM_MENUCHAR, WS_POPUP, WindowFromPoint,
};
use windows::core::{Interface, PCSTR, PCWSTR, Result, w};

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// COM for the current thread, for as long as this lives.
struct Ole(bool);

impl Ole {
    fn new() -> Ole {
        // SAFETY: balanced by `drop`, on the same thread since `Ole` isn't sent.
        Ole(unsafe { OleInitialize(None) }.is_ok())
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: see `new`.
            unsafe { OleUninitialize() }
        }
    }
}

/// Whether the pointer is over another program, even one that covers a part of
/// this window.
pub fn pointer_is_elsewhere(window: isize) -> bool {
    let mut at = POINT::default();
    // SAFETY: only reads. The window may be gone by the time, which gives null.
    unsafe { GetCursorPos(&mut at).is_ok() && GetAncestor(WindowFromPoint(at), GA_ROOT).0 as isize != window }
}

/// A picture of the file as Windows shows it, or the program's icon. The colors
/// are premultiplied RGBA.
pub fn thumbnail(path: &Path, size: u32, icon: bool) -> Option<([usize; 2], Vec<u8>)> {
    thread_local!(static OLE: Ole = Ole::new());
    OLE.with(|_| {});
    let name = wide(path);
    let side = size.min(1024) as i32;
    let flags = if icon { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY };
    // SAFETY: `name` is NUL-terminated, and the bitmap is freed exactly once.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, flags).ok()?;
        let pixels = read_bitmap(bitmap);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

/// # Safety
/// `bitmap` has to be a valid bitmap.
unsafe fn read_bitmap(bitmap: HBITMAP) -> Option<([usize; 2], Vec<u8>)> {
    let mut info = BITMAP::default();
    // SAFETY: the buffer is a BITMAP and its size is passed.
    let size = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast())) };
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    if size == 0 || !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: the top row first.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: the buffer has room for `height` rows of `width` 32-bit pixels.
    let rows = unsafe {
        let screen = GetDC(None);
        let rows =
            GetDIBits(screen, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        rows
    };
    if rows != height {
        return None;
    }
    to_premultiplied_rgba(&mut pixels);
    Some(([width as usize, height as usize], pixels))
}

/// Windows gives blue first. It has multiplied the colors of most pictures by
/// their opacity, but not those of some icons.
fn to_premultiplied_rgba(pixels: &mut [u8]) {
    let (pixels, _) = pixels.as_chunks_mut::<4>();
    // Pictures without transparency may leave that channel empty.
    let opaque = pixels.iter().all(|p| p[3] == 0);
    // A few steps too bright are only rounding.
    let straight = !opaque && pixels.iter().any(|p| p[..3].iter().any(|&c| c > p[3].saturating_add(3)));
    for p in pixels {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        }
        let alpha = p[3];
        for c in &mut p[..3] {
            *c = if straight { (u16::from(*c) * u16::from(alpha) / 255) as u8 } else { (*c).min(alpha) };
        }
    }
}

/// `paths` as one object of the shell.
fn item_array(paths: &[PathBuf]) -> Result<IShellItemArray> {
    let mut ids: Vec<*const ITEMIDLIST> = Vec::new();
    // SAFETY: every list comes from SHParseDisplayName and is freed once, after
    // the array made its own copy.
    unsafe {
        let mut failed = None;
        for path in paths {
            let mut id: *mut ITEMIDLIST = ptr::null_mut();
            match SHParseDisplayName(PCWSTR(wide(path).as_ptr()), None, &mut id, 0, None) {
                Ok(()) => ids.push(id),
                Err(e) => failed = Some(e),
            }
        }
        let array = match failed {
            Some(e) => Err(e),
            None => SHCreateShellItemArrayFromIDLists(&ids),
        };
        for id in ids {
            CoTaskMemFree(Some(id.cast()));
        }
        array
    }
}

/// Lets the person drop `paths` on any program. Returns when they did, or gave
/// up. Has to be called on the window's thread, with the mouse button down.
pub fn drag_out(window: isize, paths: &[PathBuf]) -> bool {
    let _ole = Ole::new();
    let run = || -> Result<()> {
        // SAFETY: the objects are alive during the call, and `window` is ours.
        unsafe {
            let data: IDataObject = item_array(paths)?.BindToHandler(None, &BHID_DataObject)?;
            let effects = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            SHDoDragDrop(Some(HWND(window as _)), &data, None, effects).map(drop)
        }
    };
    let trace = |what: &str| {
        use std::io::Write;
        let file =
            std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("astro-drag.log"));
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{at} {what}");
        }
    };
    trace("start");
    let result = run();
    trace(&format!("end {result:?}"));
    result.is_ok()
}

/// Shows the context menu of File Explorer for `paths` at the pointer, with
/// the entries that other programs add. Runs on its own thread, so that a slow
/// one can't freeze the window.
pub fn native_menu(window: isize, paths: Vec<PathBuf>, done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let _ole = Ole::new();
        let _ = show_menu(window, &paths);
        done();
    });
}

fn show_menu(window: isize, paths: &[PathBuf]) -> Result<()> {
    const FIRST: u32 = 1;
    const LAST: u32 = 0x7fff;
    // SAFETY: everything stays on this thread. The window outlives the menu,
    // and `handler` outlives the window that refers to it.
    unsafe {
        let menu: IContextMenu = item_array(paths)?.BindToHandler(None, &BHID_SFUIObject)?;
        // A menu needs a window of its own thread to receive its messages.
        let owner =
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
        let handler: Box<IContextMenu> = Box::new(menu.clone());
        let _ = SetWindowSubclass(owner, Some(menu_messages), 1, (&raw const *handler) as usize);
        let popup = CreatePopupMenu()?;
        menu.QueryContextMenu(popup, 0, FIRST, LAST, CMF_NORMAL | CMF_EXTENDEDVERBS).ok()?;
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this, a click elsewhere wouldn't close the menu.
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenuEx(popup, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, owner, None).0 as u32;
        if GetForegroundWindow() == owner {
            let _ = SetForegroundWindow(HWND(window as _));
        }
        if chosen >= FIRST {
            const CMIC_MASK_NOASYNC: u32 = 0x100;
            let folder = paths[0].parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let folder = std::ffi::CString::new(folder).unwrap_or_default();
            let info = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: CMIC_MASK_NOASYNC,
                hwnd: owner,
                // A number in place of a name: which entry it was.
                lpVerb: PCSTR((chosen - FIRST) as usize as *const u8),
                lpDirectory: PCSTR(folder.as_ptr().cast()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let _ = menu.InvokeCommand(&info);
            // Some entries go on working after they return, and need messages.
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            let mut message = MSG::default();
            while std::time::Instant::now() < until {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        let _ = DestroyMenu(popup);
        let _ = DestroyWindow(owner);
        drop(handler);
        // What was copied would otherwise go away with this thread.
        let _ = OleFlushClipboard();
    }
    Ok(())
}

/// Submenus such as "Send to" are filled in only when they open.
unsafe extern "system" fn menu_messages(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    menu: usize,
) -> LRESULT {
    if matches!(message, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        // SAFETY: `show_menu` passes a pointer to its `handler`, which outlives the window.
        unsafe {
            let menu = &*(menu as *const IContextMenu);
            if let Ok(menu) = menu.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                if menu.HandleMenuMsg2(message, wparam, lparam, Some(&mut result)).is_ok() {
                    return result;
                }
            } else if let Ok(menu) = menu.cast::<IContextMenu2>()
                && menu.HandleMenuMsg(message, wparam, lparam).is_ok()
            {
                return LRESULT(if message == WM_INITMENUPOPUP { 0 } else { 1 });
            }
        }
    }
    // SAFETY: passes on what it was given.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

/// Makes the shortcut `link` that starts `target`.
pub fn create_shortcut(link: &Path, target: &Path) -> Result<()> {
    let _ole = Ole::new();
    let (link, target_w) = (wide(link), wide(target));
    let dir = wide(target.parent().unwrap_or(target));
    // SAFETY: the strings are NUL-terminated and live until the calls return.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(PCWSTR(target_w.as_ptr()))?;
        shell.SetWorkingDirectory(PCWSTR(dir.as_ptr()))?;
        shell.SetIconLocation(PCWSTR(target_w.as_ptr()), 0)?;
        shell.cast::<IPersistFile>()?.Save(PCWSTR(link.as_ptr()), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_come_from_windows() {
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let (size, pixels) = thumbnail(&windows.join(r"System32\notepad.exe"), 96, true).expect("an icon");
        assert_eq!(pixels.len(), size[0] * size[1] * 4);
        assert!(size[0] >= 32 && size[0] <= 96, "{size:?}");
        assert!(pixels.chunks(4).any(|p| p[3] == 255), "all transparent");
        // Premultiplied colors can't be brighter than their opacity.
        assert!(pixels.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("wide.png");
        image::RgbImage::from_pixel(400, 200, image::Rgb([200, 30, 10])).save(&file).unwrap();
        let (size, pixels) = thumbnail(&file, 200, false).expect("a thumbnail");
        assert_eq!(size, [200, 100]);
        assert!(pixels[0] > 150 && pixels[1] < 80 && pixels[2] < 80, "{:?}", &pixels[..4]);

        let file = dir.path().join("plain.unknown");
        std::fs::write(&file, "x").unwrap();
        assert!(thumbnail(&file, 96, false).is_none());
        assert!(thumbnail(&dir.path().join("missing.exe"), 96, true).is_none());
    }

    #[test]
    fn opacity() {
        let convert = |mut pixels: Vec<u8>| {
            to_premultiplied_rgba(&mut pixels);
            pixels
        };
        assert_eq!(convert(vec![1, 2, 3, 0, 4, 5, 6, 0]), [3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(convert(vec![10, 20, 101, 100, 9, 8, 7, 255]), [100, 20, 10, 100, 7, 8, 9, 255]);
        assert_eq!(convert(vec![0, 100, 255, 51, 9, 8, 7, 255]), [51, 20, 0, 51, 7, 8, 9, 255]);
    }

    #[test]
    fn shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("ñ link.lnk");
        create_shortcut(&link, &std::env::current_exe().unwrap()).unwrap();
        assert!(link.metadata().unwrap().len() > 100);
    }
}
