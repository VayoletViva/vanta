use crate::{emit, Event};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use webview2_com::{
    DownloadStartingEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    Microsoft::Web::WebView2::Win32::*, PermissionRequestedEventHandler,
    ScreenCaptureStartingEventHandler, StateChangedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, Result, BOOL, HSTRING};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    Blackout,
    Eco,
    #[default]
    Balanced,
    Overdrive,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Blackout, Self::Eco, Self::Balanced, Self::Overdrive];
    pub fn label(self) -> &'static str {
        match self {
            Self::Blackout => "BLACKOUT",
            Self::Eco => "ECO",
            Self::Balanced => "BALANCED",
            Self::Overdrive => "OVERDRIVE",
        }
    }
    fn delay(self, pressure: bool) -> Option<Duration> {
        let seconds = match (self, pressure) {
            (Self::Overdrive, _) => return None,
            (Self::Blackout, _) | (_, true) => 0,
            (Self::Eco, false) => 15,
            (Self::Balanced, false) => 120,
        };
        Some(Duration::from_secs(seconds))
    }
}

pub fn pressure() -> bool {
    let mut stat = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        GlobalMemoryStatusEx(&mut stat) != 0
            && (stat.dwMemoryLoad >= 85 || stat.ullAvailPhys < 512 * 1024 * 1024)
    }
}

#[derive(Default)]
struct Signals {
    capture: Cell<bool>,
    downloads: RefCell<Vec<ICoreWebView2DownloadOperation>>,
    unknown: Cell<bool>,
    blocked: Cell<u64>,
    bypass: Cell<bool>,
}

#[derive(Default)]
pub struct Policy {
    flags: Rc<Signals>,
    hidden: Option<Instant>,
    pub low: bool,
    pub pinned: bool,
    pub site_pinned: bool,
    pub shield: bool,
}

impl Policy {
    pub fn bypass(&self) -> bool {
        self.flags.bypass.get()
    }
    pub fn toggle(&self) {
        self.flags.bypass.set(!self.bypass());
    }
    pub fn blocked(&self) -> u64 {
        self.flags.blocked.get()
    }

    pub unsafe fn install(&mut self, view: &ICoreWebView2, env: &ICoreWebView2Environment) {
        self.flags.unknown.set(self.watch(view).is_err());
        self.shield = self.filter(view, env).is_ok();
    }

