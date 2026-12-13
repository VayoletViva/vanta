use super::*;
mod extensions;
mod library;
use engine::{Controller, Environment, Popup, Tab};
use std::{cell::RefCell, collections::VecDeque};
use storage::List;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
type Com<T> = windows::core::Result<T>;
type Outcome = Result<(), Box<dyn std::error::Error>>;

pub enum Event {
    CatalogVisible(Com<bool>),
    Extensions,
    Catalog(u64, Com<Vec<extensions::Installed>>),
    ExtensionDone(Com<()>),
    Style(Com<bool>, bool, i32, i32),
    Library,
    Pages(List),
    Bookmark,
    Session,
    Window(bool),
    Theme,
    Downloads,
    Permissions,
    Grants(u64, Com<Vec<engine::Grant>>),
    ResetDone(Com<()>),
    Menu,
    Budget,
    Radar,
    Park,
    Restore(usize),
    SetMode(memory::Mode),
    Pin,
    PinSite(String),
    Shield,
    Ready(u64, Com<Environment>),
    Created(u64, Com<Controller>),
    Exited(u64, u32),
    Source(u64, String),
    Title(u64, String),
    Loaded(u64, bool, i32, i32),
    Popup(u64, Popup),
    Close(u64),
    CloseAt(usize),
    Select(usize),
    Open(String),
    New,
    Next,
    Previous,
    CloseActive,
    Go,
    Back,
    Forward,
    Focus,
    Reload,
    Layout,
    WindowMoved,
    Quit,
    Sample,
    SharedProfile,
    Escape,
}

// Keep COM and window callbacks short. Run transitions only outside DispatchMessage.
thread_local! {static EVENTS: RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};}
pub fn emit(e: Event) {
    EVENTS.with_borrow_mut(|q| {
        if let Some(last) = q.back_mut() {
            match (&*last, &e) {
                (Event::Layout, Event::Layout)
                | (Event::WindowMoved, Event::WindowMoved)
                | (Event::Budget, Event::Budget) => return,
                (Event::Title(a, _), Event::Title(b, _)) if a == b => {
                    *last = e;
                    return;
                }
                _ => {}
            }
        }
        if q.is_empty() {
            // A COM callback or sent message can arrive inside GetMessageW.
            unsafe {
                PostThreadMessageW(GetCurrentThreadId(), WM_NULL, 0, 0);
            }
        }
        q.push_back(e);
    });
}

pub unsafe fn shortcut(key: u32) -> bool {
    let ctrl = GetKeyState(17) < 0;
    let alt = GetKeyState(18) < 0;
    let action = match key {
        0x58 if ctrl && GetKeyState(16) < 0 => Event::Extensions,
        0x4e if ctrl && GetKeyState(16) < 0 => Event::Window(true),
        0x4f if ctrl && GetKeyState(16) < 0 => Event::Pages(List::Bookmarks),
        0x44 if ctrl => Event::Bookmark,
        0x48 if ctrl => Event::Pages(List::History),
        0x4a if ctrl => Event::Downloads,
        0x4d if ctrl && GetKeyState(16) < 0 => Event::Radar,
        0x42 if ctrl && GetKeyState(16) < 0 => Event::Menu,
        0x4c if ctrl => Event::Focus,
        0x54 if ctrl => Event::New,
        0x57 if ctrl => Event::CloseActive,
        9 if ctrl && GetKeyState(16) < 0 => Event::Previous,
        9 if ctrl => Event::Next,
        0x52 if ctrl => Event::Reload,
        0x74 => Event::Reload,
        37 if alt => Event::Back,
        39 if alt => Event::Forward,
        _ => return false,
    };
    emit(action);
    true
}

