#![windows_subsystem = "windows"]
mod browser;
mod check;
mod engine;
mod memory;
mod storage;
mod ui;
use browser::{emit, shortcut, Event};

use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const CLASS: *const u16 = w!("Vanta.Zero");
const PURPLE: u32 = 0xf65c8b; // COLORREF, BGR
const WHITE: u32 = 0xffffff;
unsafe fn app_icon(size: i32) -> HICON {
    LoadImageW(
        GetModuleHandleW(null()),
        std::ptr::without_provenance(1), // MAKEINTRESOURCEW(1)
        IMAGE_ICON,
        size,
        size,
        LR_SHARED,
    )
}

fn scale(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + dip.signum() * 48) / 96
}

struct Fonts([HFONT; 3]);

impl Fonts {
    unsafe fn new(dpi: u32) -> Self {
        Self([(14, 400), (19, 600), (42, 600)].map(|(height, weight)| {
            CreateFontW(
                -scale(height, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI"),
            )
        }))
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in self.0 {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

#[cfg(test)]
unsafe fn snapshot() -> Option<PROCESS_MEMORY_COUNTERS_EX> {
    let mut data = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    let ok = K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut data).cast(), data.cb);
    (ok != 0).then_some(data)
}

unsafe fn paint(hwnd: HWND, fonts: &Fonts) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dpi = GetDpiForWindow(hwnd);
    let px = |v| scale(v, dpi);
    let fill = |rect: RECT, color| {
        SetDCBrushColor(dc, color);
        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
    };
    let (base, panel, field, text, sub, accent) = ui::palette();
    let light = ui::BAR.with_borrow(|b| b.light);
    fill(area, base);
    fill(
        RECT {
            bottom: px(ui::BAR.with_borrow(|b| if b.tabs.is_empty() { 44 } else { ui::HEIGHT })),
            ..area
        },
        panel,
    );
    SetBkMode(dc, TRANSPARENT as i32);
    let label = |mut rect: RECT, font: usize, color, value: &str, align| {
        let text: Vec<_> = value.encode_utf16().collect();
        let old = SelectObject(dc, fonts.0[font]);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
        SelectObject(dc, old);
    };
    let width = area.right * 96 / dpi as i32;
    let box_at = |l, t, r, b| RECT {
        left: px(l),
        top: px(t),
        right: px(r),
        bottom: px(b),
    };
    let pill = |r: RECT, color, rad| {
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, color);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, px(rad), px(rad));
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
    };
    let icon = |cx: i32, cy: i32, size: i32| {
        let h = app_icon(px(size));
        DrawIconEx(
            dc,
            px(cx) - px(size) / 2,
            px(cy) - px(size) / 2,
            h,
            px(size),
            px(size),
            0,
            null_mut(),
            DI_NORMAL,
        );
    };
    let line = if light { 0xe5d6db } else { 0x47313a };
    let tint = if light { 0xefdfe8 } else { 0x3c202a };
    let ink = if light { accent } else { 0xffb3ce };
    let orbit = |cx: i32, cy: i32, radius: i32| {
        let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        for (factor, color) in [(100, line), (76, tint)] {
            SetDCPenColor(dc, color);
            let r = radius * factor / 100;
            Ellipse(dc, px(cx - r), px(cy - r / 6), px(cx + r), px(cy + r / 6));
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        for (x, y, s) in [
            (-radius, 0, 3),
            (radius * 4 / 5, -radius / 10, 4),
            (radius, 0, 2),
        ] {
            pill(
                box_at(cx + x - s, cy + y - s, cx + x + s, cy + y + s),
                ink,
                2 * s,
            );
        }
    };
    icon(23, 22, 32);
    pill(box_at(width - 39, 6, width - 6, 38), tint, 18);
    label(box_at(39, 0, 62, 44), 0, sub, "☰", DT_CENTER);
    label(box_at(width - 46, 0, width, 44), 1, text, "+", DT_CENTER);
    ui::BAR.with_borrow(|bar| {
        if bar.tabs.is_empty() {
            pill(box_at(width - 179, 7, width - 54, 37), field, 22);
            label(
                box_at(74, 0, width - 188, 44),
                0,
                if bar.private { accent } else { sub },
                if bar.private {
                    "InPrivate"
                } else {
                    "B L A C K O U T"
                },
                DT_LEFT,
            );
            label(
                box_at(width - 184, 0, width - 48, 44),
                0,
                ink,
                &format!("{}  ▾", bar.mode.label()),
                DT_CENTER,
            );
            let (l, m, w) = ui::home(width, area.bottom * 96 / dpi as i32);
            let center = width / 2;
            let small = m < 282;
            let axis = m - if small { 137 } else { 159 };
            orbit(center, axis, if small { 158 } else { 218 });
            icon(center, axis, if small { 78 } else { 116 });
            label(
                box_at(l, m - 100, l + w, m - 41),
                2,
                text,
                "V A N T A",
                DT_CENTER,
            );
            pill(box_at(l, m - 26, l + w, m + 26), accent, 36);
            pill(box_at(l + 1, m - 25, l + w - 1, m + 25), field, 35);
            label(
                box_at(l + 8, m - 24, l + 110, m + 24),
                0,
                ink,
                "DuckDuckGo",
                DT_CENTER,
            );
            fill(
                box_at(l + 111, m - 10, l + 112, m + 10),
                if light { 0xdddddd } else { 0x414141 },
            );
            pill(box_at(l + w - 46, m - 19, l + w - 8, m + 19), accent, 20);
            label(
                box_at(l + w - 46, m - 20, l + w - 8, m + 18),
                1,
                WHITE,
                "→",
                DT_CENTER,
            );
            let options = if bar.private {
                ["Новая вкладка", "Сменить тему", "Обычное окно"]
            } else {
                ["Закладки", "История", "Вернуть сессию"]
            };
            for (i, title) in options.iter().enumerate() {
                let a = l + w * i as i32 / 3;
                let b = l + w * (i as i32 + 1) / 3;
                pill(box_at(a + 3, m + 44, b - 3, m + 88), line, 22);
                pill(box_at(a + 4, m + 45, b - 4, m + 87), panel, 21);
                label(
                    box_at(a + 5, m + 44, b - 5, m + 88),
                    0,
                    text,
                    title,
                    DT_CENTER,
                );
            }
            let bottom = area.bottom * 96 / dpi as i32;
            if !bar.status.is_empty() {
                label(
                    box_at(8, m + 94, width - 8, m + 123),
                    0,
                    accent,
                    &bar.status,
                    DT_CENTER,
                );
            } else if bottom > m + 139 {
                label(
                    box_at(8, bottom - 42, width - 8, bottom - 6),
                    0,
                    sub,
                    if bar.private {
                        "Приватное окно"
                    } else {
                        "Ctrl + L    Поиск         ·         Ctrl + T    Новая вкладка"
                    },
                    DT_CENTER,
                );
            }
            return;
        }
        label(
            box_at(width - 88, 0, width - 46, 44),
            1,
            sub,
            "›",
            DT_CENTER,
        );
        if bar.draft {
            let mid = (area.bottom * 96 / dpi as i32 + ui::HEIGHT) / 2;
            orbit(width / 2, mid - 38, 194);
            icon(width / 2, mid - 38, 112);
            label(
                box_at(0, mid + 28, width, mid + 62),
                1,
                text,
                "Поиск в DuckDuckGo",
                DT_CENTER,
            );
            label(
                box_at(0, mid + 62, width, mid + 96),
                0,
                sub,
                "Введите запрос или адрес в верхней строке",
                DT_CENTER,
            );
        }
        for (i, s) in ["←", "→", "↻"].iter().enumerate() {
            let l = i as i32 * 40;
            label(box_at(l, 44, l + 40, 90), 1, text, s, DT_CENTER);
        }
        pill(box_at(123, 47, width - 117, 87), line, 28);
        pill(box_at(124, 48, width - 118, 86), field, 27);
        label(
            box_at(width - 200, 44, width - 164, 90),
            1,
            if bar.private || bar.favorite {
                accent
            } else {
                sub
            },
            if bar.private {
                "◈"
            } else if bar.favorite {
                "★"
            } else {
                "☆"
            },
            DT_CENTER,
        );
        label(
            box_at(width - 164, 44, width - 116, 90),
            1,
            text,
            "→",
            DT_CENTER,
        );
        label(
            box_at(width - 116, 44, width - 4, 90),
            0,
            ink,
            &format!("{} ▾", bar.mode.label()),
            DT_CENTER,
        );
        let (first, size, count) = ui::slots(width, bar.tabs.len(), bar.active);
        for (i, name) in bar.tabs.iter().enumerate().skip(first).take(count) {
            let l = 64 + (i - first) as i32 * size;
            if i == bar.active {
                pill(box_at(l, 5, l + size - 2, 42), tint, 18);
                fill(box_at(l + 12, 39, l + size - 14, 41), accent);
            }
            label(
                box_at(l + 10, 3, l + size - 30, 42),
                0,
                if i == bar.active { text } else { sub },
                name,
                DT_LEFT,
            );
            label(
                box_at(l + size - 30, 3, l + size, 42),
                1,
                sub,
                "×",
                DT_CENTER,
            );
        }
    });
    EndPaint(hwnd, &ps);
}

