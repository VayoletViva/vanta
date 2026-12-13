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

fn configure(profile: &std::path::Path, experiment: bool) -> std::io::Result<()> {
    let prefs = if !experiment {
        include_str!("../theme/user.js")
    } else {
        concat!(
            include_str!("../theme/user.js"),
            "\n",
            include_str!("../theme/lean.js")
        )
    };
    let chrome = profile.join("chrome");
    fs::create_dir_all(&chrome)?;
    let home = include_str!("../theme/home.css")
        .replace("VANTA_FOX", include_str!("../assets/logo.uri").trim());
    for (name, contents) in [
        (profile.join("user.js"), prefs),
        (
            chrome.join("userChrome.css"),
            include_str!("../theme/chrome.css"),
        ),
        (chrome.join("userContent.css"), home.as_str()),
    ] {
        let marker = "/* VANTA ECLIPSE managed */";
        match fs::read(&name) {
            Ok(old) if old == contents.as_bytes() || !old.starts_with(marker.as_bytes()) => {
                continue;
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let temp = name.with_extension("vanta.tmp");
        fs::write(&temp, contents)?;
        fs::rename(temp, name)?;
    }
    Ok(())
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
    if !testing || env::var_os("VANTA_CONTROL").is_none() {
        configure(
            &profile,
            testing && env::var_os("VANTA_FEED_TRIAL").is_some(),
        )?;
    }
    let page = match target.as_str() {
        "--home" => "about:home",
        "--google" if testing => "https://www.google.com/search?q=rust+programming+language&hl=en",
        "--blank" => "about:blank",
        "--example" => "https://example.com/",
        "--gemini" => "https://gemini.google.com/",
        "--spotify" => "https://open.spotify.com/",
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