pub(crate) fn destination(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower == "about:blank" {
        return Some(lower);
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(s.to_owned());
    }
    let host = s.split(['/', '?', '#']).next()?;
    let hostname = host
        .rsplit_once(':')
        .filter(|(_, port)| port.parse::<u16>().is_ok() && !host.ends_with(']'))
        .map_or(host, |(name, _)| name);
    let local = hostname.eq_ignore_ascii_case("localhost")
        || hostname
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|a| a.is_loopback())
        || hostname == "[::1]";
    if !s.contains(char::is_whitespace) && (host.contains('@') || host.contains('\\')) {
        return None;
    }
    if !s.contains(char::is_whitespace)
        && (local || host.contains('.') || host.starts_with('['))
        && !host.contains('@')
        && !host.contains('\\')
    {
        if !host.starts_with('[')
            && host
                .split_once(':')
                .is_some_and(|(_, port)| port.parse::<u16>().is_err())
        {
            return None;
        }
        return Some(format!("{}://{s}", if local { "http" } else { "https" }));
    }
    if host.contains(':') && !host.contains(' ') {
        return None;
    }
    let mut url = String::from("https://duckduckgo.com/?q=");
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            url.push(byte as char)
        } else {
            use std::fmt::Write;
            write!(url, "%{byte:02X}").ok()?;
        }
    }
    Some(url)
}

struct Request {
    catalog: bool,
    restore: Option<u64>,
    id: u64,
    url: String,
    popup: Option<Popup>,
    focus_edit: bool,
}

struct Browser {
    draft: bool,
    store: storage::Store,
    private: bool,
    light: bool,
    bookmarks: Option<Vec<storage::Page>>,
    protected_sites: Option<storage::ProtectedSites>,
    mode: memory::Mode,
    parked: Vec<(String, String, u64)>,
    deferred: Vec<(u64, storage::Page)>,
    radar: memory::Radar,
    hwnd: HWND,
    edit: HWND,
    tabs: Vec<Tab>,
    active: usize,
    env: Option<Environment>,
    com: bool,
    starting: bool,
    stopping: bool,
    generation: u64,
    next: u64,
    pending: VecDeque<Request>,
    creating: bool,
    check: Option<check::Check>,
    test_profile: bool,
}

fn tab_label(label: &mut String, tab: &Tab) {
    label.clear();
    if tab.policy.pinned || tab.policy.site_pinned {
        label.push_str("◆ ");
    } else if tab.policy.low {
        label.push_str("↓ ");
    }
    label.extend(tab.title.chars().take(60));
}

