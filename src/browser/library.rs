use super::*;
use storage::{List, Page};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(super) unsafe fn choose(hwnd: HWND, entries: &[(usize, String)]) -> usize {
    let h = CreatePopupMenu();
    if h.is_null() {
        return 0;
    }
    for (id, s) in entries {
        let flags = if s.is_empty() {
            MF_SEPARATOR
        } else if *id == 0 {
            MF_GRAYED
        } else {
            MF_STRING
        };
        AppendMenuW(h, flags, *id, wide(s).as_ptr());
    }
    let mut p = POINT {
        x: 8,
        y: scale(44, GetDpiForWindow(hwnd)),
    };
    ClientToScreen(hwnd, &mut p);
    let result =
        TrackPopupMenu(h, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, hwnd, null()) as usize;
    DestroyMenu(h);
    result
}

impl Browser {
    pub(super) unsafe fn info(&self, text: &str) {
        MessageBoxW(self.hwnd, wide(text).as_ptr(), w!("VANTA"), MB_OK);
    }
    pub(super) unsafe fn library(&self) {
        let mut items = vec![
            (1, "Новая вкладка\tCtrl+T".into()),
            (2, "Новое окно".into()),
            (3, "Новое окно InPrivate\tCtrl+Shift+N".into()),
            (0, String::new()),
        ];
        if !self.private {
            if !self.tabs.is_empty() {
                items.push((4, "Добавить или убрать закладку\tCtrl+D".into()));
            }
            items.extend([
                (5, "Закладки\tCtrl+Shift+O".into()),
                (6, "История\tCtrl+H".into()),
                (7, "Восстановить сессию".into()),
                (13, "Расширения VANTA…\tCtrl+Shift+X".into()),
                (0, String::new()),
            ]);
        }
        if !self.tabs.is_empty() {
            items.extend([
                (8, "Загрузки вкладки\tCtrl+J".into()),
                (9, "Разрешения сайтов…".into()),
                (10, "Память и ресурсы\tCtrl+Shift+M".into()),
            ]);
        }
        items.extend([
            (11, "Режим и защита вкладки\tCtrl+Shift+B".into()),
            (
                12,
                if self.light {
                    "Тёмная тема".into()
                } else {
                    "Светлая тема".into()
                },
            ),
        ]);
        let event = match choose(self.hwnd, &items) {
            1 => Event::New,
            2 => Event::Window(false),
            3 => Event::Window(true),
            4 => Event::Bookmark,
            5 => Event::Pages(List::Bookmarks),
            6 => Event::Pages(List::History),
            7 => Event::Session,
            8 => Event::Downloads,
            9 => Event::Permissions,
            10 => Event::Radar,
            11 => Event::Menu,
            12 => Event::Theme,
            13 => Event::Extensions,
            _ => return,
        };
        emit(event)
    }
    pub(super) unsafe fn pages(&self, list: List) -> Outcome {
        let pages = self.store.load(list)?;
        if pages.is_empty() {
            self.info(if list == List::Bookmarks {
                "Закладок пока нет. Используйте Ctrl+D на открытой странице."
            } else {
                "История VANTA пуста."
            });
            return Ok(());
        }
        let mut first = 0;
        loop {
            let mut options = vec![];
            if first != 0 {
                options.push((1, "‹ Назад".into()));
            }
            for (i, page) in pages.iter().enumerate().skip(first).take(18) {
                options.push((i + 10, page.caption()));
            }
            if pages.len() > first + 18 {
                options.push((2, "Далее ›".into()));
            }
            if list == List::History {
                options.push((0, String::new()));
                options.push((3, "Очистить список истории VANTA…".into()));
            }
            match choose(self.hwnd, &options) {
                1 => first -= 18,
                2 => first += 18,
                3 => {
                    if MessageBoxW(self.hwnd,w!("Удалить список посещений VANTA? Данные WebView2, файлы cookie и закладки сохранятся."),w!("История"),MB_YESNO|MB_DEFBUTTON2)==IDYES{self.store.save(list,&[])?;}
                    break;
                }
                id if id >= 10 => {
                    emit(Event::Open(pages[id - 10].url.clone()));
                    break;
                }
                _ => break,
            }
        }
        Ok(())
    }
    pub(super) unsafe fn grants(&self, id: u64, result: Com<Vec<engine::Grant>>) -> Outcome {
        let Some(t) = self.tabs.get(self.active).filter(|t| t.id == id) else {
            return Ok(());
        };
        let grants = result?;
        if grants.is_empty() {
            self.info("Сохранённых разрешений сайтов нет.");
            return Ok(());
        }
        let mut items = vec![(0, "Выберите разрешение для сброса".into())];
        items.extend(grants.iter().enumerate().map(|(i, g)| (i + 1, g.label())));
        let choice = choose(self.hwnd, &items);
        if let Some(g) = choice.checked_sub(1).and_then(|i| grants.get(i)) {
            if MessageBoxW(
                self.hwnd,
                wide(&format!("Вернуть значение по умолчанию?\n{}", g.label())).as_ptr(),
                w!("Разрешения сайтов"),
                MB_YESNO | MB_DEFBUTTON2,
            ) == IDYES
            {
                t.reset(g)?;
            }
        }
        Ok(())
    }
    pub(super) fn favorite(&mut self) -> io::Result<()> {
        if self.private {
            return Ok(());
        }
        let page = self
            .tabs
            .get(self.active)
            .and_then(|t| Page::new(&t.url, &t.title))
            .ok_or(io::Error::other("Откройте страницу HTTP или HTTPS."))?;
        self.store.record(List::Bookmarks, page)?;
        self.bookmarks = None;
        Ok(())
    }
    pub(super) unsafe fn activate_deferred(&mut self, index: usize) -> Outcome {
        let (id, page) = &self.deferred[index];
        let id = *id;
        if !self.pending.iter().any(|r| r.restore == Some(id)) {
            self.request(page.url.clone(), None, false)?;
            self.pending.back_mut().unwrap().restore = Some(id);
        }
        Ok(())
    }
    pub(super) unsafe fn restore_session(&mut self) -> Outcome {
        let pages = self.store.load(List::Session)?;
        if pages.is_empty() {
            self.info("Нет сохранённых вкладок. Сессия сохраняется при закрытии окна с открытыми сайтами.");
            return Ok(());
        }
        if MessageBoxW(
            self.hwnd,
            wide(&format!(
                "Восстановить вкладки ({})? Первая загрузится сразу, остальные — при выборе.",
                pages.len()
            ))
            .as_ptr(),
            w!("VANTA"),
            MB_YESNO,
        ) == IDYES
        {
            let index = self.deferred.len();
            for page in pages {
                self.next += 1;
                self.deferred.push((self.next, page));
            }
            self.activate_deferred(index)?;
        }
        Ok(())
    }
    pub(super) fn save_session(&self) -> io::Result<()> {
        if self.private || self.check.is_some() {
            return Ok(());
        }
        let pages: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|t| Page::new(&t.url, &t.title))
            .chain(self.deferred.iter().map(|(_, page)| page.clone()))
            .collect();
        if !pages.is_empty() {
            self.store.save(List::Session, &pages)?;
        }
        Ok(())
    }
}
