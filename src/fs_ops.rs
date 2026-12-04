use std::{
    cmp::Ordering,
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Name,
    Modified,
    Size,
    Extension,
}

impl SortMode {
    pub fn next(self) -> Self {
        match self {
            SortMode::Name => SortMode::Modified,
            SortMode::Modified => SortMode::Size,
            SortMode::Size => SortMode::Extension,
            SortMode::Extension => SortMode::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Name => "Name",
            SortMode::Modified => "Time",
            SortMode::Size => "Size",
            SortMode::Extension => "Ext",
        }
    }
}

#[derive(Clone)]
pub struct FileItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: u64,
    pub mode: u32,
}

pub fn format_mode(mode: u32, is_dir: bool, is_symlink: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_symlink {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    });
    let bits = [
        (0o400, 'r'), (0o200, 'w'), (0o100, 'x'),
        (0o040, 'r'), (0o020, 'w'), (0o010, 'x'),
        (0o004, 'r'), (0o002, 'w'), (0o001, 'x'),
    ];
    for (mask, ch) in bits {
        s.push(if mode & mask != 0 { ch } else { '-' });
    }
    s
}

pub fn format_mtime(secs: u64) -> String {
    if secs == 0 {
        return "---- -- -- --:--".to_string();
    }
    // Simple UTC-like calendar breakdown without external crates
    let days = secs / 86400;
    let rem = secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;

    let mut y = 1970u64;
    let mut d = days;
    loop {
        let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
        let ydays = if leap { 366 } else { 365 };
        if d < ydays {
            break;
        }
        d -= ydays;
        y += 1;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
    let mdays = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 1u64;
    for &md in &mdays {
        if d < md {
            break;
        }
        d -= md;
        m += 1;
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d + 1, hour, min)
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    if bytes < 1024 {
        return format!("{}B", bytes);
    }
    let mut size = bytes as f64;
    let mut idx = 0;
    while size >= 1024.0 && idx + 1 < UNITS.len() {
        size /= 1024.0;
        idx += 1;
    }
    format!("{:.1}{}", size, UNITS[idx])
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.bytes().peekable();
    let mut ib = b.bytes().peekable();

    while let (Some(&ca), Some(&cb)) = (ia.peek(), ib.peek()) {
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let mut na: u64 = 0;
            while let Some(&d) = ia.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                na = na.saturating_mul(10).saturating_add((d - b'0') as u64);
                ia.next();
            }
            let mut nb: u64 = 0;
            while let Some(&d) = ib.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                nb = nb.saturating_mul(10).saturating_add((d - b'0') as u64);
                ib.next();
            }
            match na.cmp(&nb) {
                Ordering::Equal => continue,
                ord => return ord,
            }
        } else {
            let la = ca.to_ascii_lowercase();
            let lb = cb.to_ascii_lowercase();
            match la.cmp(&lb) {
                Ordering::Equal => {
                    ia.next();
                    ib.next();
                }
                ord => return ord,
            }
        }
    }
    ia.peek().is_some().cmp(&ib.peek().is_some())
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(m) = fs::symlink_metadata(&p) {
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_dir() {
                    total = total.saturating_add(dir_size_bytes(&p));
                } else {
                    total = total.saturating_add(m.len());
                }
            }
        }
    }
    total
}

pub fn read_directory(
    dir: &Path,
    show_hidden: bool,
    sort_mode: SortMode,
    sort_reverse: bool,
) -> io::Result<Vec<FileItem>> {
    let read_dir = fs::read_dir(dir)?;
    let mut items = Vec::new();

    for entry in read_dir.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && file_name.starts_with('.') {
            continue;
        }

        let path = entry.path();
        let metadata = fs::symlink_metadata(&path);
        let (is_dir, is_symlink, size, modified, mode) = match metadata {
            Ok(m) => {
                let sym = m.file_type().is_symlink();
                let target_meta = if sym { fs::metadata(&path).ok() } else { None };
                let dir = target_meta.as_ref().map(|t| t.is_dir()).unwrap_or_else(|| m.is_dir());
                let sz = target_meta.as_ref().map(|t| t.len()).unwrap_or_else(|| m.len());
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let perm = m.permissions().mode();
                (dir, sym, sz, mtime, perm)
            }
            Err(_) => (false, false, 0, 0, 0),
        };

        items.push(FileItem {
            name: file_name,
            path,
            is_dir,
            is_symlink,
            size,
            modified,
            mode,
        });
    }

    items.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => {
            let ord = match sort_mode {
                SortMode::Name => natural_cmp(&a.name, &b.name),
                SortMode::Modified => b.modified.cmp(&a.modified).then_with(|| natural_cmp(&a.name, &b.name)),
                SortMode::Size => b.size.cmp(&a.size).then_with(|| natural_cmp(&a.name, &b.name)),
                SortMode::Extension => {
                    let ea = a.path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    let eb = b.path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    ea.to_ascii_lowercase()
                        .cmp(&eb.to_ascii_lowercase())
                        .then_with(|| natural_cmp(&a.name, &b.name))
                }
            };
            if sort_reverse { ord.reverse() } else { ord }
        }
    });

    Ok(items)
}

pub fn copy_recursive(src: &Path, dest: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dest.join(entry.file_name()))?;
        }
    } else {
        fs::copy(src, dest)?;
    }
    Ok(())
}

pub fn remove_recursive(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn move_to_trash(src: &Path) -> io::Result<()> {
    let home = env::var("HOME")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "HOME not set"))?;
    let home_path = PathBuf::from(home);

    let trash_dir = if cfg!(target_os = "macos") {
        home_path.join(".Trash")
    } else {
        let xdg_data = env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| home_path.join(".local/share"));
        xdg_data.join("Trash/files")
    };

    fs::create_dir_all(&trash_dir)?;

    let file_name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid file name"))?;
    let mut dest = trash_dir.join(file_name);

    if dest.exists() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let new_name = format!("{}_{}", file_name.to_string_lossy(), ts);
        dest = trash_dir.join(new_name);
    }

    fs::rename(src, &dest).or_else(|_| {
        copy_recursive(src, &dest)?;
        remove_recursive(src)
    })
}
