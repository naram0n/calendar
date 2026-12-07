//! Win32 backend: one window, one software framebuffer, one tray icon.
//!
//! Raw FFI to user32, gdi32, kernel32 and shell32 (no crates). The window procedure
//! turns messages into [`Input`] events, the [`App`] updates its state, and
//! `WM_PAINT` copies the app's pixel buffer to the window with
//! `StretchDIBits` (1:1, top-down 32-bit DIB). Win32 calls that can send messages back to the
//! window (capture, resize) run only after the app state is released, so
//! the window procedure never re-enters a borrowed state.

#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use crate::app::App;
use crate::date::Date;
use crate::input::{self, Button, Cursor, Input, Key, Mods, Response, Utf16Decoder};
use crate::store::{self, Store};

type HANDLE = *mut c_void;
type HWND = HANDLE;
type HINSTANCE = HANDLE;
type HMODULE = HANDLE;
type HICON = HANDLE;
type HCURSOR = HANDLE;
type HBRUSH = HANDLE;
type HDC = HANDLE;
type HMENU = HANDLE;
type HGLOBAL = HANDLE;
type BOOL = i32;
type UINT = u32;
type DWORD = u32;
type WORD = u16;
type LONG = i32;
type ATOM = u16;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;
type TIMERPROC = Option<unsafe extern "system" fn(HWND, UINT, usize, DWORD)>;

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: UINT,
    style: UINT,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: LONG,
    y: LONG,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: LONG,
    top: LONG,
    right: LONG,
    bottom: LONG,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
    lPrivate: DWORD,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: BOOL,
    rcPaint: RECT,
    fRestore: BOOL,
    fIncUpdate: BOOL,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: DWORD,
    biWidth: LONG,
    biHeight: LONG,
    biPlanes: WORD,
    biBitCount: WORD,
    biCompression: DWORD,
    biSizeImage: DWORD,
    biXPelsPerMeter: LONG,
    biYPelsPerMeter: LONG,
    biClrUsed: DWORD,
    biClrImportant: DWORD,
}

#[repr(C)]
struct RGBQUAD {
    rgbBlue: u8,
    rgbGreen: u8,
    rgbRed: u8,
    rgbReserved: u8,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [RGBQUAD; 1],
}

#[repr(C)]
struct SYSTEMTIME {
    wYear: WORD,
    wMonth: WORD,
    wDayOfWeek: WORD,
    wDay: WORD,
    wHour: WORD,
    wMinute: WORD,
    wSecond: WORD,
    wMilliseconds: WORD,
}

#[repr(C)]
struct MINMAXINFO {
    ptReserved: POINT,
    ptMaxSize: POINT,
    ptMaxPosition: POINT,
    ptMinTrackSize: POINT,
    ptMaxTrackSize: POINT,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: DWORD,
    dwFlags: DWORD,
    hwndTrack: HWND,
    dwHoverTime: DWORD,
}

/// Tray icon data (Windows Vista and later layout).
#[repr(C)]
struct NOTIFYICONDATAW {
    cbSize: DWORD,
    hWnd: HWND,
    uID: UINT,
    uFlags: UINT,
    uCallbackMessage: UINT,
    hIcon: HICON,
    szTip: [u16; 128],
    dwState: DWORD,
    dwStateMask: DWORD,
    szInfo: [u16; 256],
    uTimeout: UINT,
    szInfoTitle: [u16; 64],
    dwInfoFlags: DWORD,
    guidItem: [u32; 4],
    hBalloonIcon: HICON,
}

// Struct sizes must match the Windows SDK (x64 values).
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<WNDCLASSEXW>() == 80);
    assert!(size_of::<MSG>() == 48);
    assert!(size_of::<PAINTSTRUCT>() == 72);
    assert!(size_of::<BITMAPINFOHEADER>() == 40);
    assert!(size_of::<BITMAPINFO>() == 44);
    assert!(size_of::<SYSTEMTIME>() == 16);
    assert!(size_of::<MINMAXINFO>() == 40);
    assert!(size_of::<TRACKMOUSEEVENT>() == 24);
    assert!(size_of::<RECT>() == 16);
    assert!(size_of::<NOTIFYICONDATAW>() == 976);
};

// The same structs on 32-bit Windows.
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<WNDCLASSEXW>() == 48);
    // The SDK's MSG is 28 bytes here; ours keeps `lPrivate`, so it is larger (safe).
    assert!(size_of::<MSG>() >= 28);
    assert!(size_of::<PAINTSTRUCT>() == 64);
    assert!(size_of::<TRACKMOUSEEVENT>() == 16);
    assert!(size_of::<NOTIFYICONDATAW>() == 956);
};

// On non-Windows hosts the symbols come from the test doubles below.
#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn RegisterClassExW(wc: *const WNDCLASSEXW) -> ATOM;
    fn CreateWindowExW(
        ex_style: DWORD,
        class_name: *const u16,
        window_name: *const u16,
        style: DWORD,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn UpdateWindow(hwnd: HWND) -> BOOL;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT) -> BOOL;
    fn TranslateMessage(msg: *const MSG) -> BOOL;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> BOOL;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> HCURSOR;
    fn LoadIconW(instance: HINSTANCE, name: *const u16) -> HICON;
    fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn GetCapture() -> HWND;
    fn ReleaseCapture() -> BOOL;
    fn GetKeyState(vk: i32) -> i16;
    fn SetTimer(hwnd: HWND, id: usize, elapse_ms: UINT, func: TIMERPROC) -> usize;
    fn ScreenToClient(hwnd: HWND, pt: *mut POINT) -> BOOL;
    fn TrackMouseEvent(tme: *mut TRACKMOUSEEVENT) -> BOOL;
    fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: UINT)
        -> BOOL;
    fn SystemParametersInfoW(action: UINT, param: UINT, pv: *mut c_void, win_ini: UINT) -> BOOL;
    fn SetProcessDPIAware() -> BOOL;
    fn IsClipboardFormatAvailable(format: UINT) -> BOOL;
    fn OpenClipboard(hwnd: HWND) -> BOOL;
    fn GetClipboardData(format: UINT) -> HANDLE;
    fn CloseClipboard() -> BOOL;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, kind: UINT) -> i32;
    fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    fn GetCursorPos(pt: *mut POINT) -> BOOL;
    fn PostMessageW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> BOOL;
    fn RegisterWindowMessageW(name: *const u16) -> UINT;
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(menu: HMENU, flags: UINT, id: usize, text: *const u16) -> BOOL;
    fn TrackPopupMenu(
        menu: HMENU,
        flags: UINT,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rect: *const RECT,
    ) -> BOOL;
    fn DestroyMenu(menu: HMENU) -> BOOL;
}

