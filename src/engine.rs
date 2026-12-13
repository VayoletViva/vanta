use crate::{emit, shortcut, Event};
use std::path::PathBuf;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{Error, Interface, Result, HSTRING, PCWSTR, PWSTR},
    Win32::Foundation::{E_FAIL, HWND, RECT},
};

pub type Environment = ICoreWebView2Environment;
pub type Controller = ICoreWebView2Controller;

pub fn root() -> std::io::Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?)
            .join("VANTA"),
    )
}

pub unsafe fn start(profile: PathBuf, generation: u64, extensions: bool) -> Result<()> {
    let folder = HSTRING::from(profile.as_os_str());
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_are_browser_extensions_enabled(extensions);
    let options: ICoreWebView2EnvironmentOptions = options.into();
    CreateCoreWebView2EnvironmentWithOptions(
        PCWSTR::null(),
        &folder,
        &options,
        &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
            emit(Event::Ready(
                generation,
                hr.and_then(|_| env.ok_or_else(|| Error::from(E_FAIL))),
            ));
            Ok(())
        })),
    )
}

pub unsafe fn monitor(env: &Environment, generation: u64) -> Result<()> {
    env.cast::<ICoreWebView2Environment5>()?
        .add_BrowserProcessExited(
            &BrowserProcessExitedEventHandler::create(Box::new(move |_, args| {
                let mut pid = 0;
                if let Some(a) = args {
                    a.BrowserProcessId(&mut pid)?;
                }
                emit(Event::Exited(generation, pid));
                Ok(())
            })),
            &mut 0,
        )
}

pub unsafe fn create(env: &Environment, hwnd: HWND, id: u64, private: bool) -> Result<()> {
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
        emit(Event::Created(
            id,
            hr.and_then(|_| c.ok_or_else(|| Error::from(E_FAIL))),
        ));
        Ok(())
    }));
    if private {
        let env = env.cast::<ICoreWebView2Environment10>()?;
        let opts = env.CreateCoreWebView2ControllerOptions()?;
        opts.SetProfileName(windows::core::w!("VantaPrivate"))?;
        opts.SetIsInPrivateModeEnabled(true)?;
        env.CreateCoreWebView2ControllerWithOptions(hwnd, &opts, &handler)
    } else {
        env.CreateCoreWebView2Controller(hwnd, &handler)
    }
}

pub struct Grant {
    pub origin: String,
    pub kind: COREWEBVIEW2_PERMISSION_KIND,
    pub allowed: bool,
}
impl Grant {
    pub fn label(&self) -> String {
        let role = match self.kind {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => "Камера".into(),
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "Микрофон".into(),
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "Геолокация".into(),
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "Уведомления".into(),
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "Буфер обмена".into(),
            _ => format!("Разрешение {}", self.kind.0),
        };
        format!(
            "{}  ·  {}  ·  {}",
            self.origin.replace('&', "&&"),
            role,
            if self.allowed {
                "разрешено"
            } else {
                "запрещено"
            }
        )
    }
}

pub struct Popup(
    ICoreWebView2NewWindowRequestedEventArgs,
    ICoreWebView2Deferral,
);
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = self.1.Complete();
        }
    }
}

pub struct Tab {
    visible: Option<bool>,
    pub policy: crate::memory::Policy,
    pub id: u64,
    pub controller: Controller,
    pub view: ICoreWebView2,
    pub pid: u32,
    pub url: String,
    pub title: String,
}

impl Drop for Tab {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}