    unsafe fn watch(&self, view: &ICoreWebView2) -> Result<()> {
        let mut token = 0;
        view.cast::<ICoreWebView2_8>()?
            .add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(|_, _| {
                    emit(Event::Budget);
                    Ok(())
                })),
                &mut token,
            )?;
        let flags = self.flags.clone();
        view.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                if args.is_none_or(|a| a.PermissionKind(&mut kind).is_err())
                    || matches!(
                        kind,
                        COREWEBVIEW2_PERMISSION_KIND_CAMERA
                            | COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                    )
                {
                    flags.capture.set(true);
                    emit(Event::Budget);
                }
                Ok(())
            })),
            &mut token,
        )?;
        let flags = self.flags.clone();
        view.cast::<ICoreWebView2_27>()?.add_ScreenCaptureStarting(
            &ScreenCaptureStartingEventHandler::create(Box::new(move |_, _| {
                flags.capture.set(true);
                emit(Event::Budget);
                Ok(())
            })),
            &mut token,
        )?;
        let flags = self.flags.clone();
        view.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(op) = args.and_then(|a| a.DownloadOperation().ok()) {
                    let _ = op.add_StateChanged(
                        &StateChangedEventHandler::create(Box::new(|_, _| {
                            emit(Event::Budget);
                            Ok(())
                        })),
                        &mut 0,
                    );
                    flags.downloads.borrow_mut().push(op);
                } else {
                    flags.unknown.set(true);
                }
                emit(Event::Budget);
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }

    unsafe fn filter(&self, view: &ICoreWebView2, env: &ICoreWebView2Environment) -> Result<()> {
        // Register exact HTTPS authorities. Never intercept top-level documents or media.
        let env = env.clone();
        let flags = self.flags.clone();
        for host in [
            "www.google-analytics.com",
            "region1.google-analytics.com",
            "stats.g.doubleclick.net",
            "pagead2.googlesyndication.com",
            "googleads.g.doubleclick.net",
            "bat.bing.com",
            "static.hotjar.com",
        ] {
            view.AddWebResourceRequestedFilter(
                &HSTRING::from(format!("https://{host}/*")),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )?;
        }
        view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = args else { return Ok(()) };
                if flags.bypass.get() {
                    return Ok(());
                }
                let mut kind = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                a.ResourceContext(&mut kind)?;
                if matches!(
                    kind,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
                        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE
                        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING
                        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
                        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                ) {
                    let response = env.CreateWebResourceResponse(
                        None,
                        204,
                        w!("No Content"),
                        w!("Cache-Control: no-store\r\n"),
                    )?;
                    a.SetResponse(&response)?;
                    flags.blocked.set(flags.blocked.get().saturating_add(1));
                }
                Ok(())
            })),
            &mut 0,
        )
    }

    pub unsafe fn protected(&self, view: &ICoreWebView2) -> bool {
        if self.busy() {
            return true;
        }
        let mut audio = BOOL::default();
        self.pinned
            || self.site_pinned
            || self.flags.unknown.get()
            || self.flags.capture.get()
            || view
                .cast::<ICoreWebView2_8>()
                .and_then(|v| v.IsDocumentPlayingAudio(&mut audio))
                .is_err()
            || audio.as_bool()
    }
    unsafe fn busy(&self) -> bool {
        let mut ops = self.flags.downloads.take();
        ops.retain(|op| {
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            let mut resumable = BOOL::default();
            if op.State(&mut state).is_err() {
                return true;
            }
            match state {
                COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => false,
                COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => {
                    op.CanResume(&mut resumable).is_err() || resumable.as_bool()
                }
                _ => true,
            }
        });
        let busy = !ops.is_empty();
        self.flags.downloads.borrow_mut().extend(ops);
        busy
    }

    pub unsafe fn update(
        &mut self,
        view: &ICoreWebView2,
        visible: bool,
        mode: Mode,
        pressure: bool,
    ) -> Option<Duration> {
        // Unpinning triggers a fresh budget pass. No wakeup while exempt.
        let wait = if visible || self.pinned || self.site_pinned {
            self.hidden = None;
            None
        } else {
            let elapsed = self.hidden.get_or_insert_with(Instant::now).elapsed();
            mode.delay(pressure).map(|d| d.saturating_sub(elapsed))
        };
        let low = if wait == Some(Duration::ZERO) {
            !self.protected(view)
        } else {
            // Release completed operation objects even for foreground tabs.
            self.busy();
            false
        };
        if low != self.low {
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            if let Ok(ext) = view.cast::<ICoreWebView2_19>() {
                let mut actual = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL::default();
                if ext.SetMemoryUsageTargetLevel(level).is_ok()
                    && ext.MemoryUsageTargetLevel(&mut actual).is_ok()
                {
                    self.low = actual == COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW;
                }
            }
        }
        wait.filter(|d| !d.is_zero())
    }
}

#[derive(Default)]
pub struct Radar {
    previous: Option<(usize, usize)>,
    rises: u8,
}
impl Radar {
    pub fn record(&mut self, count: usize, bytes: usize) -> bool {
        self.rises = if self
            .previous
            .is_some_and(|(n, b)| count == n && bytes > b.saturating_add(32 * 1024 * 1024))
        {
            self.rises.saturating_add(1)
        } else {
            0
        };
        self.previous = Some((count, bytes));
        self.rises >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadlines() {
        assert_eq!(Mode::Blackout.delay(false), Some(Duration::ZERO));
        assert!(Mode::Eco.delay(false) < Mode::Balanced.delay(false));
        assert_eq!(Mode::Overdrive.delay(true), None);
        assert_eq!(Mode::Balanced.delay(true), Some(Duration::ZERO));
    }
    #[test]
    fn growth_requires_repeated_samples_with_same_count() {
        let mut radar = Radar::default();
        assert!(!radar.record(2, 1));
        assert!(!radar.record(2, 50_000_000));
        assert!(radar.record(2, 100_000_000));
        assert!(!radar.record(3, 200_000_000));
    }
}
