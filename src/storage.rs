use std::{
    fs, io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum List {
    Bookmarks,
    History,
    Session,
}
impl List {
    fn name(self) -> &'static str {
        match self {
            Self::Bookmarks => "bookmarks.tsv",
            Self::History => "history.tsv",
            Self::Session => "session.tsv",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub url: String,
    pub title: String,
}
impl Page {
    pub fn new(url: &str, title: &str) -> Option<Self> {
        let authority = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?
            .split(['/', '?', '#'])
            .next()?;
        if authority.is_empty()
            || authority.contains('@')
            || url.len() > 8192
            || url.chars().any(char::is_control)
        {
            return None;
        }
        let title: String = title
            .chars()
            .filter(|c| !c.is_control())
            .take(128)
            .collect();
        Some(Self {
            url: url.into(),
            title,
        })
    }
    pub fn caption(&self) -> String {
        let host = self.url.split('/').nth(2).unwrap_or_default();
        let title: String = if self.title.is_empty() {
            &self.url
        } else {
            &self.title
        }
        .chars()
        .take(50)
        .collect();
        format!("{host}   ·   {title}").replace('&', "&&")
    }
}
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    if unsafe {
        MoveFileExW(
            wide(&temp).as_ptr(),
            wide(path).as_ptr(),
            MOVEFILE_REPLACE_EXISTING,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
pub struct Store(pub PathBuf);
#[derive(Default, Clone)]
pub struct ProtectedSites(Vec<String>);

// WebView2 reports canonical ASCII hosts. Ignore ports, paths and queries.
pub fn web_host(url: &str) -> Option<&str> {
    let authority = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?
        .split(['/', '?', '#'])
        .next()?;
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => authority,
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    valid_host(host).then_some(host)
}

fn valid_host(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|s| {
            !s.is_empty()
                && s.len() <= 63
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

impl ProtectedSites {
    pub fn contains(&self, url: &str) -> bool {
        !self.0.is_empty()
            && web_host(url).is_some_and(|host| self.0.iter().any(|h| h.eq_ignore_ascii_case(host)))
    }
    pub fn toggle(&mut self, host: &str, store: Option<&Store>) -> io::Result<()> {
        if !valid_host(host) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let mut next = self.0.clone();
        if let Some(i) = next.iter().position(|h| h.eq_ignore_ascii_case(host)) {
            next.swap_remove(i);
        } else {
            next.push(host.to_ascii_lowercase());
        }
        if let Some(s) = store {
            replace(&s.0.join("protected-sites.txt"), next.join("\n").as_bytes())?;
        }
        self.0 = next;
        Ok(())
    }
}

impl Store {
    pub fn protected_sites(&self) -> io::Result<ProtectedSites> {
        match fs::read_to_string(self.0.join("protected-sites.txt")) {
            Ok(text) => Ok(ProtectedSites(
                text.lines()
                    .filter(|h| valid_host(h))
                    .map(str::to_ascii_lowercase)
                    .collect(),
            )),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(ProtectedSites::default()),
            Err(e) => Err(e),
        }
    }
    pub fn load(&self, list: List) -> io::Result<Vec<Page>> {
        match fs::read_to_string(self.0.join(list.name())) {
            Ok(s) => Ok(s
                .lines()
                .filter_map(|line| {
                    let (url, title) = line.split_once('\t')?;
                    Page::new(url, title)
                })
                .collect()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, list: List, pages: &[Page]) -> io::Result<()> {
        let mut s = String::new();
        for p in pages {
            s.push_str(&p.url);
            s.push('\t');
            s.push_str(&p.title);
            s.push('\n');
        }
        replace(&self.0.join(list.name()), s.as_bytes())
    }
    pub fn record(&self, list: List, page: Page) -> io::Result<bool> {
        let mut pages = self.load(list)?;
        let before = pages.len();
        pages.retain(|old| old.url != page.url);
        let add = list != List::Bookmarks || before == pages.len();
        if add {
            pages.insert(0, page);
        }
        if list == List::History {
            pages.truncate(100);
        }
        self.save(list, &pages)?;
        Ok(add)
    }
    pub fn settings(&self) -> (bool, crate::memory::Mode) {
        let data = fs::read(self.0.join("appearance")).unwrap_or_default();
        let mode = data
            .get(1)
            .and_then(|i| crate::memory::Mode::ALL.get(*i as usize))
            .copied()
            .unwrap_or_default();
        (data.first() == Some(&1), mode)
    }
    pub fn preferences(&self, light: bool, mode: crate::memory::Mode) -> io::Result<()> {
        replace(&self.0.join("appearance"), &[light as u8, mode as u8])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protection_is_exact_and_private_changes_are_ephemeral() {
        let mut sites = ProtectedSites::default();
        sites.toggle("EXAMPLE.com", None).unwrap();
        assert!(sites.contains("https://example.com.:443/a?key=1"));
        for url in [
            "https://sub.example.com/",
            "https://example.com.evil/",
            "https://example.com@evil/",
            "file://example.com/",
            "https://example.com:bad/",
        ] {
            assert!(!sites.contains(url));
        }
        sites.toggle("example.com", None).unwrap();
        assert!(!sites.contains("http://example.com"));
    }
    #[test]
    fn safe_pages() {
        for url in [
            "file:///x",
            "https://user:secret@a.test/",
            "https://x/\n",
            "about:blank",
        ] {
            assert!(Page::new(url, "").is_none());
        }
        assert_eq!(Page::new("https://x/", "abc\tд\n").unwrap().title, "abcд");
    }
    #[test]
    fn round_trip() {
        let store = Store(std::env::temp_dir().join(format!(
                "vanta-store-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )));
        let page = Page::new("https://example.com/", "Заголовок").unwrap();
        for _ in 0..2 {
            store.record(List::History, page.clone()).unwrap();
        }
        assert_eq!(
            store.load(List::History).unwrap(),
            std::slice::from_ref(&page)
        );
        assert!(store.record(List::Bookmarks, page.clone()).unwrap());
        assert!(!store.record(List::Bookmarks, page.clone()).unwrap());
        assert!(store.load(List::Bookmarks).unwrap().is_empty());
        store
            .save(List::Session, &[page.clone(), page.clone()])
            .unwrap();
        assert_eq!(store.load(List::Session).unwrap().len(), 2);
        store.preferences(true, crate::memory::Mode::Eco).unwrap();
        assert_eq!(store.settings(), (true, crate::memory::Mode::Eco));
        let mut sites = store.protected_sites().unwrap();
        sites.toggle("example.com", Some(&store)).unwrap();
        assert!(store
            .protected_sites()
            .unwrap()
            .contains("https://example.com/"));
        for file in [
            "history.tsv",
            "bookmarks.tsv",
            "session.tsv",
            "appearance",
            "protected-sites.txt",
        ] {
            fs::remove_file(store.0.join(file)).unwrap();
        }
        fs::remove_dir(store.0).unwrap();
    }
}