impl Tab {
    pub unsafe fn downloads(&self) -> Result<()> {
        let v = self.view.cast::<ICoreWebView2_9>()?;
        let mut open = windows::core::BOOL::default();
        v.IsDefaultDownloadDialogOpen(&mut open)?;
        if open.as_bool() {
            v.CloseDefaultDownloadDialog()
        } else {
            v.OpenDefaultDownloadDialog()
        }
    }
    unsafe fn profile(&self) -> Result<ICoreWebView2Profile4> {
        self.view.cast::<ICoreWebView2_13>()?.Profile()?.cast()
    }
    pub unsafe fn permissions(&self) -> Result<()> {
        let id = self.id;
        self.profile()?.GetNonDefaultPermissionSettings(
            &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |hr, items| {
                let read = || -> Result<Vec<Grant>> {
                    hr?;
                    let items = items.ok_or_else(|| Error::from(E_FAIL))?;
                    let mut count = 0;
                    items.Count(&mut count)?;
                    let mut result = Vec::new();
                    for i in 0..count {
                        let item = items.GetValueAtIndex(i)?;
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
                        let mut origin = PWSTR::null();
                        item.PermissionKind(&mut kind)?;
                        item.PermissionState(&mut state)?;
                        item.PermissionOrigin(&mut origin)?;
                        result.push(Grant {
                            kind,
                            origin: take_pwstr(origin),
                            allowed: state == COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                        });
                    }
                    Ok(result)
                };
                emit(Event::Grants(id, read()));
                Ok(())
            })),
        )
    }
    pub unsafe fn reset(&self, grant: &Grant) -> Result<()> {
        self.profile()?.SetPermissionState(
            grant.kind,
            &HSTRING::from(grant.origin.as_str()),
            COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            &SetPermissionStateCompletedHandler::create(Box::new(|hr| {
                emit(Event::ResetDone(hr));
                Ok(())
            })),
        )
    }
    pub unsafe fn check_catalog(&self) -> Result<()> {
        self.view.ExecuteScript(
            windows::core::w!(r#"location.origin === 'https://open.spotify.com' && document.visibilityState === 'visible' && document.readyState === 'complete' && Array.from(document.querySelectorAll('a[href]')).some(a => /^\/(album|playlist|artist|track)\//.test(a.pathname) && a.offsetWidth > 0 && a.offsetHeight > 0)"#),
            &ExecuteScriptCompletedHandler::create(Box::new(|hr, value| {
                emit(Event::CatalogVisible(hr.map(|_| value == "true")));
                Ok(())
            })),
        )
    }
    pub unsafe fn attach(
        env: &Environment,
        id: u64,
        controller: Controller,
        popup: Option<Popup>,
        url: &str,
        private: bool,
        no_art: bool,
    ) -> Result<Self> {
        let view = controller.CoreWebView2()?;
        if private {
            let mut enabled = windows::core::BOOL::default();
            view.cast::<ICoreWebView2_13>()?
                .Profile()?
                .IsInPrivateModeEnabled(&mut enabled)?;
            if !enabled.as_bool() {
                controller.Close()?;
                return Err(Error::from(E_FAIL));
            }
        }
        let mut pid = 0;
        view.BrowserProcessId(&mut pid)?;
        let mut policy = crate::memory::Policy::default();
        policy.install(&view, env);
        if no_art {
            view.AddWebResourceRequestedFilter(
                windows::core::w!("https://i.scdn.co/image/*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
            )?;
        }
        let tab = Self {
            visible: None,
            policy,
            id,
            controller,
            view,
            pid,
            url: url.into(),
            title: "Новая вкладка".into(),
        };
        let view = &tab.view;
        let mut token = 0;
        view.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(v) = sender {
                    let mut s = PWSTR::null();
                    v.Source(&mut s)?;
                    emit(Event::Source(id, take_pwstr(s)));
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(v) = sender {
                    let mut s = PWSTR::null();
                    v.DocumentTitle(&mut s)?;
                    emit(Event::Title(id, take_pwstr(s)));
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut success = windows::core::BOOL::default();
                    let mut error = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    a.IsSuccess(&mut success)?;
                    a.WebErrorStatus(&mut error)?;
                    let mut status = 0;
                    if let Ok(ext) = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                        ext.HttpStatusCode(&mut status)?;
                    }
                    emit(Event::Loaded(id, success.as_bool(), status, error.0));
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut user = windows::core::BOOL::default();
                    a.IsUserInitiated(&mut user)?;
                    a.SetHandled(true)?;
                    if user.as_bool() {
                        let d = a.GetDeferral()?;
                        emit(Event::Popup(id, Popup(a, d)));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                emit(Event::Close(id));
                Ok(())
            })),
            &mut token,
        )?;
        tab.controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut k = 0;
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    a.KeyEventKind(&mut kind)?;
                    a.VirtualKey(&mut k)?;
                    if (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)
                        && shortcut(k)
                    {
                        a.SetHandled(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        if let Some(p) = popup {
            p.0.SetNewWindow(view)?;
        } else {
            tab.navigate(url)?;
        }
        Ok(tab)
    }
    pub unsafe fn navigate(&self, url: &str) -> Result<()> {
        self.view.Navigate(&HSTRING::from(url))
    }
    pub unsafe fn set_visible(&mut self, visible: bool) -> Result<()> {
        if self.visible != Some(visible) {
            self.controller.SetIsVisible(visible)?;
            self.visible = Some(visible);
        }
        Ok(())
    }
    pub unsafe fn show(&mut self, rect: RECT, focus: bool) -> Result<()> {
        self.controller.SetBounds(rect)?;
        self.set_visible(true)?;
        if focus {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
        }
        Ok(())
    }
}
