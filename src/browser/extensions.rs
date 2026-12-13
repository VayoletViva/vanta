use super::*;
use webview2_com::{
    take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
};
use windows::core::{w, Error, Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::E_FAIL;

struct Item {
    key: &'static str,
    title: &'static str,
    description: &'static str,
    css: &'static str,
}
const STORE:[Item;4]=[
    Item{key:"links",title:"Заметные ссылки",description:"Подчёркивает ссылки и увеличивает расстояние до линии.",css:"a[href] { text-decoration-line:underline!important; text-underline-offset:3px!important; text-decoration-thickness:2px!important }"},
    Item{key:"reader",title:"Удобное чтение",description:"Увеличивает межстрочный интервал и ограничивает ширину текста статей.",css:"article p,main p { line-height:1.8!important; max-width:72ch!important; font-size:1.125rem!important }"},
    Item{key:"motion",title:"Меньше движения",description:"Сокращает CSS-анимации, переходы и отключает плавную прокрутку.",css:"*,*::before,*::after{animation-duration:.01ms!important;animation-iteration-count:1!important;transition-duration:.01ms!important;scroll-behavior:auto!important}"},
    Item{key:"focus",title:"Фокус клавиатуры",description:"Выделяет элемент при навигации клавишей Tab.",css:":focus-visible{outline:3px solid #8b5cf6!important;outline-offset:4px!important;box-shadow:0 0 0 4px white!important}"},
];

pub struct Installed {
    name: String,
    ext: ICoreWebView2BrowserExtension,
    enabled: bool,
}
fn extension_name(item: &Item) -> String {
    format!("VANTA / {}", item.title)
}
fn unpack(item: &Item, test: bool) -> io::Result<std::path::PathBuf> {
    let dir = engine::root()?
        .join(if test { "TestExtensions" } else { "Extensions" })
        .join(item.key);
    std::fs::create_dir_all(&dir)?;
    let manifest = format!(
        r#"{{
        "manifest_version":3,
        "name":"{}",
        "version":"1.0.0",
        "description":"{}",
        "content_scripts":[{{"matches":["https://*/*","http://*/*"],"css":["style.css"]}}]
    }}"#,
        extension_name(item),
        item.description
    );
    std::fs::write(dir.join("style.css"), item.css)?;
    std::fs::write(dir.join("manifest.json"), manifest)?;
    Ok(dir)
}

unsafe fn profile(tab: &Tab) -> Com<ICoreWebView2Profile7> {
    tab.view.cast::<ICoreWebView2_13>()?.Profile()?.cast()
}

pub unsafe fn query(tab: &Tab) -> Com<()> {
    let id = tab.id;
    profile(tab)?.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(
        Box::new(move |hr, list| {
            let read = || -> Com<Vec<Installed>> {
                hr?;
                let list = list.ok_or_else(|| Error::from(E_FAIL))?;
                let mut n = 0;
                list.Count(&mut n)?;
                let mut out = vec![];
                for i in 0..n {
                    let ext = list.GetValueAtIndex(i)?;
                    let mut raw = PWSTR::null();
                    let mut flag = BOOL::default();
                    ext.IsEnabled(&mut flag)?;
                    ext.Name(&mut raw)?;
                    out.push(Installed {
                        name: take_pwstr(raw),
                        ext,
                        enabled: flag.as_bool(),
                    });
                }
                Ok(out)
            };
            emit(Event::Catalog(id, read()));
            Ok(())
        }),
    ))
}

unsafe fn install(tab: &Tab, item: &Item, test: bool) -> Outcome {
    let path = unpack(item, test)?;
    profile(tab)?.AddBrowserExtension(
        &HSTRING::from(path.as_os_str()),
        &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |hr, ext| {
            emit(Event::ExtensionDone(hr.and_then(|_| {
                ext.map(|_| ()).ok_or_else(|| Error::from(E_FAIL))
            })));
            Ok(())
        })),
    )?;
    Ok(())
}

unsafe fn remove(ext: &ICoreWebView2BrowserExtension) -> Com<()> {
    ext.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
        |hr| {
            emit(Event::ExtensionDone(hr));
            Ok(())
        },
    )))
}

impl Browser {
    pub(super) unsafe fn catalog(&self, id: u64, installed: Vec<Installed>) -> Outcome {
        let Some(tab) = self.tabs.get(self.active).filter(|t| t.id == id) else {
            return Ok(());
        };
        let lookup = |item: &Item| installed.iter().find(|e| e.name == extension_name(item));
        let mut rows = vec![(0, "VANTA  ·  Расширения для сайтов".to_string())];
        for (i, item) in STORE.iter().enumerate() {
            let state = match lookup(item) {
                Some(e) if e.enabled => "Включено",
                Some(_) => "Отключено",
                None => "Установить…",
            };
            rows.push((i + 1, format!("{}\t{}", item.title, state)));
        }
        let choice = library::choose(self.hwnd, &rows);
        if choice == 0 {
            return Ok(());
        }
        let item = &STORE[choice - 1];
        if let Some(e) = lookup(item) {
            let options = vec![
                (0, item.title.into()),
                (
                    1,
                    if e.enabled {
                        "Отключить".into()
                    } else {
                        "Включить".into()
                    },
                ),
                (2, "Удалить из профиля".into()),
            ];
            match library::choose(self.hwnd, &options) {
                1 => e.ext.Enable(
                    !e.enabled,
                    &BrowserExtensionEnableCompletedHandler::create(Box::new(|hr| {
                        emit(Event::ExtensionDone(hr));
                        Ok(())
                    })),
                )?,
                2 => remove(&e.ext)?,
                _ => {}
            }
        } else {
            let message=format!("{}\n\n{}\n\nИзменяет оформление на всех HTTP- и HTTPS-сайтах обычного профиля. В составе только CSS, без JavaScript. Установить?\0",item.title,item.description);
            let text: Vec<_> = message.encode_utf16().collect();
            if MessageBoxW(
                self.hwnd,
                text.as_ptr(),
                windows_sys::core::w!("VANTA · Расширения"),
                MB_YESNO | MB_DEFBUTTON2,
            ) == IDYES
            {
                install(tab, item, self.test_profile)?;
            }
        }
        Ok(())
    }
}

// Smoke test on a separate profile. Verify an actual style change, then remove it.
pub unsafe fn try_install(tab: &Tab) -> Outcome {
    install(tab, &STORE[0], true)
}
pub unsafe fn check_style(tab: &Tab, ok: bool, status: i32, error: i32) -> Com<()> {
    tab.view.ExecuteScript(
        w!("getComputedStyle(document.querySelector('a[href]')).textUnderlineOffset"),
        &ExecuteScriptCompletedHandler::create(Box::new(move |hr, value| {
            emit(Event::Style(
                hr.map(|_| value == "\"3px\""),
                ok,
                status,
                error,
            ));
            Ok(())
        })),
    )
}
pub unsafe fn uninstall(items: &[Installed]) -> Outcome {
    let found = items
        .iter()
        .find(|e| e.name == extension_name(&STORE[0]))
        .ok_or("Extension not listed")?;
    remove(&found.ext)?;
    Ok(())
}