impl Browser {
    unsafe fn can_park(t: &Tab) -> bool {
        (t.url.starts_with("https://") || t.url.starts_with("http://"))
            && !t.policy.protected(&t.view)
    }
    unsafe fn menu(&self) {
        let h = CreatePopupMenu();
        if h.is_null() {
            return;
        }
        let add = |id, txt: &str, on: bool, enabled: bool| {
            let s: Vec<_> = txt.encode_utf16().chain([0]).collect();
            let flags = if on { MF_CHECKED } else { 0 } | if enabled { 0 } else { MF_GRAYED };
            AppendMenuW(h, flags, id, s.as_ptr());
        };
        for (i, m) in memory::Mode::ALL.iter().enumerate() {
            add(i + 1, m.label(), *m == self.mode, true);
        }
        AppendMenuW(h, MF_SEPARATOR, 0, null());
        let site = self
            .tabs
            .get(self.active)
            .and_then(|t| storage::web_host(&t.url));
        if let Some(t) = self.tabs.get(self.active) {
            add(5, "Защитить вкладку от экономии", t.policy.pinned, true);
            if let Some(host) = site {
                let scope = if self.private {
                    "до закрытия окна"
                } else {
                    "всегда"
                };
                add(
                    9,
                    &format!("Защищать {host} · {scope}"),
                    t.policy.site_pinned,
                    self.protected_sites.is_some(),
                );
            }
            add(
                6,
                "Блокировать трекеры в этой вкладке",
                t.policy.shield && !t.policy.bypass(),
                t.policy.shield,
            );
            add(7, "Выгрузить вкладку…", false, Self::can_park(t));
            add(8, "Память и ресурсы\tCtrl+Shift+M", false, true);
        }
        if !self.parked.is_empty() {
            AppendMenuW(h, MF_SEPARATOR, 0, null());
            for (i, (title, _, _)) in self.parked.iter().enumerate() {
                let name: String = title.chars().filter(|c| !c.is_control()).take(55).collect();
                add(
                    100 + i,
                    &format!("Открыть снова · {}", name.replace('&', "&&")),
                    false,
                    true,
                );
            }
        }
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        let mut p = POINT {
            x: r.right - 4,
            y: scale(ui::HEIGHT, GetDpiForWindow(self.hwnd)),
        };
        ClientToScreen(self.hwnd, &mut p);
        let id = TrackPopupMenu(
            h,
            TPM_RIGHTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            p.x,
            p.y,
            0,
            self.hwnd,
            null(),
        ) as usize;
        DestroyMenu(h);
        match id {
            1..=4 => emit(Event::SetMode(memory::Mode::ALL[id - 1])),
            5 => emit(Event::Pin),
            6 => emit(Event::Shield),
            7 => emit(Event::Park),
            8 => emit(Event::Radar),
            9 => {
                if let Some(host) = site {
                    emit(Event::PinSite(host.to_owned()));
                }
            }
            100.. => emit(Event::Restore(id - 100)),
            _ => {}
        }
    }
    unsafe fn report(&mut self) -> Outcome {
        if self.env.is_none() {
            return Ok(());
        }
        if self.tabs.is_empty() {
            return Ok(());
        }
        self.budget();
        let env = self.env.as_ref().ok_or("Нет окружения")?;
        let check::Snapshot {
            resident,
            private,
            pids,
            ..
        } = check::Check::read(env)?;
        let n = self.tabs.len();
        let warning = if self.radar.record(n, private) {
            "\n\nPrivate Bytes выросли более чем на 32 МиБ дважды подряд. Проверьте активность страниц."
        } else {
            ""
        };
        let low = self.tabs.iter().filter(|t| t.policy.low).count();
        let blocked: u64 = self.tabs.iter().map(|t| t.policy.blocked()).sum();
        let message=format!("{}   ·   Вкладок {}   ·   Процессов {}\nPrivate Working Set   {:.1} МиБ\nPrivate Bytes   {:.1} МиБ\n\nПониженный расход памяти   {}\nВыгружено вручную   {}\nЗаблокировано запросов   {}{}\0", self.mode.label(),n,pids.len(),resident as f64/1048576.,private as f64/1048576.,low,self.parked.len(),blocked,warning);
        let wide: Vec<_> = message.encode_utf16().collect();
        MessageBoxW(self.hwnd, wide.as_ptr(), w!("VANTA · Memory Radar"), MB_OK);
        Ok(())
    }
    unsafe fn sync(&mut self, update_url: bool) {
        if update_url
            && !self.private
            && !self.tabs.is_empty()
            && self.check.is_none()
            && self.bookmarks.is_none()
        {
            self.bookmarks = self.store.load(List::Bookmarks).ok();
        }
        ui::BAR.with_borrow_mut(|b| {
            b.draft = self.draft;
            b.favorite = !self.draft
                && self.tabs.get(self.active).is_some_and(|t| {
                    self.bookmarks
                        .as_ref()
                        .is_some_and(|pages| pages.iter().any(|p| p.url == t.url))
                });
            b.mode = self.mode;
            let count = self.tabs.len() + self.deferred.len();
            b.tabs.resize_with(count + self.draft as usize, String::new);
            for (label, tab) in b.tabs.iter_mut().zip(&self.tabs) {
                tab_label(label, tab);
            }
            for (i, (_, page)) in self.deferred.iter().enumerate() {
                let label = &mut b.tabs[self.tabs.len() + i];
                label.clear();
                label.push_str("○ ");
                let title = if page.title.is_empty() {
                    &page.url
                } else {
                    &page.title
                };
                label.extend(title.chars().take(60));
            }
            b.active = self.active;
            if self.draft {
                b.active = count;
                b.tabs[count].clear();
                b.tabs[count].push_str("Новая вкладка");
            }
            b.status = if self.stopping {
                "Завершение движка…"
            } else if self.starting || self.creating {
                "Запуск WebView2…"
            } else {
                ""
            }
            .into();
        });
        if update_url {
            let url = self
                .tabs
                .get(self.active)
                .map(|t| t.url.as_str())
                .unwrap_or("");
            ui::address(
                self.edit,
                if self.draft || url == "about:blank" {
                    ""
                } else {
                    url
                },
            );
        }
        InvalidateRect(self.hwnd, null(), 0);
    }
    unsafe fn budget(&mut self) {
        KillTimer(self.hwnd, 44);
        // Only the controlled experiment requests LOW on a foreground WebView.
        // The controller remains visible and audio/capture/download guards still apply.
        let trial = self.check.as_ref().is_some_and(|c| c.visible_low);
        let visible = !self.draft && IsIconic(self.hwnd) == 0;
        let pressure = !self.tabs.is_empty() && memory::pressure();
        let mut changed = false;
        let next = self
            .tabs
            .iter_mut()
            .enumerate()
            .filter_map(|(i, t)| {
                let before = t.policy.low;
                let wait = t.policy.update(
                    &t.view,
                    visible && self.active == i && !trial,
                    if trial {
                        memory::Mode::Blackout
                    } else {
                        self.mode
                    },
                    pressure,
                );
                changed |= before != t.policy.low;
                wait
            })
            .min();
        if let Some(d) = next {
            SetTimer(self.hwnd, 44, (d.as_millis() as u32).max(10), None);
        }
        if changed {
            self.sync(false);
        }
    }
    unsafe fn layout(&mut self, focus: bool) -> Outcome {
        self.budget();
        let r = ui::geometry(self.hwnd, self.edit);
        let visible = !self.draft && IsIconic(self.hwnd) == 0;
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if visible && i == self.active {
                t.show(r, focus)?;
                t.controller.NotifyParentWindowPositionChanged()?;
            } else {
                t.set_visible(false)?;
            }
        }
        Ok(())
    }
    unsafe fn begin_environment(&mut self) -> Outcome {
        if !self.com {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            self.com = true;
        }
        self.generation += 1;
        let profile = engine::root()?.join(
            if self.check.as_ref().is_some_and(|c| c.extension.is_some()) {
                "ExtensionSmoke"
            } else {
                match (self.test_profile, self.private) {
                    (true, true) => "TestPrivate",
                    (true, false) => "TestProfile",
                    (false, true) => "Private",
                    (false, false) => "Profile",
                }
            },
        );
        std::fs::create_dir_all(&profile)?;
        let extensions = !self.private && !self.check.as_ref().is_some_and(|c| c.no_extensions);
        engine::start(profile, self.generation, extensions)?;
        self.starting = true;
        Ok(())
    }
    unsafe fn pump(&mut self) -> Outcome {
        if self.stopping || self.starting || self.creating || self.pending.is_empty() {
            return Ok(());
        }
        if let Some(env) = &self.env {
            engine::create(
                env,
                windows::Win32::Foundation::HWND(self.hwnd),
                self.pending[0].id,
                self.private,
            )?;
            self.creating = true;
        } else {
            self.begin_environment()?;
        }
        self.sync(false);
        Ok(())
    }
    unsafe fn request(&mut self, url: String, popup: Option<Popup>, focus_edit: bool) -> Outcome {
        self.next += 1;
        self.pending.push_back(Request {
            catalog: false,
            restore: None,
            id: self.next,
            url,
            popup,
            focus_edit,
        });
        self.pump()
    }
    unsafe fn handle(&mut self, e: Event) -> Outcome {
        use Event::*;
        let n = self.tabs.len();
        let total = n + self.deferred.len();
        match e {
            Extensions if !self.private => {
                if let Some(tab) = self.tabs.get(self.active) {
                    extensions::query(tab)?;
                } else if self.pending.is_empty() && MessageBoxW(self.hwnd,w!("Для доступа к профилю расширений откроется пустая веб-вкладка. Продолжить?"),w!("VANTA · Расширения"),MB_YESNO)==IDYES {
                    self.request("about:blank".into(),None,false)?;
                    if let Some(r)=self.pending.back_mut(){r.catalog=true;}
                }
            }
            Catalog(id, result) if !self.private => {
                let items = result?;
                if self.check.as_ref().is_some_and(|c| c.extension == Some(2)) {
                    extensions::uninstall(&items)?;
                } else {
                    self.catalog(id, items)?;
                }
            }
            ExtensionDone(result) => {
                result?;
                if let Some(stage) = self.check.as_mut().and_then(|c| c.extension.as_mut()) {
                    *stage += 1;
                    self.tabs[self.active].navigate("https://example.com/")?;
                } else {
                    self.info("Готово. Обновите открытые страницы, чтобы применить изменения.");
                }
            }
            Style(result,ok,status,error) => {
                let applied = result?;
                if let Some(c) = self.check.as_mut() {
                    match (c.extension, applied) {
                        (Some(1), true) => {
                            c.extension = Some(2);
                            extensions::query(&self.tabs[self.active])?;
                        }
                        (Some(3), false) => {
                            c.loaded(self.hwnd, ok,status,error)?;
                        }
                        _ => return Err("Extension CSS verification failed".into()),
                    }
                }
            }
            Bookmark | Downloads | Permissions | Park | Shield | Pin | Back | Forward | Reload
                if self.draft => {}
            Library => self.library(),
            Pages(list) if !self.private => self.pages(list)?,
            Bookmark if !self.private && n > 0 => {
                self.favorite()?;
                self.sync(true);
            }
            Session if !self.private => self.restore_session()?,
            Window(private) => {
                let mut cmd = std::process::Command::new(std::env::current_exe()?);
                if private {
                    cmd.arg("--private");
                }
                cmd.spawn()?;
            }
            Theme => {
                self.light = !self.light;
                ui::theme(self.hwnd, self.light);
                if !self.private {
                    self.store.preferences(self.light, self.mode)?;
                }
            }
            Downloads if n > 0 => self.tabs[self.active].downloads()?,
            Permissions if n > 0 => self.tabs[self.active].permissions()?,
            Grants(id, result) => self.grants(id, result)?,
            ResetDone(status) => {
                status?;
                self.info("Разрешение сброшено. Обновите страницу для применения.");
            }
            Menu => self.menu(),
            PinSite(host) => {
                if let Some(sites) = &mut self.protected_sites {
                    sites.toggle(&host, (!self.private).then_some(&self.store))?;
                    for tab in &mut self.tabs {
                        tab.policy.site_pinned = sites.contains(&tab.url);
                    }
                    self.budget();
                    self.sync(false);
                }
            }
            Budget => self.budget(),
            SetMode(mode) => {
                self.mode = mode;
                self.budget();
                self.sync(false);
                if !self.private {
                    self.store.preferences(self.light, mode)?;
                }
            }
            Pin if n > 0 => {
                let p = &mut self.tabs[self.active].policy;
                p.pinned = !p.pinned;
                self.budget();
                self.sync(false);
            }
            Shield if n > 0 => self.tabs[self.active].policy.toggle(),
            Radar => self.report()?,
            Park if n > 0 => {
                let t = &self.tabs[self.active];
                if !Self::can_park(t) {
                    return Ok(());
                }
                if MessageBoxW(self.hwnd,w!("Сохранится только адрес и заголовок. Ввод, история переходов и состояние страницы будут потеряны. Выгрузить вкладку?"),w!("VANTA · Ghost Tabs"),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)==IDYES && Self::can_park(t){
                    self.parked.push((t.title.clone(),t.url.clone(),t.id));
                    return self.handle(CloseAt(self.active));
                }
            }
            Restore(i) if i < self.parked.len() => {
                let (_, url, old_id) = self.parked[i].clone();
                if self.pending.iter().any(|r| r.restore == Some(old_id)) {
                    return Ok(());
                }
                self.request(url, None, false)?;
                if let Some(r) = self.pending.back_mut() {
                    r.restore = Some(old_id);
                }
            }
            New => {
                if !self.draft {
                    self.draft = n > 0;
                    self.sync(true);
                    self.layout(false)?;
                }
                ui::focus(self.edit);
            }
            Open(url) => self.request(url, None, false)?,
            Popup(id, p) if self.tabs.iter().any(|t| t.id == id) => {
                self.request(String::new(), Some(p), false)?
            }
            Ready(gen, res) if gen == self.generation => {
                self.starting = false;
                let env = res?;
                engine::monitor(&env, gen)?;
                self.env = Some(env);
                if self.test_profile && self.pending.is_empty() && self.tabs.is_empty() {
                    SetWindowTextW(self.hwnd, w!("VANTA Environment Ready"));
                }
                self.pump()?;
            }
            Created(id, res) if self.pending.front().is_some_and(|r| r.id == id) => {
                self.creating = false;
                let r = self.pending.pop_front().unwrap();
                let mut tab = Tab::attach(
                    self.env.as_ref().ok_or("Нет окружения WebView2")?,
                    id,
                    res?,
                    r.popup,
                    &r.url,
                    self.private,
                    self.check.as_ref().is_some_and(|c| c.no_art),
                )?;
                if self.protected_sites.is_none() {
                    self.protected_sites = if self.private || self.check.is_some() {
                        Some(storage::ProtectedSites::default())
                    } else {
                        self.store.protected_sites().ok()
                    };
                }
                tab.policy.site_pinned = self.protected_sites.as_ref().is_some_and(|s| s.contains(&tab.url));
                if let Some(c) = &mut self.check {
                    c.created(tab.pid)?;
                }
                self.draft = false;
                self.active = n;
                self.tabs.push(tab);
                if let Some(old_id) = r.restore {
                    self.parked.retain(|(_, _, id)| *id != old_id);
                    self.deferred.retain(|(id, _)| *id != old_id);
                }
                self.sync(true);
                self.layout(!r.focus_edit)?;
                if r.catalog{emit(Extensions);}
                if r.focus_edit {
                    ui::focus(self.edit);
                }
                self.pump()?;
            }
            Created(_, Ok(c)) => {
                c.Close()?;
            }
            Source(id, url) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    let protected = self.protected_sites.as_ref().is_some_and(|s| s.contains(&url));
                    let changed = self.tabs[i].policy.site_pinned != protected;
                    self.tabs[i].policy.site_pinned = protected;
                    self.tabs[i].url = url;
                    if changed {
                        self.budget();
                    }
                    if i == self.active && !self.draft {
                        self.sync(true);
                    } else if changed {
                        self.sync(false);
                    }
                }
            }
            Title(id, title) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    let t = &mut self.tabs[i];
                    let title = if title.is_empty() {
                        "Новая вкладка".into()
                    } else {
                        title
                    };
                    if t.title != title {
                        t.title = title;
                        ui::BAR.with_borrow_mut(|b| {
                            if let Some(label) = b.tabs.get_mut(i) {
                                tab_label(label, t);
                            }
                        });
                        let mut strip = RECT::default();
                        GetClientRect(self.hwnd, &mut strip);
                        strip.bottom = scale(44, GetDpiForWindow(self.hwnd));
                        InvalidateRect(self.hwnd, &strip, 0);
                    }
                }
            }
            Loaded(id, ok, status, error) => {
                if ok && !self.private && self.check.is_none() {
                    if let Some(page) = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .and_then(|t| storage::Page::new(&t.url, &t.title))
                    {
                        self.store.record(List::History, page)?;
                    }
                }
                if let Some(c) = &mut self.check {
                    if self.tabs.get(self.active).is_some_and(|t| t.id == id) {
                        if let Some(stage) = c.extension {
                            if !ok || (stage != 0 && status != 200) {
                                return Err("Extension test navigation failed".into());
                            }
                            if stage == 0 {
                                extensions::try_install(&self.tabs[self.active])?;
                            } else {
                                extensions::check_style(&self.tabs[self.active],ok,status,error)?;
                            }
                            return Ok(());
                        }
                        if c.pair && n == 1 {
                            if !ok || status != 200 {
                                return Err("Background navigation failed".into());
                            }
                            emit(Open("https://example.com/".into()));
                            return Ok(());
                        }
                        c.loaded(self.hwnd, ok, status, error)?;
                    }
                }
            }
            Next if self.draft => emit(Select(0)),
            Previous if self.draft => emit(Select(total.saturating_sub(1))),
            Next if total > 0 => emit(Select((self.active + 1) % total)),
            Previous if total > 0 => emit(Select((self.active + total - 1) % total)),
            Select(i) if i >= n && i < total => self.activate_deferred(i - n)?,
            CloseAt(i) if i >= n && i < total => {
                let id = self.deferred[i - n].0;
                if !self.pending.iter().any(|r| r.restore == Some(id)) {
                    self.deferred.remove(i - n);
                    self.sync(false);
                }
            }
            Select(i) if i < n => {
                self.draft = false;
                self.active = i;
                self.sync(true);
                self.layout(true)?;
            }
            CloseActive | Escape if self.draft => emit(Select(self.active)),
            CloseAt(i) if self.draft && i == total => emit(Select(self.active)),
            Select(i) if self.draft && i == total => ui::focus(self.edit),
            CloseActive => emit(CloseAt(self.active)),
            Close(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    emit(CloseAt(i));
                }
            }
            CloseAt(i) if i < n => {
                self.tabs.remove(i);
                if self.tabs.is_empty() {
                    self.draft = false;
                }
                if i < self.active || self.active >= self.tabs.len() {
                    self.active = self.active.saturating_sub(1);
                }
                self.stopping = self.tabs.is_empty() && !self.creating;
                // Another VANTA window can keep the shared browser process alive.
                if self.stopping && self.check.is_none() && SetTimer(self.hwnd, 43, 2500, None) == 0
                {
                    emit(SharedProfile);
                }
                self.sync(!self.draft);
                self.layout(!self.draft)?;
                if self.tabs.is_empty() {
                    ui::focus(self.edit);
                    if !self.deferred.is_empty() {
                        self.activate_deferred(0)?;
                    }
                }
            }
            Exited(gen, pid) if gen == self.generation => {
                KillTimer(self.hwnd, 43);
                if self.tabs.iter().any(|t| t.pid != pid) {
                    return Ok(());
                }
                let unexpected = !self.tabs.is_empty();
                self.draft = false;
                self.tabs.clear();
                self.active = 0;
                self.env = None;
                self.stopping = false;
                self.generation += 1;
                self.sync(true);
                if let Some(c) = &mut self.check {
                    c.exited(pid)?;
                    emit(Quit);
                }
                if unexpected {
                    return Err("Процесс WebView2 неожиданно завершился".into());
                }
                self.pump()?;
            }
            SharedProfile if self.stopping && self.check.is_none() => {
                KillTimer(self.hwnd, 43);
                self.stopping = false;
                self.env = None;
                self.generation += 1;
                self.sync(false);
                self.pump()?;
            }
            Focus => ui::focus(self.edit),
            Escape => {
                self.sync(true);
                self.layout(true)?;
            }
            Go => {
                let url = destination(&ui::read(self.edit))
                    .ok_or("Введите адрес HTTP(S) или поисковый запрос")?;
                if self.draft {
                    emit(Open(url));
                } else if let Some(t) = self.tabs.get(self.active) {
                    t.navigate(&url)?;
                    self.layout(true)?;
                } else {
                    emit(Open(url));
                }
            }
            Back | Forward if n > 0 => {
                let v = &self.tabs[self.active].view;
                let mut can = windows::core::BOOL::default();
                if matches!(e, Back) {
                    v.CanGoBack(&mut can)?;
                    if can.as_bool() {
                        v.GoBack()?;
                    }
                } else {
                    v.CanGoForward(&mut can)?;
                    if can.as_bool() {
                        v.GoForward()?;
                    }
                }
            }
            Reload if n > 0 => self.tabs[self.active].view.Reload()?,
            Reload => self.sync(false),
            Layout => self.layout(false)?,
            WindowMoved if !self.draft && self.active < n => {
                self.tabs[self.active].controller.NotifyParentWindowPositionChanged()?;
            }
            Sample => {
                if let (Some(c), Some(env)) = (&mut self.check, &self.env) {
                    if c.visible_low && (n != 1 || !self.tabs[0].policy.low || IsIconic(self.hwnd) != 0) {
                        return Err("Visible LOW test conditions changed".into());
                    }
                    if c.pair
                        && (n != 2
                            || self.active != 1
                            || self.tabs[0].policy.low != (c.mode == memory::Mode::Blackout)
                            || self.tabs[1].policy.low)
                    {
                        return Err("Invalid background memory target".into());
                    }
                    if c.catalog {
                        if n != 1 || IsIconic(self.hwnd) != 0 || c.attempts >= 40 {
                            return Err("Spotify catalog not available".into());
                        }
                        c.attempts += 1;
                        if !c.pending_dom {
                            c.pending_dom = true;
                            self.tabs[0].check_catalog()?;
                        }
                    } else {
                        c.sample(self.hwnd, env)?;
                    }
                }
            }
            CatalogVisible(result) => {
                if let (Some(c), Some(env)) = (&mut self.check, &self.env) {
                    c.pending_dom = false;
                    if result? {
                        c.sample(self.hwnd, env)?;
                    }
                }
            }
            Quit => {
                if let Err(err) = self.save_session() {
                    self.info(&format!("Не удалось сохранить сессию. {err}"));
                }
                self.pending.clear();
                self.tabs.clear();
                self.env = None;
                DestroyWindow(self.hwnd);
            }
            _ => {}
        }
        Ok(())
    }
}