// The UI thread owns one Fonts allocation per window, released at WM_NCDESTROY.
unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Fonts;
    match msg {
        WM_CREATE => {
            let fonts = Box::new(Fonts::new(GetDpiForWindow(hwnd)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(fonts) as isize);
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd);
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: scale(560, dpi),
                y: scale(450, dpi),
            };
        }
        WM_DPICHANGED if !ptr.is_null() => {
            let edit = GetDlgItem(hwnd, 1);
            *ptr = Fonts::new((wp & 0xffff) as u32);
            if !edit.is_null() {
                SendMessageW(edit, WM_SETFONT, (*ptr).0[0] as usize, 1);
            }
            let r = *(lp as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(hwnd, null(), 0);
        }
        WM_PAINT if !ptr.is_null() => paint(hwnd, &*ptr),
        WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            let (_, _, field, text, _, _) = ui::palette();
            SetTextColor(dc, text);
            SetBkColor(dc, field);
            SetDCBrushColor(dc, field);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_SIZE => emit(Event::Layout),
        WM_MOVE => emit(Event::WindowMoved),
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd) as i32;
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            ui::click(
                lp as i16 as i32 * 96 / dpi,
                (lp >> 16) as i16 as i32 * 96 / dpi,
                r.right * 96 / dpi,
                r.bottom * 96 / dpi,
            );
        }
        WM_CLOSE => emit(Event::Quit),
        WM_TIMER if wp == 42 => emit(Event::Sample),
        WM_TIMER if wp == 43 => emit(Event::SharedProfile),
        WM_TIMER if wp == 44 => emit(Event::Budget),
        WM_DESTROY => PostQuitMessage(0),
        WM_NCDESTROY if !ptr.is_null() => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

