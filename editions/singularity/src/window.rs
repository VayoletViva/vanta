use servo::{
    DevicePoint, InputEvent, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
    WebView, WebViewPoint,
};
use std::{
    cell::RefCell,
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

thread_local! {
    static FRAME: RefCell<Vec<u8>> = const {RefCell::new(Vec::new())};
}
pub struct Window(HWND);
pub fn wake(hwnd: usize) {
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, WM_APP, 0, 0);
        }
    }
}
pub fn error(message: &str) {
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("VANTA SINGULARITY"),
            MB_ICONERROR,
        );
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                FRAME.with_borrow(|pixels| {
                    if pixels.is_empty() {
                        return;
                    }
                    let info = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: 960,
                            biHeight: -540,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut rect = RECT::default();
                    GetClientRect(hwnd, &mut rect);
                    StretchDIBits(
                        dc,
                        0,
                        0,
                        rect.right,
                        rect.bottom,
                        0,
                        0,
                        960,
                        540,
                        pixels.as_ptr().cast(),
                        &info,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                });
                EndPaint(hwnd, &paint);
                0
            }
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_APP => 0,
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
impl Window {
    pub fn new() -> io::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let name = w!("Vanta.Singularity");
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: name,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
                hbrBackground: GetStockObject(BLACK_BRUSH).cast(),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
            let style = WS_CAPTION | WS_MINIMIZEBOX | WS_SYSMENU;
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 960,
                bottom: 540,
            };
            AdjustWindowRect(&mut rect, style, 0);
            let hwnd = CreateWindowExW(
                0,
                name,
                w!("VANTA SINGULARITY · Запуск"),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                rect.right - rect.left,
                rect.bottom - rect.top,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            ShowWindow(hwnd, SW_SHOW);
            Ok(Self(hwnd))
        }
    }
    pub fn handle(&self) -> usize {
        self.0 as usize
    }
    pub fn ready(&self) {
        unsafe {
            SetWindowTextW(self.0, w!("VANTA SINGULARITY"));
        }
    }
    pub fn present(&self, mut rgba: Vec<u8>) {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        FRAME.with_borrow_mut(|pixels| *pixels = rgba);
        unsafe {
            InvalidateRect(self.0, null(), 0);
        }
    }
    pub fn pump(&self, tab: &WebView, timeout: u32) -> bool {
        unsafe {
            MsgWaitForMultipleObjectsEx(0, null(), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return false;
                }
                if msg.hwnd == self.0
                    && matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP)
                {
                    let mut r = RECT::default();
                    GetClientRect(self.0, &mut r);
                    let pos = WebViewPoint::Device(DevicePoint::new(
                        (msg.lParam as i16) as f32 * 960.0 / r.right.max(1) as f32,
                        ((msg.lParam >> 16) as i16) as f32 * 540.0 / r.bottom.max(1) as f32,
                    ));
                    let event = if msg.message == WM_MOUSEMOVE {
                        InputEvent::MouseMove(MouseMoveEvent::new(pos))
                    } else {
                        let action = if msg.message == WM_LBUTTONDOWN {
                            MouseButtonAction::Down
                        } else {
                            MouseButtonAction::Up
                        };
                        InputEvent::MouseButton(MouseButtonEvent::new(
                            action,
                            MouseButton::Primary,
                            pos,
                        ))
                    };
                    tab.notify_input_event(event);
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            true
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