pub unsafe fn run(hwnd: HWND, edit: HWND, store: storage::Store, private: bool) -> io::Result<()> {
    let arg = std::env::args_os()
        .nth(1)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let check = check::Check::begin(&arg)?;
    if let Some(c) = &check {
        emit(Event::Open(c.url.clone()));
    } else if arg.starts_with("https://") || arg.starts_with("http://") || arg == "about:blank" {
        emit(Event::Open(arg.clone()));
    }
    let mut app = Browser {
        draft: false,
        mode: check
            .as_ref()
            .map(|c| c.mode)
            .unwrap_or_else(|| ui::BAR.with_borrow(|b| b.mode)),
        light: ui::BAR.with_borrow(|b| b.light),
        store,
        private,
        bookmarks: None,
        protected_sites: None,
        parked: vec![],
        deferred: vec![],
        radar: memory::Radar::default(),
        hwnd,
        edit,
        test_profile: check.is_some()
            || matches!(
                arg.as_ref(),
                "--test-window" | "--test-private" | "--test-ready"
            ),
        check,
        tabs: vec![],
        active: 0,
        env: None,
        com: false,
        starting: false,
        stopping: false,
        generation: 0,
        next: 0,
        pending: VecDeque::new(),
        creating: false,
    };
    if arg == "--test-ready" {
        app.begin_environment()
            .map_err(|e| io::Error::other(e.to_string()))?;
    }
    let mut msg = MSG::default();
    loop {
        while let Some(e) = EVENTS.with_borrow_mut(|q| q.pop_front()) {
            if IsWindow(hwnd) == 0 {
                break;
            }
            let init = matches!(
                e,
                Event::Ready(..)
                    | Event::Created(..)
                    | Event::Open(..)
                    | Event::Restore(..)
                    | Event::New
                    | Event::Popup(..)
            );
            if let Err(err) = app.handle(e) {
                if init {
                    app.starting = false;
                    app.creating = false;
                    app.pending.clear();
                    if app.tabs.is_empty() && !app.stopping {
                        app.env = None;
                        app.generation += 1;
                        KillTimer(hwnd, 44);
                    }
                    app.sync(false);
                }
                if let Some(c) = &mut app.check {
                    c.fail(&err.to_string());
                    emit(Event::Quit);
                } else {
                    let s: Vec<_> = format!("{err}\0").encode_utf16().collect();
                    MessageBoxW(hwnd, s.as_ptr(), w!("VANTA · WebView2"), MB_ICONERROR);
                }
            }
        }
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => return Err(io::Error::last_os_error()),
            0 => break,
            _ => {
                if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                    if shortcut(msg.wParam as u32) {
                        continue;
                    }
                    if msg.hwnd == edit {
                        match msg.wParam {
                            13 => {
                                emit(Event::Go);
                                continue;
                            }
                            27 => {
                                emit(Event::Escape);
                                continue;
                            }
                            65 if GetKeyState(17) < 0 => {
                                ui::focus(edit);
                                continue;
                            }
                            _ => {}
                        }
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    let com = app.com;
    drop(app);
    EVENTS.with_borrow_mut(|q| q.clear());
    if com {
        CoUninitialize();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for (s, url) in [
            (" example.org ", "https://example.org"),
            ("пример.рф/путь", "https://пример.рф/путь"),
            ("localhost:8000", "http://localhost:8000"),
            ("http://a.b", "http://a.b"),
            ("a + b", "https://duckduckgo.com/?q=a%20%2B%20b"),
            (
                "да & #",
                "https://duckduckgo.com/?q=%D0%B4%D0%B0%20%26%20%23",
            ),
        ] {
            assert_eq!(destination(s).as_deref(), Some(url));
        }
        for s in [
            "javascript:alert(1)",
            "file:///C:/",
            "data:text/html,x",
            "",
            "a\nb",
        ] {
            assert!(destination(s).is_none());
        }
    }
    #[test]
    fn active_tab_is_visible() {
        for i in 0..50 {
            let (start, _, count) = ui::slots(470, 50, i);
            assert!(i >= start && i < start + count);
        }
    }
}
