//! Servo 0.9 Windows local rendering probe. No external navigation.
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
struct Wake(Thread);
impl EventLoopWaker for Wake {
    fn wake(&self) {
        self.0.unpark();
    }
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
}

#[derive(Default)]
struct Probe {
    complete: Cell<bool>,
    frames: Cell<usize>,
}
impl servo::WebViewDelegate for Probe {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        if matches!(status, LoadStatus::Complete) {
            self.complete.set(true);
        }
    }
    fn notify_new_frame_ready(&self, view: WebView) {
        view.paint();
        self.frames.set(self.frames.get() + 1);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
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
    if !codec_test && !decode_test && args.as_slice() != ["--local-probe"] {
        return Err("Windows Servo requires --local-probe. Network pages unavailable.".into());
    }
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
        .event_loop_waker(Box::new(Wake(thread::current())))
        .build();
    let listener = Rc::new(Probe::default());
    let document = concat!(
        "data:text/html;charset=utf-8,<!doctype html><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; img-src data:; media-src data:; style-src 'unsafe-inline'\">",
        "<title>VANTA SINGULARITY</title><style>body{background:#080808;color:#14B8A6;display:grid;place-items:center;height:90vh}</style>",
        "<img width=128 height=128 alt='' src='",
        include_str!("../assets/logo.uri"),
        "'>",
        "<h1>VANTA SINGULARITY</h1>"
    );
    let page = url::Url::parse(&document.replace('#', "%23"))?;
    let tab = WebViewBuilder::new(&servo, context.clone())
        .url(page)
        .delegate(listener.clone())
        .build();
    let mut ready = None;
    let codec = Rc::new(Cell::new(None));
    let pending = Rc::new(Cell::new(false));
    loop {
        servo.spin_event_loop();
        if ready.is_none() && listener.complete.get() && listener.frames.get() > 0 {
            tab.paint();
            context.present();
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
        if decode_test && ready.is_some() && !pending.replace(true) {
            let response = codec.clone();
            let waiting = pending.clone();
            tab.evaluate_javascript("window.vantaDecoded === undefined ? null : String(window.vantaDecoded) + ':' + window.vantaDuration", move |value| {
                waiting.set(false);
                if let Ok(servo::JSValue::String(status)) = value {
                    println!("Local loadeddata and duration (s): {status}");
                    response.set(Some(Ok(status.starts_with("true:"))));
                }
            });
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
        if ready.is_some_and(|t| t.elapsed() >= Duration::from_secs(10)) {
            break;
        }
        if start.elapsed() > Duration::from_secs(90) {
            return Err("No confirmed complete frame".into());
        }
        thread::park_timeout(Duration::from_millis(250));
    }
    drop(tab);
    drop(servo);
    drop(context);
    Ok(())
}