unsafe fn run() -> io::Result<()> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dispatch),
        hInstance: GetModuleHandleW(null()),
        hIcon: app_icon(48),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: CLASS,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(io::Error::last_os_error());
    }
    let dpi = GetDpiForSystem();
    let hwnd = CreateWindowExW(
        0,
        CLASS,
        w!("VANTA"),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        scale(960, dpi),
        scale(620, dpi),
        null_mut(),
        null_mut(),
        class.hInstance,
        null(),
    );
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let edit = CreateWindowExW(
        0,
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        0,
        0,
        0,
        0,
        hwnd,
        1 as HMENU,
        class.hInstance,
        null(),
    );
    if edit.is_null() {
        return Err(io::Error::last_os_error());
    }
    let fonts = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Fonts;
    SendMessageW(edit, WM_SETFONT, (*fonts).0[0] as usize, 1);
    SendMessageW(edit, 0xc5, 32768, 0);
    SendMessageW(hwnd, WM_SETICON, 0, app_icon(scale(16, dpi)) as isize);
    let arg = std::env::args_os().nth(1).unwrap_or_default();
    let private = arg == "--private" || arg == "--test-private";
    let test = arg.to_string_lossy().starts_with("--test-")
        || arg.to_string_lossy().starts_with("--verify=");
    let store = storage::Store(engine::root()?.join(if test { "TestShell" } else { "Shell" }));
    let (light, mode) = store.settings();
    ui::BAR.with_borrow_mut(|bar| {
        bar.private = private;
        bar.mode = mode;
    });
    if private {
        SetWindowTextW(hwnd, w!("VANTA   ·   InPrivate"));
    }
    ui::theme(hwnd, light);
    ui::geometry(hwnd, edit);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    SetFocus(edit);
    // Signal only after synchronous painting, before blocking for input.
    if let Some(event) = std::env::args_os().nth(1) {
        use std::os::windows::ffi::OsStrExt;
        if event.to_string_lossy().starts_with("Local\\VantaReady-") {
            let name: Vec<_> = event.encode_wide().chain([0]).collect();
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if !handle.is_null() {
                SetEvent(handle);
                CloseHandle(handle);
            }
        }
    }
    browser::run(hwnd, edit, store, private)
}

fn main() -> io::Result<()> {
    // All HWND and GDI operations stay on this thread.
    unsafe { run() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dpi_scaling() {
        assert_eq!(scale(14, 96), 14);
        assert_eq!(scale(14, 144), 21);
        assert_eq!(scale(19, 120), 24);
        assert_eq!(scale(-19, 120), -24);
    }
    #[test]
    fn process_counters_are_live() {
        let m = unsafe { snapshot() }.unwrap();
        assert!(m.WorkingSetSize > 0 && m.PrivateUsage > 0);
    }
}
