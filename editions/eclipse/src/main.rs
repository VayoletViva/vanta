//! Isolated Firefox baseline. No access to the user's default browser profile.
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, ExitCode},
};

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1).peekable();
    let testing = args.peek().is_some_and(|s| s == "--test");
    if testing {
        args.next();
    }
    let target = args.next().unwrap_or_else(|| "--home".into());
    if args.next().is_some() {
        return Err("Only one scenario allowed".into());
    }
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA missing")?)
        .join("VANTA")
        .join(if testing { "EclipseTest" } else { "Eclipse" });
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
                    "<h1>VANTA ECLIPSE</h1><p>Gecko · отдельный профиль Firefox</p>",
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
    let firefox = env::var_os("VANTA_FIREFOX")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Mozilla Firefox\firefox.exe"));
    if !firefox.is_absolute() || !firefox.is_file() {
        return Err("Set VANTA_FIREFOX to the absolute path of a Firefox x64 executable".into());
    }
    let status = Command::new(firefox)
        .args(["-wait-for-browser", "-no-remote", "-profile"])
        .arg(profile)
        .arg("-new-window")
        .arg(page)
        .status()?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
