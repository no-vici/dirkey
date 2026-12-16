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
        let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
        let ydays = if leap { 366 } else { 365 };
        if d < ydays {
            break;
        }
        d -= ydays;
        y += 1;
    }
    let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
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

#[cfg(target_os = "macos")]
#[repr(C)]
struct StatVfs {
    f_bsize: std::os::raw::c_ulong,
    f_frsize: std::os::raw::c_ulong,
    f_blocks: u32,
    f_bfree: u32,
    f_bavail: u32,
    f_files: u32,
    f_ffree: u32,
    f_favail: u32,
    f_fsid: std::os::raw::c_ulong,
    f_flag: std::os::raw::c_ulong,
    f_namemax: std::os::raw::c_ulong,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct StatVfs {
    f_bsize: std::os::raw::c_ulong,
    f_frsize: std::os::raw::c_ulong,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_favail: u64,
    f_fsid: std::os::raw::c_ulong,
    #[cfg(target_pointer_width = "32")]
    __f_unused: std::os::raw::c_int,
    f_flag: std::os::raw::c_ulong,
    f_namemax: std::os::raw::c_ulong,
    __f_spare: [std::os::raw::c_int; 6],
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn free_disk_space(path: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut buf: StatVfs = unsafe { std::mem::zeroed() };
    unsafe extern "C" {
        fn statvfs(path: *const std::os::raw::c_char, buf: *mut StatVfs) -> std::os::raw::c_int;
    }
    let ret = unsafe { statvfs(c_path.as_ptr(), &mut buf) };
    if ret != 0 {
        return None;
    }
    let free_bytes = (buf.f_bavail as u64).saturating_mul(buf.f_frsize as u64);
    Some(format_size(free_bytes))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn free_disk_space(_path: &Path) -> Option<String> {
    None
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

fn is_virtual_or_system_dir(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if matches!(
        s.as_ref(),
        "/System" | "/Volumes" | "/dev" | "/proc" | "/sys" | "/private/var/vm"
    ) {
        return true;
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && matches!(name, ".Trashes" | ".Spotlight-V100" | ".fseventsd")
    {
        return true;
    }
    false
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    if is_virtual_or_system_dir(path) {
        return 0;
    }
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

pub fn canonicalize_with_nonexistent(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return c;
    }
    let mut cur = path.to_path_buf();
    let mut tail = Vec::new();
    while !cur.exists() && fs::symlink_metadata(&cur).is_err() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        } else {
            break;
        }
        if let Some(parent) = cur.parent() {
            if parent.as_os_str().is_empty() {
                break;
            }
            cur = parent.to_path_buf();
        } else {
            break;
        }
    }
    let mut base = fs::canonicalize(&cur).unwrap_or(cur);
    for comp in tail.into_iter().rev() {
        base.push(comp);
    }
    base
}

pub fn is_same_or_subpath(parent: &Path, child: &Path) -> bool {
    let p = canonicalize_with_nonexistent(parent);
    let c = canonicalize_with_nonexistent(child);
    c == p || c.starts_with(&p)
}

pub fn copy_recursive(src: &Path, dest: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        if fs::symlink_metadata(dest).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Destination already exists"));
        }
        let target = fs::read_link(src)?;
        return std::os::unix::fs::symlink(target, dest);
    }
    if meta.is_dir() {
        if is_same_or_subpath(src, dest) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Cannot copy a directory into itself",
            ));
        }
        if fs::symlink_metadata(dest).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Destination directory already exists"));
        }
        fs::create_dir(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dest.join(entry.file_name()))?;
        }
    } else {
        let mut src_f = fs::File::open(src)?;
        let mut dst_f = fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
        io::copy(&mut src_f, &mut dst_f)?;
        let _ = dst_f.set_permissions(meta.permissions());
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
    // 1. Prefer system trash tools if available
    if cfg!(target_os = "macos") {
        if let Ok(status) = std::process::Command::new("trash")
            .arg(src)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            && status.success() {
                return Ok(());
            }
    } else {
        if let Ok(status) = std::process::Command::new("trash-put")
            .arg(src)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            && status.success() {
                return Ok(());
            }
        if let Ok(status) = std::process::Command::new("gio")
            .args(["trash"])
            .arg(src)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            && status.success() {
                return Ok(());
            }
    }

    // 2. Built-in fallback
    let home = env::var("HOME")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "HOME not set"))?;
    let home_path = PathBuf::from(home);

    let file_name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid file name"))?;

    if cfg!(target_os = "macos") {
        let trash_dir = home_path.join(".Trash");
        fs::create_dir_all(&trash_dir)?;
        let base = file_name.to_string_lossy();
        let mut dest = trash_dir.join(file_name);
        let mut counter = 1usize;
        while fs::symlink_metadata(&dest).is_ok() {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            dest = trash_dir.join(format!("{}_{}_{}", base, ts, counter));
            counter += 1;
        }
        return fs::rename(src, &dest).or_else(|e| {
            if e.raw_os_error() == Some(18) {
                copy_recursive(src, &dest)?;
                remove_recursive(src)
            } else {
                Err(e)
            }
        });
    }

    // Linux FreeDesktop.org Trash Spec (~/.local/share/Trash/files + info/*.trashinfo)
    let xdg_data = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_path.join(".local/share"));
    let files_dir = xdg_data.join("Trash/files");
    let info_dir = xdg_data.join("Trash/info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    // Resolve parent directory without following a symlink at src itself
    let abs_src = match src.parent() {
        Some(p) if !p.as_os_str().is_empty() => {
            fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).join(file_name)
        }
        _ => env::current_dir().unwrap_or_else(|_| PathBuf::from("/")).join(file_name),
    };
    let base_name = file_name.to_string_lossy();
    let mut trashed_name = base_name.to_string();
    let mut dest = files_dir.join(&trashed_name);
    let mut info_file = info_dir.join(format!("{}.trashinfo", trashed_name));

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    use std::os::unix::ffi::OsStrExt;
    let encoded_path = encode_trash_path_bytes(abs_src.as_os_str().as_bytes());
    let deletion_date = format_iso8601_utc(now_secs);
    let trashinfo_content = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded_path, deletion_date
    );

    let mut counter = 1usize;
    loop {
        if fs::symlink_metadata(&dest).is_err() {
            match fs::OpenOptions::new().write(true).create_new(true).open(&info_file) {
                Ok(mut f) => {
                    use std::io::Write;
                    f.write_all(trashinfo_content.as_bytes())?;
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        trashed_name = format!("{}_{}", base_name, counter);
        dest = files_dir.join(&trashed_name);
        info_file = info_dir.join(format!("{}.trashinfo", trashed_name));
        counter += 1;
    }

    if let Err(e) = fs::rename(src, &dest).or_else(|e| {
        if e.raw_os_error() == Some(18) {
            copy_recursive(src, &dest)?;
            remove_recursive(src)
        } else {
            Err(e)
        }
    }) {
        let _ = fs::remove_file(&info_file);
        return Err(e);
    }

    Ok(())
}

fn encode_trash_path_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

fn format_iso8601_utc(secs: u64) -> String {
    let days = secs / 86400;
    let rem = secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let mut y = 1970u64;
    let mut d = days;
    loop {
        let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
        let ydays = if leap { 366 } else { 365 };
        if d < ydays {
            break;
        }
        d -= ydays;
        y += 1;
    }
    let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
    let mdays = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 1u64;
    for &md in &mdays {
        if d < md {
            break;
        }
        d -= md;
        m += 1;
    }
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", y, m, d + 1, hour, min, sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_natural_cmp() {
        assert_eq!(natural_cmp("file2.txt", "file10.txt"), Ordering::Less);
        assert_eq!(natural_cmp("chap10", "chap2"), Ordering::Greater);
    }

    #[test]
    fn test_copy_no_overwrite_and_symlink() {
        let tmp = env::temp_dir().join(format!("dirkey-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let src = tmp.join("a.txt");
        let dst = tmp.join("b.txt");
        fs::write(&src, b"hello").unwrap();
        fs::write(&dst, b"world").unwrap();

        let err = copy_recursive(&src, &dst).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dst).unwrap(), b"world");

        let broken_link = tmp.join("broken");
        std::os::unix::fs::symlink("/nonexistent/target", &broken_link).unwrap();
        let copied_link = tmp.join("broken_copy");
        copy_recursive(&broken_link, &copied_link).unwrap();
        assert!(fs::symlink_metadata(&copied_link).unwrap().file_type().is_symlink());

        let dir = tmp.join("d1");
        fs::create_dir_all(&dir).unwrap();
        let sub = dir.join("sub");
        let err_sub = copy_recursive(&dir, &sub).unwrap_err();
        assert_eq!(err_sub.kind(), io::ErrorKind::InvalidInput);

        // Copying via a symlink pointing inside src must also be rejected
        let sub_real = dir.join("inner");
        fs::create_dir_all(&sub_real).unwrap();
        let link_to_sub = tmp.join("link_to_inner");
        std::os::unix::fs::symlink(&sub_real, &link_to_sub).unwrap();
        let err_via_link = copy_recursive(&dir, &link_to_sub.join("nested")).unwrap_err();
        assert_eq!(err_via_link.kind(), io::ErrorKind::InvalidInput);

        // encode_trash_path_bytes must preserve raw bytes
        assert_eq!(encode_trash_path_bytes(b"/tmp/a b\xff"), "/tmp/a%20b%FF");

        let _ = fs::remove_dir_all(&tmp);
    }
}
