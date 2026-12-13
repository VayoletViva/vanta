//! Portable ECLIPSE entry point. Only benchmark mode accepts an external engine.
#![windows_subsystem = "windows"]
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, ExitCode},
};

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
}

fn main() -> ExitCode {
    let testing = env::args_os().nth(1).is_some_and(|s| s == "--test");
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if !testing {
                let title: Vec<_> = "VANTA ECLIPSE\0".encode_utf16().collect();
                let text: Vec<_> = format!("{error}\0").encode_utf16().collect();
                // Both UTF-16 buffers live through the synchronous call.
                unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10) };
            }
            ExitCode::FAILURE
        }
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1).peekable();
    let testing = args.peek().is_some_and(|s| s == "--test");
    if testing {
        args.next();
    }
    let target = args.next().unwrap_or_else(|| "--home".into());
    if args.next().is_some() {
        return Err("Only one scenario allowed".into());
    }
    let bundled = env::current_exe()?
        .with_file_name("runtime")
        .join("firefox.exe");
    let engine = if testing {
        env::var_os("VANTA_FIREFOX")
            .map(PathBuf::from)
            .unwrap_or(bundled)
    } else {
        bundled
    };
    if !engine.is_absolute() || !engine.is_file() || !engine.with_file_name("xul.dll").is_file() {
        return Err("Движок ECLIPSE не найден. Распакуйте весь архив VANTA-ECLIPSE вместе с папкой runtime.".into());
    }
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA missing")?)
        .join("VANTA")
        .join(if testing {
            "EclipseTest"
        } else {
            "EclipseStandalone"
        });
    let profile = root.join("Profile");
    fs::create_dir_all(&profile)?;
    let page = match target.as_str() {
        "--home" => {
            let file = root.join("index.html");
            fs::write(
                &file,
                concat!(
                    "<!doctype html><meta charset=utf-8><title>VANTA ECLIPSE</title>",
                    "<link rel=icon href='",
                    include_str!("../assets/logo.uri"),
                    "'>",
                    "<style>body{background:#080808;color:white;text-align:center;font:16px system-ui;margin:18vh auto}h1{letter-spacing:.16em}a{color:#3B82F6;margin:1em}p{color:#aaa}</style>",
                    "<img width=128 height=128 alt='' src='",
                    include_str!("../assets/logo.uri"),
                    "'>",
                    "<h1>VANTA ECLIPSE</h1><form action='https://duckduckgo.com/' method='get'>",
                    "<input name=q type=search placeholder='Поиск в DuckDuckGo' autofocus required>",
                    "<button>Найти</button></form><p>Gecko</p>",
                    "<a href='https://duckduckgo.com/'>DuckDuckGo</a><a href='https://gemini.google.com/'>Gemini</a><a href='https://open.spotify.com/'>Spotify</a>"
                ),
            )?;
            file
        }
        "--blank" => "about:blank".into(),
        "--example" => "https://example.com/".into(),
        "--gemini" => "https://gemini.google.com/".into(),
        "--spotify" => "https://open.spotify.com/".into(),
        _ => return Err("Expected [--test] --home|--blank|--example|--gemini|--spotify".into()),
    };
    let status = Command::new(engine)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW for any console subsystem child
        .args(["-wait-for-browser", "-no-remote", "-profile"])
        .arg(profile)
        .arg("-new-window")
        .arg(page)
        .status()?;
    if !status.success() {
        return Err(format!("ECLIPSE завершился с ошибкой ({status})").into());
    }
    Ok(())
}