// On non-Windows hosts the symbols come from the test doubles below.
#[cfg_attr(windows, link(name = "gdi32"))]
extern "system" {
    fn StretchDIBits(
        hdc: HDC,
        x_dest: i32,
        y_dest: i32,
        dest_w: i32,
        dest_h: i32,
        x_src: i32,
        y_src: i32,
        src_w: i32,
        src_h: i32,
        bits: *const c_void,
        bmi: *const BITMAPINFO,
        usage: UINT,
        rop: DWORD,
    ) -> i32;
}

// On non-Windows hosts the symbols come from the test doubles below.
#[cfg_attr(windows, link(name = "shell32"))]
extern "system" {
    fn Shell_NotifyIconW(message: DWORD, data: *mut NOTIFYICONDATAW) -> BOOL;
}

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HMODULE;
    fn GetProcAddress(module: HMODULE, name: *const c_char) -> *mut c_void;
    fn GetLocalTime(st: *mut SYSTEMTIME);
    fn GetTickCount64() -> u64;
    fn GlobalLock(mem: HGLOBAL) -> *mut c_void;
    fn GlobalUnlock(mem: HGLOBAL) -> BOOL;
    fn GlobalSize(mem: HGLOBAL) -> usize;
}

const CS_VREDRAW: UINT = 0x0001;
const CS_HREDRAW: UINT = 0x0002;
const CS_DBLCLKS: UINT = 0x0008;
const WS_OVERLAPPEDWINDOW: DWORD = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const SW_SHOWDEFAULT: i32 = 10;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;

const WM_NULL: UINT = 0x0000;
const WM_DESTROY: UINT = 0x0002;
const WM_CLOSE: UINT = 0x0010;
const WM_CONTEXTMENU: UINT = 0x007B;
const WM_RBUTTONUP: UINT = 0x0205;
const WM_APP: UINT = 0x8000;
/// Mouse messages from the tray icon.
const WM_TRAY: UINT = WM_APP + 1;
const NIN_BALLOONUSERCLICK: UINT = 0x0400 + 5;
const WM_SIZE: UINT = 0x0005;
const WM_PAINT: UINT = 0x000F;
const WM_ERASEBKGND: UINT = 0x0014;
const WM_SETCURSOR: UINT = 0x0020;
const WM_GETMINMAXINFO: UINT = 0x0024;
const WM_KEYDOWN: UINT = 0x0100;
const WM_CHAR: UINT = 0x0102;
const WM_TIMER: UINT = 0x0113;
const WM_MOUSEMOVE: UINT = 0x0200;
const WM_LBUTTONDOWN: UINT = 0x0201;
const WM_LBUTTONUP: UINT = 0x0202;
const WM_LBUTTONDBLCLK: UINT = 0x0203;
const WM_RBUTTONDOWN: UINT = 0x0204;
const WM_MOUSEWHEEL: UINT = 0x020A;
const WM_CAPTURECHANGED: UINT = 0x0215;
const WM_MOUSELEAVE: UINT = 0x02A3;
const WM_DPICHANGED: UINT = 0x02E0;

const HTCLIENT: u16 = 1;
const TME_LEAVE: DWORD = 0x0002;
const SPI_GETWORKAREA: UINT = 0x0030;
const SWP_NOZORDER: UINT = 0x0004;
const SWP_NOACTIVATE: UINT = 0x0010;
const BI_RGB: DWORD = 0;
const DIB_RGB_COLORS: UINT = 0;
const SRCCOPY: DWORD = 0x00CC_0020;
const CF_UNICODETEXT: UINT = 13;
const MB_ICONERROR: UINT = 0x0010;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const TIMER_ID: usize = 1;
/// Animation frames (about 60 per second, only while an animation runs).
const FRAME_TIMER: usize = 2;
const FRAME_MS: UINT = 15;
const NIM_ADD: DWORD = 0;
const NIM_MODIFY: DWORD = 1;
const NIM_DELETE: DWORD = 2;
const NIF_MESSAGE: UINT = 0x01;
const NIF_ICON: UINT = 0x02;
const NIF_TIP: UINT = 0x04;
const NIF_INFO: UINT = 0x10;
const NIIF_INFO: DWORD = 0x01;
const MF_STRING: UINT = 0x0000;
const MF_SEPARATOR: UINT = 0x0800;
const TPM_RIGHTBUTTON: UINT = 0x0002;
const TPM_NONOTIFY: UINT = 0x0080;
const TPM_RETURNCMD: UINT = 0x0100;
const CMD_OPEN: usize = 1;
const CMD_EXIT: usize = 2;

