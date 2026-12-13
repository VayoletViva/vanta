//! Servo 0.9 Windows local rendering probe. No external navigation.
#![windows_subsystem = "windows"]
mod window;
use servo::{
    EventLoopWaker, LoadStatus, RenderingContext, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder,
};
use std::{
    cell::Cell,
    error::Error,
    rc::Rc,
    thread::{self, Thread},
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Wake(Thread, usize);
impl EventLoopWaker for Wake {
    fn wake(&self) {
        self.0.unpark();
        window::wake(self.1);
    }
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
}

struct Probe {
    page: url::Url,
    complete: Cell<bool>,
    frame_pending: Cell<bool>,
    result: Cell<Option<String>>,
    failure: Cell<Option<String>>,
}
fn allowed(page: &url::Url, url: &url::Url, redirect: bool) -> bool {
    !redirect
        && url.scheme() == "data"
        && (url == page
            || url.as_str() == include_str!("../assets/logo.uri").trim()
            || url.as_str() == include_str!("../assets/silence.uri").trim()
            || url.as_str().starts_with("data:audio/wav;base64,"))
}
impl Probe {
    fn filter(&self, load: servo::WebResourceLoad) {
        let request = load.request();
        let url = request.url.as_url();
        // Servo 0.9 intercepts data: before its local protocol handler too.
        if !allowed(&self.page, url, request.is_redirect) {
            let response = servo::WebResourceResponse::new(url.clone());
            load.intercept(response).cancel();
        }
    }
}
impl servo::ServoDelegate for Probe {
    fn load_web_resource(&self, load: servo::WebResourceLoad) {
        self.filter(load);
    }
    fn notify_error(&self, error: servo::ServoError) {
        self.failure.set(Some(format!("Servo error: {error:?}")));
    }
}
impl servo::WebViewDelegate for Probe {
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        self.failure.set(Some(reason));
    }
    fn request_navigation(&self, _: WebView, request: servo::NavigationRequest) {
        if request.url == self.page {
            request.allow();
        } else {
            request.deny();
        }
    }
    fn load_web_resource(&self, _: WebView, load: servo::WebResourceLoad) {
        self.filter(load);
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        if matches!(status, LoadStatus::Complete) {
            self.complete.set(true);
            self.frame_pending.set(true);
        } else if matches!(status, LoadStatus::Stopped) {
            self.failure.set(Some("Local load stopped".into()));
        }
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frame_pending.set(true);
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        let title = title.as_deref().unwrap_or_default();
        if let Some(status) = title.strip_prefix("VANTA_RESULT:") {
            self.result.set(Some(status.to_owned()));
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let result = run();
    if let Err(e) = &result
        && std::env::args_os().len() == 1
    {
        window::error(&format!(
            "Не удалось запустить Servo. Проверьте, что обе DLL находятся рядом с EXE.\n{e}"
        ));
    }
    result
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag, token] = args.as_slice()
        && flag == "--content-process"
    {
        servo::run_content_process(token.clone());
        return Ok(());
    }
    let codec_test = args.as_slice() == ["--codec-probe"];
    let opus_test = args.as_slice() == ["--opus-probe"];
    let decode_test = opus_test || args.as_slice() == ["--decode-probe"];
    let capture = args.as_slice() == ["--frame-probe"];
    let gui = args.is_empty();
    if !gui && !codec_test && !decode_test && !capture && args.as_slice() != ["--local-probe"] {
        return Err("Windows Servo requires --local-probe. Network pages unavailable.".into());
    }
    let window = gui.then(window::Window::new).transpose()?;
    let start = Instant::now();
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| "TLS provider already set")?;
    let context = Rc::new(
        SoftwareRenderingContext::new(dpi::PhysicalSize::new(960, 540))
            .map_err(|e| format!("Software renderer: {e:?}"))?,
    );
    context
        .make_current()
        .map_err(|e| format!("Current context: {e:?}"))?;
    let opts = servo::Opts {
        multiprocess: true,
        ..Default::default()
    };
    let servo = ServoBuilder::default()
        .opts(opts)
        .event_loop_waker(Box::new(Wake(
            thread::current(),
            window.as_ref().map_or(0, window::Window::handle),
        )))
        .build();
    let document =
        include_str!("home.html").replace("VANTA_IMAGE", include_str!("../assets/logo.uri").trim());
    let page = url::Url::parse(&format!(
        "data:text/html;charset=utf-8,{}",
        document.replace('%', "%25").replace('#', "%23")
    ))?;
    let listener = Rc::new(Probe {
        page: page.clone(),
        complete: Cell::new(false),
        frame_pending: Cell::new(false),
        result: Cell::new(None),
        failure: Cell::new(None),
    });
    servo.set_delegate(listener.clone());
    let tab = WebViewBuilder::new(&servo, context.clone())
        .url(page)
        .delegate(listener.clone())
        .build();
    tab.set_focused(gui);
    let mut ready = None;
    let codec = Rc::new(Cell::new(None));
    let mut painted = false;
    loop {
        servo.spin_event_loop();
        if let Some(reason) = listener.failure.take() {
            return Err(reason.into());
        }
        if listener.frame_pending.replace(false) {
            tab.paint();
            if (capture || gui) && listener.complete.get() {
                let size = servo::DeviceIntSize::new(960, 540);
                let frame = context
                    .read_to_image(servo::DeviceIntRect::from_size(size))
                    .ok_or("Frame unavailable")?;
                if let Some(win) = &window {
                    win.present(frame.into_raw());
                } else if frame.pixels().any(|p| p[1] > 100 && p[0] < 80 && p[2] > 90) {
                    frame.save("servo-frame.png")?;
                    break;
                }
            }
            context.present();
            painted = true;
        }
        if ready.is_none() && listener.complete.get() && painted {
            if let Some(win) = &window {
                win.ready();
            }
            println!(
                "Local frame ready after {} ms, PID {}",
                start.elapsed().as_millis(),
                std::process::id()
            );
            ready = Some(Instant::now());
            if decode_test {
                let source = if opus_test {
                    include_str!("../assets/silence.uri")
                } else {
                    ""
                };
                let script = include_str!("decode.js").replace("VANTA_AUDIO_FIXTURE", source);
                tab.evaluate_javascript(script, |_| {});
            }
            if codec_test {
                let response = codec.clone();
                tab.evaluate_javascript(
                    r#"document.createElement('audio').canPlayType('audio/ogg; codecs="opus"') !== ''"#,
                    move |value| {
                        response.set(Some(match value {
                            Ok(servo::JSValue::Boolean(supported)) => Ok(supported),
                            _ => Err("Unexpected media capability response"),
                        }));
                    },
                );
            }
        }
        if let Some(status) = listener.result.take().filter(|_| decode_test) {
            println!("Local loadeddata and duration (s): {status}");
            codec.set(Some(Ok(status.starts_with("true:"))));
        }
        if codec_test || decode_test {
            if let Some(result) = codec.take() {
                if decode_test {
                    if !result? {
                        return Err("Local audio decode failed".into());
                    }
                    let format = if opus_test { "Ogg Opus" } else { "WAV" };
                    println!("Local {format} loadeddata: true");
                } else {
                    println!("Ogg Opus canPlayType: {}", result?);
                }
                break;
            }
            if ready.is_some_and(|t| t.elapsed() >= Duration::from_secs(10)) {
                return Err("Codec probe timed out".into());
            }
        }
        if !gui && ready.is_some_and(|t| t.elapsed() >= Duration::from_secs(10)) {
            if capture {
                return Err("No teal content in rendered frame".into());
            }
            break;
        }
        if ready.is_none() && start.elapsed() > Duration::from_secs(90) {
            return Err(format!(
                "No confirmed frame: complete={}, painted={painted}",
                listener.complete.get()
            )
            .into());
        }
        if let Some(win) = &window {
            if !win.pump(&tab, if ready.is_some() { u32::MAX } else { 250 }) {
                break;
            }
        } else {
            thread::park_timeout(Duration::from_millis(250));
        }
    }
    drop(tab);
    drop(servo);
    drop(context);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::allowed;
    use url::Url;

    #[test]
    fn only_local_fixtures_and_no_redirects() {
        let page = Url::parse("data:text/html,test").unwrap();
        assert!(allowed(&page, &page, false));
        assert!(!allowed(&page, &page, true));
        for value in [
            include_str!("../assets/logo.uri"),
            include_str!("../assets/silence.uri"),
            "data:audio/wav;base64,UklGRg==",
        ] {
            assert!(allowed(&page, &Url::parse(value).unwrap(), false));
        }
        for value in [
            "https://example.invalid/",
            "file:///test",
            "data:text/html,other",
            "data:image/png;base64,other",
        ] {
            assert!(!allowed(&page, &Url::parse(value).unwrap(), false));
        }
    }
}
