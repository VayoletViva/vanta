use std::{error::Error, sync::mpsc, time::Instant};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::CreateCoreWebView2Environment,
};
use windows::{
    core::w,
    Win32::{Foundation::*, System::Com::*, UI::WindowsAndMessaging::*},
};

unsafe fn probe() -> Result<(), Box<dyn Error>> {
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        w!("STATIC"),
        w!("VANTA Arena / WebView2"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        800,
        500,
        None,
        None,
        None,
        None,
    )?;
    let start = Instant::now();
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(|h| CreateCoreWebView2Environment(&h).map_err(webview2_com::Error::WindowsError)),
        Box::new(move |hr, env| {
            hr?;
            tx.send(env).map_err(|_| windows::core::Error::from(E_FAIL))
        }),
    )?;
    let env = rx.recv()?.ok_or("missing WebView2 environment")?;
    println!("Environment: {:?}", start.elapsed());
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |h| {
            env.CreateCoreWebView2Controller(hwnd, &h)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |hr, controller| {
            hr?;
            tx.send(controller)
                .map_err(|_| windows::core::Error::from(E_FAIL))
        }),
    )?;
    let controller = rx.recv()?.ok_or("missing WebView2 controller")?;
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds)?;
    controller.SetBounds(bounds)?;
    controller.SetIsVisible(true)?;
    let view = controller.CoreWebView2()?;
    let mut pid = 0;
    view.BrowserProcessId(&mut pid)?;
    println!("Controller: {:?}, browser PID: {pid}", start.elapsed());
    let _ = ShowWindow(hwnd, SW_SHOW);
    view.Navigate(w!("about:blank"))?;
    if SetTimer(Some(hwnd), 1, 5000, None) == 0 {
        return Err("timer failed".into());
    }
    let mut msg = MSG::default();
    loop {
        match GetMessageW(&mut msg, None, 0, 0).0 {
            -1 => return Err(windows::core::Error::from_thread().into()),
            0 => break,
            _ if msg.hwnd == hwnd
                && (msg.message == WM_CLOSE || (msg.message == WM_TIMER && msg.wParam.0 == 1)) =>
            {
                break
            }
            _ => {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if !IsWindow(Some(hwnd)).as_bool() {
                    break;
                }
            }
        }
    }
    if IsWindow(Some(hwnd)).as_bool() {
        KillTimer(Some(hwnd), 1)?;
        controller.Close()?;
        DestroyWindow(hwnd)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = probe();
        CoUninitialize();
        result
    }
}