const IDC_ARROW: usize = 32512;
const IDC_IBEAM: usize = 32513;
const IDC_SIZENS: usize = 32645;
const IDC_SIZEALL: usize = 32646;
const IDC_HAND: usize = 32649;
const IDI_APPLICATION: usize = 32512;

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`
const DPI_PER_MONITOR_V2: isize = -4;

struct Win {
    app: App,
    /// Arrow, Hand, IBeam, SizeNS, Move.
    cursors: [HCURSOR; 5],
    tracking_leave: bool,
    utf16: Utf16Decoder,
    icon: HICON,
    /// The tray icon is shown.
    tray: bool,
    /// The window is hidden in the tray.
    hidden: bool,
    frame_timer: bool,
    /// "TaskbarCreated": Explorer restarted, so the tray icon must be added again.
    taskbar_msg: UINT,
}

thread_local! {
    static STATE: RefCell<Option<Win>> = const { RefCell::new(None) };
}

/// Runs `f` on the window state. Returns `None` if the state is missing or
/// already borrowed (a nested message), so it never panics.
fn with_win<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    STATE.with(|s| {
        let mut guard = s.try_borrow_mut().ok()?;
        let win = guard.as_mut()?;
        Some(f(win))
    })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn cursor_index(c: Cursor) -> usize {
    match c {
        Cursor::Arrow => 0,
        Cursor::Hand => 1,
        Cursor::IBeam => 2,
        Cursor::SizeNS => 3,
        Cursor::Move => 4,
    }
}

/// Local date, minutes after midnight, and a monotonic millisecond count.
fn now() -> (Date, u16, u64) {
    // SAFETY: SYSTEMTIME is plain data; GetLocalTime fills it.
    let st = unsafe {
        let mut st: SYSTEMTIME = zeroed();
        GetLocalTime(&mut st);
        st
    };
    let date = Date::new(st.wYear as i32, st.wMonth as u8, st.wDay as u8)
        .unwrap_or_else(|| Date::from_days(0));
    let minute = (st.wHour.min(23) * 60 + st.wMinute.min(59)) as u16;
    // SAFETY: no arguments.
    let ms = unsafe { GetTickCount64() };
    (date, minute, ms)
}

fn tick() -> Input {
    let (today, minute, ms) = now();
    Input::Tick { today, minute, ms }
}

unsafe fn enable_dpi_awareness() {
    let user32 = wide("user32.dll");
    let module = GetModuleHandleW(user32.as_ptr());
    if !module.is_null() {
        let f = GetProcAddress(module, c"SetProcessDpiAwarenessContext".as_ptr());
        if !f.is_null() {
            // SAFETY: the export has this signature on Windows 10 1703+.
            let set: unsafe extern "system" fn(HANDLE) -> BOOL = std::mem::transmute(f);
            if set(DPI_PER_MONITOR_V2 as HANDLE) != 0 {
                return;
            }
        }
    }
    SetProcessDPIAware();
}

/// A 16:9 window at 85% of the work area, centered.
unsafe fn initial_rect() -> (i32, i32, i32, i32) {
    let mut wa = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut c_void, 0);
    let aw = wa.right - wa.left;
    let ah = wa.bottom - wa.top;
    if ok == 0 || aw < 200 || ah < 200 {
        return (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT);
    }
    let mut w = aw * 85 / 100;
    let mut h = w * 9 / 16;
    if h > ah * 90 / 100 {
        h = ah * 90 / 100;
        w = h * 16 / 9;
    }
    (wa.left + (aw - w) / 2, wa.top + (ah - h) / 2, w, h)
}

unsafe fn clipboard_text(hwnd: HWND) -> Option<String> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 || OpenClipboard(hwnd) == 0 {
        return None;
    }
    let mut out = None;
    let h = GetClipboardData(CF_UNICODETEXT);
    if !h.is_null() {
        let p = GlobalLock(h) as *const u16;
        if !p.is_null() {
            let units = (GlobalSize(h) / 2).min(1 << 20);
            // SAFETY: the locked block holds `GlobalSize` bytes.
            let slice = std::slice::from_raw_parts(p, units);
            out = Some(input::utf16_until_nul(slice));
            GlobalUnlock(h);
        }
    }
    CloseClipboard();
    out
}

fn fatal(text: &str) {
    let t = wide(text);
    let c = wide("Year View");
    // SAFETY: valid NUL-terminated strings.
    unsafe {
        MessageBoxW(null_mut(), t.as_ptr(), c.as_ptr(), MB_ICONERROR);
    }
}

/// Sends an input to the app, then does what the response asks.
unsafe fn dispatch(hwnd: HWND, input: Input, mouse: bool) {
    let ms = GetTickCount64();
    let Some((resp, cursor)) = with_win(|w| {
        w.app.set_now_ms(ms);
        let r = w.app.handle(input);
        (r, w.cursors[cursor_index(w.app.cursor())])
    }) else {
        return;
    };
    apply(hwnd, resp);
    if mouse && !cursor.is_null() {
        SetCursor(cursor);
    }
    sync_frames(hwnd);
    sync_tray(hwnd);
}

/// Starts the frame timer while an animation runs, and stops it after.
unsafe fn sync_frames(hwnd: HWND) {
    let Some((want, running)) = with_win(|w| (w.app.wants_frames(), w.frame_timer)) else {
        return;
    };
    if want && !running {
        let ok = SetTimer(hwnd, FRAME_TIMER, FRAME_MS, None) != 0;
        with_win(|w| w.frame_timer = ok);
    } else if !want && running {
        KillTimer(hwnd, FRAME_TIMER);
        with_win(|w| w.frame_timer = false);
    }
}

/// Copies `s` into a fixed UTF-16 buffer, cut to fit, NUL-terminated.
fn copy_wide(dst: &mut [u16], s: &str) {
    let Some(max) = dst.len().checked_sub(1) else {
        return;
    };
    let mut n = 0;
    for u in s.encode_utf16() {
        if n == max {
            break;
        }
        dst[n] = u;
        n += 1;
    }
    // Do not end on half of a surrogate pair.
    if n > 0 && (0xD800..0xDC00).contains(&dst[n - 1]) {
        n -= 1;
    }
    dst[n] = 0;
}

unsafe fn tray_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as DWORD;
    d.hWnd = hwnd;
    d.uID = 1;
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = icon;
    copy_wide(&mut d.szTip, "Year View");
    d
}

/// Adds or removes the tray icon to match the settings, and shows due
/// notifications as tray balloons.
unsafe fn sync_tray(hwnd: HWND) {
    let Some((wanted, shown, hidden, icon, notes)) = with_win(|w| {
        (
            w.app.tray_wanted(),
            w.tray,
            w.hidden,
            w.icon,
            w.app.take_notifications(),
        )
    }) else {
        return;
    };
    let mut tray = shown;
    if wanted && !shown {
        let mut d = tray_data(hwnd, icon);
        tray = Shell_NotifyIconW(NIM_ADD, &mut d) != 0;
    } else if !wanted && shown {
        let mut d = tray_data(hwnd, icon);
        Shell_NotifyIconW(NIM_DELETE, &mut d);
        tray = false;
    }
    with_win(|w| w.tray = tray);
    if !tray && hidden {
        // Without a tray icon a hidden window could not come back.
        show_window(hwnd);
    }
    if tray {
        for (title, body) in notes {
            let mut d = tray_data(hwnd, icon);
            d.uFlags = NIF_INFO;
            d.dwInfoFlags = NIIF_INFO;
            d.uTimeout = 10_000;
            copy_wide(&mut d.szInfoTitle, &title);
            copy_wide(&mut d.szInfo, &body);
            Shell_NotifyIconW(NIM_MODIFY, &mut d);
        }
    }
}

unsafe fn show_window(hwnd: HWND) {
    ShowWindow(
        hwnd,
        if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        },
    );
    SetForegroundWindow(hwnd);
    with_win(|w| w.hidden = false);
}

unsafe fn tray_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let (open, exit) = (wide("Open"), wide("Exit"));
    AppendMenuW(menu, MF_STRING, CMD_OPEN, open.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, CMD_EXIT, exit.as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    // Without this the menu does not close when the user clicks elsewhere.
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match cmd as usize {
        CMD_OPEN => show_window(hwnd),
        CMD_EXIT => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe fn apply(hwnd: HWND, r: Response) {
    if r.repaint {
        InvalidateRect(hwnd, null(), 0);
    } else if let Some((left, top, right, bottom)) = r.repaint_rect {
        let rc = RECT {
            left,
            top,
            right,
            bottom,
        };
        InvalidateRect(hwnd, &rc, 0);
    }
    match r.capture {
        Some(true) => {
            SetCapture(hwnd);
        }
        Some(false) if GetCapture() == hwnd => {
            ReleaseCapture();
        }
        _ => {}
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    if !hdc.is_null() {
        with_win(|w| {
            let (px, width, height) = w.app.frame();
            if width == 0 || height == 0 || px.len() < width * height {
                return;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as DWORD,
                    biWidth: width as LONG,
                    biHeight: -(height as LONG),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD {
                    rgbBlue: 0,
                    rgbGreen: 0,
                    rgbRed: 0,
                    rgbReserved: 0,
                }],
            };
            // SAFETY: `px` holds width * height 32-bit pixels, top-down.
            // A 1:1 StretchDIBits is a plain copy.
            StretchDIBits(
                hdc,
                0,
                0,
                width as i32,
                height as i32,
                0,
                0,
                width as i32,
                height as i32,
                px.as_ptr() as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        });
    }
    EndPaint(hwnd, &ps);
}

fn mouse_xy(lparam: LPARAM) -> (f32, f32) {
    let (x, y) = input::lparam_point(lparam);
    (x as f32, y as f32)
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg >= 0xC000 && with_win(|w| w.taskbar_msg) == Some(msg) {
        // Explorer restarted: add the tray icon again.
        with_win(|w| w.tray = false);
        sync_tray(hwnd);
        return 0;
    }
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let (w, h) = input::lparam_size(lparam);
            dispatch(hwnd, Input::Resize { w, h }, false);
            0
        }
        WM_MOUSEMOVE => {
            if with_win(|w| !w.tracking_leave) == Some(true) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as DWORD,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme) != 0 {
                    with_win(|w| w.tracking_leave = true);
                }
            }
            let (x, y) = mouse_xy(lparam);
            dispatch(hwnd, Input::MouseMove { x, y }, true);
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = mouse_xy(lparam);
            let double = msg == WM_LBUTTONDBLCLK;
            dispatch(
                hwnd,
                Input::MouseDown {
                    x,
                    y,
                    button: Button::Left,
                    double,
                },
                true,
            );
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = mouse_xy(lparam);
            dispatch(
                hwnd,
                Input::MouseUp {
                    x,
                    y,
                    button: Button::Left,
                },
                true,
            );
            0
        }
        WM_RBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam);
            dispatch(
                hwnd,
                Input::MouseDown {
                    x,
                    y,
                    button: Button::Right,
                    double: false,
                },
                true,
            );
            0
        }
        WM_MOUSEWHEEL => {
            // Wheel positions are in screen coordinates.
            let (sx, sy) = input::lparam_point(lparam);
            let mut pt = POINT { x: sx, y: sy };
            ScreenToClient(hwnd, &mut pt);
            let notches = input::wheel_notches(wparam);
            dispatch(
                hwnd,
                Input::Wheel {
                    x: pt.x as f32,
                    y: pt.y as f32,
                    notches,
                },
                true,
            );
            0
        }
        WM_MOUSELEAVE => {
            with_win(|w| w.tracking_leave = false);
            dispatch(hwnd, Input::MouseLeave, false);
            0
        }
        WM_CAPTURECHANGED => {
            dispatch(hwnd, Input::CaptureLost, false);
            0
        }
        WM_KEYDOWN => {
            if let Some(key) = input::vk_to_key(wparam) {
                // AltGr reports Ctrl + Alt: it types characters, so it is not a Ctrl shortcut.
                let alt = GetKeyState(VK_MENU) < 0;
                let mods = Mods {
                    ctrl: GetKeyState(VK_CONTROL) < 0 && !alt,
                    shift: GetKeyState(VK_SHIFT) < 0,
                };
                if mods.ctrl && key == Key::Char('V') {
                    if with_win(|w| w.app.is_editing()) == Some(true) {
                        if let Some(text) = clipboard_text(hwnd) {
                            dispatch(hwnd, Input::Paste(text), false);
                        }
                    }
                } else {
                    dispatch(hwnd, Input::Key { key, mods }, false);
                }
            }
            0
        }
        WM_CHAR => {
            let c = with_win(|w| w.utf16.push(wparam as u16)).flatten();
            if let Some(c) = c {
                if !c.is_control() {
                    dispatch(hwnd, Input::Char(c), false);
                }
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ID {
                dispatch(hwnd, tick(), false);
            } else if wparam == FRAME_TIMER {
                dispatch(
                    hwnd,
                    Input::Frame {
                        ms: GetTickCount64(),
                    },
                    false,
                );
            }
            0
        }
        WM_TRAY => {
            match (lparam & 0xFFFF) as UINT {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_BALLOONUSERCLICK => show_window(hwnd),
                WM_RBUTTONUP | WM_CONTEXTMENU => tray_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            let to_tray = with_win(|w| w.app.close_to_tray() && w.tray).unwrap_or(false);
            if to_tray {
                // End any drag, then hide in the tray.
                dispatch(hwnd, Input::CaptureLost, false);
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                ShowWindow(hwnd, SW_HIDE);
                with_win(|w| w.hidden = true);
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u16 == HTCLIENT {
                if let Some(c) = with_win(|w| w.cursors[cursor_index(w.app.cursor())]) {
                    if !c.is_null() {
                        SetCursor(c);
                        return 1;
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            let mmi = lparam as *mut MINMAXINFO;
            if !mmi.is_null() {
                (*mmi).ptMinTrackSize = POINT { x: 960, y: 560 };
            }
            0
        }
        WM_DPICHANGED => {
            let r = lparam as *const RECT;
            if !r.is_null() {
                let r = *r;
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            0
        }
        WM_DESTROY => {
            if let Some((true, icon)) =
                with_win(|w| (std::mem::replace(&mut w.tray, false), w.icon))
            {
                let mut d = tray_data(hwnd, icon);
                Shell_NotifyIconW(NIM_DELETE, &mut d);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Opens the window and runs the message loop. Returns the exit code.
pub fn run() -> i32 {
    // SAFETY: all calls below are plain Win32 calls with valid arguments;
    // pointers passed in live for the duration of each call.
    unsafe {
        enable_dpi_awareness();
        let instance = GetModuleHandleW(null());

        let (today, minute, ms) = now();
        let (store, warning) = match store::default_path() {
            Some(path) => match Store::open(path) {
                Ok(s) => (s, None),
                Err(e) => (
                    Store::in_memory(),
                    Some(format!(
                        "Could not read the data file ({e}). Changes will not be saved."
                    )),
                ),
            },
            None => (
                Store::in_memory(),
                Some("No APPDATA folder. Changes will not be saved.".to_string()),
            ),
        };
        let mut app = App::new(store, today, minute, 0, 0);
        app.handle(Input::Tick { today, minute, ms });
        if let Some(w) = warning {
            app.show_toast(w);
        }

        let cursors = [IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZENS, IDC_SIZEALL]
            .map(|id| LoadCursorW(null_mut(), id as *const u16));
        let icon = LoadIconW(null_mut(), IDI_APPLICATION as *const u16);
        let taskbar = wide("TaskbarCreated");
        let taskbar_msg = RegisterWindowMessageW(taskbar.as_ptr());
        STATE.with(|s| {
            *s.borrow_mut() = Some(Win {
                app,
                cursors,
                tracking_leave: false,
                utf16: Utf16Decoder::default(),
                icon,
                tray: false,
                hidden: false,
                frame_timer: false,
                taskbar_msg,
            });
        });

        let class = wide("YearViewWindow");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as UINT,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon,
            hCursor: cursors[0],
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        if RegisterClassExW(&wc) == 0 {
            fatal("Could not register the window class.");
            return 1;
        }

        let (x, y, w, h) = initial_rect();
        let title = wide("Year View");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            fatal("Could not create the window.");
            return 1;
        }
        ShowWindow(hwnd, SW_SHOWDEFAULT);
        UpdateWindow(hwnd);
        SetTimer(hwnd, TIMER_ID, 1000, None);
        sync_tray(hwnd);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STATE.with(|s| s.borrow_mut().take());
        msg.wParam as i32
    }
}

/// End-to-end tests of the window procedure on non-Windows hosts.
///
/// Test doubles stand in for the Win32 exports (same names, same ABI). They
/// copy the Win32 behaviour that matters here: `CreateWindowExW`,
/// `UpdateWindow`, `ReleaseCapture`, `SetCapture` and `SetWindowPos` send
/// messages back into the window procedure synchronously, exactly as Windows
/// does, so re-entrancy is exercised.
#[cfg(all(test, not(windows)))]
#[allow(clippy::missing_safety_doc)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    type Lazy = Box<dyn Fn(&App) -> (UINT, WPARAM, LPARAM)>;

    enum Item {
        Msg(UINT, WPARAM, LPARAM),
        Lazy(Lazy),
    }

    #[derive(Default)]
    struct Mock {
        wndproc: WNDPROC,
        hwnd: usize,
        queue: VecDeque<Item>,
        capture: usize,
        ctrl_down: bool,
        quit: Option<i32>,
        ticks: u64,
        blits: Vec<(u32, u32, i32)>,
        invalidations: usize,
        set_captures: usize,
        capture_changed_sent: usize,
        cursors_set: usize,
        message_boxes: usize,
        clip: Vec<u16>,
        client: (i32, i32),
        shows: Vec<i32>,
        tray_adds: usize,
        tray_deletes: usize,
        balloons: Vec<(String, String)>,
        menu_cmd: usize,
        timers_set: Vec<usize>,
        timers_killed: Vec<usize>,
        posted: usize,
    }

    thread_local! {
        static MOCK: RefCell<Mock> = RefCell::new(Mock::default());
    }

    fn m<R>(f: impl FnOnce(&mut Mock) -> R) -> R {
        MOCK.with(|c| f(&mut c.borrow_mut()))
    }

    /// Sends a message synchronously (the mock borrow is released first).
    fn send(msg: UINT, w: WPARAM, l: LPARAM) -> LRESULT {
        let (proc_, hwnd) = m(|s| (s.wndproc, s.hwnd));
        let p = proc_.expect("window class registered");
        unsafe { p(hwnd as HWND, msg, w, l) }
    }

    fn lp(x: i32, y: i32) -> LPARAM {
        (((y as u16) as u32) << 16 | (x as u16) as u32) as i32 as isize
    }

    const WINDOW_ORIGIN: (i32, i32) = (100, 50);

    #[no_mangle]
    unsafe extern "system" fn RegisterClassExW(wc: *const WNDCLASSEXW) -> ATOM {
        assert_eq!((*wc).cbSize as usize, size_of::<WNDCLASSEXW>());
        assert!((*wc).style & CS_DBLCLKS != 0, "double clicks enabled");
        m(|s| s.wndproc = (*wc).lpfnWndProc);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn CreateWindowExW(
        _ex: DWORD,
        _class: *const u16,
        _name: *const u16,
        _style: DWORD,
        _x: i32,
        _y: i32,
        w: i32,
        h: i32,
        _parent: HWND,
        _menu: HMENU,
        _inst: HINSTANCE,
        _param: *mut c_void,
    ) -> HWND {
        m(|s| s.hwnd = 0x1000);
        let mut mmi: MINMAXINFO = zeroed();
        send(WM_GETMINMAXINFO, 0, &mut mmi as *mut MINMAXINFO as LPARAM);
        assert_eq!(mmi.ptMinTrackSize.x, 960);
        let (cw, ch) = (w - 16, h - 39);
        m(|s| s.client = (cw, ch));
        send(WM_SIZE, 0, lp(cw, ch));
        0x1000 as HWND
    }
    #[no_mangle]
    unsafe extern "system" fn ShowWindow(_h: HWND, cmd: i32) -> BOOL {
        m(|s| s.shows.push(cmd));
        1
    }
    #[no_mangle]
    unsafe extern "system" fn UpdateWindow(_h: HWND) -> BOOL {
        send(WM_PAINT, 0, 0);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn GetMessageW(msg: *mut MSG, _h: HWND, _a: UINT, _b: UINT) -> BOOL {
        if let Some(code) = m(|s| s.quit) {
            (*msg).wParam = code as WPARAM;
            return 0;
        }
        let item = m(|s| s.queue.pop_front());
        let (message, w, l) = match item {
            None => panic!("script ended without WM_DESTROY"),
            Some(Item::Msg(a, b, c)) => (a, b, c),
            Some(Item::Lazy(f)) => {
                with_win(|win| f(&win.app)).expect("state available between messages")
            }
        };
        (*msg).hwnd = m(|s| s.hwnd) as HWND;
        (*msg).message = message;
        (*msg).wParam = w;
        (*msg).lParam = l;
        1
    }
    #[no_mangle]
    unsafe extern "system" fn TranslateMessage(_m: *const MSG) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn DispatchMessageW(msg: *const MSG) -> LRESULT {
        send((*msg).message, (*msg).wParam, (*msg).lParam)
    }
    #[no_mangle]
    unsafe extern "system" fn DefWindowProcW(
        _h: HWND,
        _m: UINT,
        _w: WPARAM,
        _l: LPARAM,
    ) -> LRESULT {
        0
    }
    #[no_mangle]
    unsafe extern "system" fn PostQuitMessage(code: i32) {
        m(|s| s.quit = Some(code));
    }
    #[no_mangle]
    unsafe extern "system" fn BeginPaint(_h: HWND, _ps: *mut PAINTSTRUCT) -> HDC {
        0x2000 as HDC
    }
    #[no_mangle]
    unsafe extern "system" fn EndPaint(_h: HWND, _ps: *const PAINTSTRUCT) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn InvalidateRect(_h: HWND, _r: *const RECT, _e: BOOL) -> BOOL {
        m(|s| s.invalidations += 1);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn LoadCursorW(_i: HINSTANCE, name: *const u16) -> HCURSOR {
        name as HCURSOR
    }
    #[no_mangle]
    unsafe extern "system" fn LoadIconW(_i: HINSTANCE, name: *const u16) -> HICON {
        name as HICON
    }
    #[no_mangle]
    unsafe extern "system" fn SetCursor(c: HCURSOR) -> HCURSOR {
        assert!(!c.is_null());
        m(|s| s.cursors_set += 1);
        null_mut()
    }
    #[no_mangle]
    unsafe extern "system" fn SetCapture(h: HWND) -> HWND {
        let prev = m(|s| {
            s.set_captures += 1;
            std::mem::replace(&mut s.capture, h as usize)
        });
        if prev != 0 && prev != h as usize {
            send(WM_CAPTURECHANGED, 0, h as LPARAM);
        }
        prev as HWND
    }
    #[no_mangle]
    unsafe extern "system" fn GetCapture() -> HWND {
        m(|s| s.capture) as HWND
    }
    #[no_mangle]
    unsafe extern "system" fn ReleaseCapture() -> BOOL {
        let had = m(|s| std::mem::replace(&mut s.capture, 0));
        if had != 0 {
            m(|s| s.capture_changed_sent += 1);
            send(WM_CAPTURECHANGED, 0, 0);
        }
        1
    }
    #[no_mangle]
    unsafe extern "system" fn GetKeyState(vk: i32) -> i16 {
        if vk == VK_CONTROL && m(|s| s.ctrl_down) {
            -128
        } else {
            0
        }
    }
    #[no_mangle]
    unsafe extern "system" fn SetTimer(_h: HWND, id: usize, ms: UINT, _f: TIMERPROC) -> usize {
        assert!(
            [(TIMER_ID, 1000), (FRAME_TIMER, FRAME_MS)].contains(&(id, ms)),
            "{id} {ms}"
        );
        m(|s| s.timers_set.push(id));
        id
    }
    #[no_mangle]
    unsafe extern "system" fn KillTimer(_h: HWND, id: usize) -> BOOL {
        m(|s| s.timers_killed.push(id));
        1
    }
    #[no_mangle]
    unsafe extern "system" fn DestroyWindow(_h: HWND) -> BOOL {
        // Windows sends WM_DESTROY before DestroyWindow returns.
        send(WM_DESTROY, 0, 0);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn IsIconic(_h: HWND) -> BOOL {
        0
    }
    #[no_mangle]
    unsafe extern "system" fn SetForegroundWindow(_h: HWND) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn GetCursorPos(pt: *mut POINT) -> BOOL {
        *pt = POINT { x: 1800, y: 1000 };
        1
    }
    #[no_mangle]
    unsafe extern "system" fn PostMessageW(_h: HWND, msg: UINT, _w: WPARAM, _l: LPARAM) -> BOOL {
        assert_eq!(msg, WM_NULL);
        m(|s| s.posted += 1);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn RegisterWindowMessageW(name: *const u16) -> UINT {
        let s = input::utf16_until_nul(std::slice::from_raw_parts(name, 15));
        assert_eq!(s, "TaskbarCreated");
        TASKBAR_MSG
    }
    #[no_mangle]
    unsafe extern "system" fn CreatePopupMenu() -> HMENU {
        0x4000 as HMENU
    }
    #[no_mangle]
    unsafe extern "system" fn AppendMenuW(_m: HMENU, _f: UINT, _id: usize, _t: *const u16) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn TrackPopupMenu(
        menu: HMENU,
        flags: UINT,
        _x: i32,
        _y: i32,
        _r: i32,
        _h: HWND,
        _rc: *const RECT,
    ) -> BOOL {
        assert!(!menu.is_null());
        assert!(flags & TPM_RETURNCMD != 0);
        m(|s| s.menu_cmd) as BOOL
    }
    #[no_mangle]
    unsafe extern "system" fn DestroyMenu(_m: HMENU) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn Shell_NotifyIconW(message: DWORD, d: *mut NOTIFYICONDATAW) -> BOOL {
        let d = &*d;
        assert_eq!(d.cbSize as usize, size_of::<NOTIFYICONDATAW>());
        assert_eq!(d.uID, 1);
        match message {
            NIM_ADD => {
                assert_eq!(d.uCallbackMessage, WM_TRAY);
                assert_eq!(input::utf16_until_nul(&d.szTip), "Year View");
                m(|s| s.tray_adds += 1);
            }
            NIM_DELETE => m(|s| s.tray_deletes += 1),
            NIM_MODIFY => {
                assert!(d.uFlags & NIF_INFO != 0);
                let title = input::utf16_until_nul(&d.szInfoTitle);
                let body = input::utf16_until_nul(&d.szInfo);
                m(|s| s.balloons.push((title, body)));
            }
            _ => panic!("bad tray message {message}"),
        }
        1
    }
    #[no_mangle]
    unsafe extern "system" fn ScreenToClient(_h: HWND, pt: *mut POINT) -> BOOL {
        (*pt).x -= WINDOW_ORIGIN.0;
        (*pt).y -= WINDOW_ORIGIN.1;
        1
    }
    #[no_mangle]
    unsafe extern "system" fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> BOOL {
        assert_eq!((*t).cbSize as usize, size_of::<TRACKMOUSEEVENT>());
        1
    }
    #[no_mangle]
    unsafe extern "system" fn SetWindowPos(
        _h: HWND,
        _a: HWND,
        _x: i32,
        _y: i32,
        cx: i32,
        cy: i32,
        _f: UINT,
    ) -> BOOL {
        let (cw, ch) = (cx - 16, cy - 39);
        m(|s| s.client = (cw, ch));
        send(WM_SIZE, 0, lp(cw, ch));
        1
    }
    #[no_mangle]
    unsafe extern "system" fn SystemParametersInfoW(
        a: UINT,
        _p: UINT,
        pv: *mut c_void,
        _w: UINT,
    ) -> BOOL {
        assert_eq!(a, SPI_GETWORKAREA);
        *(pv as *mut RECT) = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        1
    }
    #[no_mangle]
    unsafe extern "system" fn SetProcessDPIAware() -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn IsClipboardFormatAvailable(f: UINT) -> BOOL {
        (f == CF_UNICODETEXT) as BOOL
    }
    #[no_mangle]
    unsafe extern "system" fn OpenClipboard(_h: HWND) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn GetClipboardData(_f: UINT) -> HANDLE {
        m(|s| s.clip.as_mut_ptr()) as HANDLE
    }
    #[no_mangle]
    unsafe extern "system" fn CloseClipboard() -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn MessageBoxW(
        _h: HWND,
        _t: *const u16,
        _c: *const u16,
        _k: UINT,
    ) -> i32 {
        m(|s| s.message_boxes += 1);
        1
    }
    #[no_mangle]
    unsafe extern "system" fn StretchDIBits(
        hdc: HDC,
        xd: i32,
        yd: i32,
        dw: i32,
        dh: i32,
        xs: i32,
        ys: i32,
        sw: i32,
        sh: i32,
        bits: *const c_void,
        bmi: *const BITMAPINFO,
        usage: UINT,
        rop: DWORD,
    ) -> i32 {
        assert!(!hdc.is_null() && !bits.is_null());
        assert_eq!((xd, yd, xs, ys), (0, 0, 0, 0));
        assert_eq!((dw, dh), (sw, sh), "1:1 copy");
        assert_eq!((usage, rop), (DIB_RGB_COLORS, SRCCOPY));
        let (w, h) = (sw as u32, sh as u32);
        let hdr = &(*bmi).bmiHeader;
        assert_eq!(
            (hdr.biSize, hdr.biBitCount, hdr.biPlanes, hdr.biCompression),
            (40, 32, 1, BI_RGB)
        );
        assert_eq!(hdr.biWidth as u32, w);
        assert_eq!(-hdr.biHeight as u32, h, "top-down DIB");
        // Touch the first and last pixel: the buffer must cover w * h.
        let px = bits as *const u32;
        let _ = (*px, *px.add(w as usize * h as usize - 1));
        m(|s| s.blits.push((w, h, hdr.biHeight)));
        h as i32
    }
    #[no_mangle]
    unsafe extern "system" fn GetModuleHandleW(_n: *const u16) -> HMODULE {
        0x3000 as HMODULE
    }
    #[no_mangle]
    unsafe extern "system" fn GetProcAddress(_m: HMODULE, _n: *const c_char) -> *mut c_void {
        null_mut()
    }
    #[no_mangle]
    unsafe extern "system" fn GetLocalTime(st: *mut SYSTEMTIME) {
        *st = SYSTEMTIME {
            wYear: 2027,
            wMonth: 1,
            wDayOfWeek: 1,
            wDay: 4,
            wHour: 11,
            wMinute: 20,
            wSecond: 0,
            wMilliseconds: 0,
        };
    }
    #[no_mangle]
    unsafe extern "system" fn GetTickCount64() -> u64 {
        m(|s| {
            s.ticks += 1000;
            s.ticks
        })
    }
    #[no_mangle]
    unsafe extern "system" fn GlobalLock(h: HGLOBAL) -> *mut c_void {
        h
    }
    #[no_mangle]
    unsafe extern "system" fn GlobalUnlock(_h: HGLOBAL) -> BOOL {
        1
    }
    #[no_mangle]
    unsafe extern "system" fn GlobalSize(_h: HGLOBAL) -> usize {
        m(|s| s.clip.len() * 2)
    }

    fn push(item: Item) {
        m(|s| s.queue.push_back(item));
    }
    fn msg(message: UINT, w: WPARAM, l: LPARAM) {
        push(Item::Msg(message, w, l));
    }
    fn lazy(f: impl Fn(&App) -> (UINT, WPARAM, LPARAM) + 'static) {
        push(Item::Lazy(Box::new(f)));
    }
    fn at(message: UINT, wparam: WPARAM, pick: impl Fn(&App) -> (f32, f32) + 'static) {
        lazy(move |a| {
            let (x, y) = pick(a);
            (message, wparam, lp(x as i32, y as i32))
        });
    }

    const TASKBAR_MSG: UINT = 0xC0DE;

    #[test]
    fn copy_wide_cuts_and_terminates() {
        let mut b = [7u16; 4];
        copy_wide(&mut b, "abcdef");
        assert_eq!(b, [97, 98, 99, 0]);
        // A surrogate pair that does not fit is dropped whole.
        let mut b = [7u16; 4];
        copy_wide(&mut b, "ab\u{1F600}");
        assert_eq!(b[..3], [97, 98, 0]);
        copy_wide(&mut [], "x");
    }

    #[test]
    fn full_session_through_the_window_procedure() {
        use crate::app::{Hit, Mode, Panel, View};
        use crate::layout::IconKind;

        let dir = std::env::temp_dir().join(format!("yearview-win32-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("yearview")).unwrap();
        // One event with a notification at 11:20, the mock's local time.
        std::fs::write(
            dir.join("yearview").join("yearview.txt"),
            "yearview 2\nevent id=5 start=2027-01-04 end=2027-01-04 from=690 to=720 notify=1 at=680 \
             color=- kind=- loc=Room\\s4 title=Standup\n",
        )
        .unwrap();
        std::env::set_var("XDG_DATA_HOME", &dir);
        m(|s| {
            s.clip = "  there\0garbage".encode_utf16().collect();
            s.menu_cmd = CMD_EXIT;
        });

        let icon = |k: IconKind| {
            move |a: &App| {
                let r = a.layout().icon_hit(k);
                (r.cx(), r.cy())
            }
        };
        let grid_center = |a: &App| {
            let g = a.layout().grid();
            (g.cx(), g.cy())
        };
        let screen =
            |(x, y): (f32, f32)| lp(x as i32 + WINDOW_ORIGIN.0, y as i32 + WINDOW_ORIGIN.1);
        // The star icon (Home), twice.
        at(WM_MOUSEMOVE, 0, icon(IconKind::Star));
        msg(WM_SETCURSOR, 0x1000, HTCLIENT as LPARAM);
        at(WM_LBUTTONDOWN, 1, icon(IconKind::Star));
        at(WM_LBUTTONUP, 0, icon(IconKind::Star));
        lazy(|a| {
            assert_eq!(a.mode(), Mode::Home);
            (WM_PAINT, 0, 0)
        });
        at(WM_LBUTTONDOWN, 1, icon(IconKind::Star));
        at(WM_LBUTTONUP, 0, icon(IconKind::Star));
        // The wheel moves one day (wheel down = next day).
        lazy(move |a| (WM_MOUSEWHEEL, 0xFF88usize << 16, screen(grid_center(a))));
        lazy(|a| {
            assert_eq!(a.selected(), Date::new(2027, 1, 5).unwrap());
            (WM_KEYDOWN, 0x0D, 0)
        });
        msg(WM_CHAR, 0x0D, 0);
        // Drag 09:00 -> 10:00 on the free left part of the timeline.
        let tl = |m_: f32| {
            move |a: &App| {
                assert_eq!(a.view(), View::Day);
                let g = a.day_geom();
                (g.grid.x0 + a.layout().d(120.0), a.min_to_y(&g, m_) + 1.0)
            }
        };
        at(WM_LBUTTONDOWN, 1, tl(540.0));
        at(WM_MOUSEMOVE, 1, tl(570.0));
        at(WM_MOUSEMOVE, 1, tl(600.0));
        at(WM_LBUTTONUP, 0, tl(600.0));
        // Type a title, with a surrogate pair and a paste.
        for u in "Hi".encode_utf16() {
            msg(WM_CHAR, u as WPARAM, 0);
        }
        msg(WM_CHAR, 0xD83D, 0);
        msg(WM_CHAR, 0xDE00, 0);
        lazy(|_| {
            m(|s| s.ctrl_down = true);
            (WM_KEYDOWN, 0x56, 0)
        });
        lazy(|_| {
            m(|s| s.ctrl_down = false);
            (WM_CHAR, 0x16, 0)
        });
        msg(WM_KEYDOWN, 0x0D, 0);
        // Escape closes the event form.
        msg(WM_KEYDOWN, 0x1B, 0);
        msg(WM_TIMER, TIMER_ID, 0);
        msg(WM_PAINT, 0, 0);
        // Wheel over the timeline: next day.
        lazy(move |a| {
            assert!(a.panel().is_none());
            let g = a.day_geom();
            (
                WM_MOUSEWHEEL,
                0xFF88usize << 16,
                screen((g.grid.cx(), g.grid.cy())),
            )
        });
        msg(WM_MOUSELEAVE, 0, 0);
        // Capture lost in the middle of a drag (alt-tab).
        at(WM_LBUTTONDOWN, 1, tl(780.0));
        at(WM_MOUSEMOVE, 1, tl(840.0));
        msg(WM_CAPTURECHANGED, 0, 0);
        // Settings: turn on "Close to tray". The panel animation runs on the frame timer.
        let button = |i: usize| {
            move |a: &App| {
                let r = a.layout().button(i);
                (r.cx(), r.cy())
            }
        };
        at(WM_LBUTTONDOWN, 1, button(2));
        at(WM_LBUTTONUP, 0, button(2));
        msg(WM_TIMER, FRAME_TIMER, 0);
        let row = |a: &App| {
            assert_eq!(a.panel(), Some(Panel::Settings));
            let ui = a.panel_ui().expect("settings panel");
            let r = ui
                .hits
                .iter()
                .find(|(_, h)| *h == Hit::Row(3))
                .expect("close to tray row")
                .0;
            (r.cx(), r.cy())
        };
        at(WM_LBUTTONDOWN, 1, row);
        at(WM_LBUTTONUP, 0, row);
        msg(WM_KEYDOWN, 0x1B, 0);
        // Close hides the window in the tray; a double click on the icon shows it.
        lazy(|a| {
            assert!(a.close_to_tray());
            (WM_CLOSE, 0, 0)
        });
        msg(WM_TRAY, 1, WM_LBUTTONDBLCLK as LPARAM);
        // Explorer restarts: the icon comes back.
        msg(TASKBAR_MSG, 0, 0);
        // DPI change resizes the window synchronously.
        let rect = Box::leak(Box::new(RECT {
            left: 0,
            top: 0,
            right: 1400 + 16,
            bottom: 800 + 39,
        }));
        msg(WM_DPICHANGED, 0, rect as *mut RECT as LPARAM);
        msg(WM_PAINT, 0, 0);
        // Minimize (0 x 0) and paint: nothing is drawn, nothing breaks.
        msg(WM_SIZE, 1, 0);
        msg(WM_PAINT, 0, 0);
        msg(WM_SIZE, 0, lp(1400, 800));
        msg(WM_PAINT, 0, 0);
        // Tray menu "Exit" ends the program.
        msg(WM_TRAY, 1, WM_RBUTTONUP as LPARAM);

        let code = run();
        assert_eq!(code, 0);

        let mock = MOCK.with(|c| std::mem::take(&mut *c.borrow_mut()));
        assert_eq!(mock.message_boxes, 0);
        assert!(mock.blits.len() >= 4, "paints: {:?}", mock.blits);
        assert_eq!(*mock.blits.last().unwrap(), (1400, 800, -800));
        assert!(mock.set_captures >= 2);
        assert!(
            mock.capture_changed_sent >= 1,
            "ReleaseCapture re-entered the window procedure"
        );
        assert!(mock.invalidations > 5);
        assert!(mock.cursors_set > 0);
        assert_eq!(
            mock.tray_adds, 2,
            "icon added at start and after TaskbarCreated"
        );
        assert_eq!(mock.tray_deletes, 1, "icon removed on exit");
        assert_eq!(
            mock.balloons,
            vec![(
                "Standup".to_string(),
                "11:30AM - 12:00PM, Room 4".to_string()
            )]
        );
        assert!(
            mock.shows.contains(&SW_HIDE) && mock.shows.contains(&SW_SHOW),
            "{:?}",
            mock.shows
        );
        assert!(
            mock.timers_set.contains(&FRAME_TIMER) && mock.timers_killed.contains(&FRAME_TIMER)
        );
        assert_eq!(mock.posted, 1);
        assert!(
            STATE.with(|s| s.borrow().is_none()),
            "state dropped after the loop"
        );

        let saved =
            std::fs::read_to_string(dir.join("yearview").join("yearview.txt")).expect("data saved");
        assert!(saved.contains("set close_to_tray 1"), "{saved}");
        let events: Vec<&str> = saved.lines().filter(|l| l.starts_with("event ")).collect();
        assert_eq!(
            events.len(),
            2,
            "a create drag ended by capture loss creates nothing: {saved}"
        );
        let line = events.iter().find(|l| !l.contains("Standup")).unwrap();
        assert!(
            line.contains("start=2027-01-05 end=2027-01-05 from=540 to=600"),
            "{line}"
        );
        assert!(line.ends_with("title=Hi\u{1F600}\\s\\sthere"), "{line}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
