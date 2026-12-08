use crate::plugin;
use std::{
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
    time::Duration,
};

pub struct Previewer {
    fifo_path: PathBuf,
    tx: Option<SyncSender<PathBuf>>,
    last_sent: Option<PathBuf>,
}

impl Previewer {
    /// Initialize FIFO pipe and auto-open preview pane on WezTerm / Foot / tmux.
    pub fn start(initial_path: Option<&Path>) -> Result<Self, String> {
        let plugin_path = plugin::get_plugin_dir().join("preview-tui");
        if !plugin_path.is_file() {
            return Err("Missing ~/.config/dirkey/plugins/preview-tui".to_string());
        }

        let fifo_path = env::temp_dir().join(format!("dirkey-fifo-{}", std::process::id()));
        let _ = fs::remove_file(&fifo_path);

        let status = Command::new("mkfifo")
            .arg(&fifo_path)
            .status()
            .map_err(|e| format!("mkfifo failed: {}", e))?;
        if !status.success() {
            return Err("mkfifo returned non-zero".to_string());
        }

        if let Err(e) = spawn_preview_pane(&plugin_path, &fifo_path) {
            let _ = fs::remove_file(&fifo_path);
            return Err(e);
        }

        let (tx, rx) = mpsc::sync_channel::<PathBuf>(1);
        let fifo_clone = fifo_path.clone();

        #[cfg(target_os = "macos")]
        const O_NONBLOCK: i32 = 0x0004;
        #[cfg(not(target_os = "macos"))]
        const O_NONBLOCK: i32 = 0o4000;

        thread::spawn(move || {
            let mut opened = None;
            for _ in 0..150 {
                if let Ok(f) = fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(O_NONBLOCK)
                    .open(&fifo_clone)
                {
                    opened = Some(f);
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }

            if let Some(mut file) = opened {
                while let Ok(path) = rx.recv() {
                    let line = format!("{}\n", path.to_string_lossy());
                    loop {
                        match file.write_all(line.as_bytes()) {
                            Ok(()) => {
                                let _ = file.flush();
                                break;
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(10));
                            }
                            Err(_) => return,
                        }
                    }
                }
            }
        });

        let mut previewer = Self {
            fifo_path,
            tx: Some(tx),
            last_sent: None,
        };

        if let Some(p) = initial_path {
            previewer.notify(p);
        }

        Ok(previewer)
    }

    /// Send current hovered path to the preview pane whenever cursor moves.
    pub fn notify(&mut self, path: &Path) {
        if self.last_sent.as_deref() == Some(path) {
            return;
        }
        if let Some(tx) = &self.tx
            && tx.try_send(path.to_path_buf()).is_ok() {
                self.last_sent = Some(path.to_path_buf());
            }
    }
}

impl Drop for Previewer {
    fn drop(&mut self) {
        self.tx.take();
        let _ = fs::remove_file(&self.fifo_path);
    }
}

fn spawn_preview_pane(plugin_path: &Path, fifo_path: &Path) -> Result<(), String> {
    if env::var_os("WEZTERM_PANE").is_some() {
        let shell_cmd = format!(
            "env NNN_FIFO='{}' DIRKEY_FIFO='{}' '{}'",
            fifo_path.to_string_lossy(),
            fifo_path.to_string_lossy(),
            plugin_path.to_string_lossy()
        );
        let out = Command::new("wezterm")
            .args(["cli", "split-pane", "--right", "--percent", "50", "--", "sh", "-c"])
            .arg(&shell_cmd)
            .output()
            .map_err(|e| format!("WezTerm split failed: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("WezTerm split error: {}", err));
        }
        let _ = Command::new("wezterm")
            .args(["cli", "activate-pane-direction", "Left"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else if env::var_os("TMUX").is_some() {
        Command::new("tmux")
            .args(["split-window", "-h", "-p", "50"])
            .arg(plugin_path)
            .env("NNN_FIFO", fifo_path)
            .env("DIRKEY_FIFO", fifo_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("tmux split failed: {}", e))?;
    } else if env::var("TERM").unwrap_or_default().contains("foot")
        || env::var_os("WAYLAND_DISPLAY").is_some()
    {
        Command::new("foot")
            .args(["--app-id=dirkey-preview", "-e"])
            .arg(plugin_path)
            .env("NNN_FIFO", fifo_path)
            .env("DIRKEY_FIFO", fifo_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Foot launch failed: {}", e))?;
    } else {
        return Err("Unsupported terminal for auto-split (use WezTerm, Foot, or tmux)".to_string());
    }
    Ok(())
}
