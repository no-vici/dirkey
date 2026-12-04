use crossterm::{
    cursor::{Hide, Show},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, BufWriter},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub fn get_plugin_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("dirkey").join("plugins")
    } else if let Ok(home) = env::var("HOME") {
        PathBuf::from(home).join(".config").join("dirkey").join("plugins")
    } else {
        PathBuf::from("/tmp/dirkey/plugins")
    }
}

pub fn load_plugins() -> Vec<(String, PathBuf)> {
    let mut plugins = Vec::new();
    let plugin_dir = get_plugin_dir();
    let _ = fs::create_dir_all(&plugin_dir);

    if let Ok(entries) = fs::read_dir(&plugin_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let is_exec = fs::metadata(&path)
                    .map(|m| m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false);
                if is_exec {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    plugins.push((name, path));
                }
            }
        }
    }
    plugins.sort_by(|a, b| a.0.cmp(&b.0));
    plugins
}

pub fn open_in_editor(out: &mut BufWriter<io::Stdout>, file_path: &Path) -> io::Result<()> {
    let editor = env::var("EDITOR").unwrap_or_else(|_| "vi".to_string());

    execute!(out, Show, LeaveAlternateScreen)?;
    terminal::disable_raw_mode()?;

    let status = Command::new(&editor).arg(file_path).status();

    terminal::enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, Hide)?;

    if let Err(e) = status {
        eprintln!("Failed to launch {}: {}", editor, e);
    }
    Ok(())
}

/// Thực thi plugin chuẩn nnn, trả về Some(PathBuf) nếu plugin yêu cầu đổi thư mục (`0c<path>`)
pub fn execute_plugin(
    plugin_path: &Path,
    current_dir: &Path,
    hovered_name: Option<&str>,
    selection: &HashSet<PathBuf>,
    out: &mut BufWriter<io::Stdout>,
) -> io::Result<Option<PathBuf>> {
    use std::io::Read;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    // Private 0700 working dir per invocation
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let work_dir = env::temp_dir().join(format!("dirkey-{}-{}", std::process::id(), nonce));
    fs::DirBuilder::new().mode(0o700).create(&work_dir)?;
    let pipe_file = work_dir.join("pipe");
    let sel_file = work_dir.join("selection");

    let cleanup = |dir: &Path| {
        let _ = fs::remove_dir_all(dir);
    };

    // Real named pipe (nnn plugins check `[ -p "$NNN_PIPE" ]`)
    let mk = Command::new("mkfifo").arg("-m").arg("600").arg(&pipe_file).status();
    if !matches!(mk, Ok(s) if s.success()) {
        cleanup(&work_dir);
        return Err(io::Error::other("mkfifo failed"));
    }

    let mut sel_bytes = Vec::new();
    for p in selection {
        sel_bytes.extend_from_slice(p.as_os_str().as_bytes());
        sel_bytes.push(0);
    }
    if let Err(e) = fs::write(&sel_file, &sel_bytes) {
        cleanup(&work_dir);
        return Err(e);
    }

    // Reader thread: reads concurrently while plugin runs
    let reader_done = Arc::new(AtomicBool::new(false));
    let reader_done_clone = Arc::clone(&reader_done);
    let reader_path = pipe_file.clone();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Ok(mut f) = fs::File::open(&reader_path) {
            let _ = f.read_to_end(&mut buf);
        }
        reader_done_clone.store(true, Ordering::Release);
        buf
    });

    execute!(out, Show, LeaveAlternateScreen)?;
    terminal::disable_raw_mode()?;

    let mut cmd = Command::new(plugin_path);
    cmd.current_dir(current_dir)
        .env("NNN_PIPE", &pipe_file)
        .env("DIRKEY_PIPE", &pipe_file)
        .env("NNN_SEL", &sel_file)
        .env("DIRKEY_SEL", &sel_file);

    if let Some(name) = hovered_name
        && !name.is_empty() {
            cmd.arg(name);
        }

    let status = cmd.status();

    terminal::enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, Hide)?;

    // Unblock reader with O_NONBLOCK so open() never hangs even if reader already exited
    use std::os::unix::fs::OpenOptionsExt;
    #[cfg(target_os = "macos")]
    const O_NONBLOCK: i32 = 0x0004;
    #[cfg(not(target_os = "macos"))]
    const O_NONBLOCK: i32 = 0o4000;
    if !reader_done.load(Ordering::Acquire)
        && let Ok(w) = fs::OpenOptions::new()
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(&pipe_file)
    {
        drop(w);
    }
    let data = reader.join().unwrap_or_default();

    let mut target_dir = None;
    // Messages: <ctx><op><payload>, e.g. "0c/path" (cd). May be NUL/newline separated.
    for msg in data.split(|b| *b == 0 || *b == b'\n') {
        if msg.len() > 2 && msg[1] == b'c' {
            let p = PathBuf::from(std::ffi::OsStr::from_bytes(&msg[2..]));
            if p.is_dir() {
                target_dir = Some(p);
            }
        }
    }

    cleanup(&work_dir);
    status?;
    Ok(target_dir)
}
