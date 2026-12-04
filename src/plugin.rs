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
    let pid = std::process::id();
    let tmp_dir = env::temp_dir();
    let pipe_file = tmp_dir.join(format!("dirkey-pipe-{}", pid));
    let sel_file = tmp_dir.join(format!("dirkey-sel-{}", pid));

    let _ = fs::remove_file(&pipe_file);
    let _ = fs::write(&pipe_file, b"");

    let mut sel_bytes = Vec::new();
    for p in selection {
        sel_bytes.extend_from_slice(p.to_string_lossy().as_bytes());
        sel_bytes.push(0);
    }
    let _ = fs::write(&sel_file, &sel_bytes);

    execute!(out, Show, LeaveAlternateScreen)?;
    terminal::disable_raw_mode()?;

    let mut cmd = Command::new(plugin_path);
    cmd.current_dir(current_dir)
        .env("NNN_PIPE", &pipe_file)
        .env("DIRKEY_PIPE", &pipe_file)
        .env("NNN_SEL", &sel_file)
        .env("DIRKEY_SEL", &sel_file);

    if let Some(name) = hovered_name {
        if !name.is_empty() {
            cmd.arg(name);
        }
    }

    let status = cmd.status();

    terminal::enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, Hide)?;

    let mut target_dir = None;
    if let Ok(pipe_data) = fs::read_to_string(&pipe_file) {
        if let Some(new_path_str) = pipe_data.trim().strip_prefix("0c") {
            let new_path = PathBuf::from(new_path_str);
            if new_path.is_dir() {
                target_dir = Some(new_path);
            }
        }
    }

    let _ = fs::remove_file(&pipe_file);
    let _ = fs::write(&pipe_file, b"");
    let _ = fs::remove_file(&sel_file);

    status?;
    Ok(target_dir)
}
