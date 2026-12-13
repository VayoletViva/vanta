// Process enumeration is shared by benchmark runs and on-demand Memory Radar.
use super::*;
use std::{fs::File, io::Write, time::Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8;
use windows::core::Interface;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

// GetProcessInfos explicitly excludes Crashpad. Add descendants of this
// test instance only, without including other apps using the same Runtime.
unsafe fn include_children(pids: &mut Vec<u32>) -> io::Result<()> {
    let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut edges = Vec::new();
    let mut ok = Process32FirstW(snapshot, &mut entry);
    while ok != 0 {
        edges.push((entry.th32ParentProcessID, entry.th32ProcessID));
        ok = Process32NextW(snapshot, &mut entry);
    }
    let error = GetLastError();
    CloseHandle(snapshot);
    if error != ERROR_NO_MORE_FILES {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let mut index = 0;
    while index < pids.len() {
        for &(parent, child) in &edges {
            if parent == pids[index] && child != 0 && !pids.contains(&child) {
                pids.push(child);
            }
        }
        index += 1;
    }
    Ok(())
}

pub struct Check {
    pub no_art: bool,
    pub catalog: bool,
    pub pending_dom: bool,
    pub attempts: usize,
    pub no_extensions: bool,
    pub visible_low: bool,
    pub extension: Option<u8>,
    pub mode: memory::Mode,
    pub pair: bool,
    pub url: String,
    file: File,
    start: Instant,
    samples: usize,
    loaded: bool,
    pid: u32,
}
type Outcome = Result<(), Box<dyn std::error::Error>>;
pub struct Snapshot {
    pub resident: usize,
    pub private: usize,
    pub ws: usize,
    pub pids: Vec<u32>,
}

impl Check {
    pub fn begin(arg: &str) -> io::Result<Option<Self>> {
        let Some(name) = arg.strip_prefix("--verify=") else {
            return Ok(None);
        };
        let Some((case, id)) = name.split_once('-') else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let url = match case {
            "duck" => browser::destination("rust programming language").unwrap(),
            _ => match case {
                "blank" | "plugin" => "about:blank",
                "example" => "https://example.com/",
                "gemini" => "https://gemini.google.com/",
                "spotify" | "spotifylow" | "spotifybare" | "spotifyboth" | "catalog" | "lite" => {
                    "https://open.spotify.com/"
                }
                "youtube" => "https://www.youtube.com/",
                "wiki" | "fast" | "low" => "https://en.wikipedia.org/wiki/Main_Page",
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
            .to_owned(),
        };
        let dir = engine::root()?.join("Checks");
        std::fs::create_dir_all(&dir)?;
        let file = File::create_new(dir.join(format!("{name}.tsv")))?;
        Ok(Some(Self {
            no_art: case == "lite",
            catalog: matches!(case, "catalog" | "lite"),
            pending_dom: false,
            attempts: 0,
            no_extensions: matches!(case, "spotifybare" | "spotifyboth"),
            visible_low: matches!(case, "spotifylow" | "spotifyboth"),
            extension: (case == "plugin").then_some(0),
            mode: match case {
                "fast" => memory::Mode::Overdrive,
                "low" => memory::Mode::Blackout,
                _ => memory::Mode::Balanced,
            },
            pair: matches!(case, "fast" | "low"),
            url,
            file,
            start: Instant::now(),
            samples: 0,
            loaded: false,
            pid: 0,
        }))
    }
    pub fn created(&mut self, pid: u32) -> io::Result<()> {
        self.pid = pid;
        writeln!(
            self.file,
            "controller\t{}\t{pid}",
            self.start.elapsed().as_millis()
        )
    }
    pub unsafe fn loaded(
        &mut self,
        hwnd: HWND,
        ok: bool,
        status: i32,
        error: i32,
    ) -> io::Result<()> {
        writeln!(
            self.file,
            "navigation\t{}\t{ok}\t{status}\t{error}",
            self.start.elapsed().as_millis()
        )?;
        if !self.loaded {
            self.loaded = true;
            if SetTimer(hwnd, 42, 1000, None) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
    pub unsafe fn sample(&mut self, hwnd: HWND, env: &engine::Environment) -> Outcome {
        let Snapshot {
            resident: private_ws,
            private,
            ws,
            pids,
        } = Self::read(env)?;
        if !pids.contains(&self.pid) {
            return Err("Browser PID missing".into());
        }
        writeln!(
            self.file,
            "sample\t{}\t{private_ws}\t{private}\t{ws}\t{pids:?}",
            self.start.elapsed().as_millis()
        )?;
        self.samples += 1;
        if self.samples == if self.catalog { 15 } else { 5 } {
            KillTimer(hwnd, 42);
            emit(Event::CloseAt(0));
            if self.pair {
                emit(Event::CloseAt(0));
            }
        }
        Ok(())
    }
    pub unsafe fn read(env: &engine::Environment) -> Result<Snapshot, Box<dyn std::error::Error>> {
        let list = env.cast::<ICoreWebView2Environment8>()?.GetProcessInfos()?;
        let mut count = 0;
        list.Count(&mut count)?;
        let mut pids = vec![GetCurrentProcessId()];
        for i in 0..count {
            let mut pid = 0;
            list.GetValueAtIndex(i)?.ProcessId(&mut pid)?;
            if pid > 0 {
                pids.push(pid as u32);
            }
        }
        include_children(&mut pids)?;
        pids.sort_unstable();
        pids.dedup();
        if pids.len() < 3 {
            return Err("Incomplete WebView2 process list".into());
        }
        let (mut private_ws, mut private, mut ws) = (0, 0, 0);
        for &pid in &pids {
            let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if h.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            let mut m = PROCESS_MEMORY_COUNTERS_EX2 {
                cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
                ..Default::default()
            };
            let ok = K32GetProcessMemoryInfo(h, (&raw mut m).cast(), m.cb);
            CloseHandle(h);
            if ok == 0 || m.PrivateWorkingSetSize == 0 || m.PrivateWorkingSetSize > m.WorkingSetSize
            {
                return Err(format!("No private WS for {pid}").into());
            }
            private_ws += m.PrivateWorkingSetSize;
            private += m.PrivateUsage;
            ws += m.WorkingSetSize;
        }
        Ok(Snapshot {
            resident: private_ws,
            private,
            ws,
            pids,
        })
    }
    pub fn exited(&mut self, pid: u32) -> io::Result<()> {
        writeln!(
            self.file,
            "exit\t{}\t{pid}",
            self.start.elapsed().as_millis()
        )
    }
    pub fn fail(&mut self, message: &str) {
        let _ = writeln!(self.file, "error\t{message}");
    }
}
