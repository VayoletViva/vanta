use super::*;
use std::cell::RefCell;

#[derive(Default)]
pub struct Bar {
    pub draft: bool,
    pub light: bool,
    pub private: bool,
    pub favorite: bool,
    pub mode: memory::Mode,
    pub tabs: Vec<String>,
    pub active: usize,
    pub status: String,
}
thread_local! {pub static BAR:RefCell<Bar>=RefCell::default();}

pub const HEIGHT: i32 = 92;
pub fn home(width: i32, height: i32) -> (i32, i32, i32) {
    let w = (width - 56).clamp(300, 580);
    ((width - w) / 2, (height + 44) / 2 + 23, w)
}
pub fn slots(width: i32, n: usize, active: usize) -> (usize, i32, usize) {
    let space = (width - 152).max(96);
    let count = (space / 112).max(1) as usize;
    let first = (active / count) * count;
    (first, (space / n.max(1).min(count) as i32).min(210), count)
}
pub fn click(x: i32, y: i32, width: i32, height: i32) {
    let empty = BAR.with_borrow(|b| b.tabs.is_empty());
    let action = if y < 44 {
        if x < 64 {
            Event::Library
        } else if x >= width - 46 {
            Event::New
        } else if empty && x >= width - 184 {
            Event::Menu
        } else if x >= width - 88 {
            Event::Next
        } else {
            BAR.with_borrow(|b| {
                let (start, size, count) = slots(width, b.tabs.len(), b.active);
                let pos = x - 64;
                let i = (pos.max(0) / size) as usize;
                if pos < 0 || i >= count || i + start >= b.tabs.len() {
                    Event::Focus
                } else if pos % size >= size - 30 {
                    Event::CloseAt(start + i)
                } else {
                    Event::Select(start + i)
                }
            })
        }
    } else if empty {
        let (left, mid, w) = home(width, height);
        if x < left || x > left + w {
            return;
        }
        if (mid - 26..mid + 26).contains(&y) {
            if x > left + w - 52 {
                Event::Go
            } else {
                Event::Focus
            }
        } else if (mid + 44..mid + 88).contains(&y) {
            let col = (x - left) * 3 / w;
            if BAR.with_borrow(|b| b.private) {
                match col {
                    0 => Event::New,
                    1 => Event::Theme,
                    _ => Event::Window(false),
                }
            } else {
                match col {
                    0 => Event::Pages(storage::List::Bookmarks),
                    1 => Event::Pages(storage::List::History),
                    _ => Event::Session,
                }
            }
        } else {
            return;
        }
    } else if y < HEIGHT {
        match x {
            0..=40 => Event::Back,
            41..=80 => Event::Forward,
            81..=120 => Event::Reload,
            _ if x >= width - 116 => Event::Menu,
            _ if x >= width - 164 => Event::Go,
            _ if x >= width - 200 && BAR.with_borrow(|b| b.private) => Event::Library,
            _ if x >= width - 200 => Event::Bookmark,
            _ => Event::Focus,
        }
    } else {
        return;
    };
    emit(action);
}

pub unsafe fn geometry(hwnd: HWND, edit: HWND) -> windows::Win32::Foundation::RECT {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let dpi = GetDpiForWindow(hwnd);
    let px = |v| scale(v, dpi);
    if BAR.with_borrow(|b| b.tabs.is_empty()) {
        let (left, mid, w) = home(r.right * 96 / dpi as i32, r.bottom * 96 / dpi as i32);
        MoveWindow(edit, px(left + 127), px(mid - 10), px(w - 185), px(22), 1);
    } else {
        MoveWindow(edit, px(138), px(57), (r.right - px(342)).max(1), px(22), 1);
    }
    windows::Win32::Foundation::RECT {
        left: 0,
        top: px(HEIGHT),
        right: r.right.max(1),
        bottom: r.bottom.max(px(HEIGHT) + 1),
    }
}

pub fn palette() -> (u32, u32, u32, u32, u32, u32) {
    if BAR.with_borrow(|b| b.light) {
        (0xfff9f8, 0xf8efee, 0xffffff, 0x2d1721, 0x746074, 0xd04370)
    } else {
        (0x100909, 0x1e1315, 0x281b1e, WHITE, 0xc0aab4, PURPLE)
    }
}

pub unsafe fn theme(hwnd: HWND, light: bool) {
    BAR.with_borrow_mut(|b| b.light = light);
    let dark = i32::from(!light);
    let _ = windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
        hwnd,
        20,
        (&raw const dark).cast(),
        4,
    );
    InvalidateRect(hwnd, null(), 0);
    InvalidateRect(GetDlgItem(hwnd, 1), null(), 1);
}

pub unsafe fn address(edit: HWND, value: &str) {
    let s: Vec<_> = value.encode_utf16().chain([0]).collect();
    SetWindowTextW(edit, s.as_ptr());
    SendMessageW(edit, 0xb1, 0, 0);
}
pub unsafe fn focus(edit: HWND) {
    SetFocus(edit);
    SendMessageW(edit, 0xb1, 0, -1);
}
pub unsafe fn read(edit: HWND) -> String {
    let mut s = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
    let n = GetWindowTextW(edit, s.as_mut_ptr(), s.len() as i32);
    String::from_utf16_lossy(&s[..n as usize])
}
