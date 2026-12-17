mod app;
mod fs_ops;
mod plugin;
mod preview;
mod ui;

use app::{App, InputMode, NewItemKind, MAX_TABS};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env, fs,
    io::{self, BufWriter, Write},
    path::PathBuf,
};

/// RAII Guard ensuring the terminal always returns to normal mode on exit or panic.
struct TerminalGuard;

impl TerminalGuard {
    fn new() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(e) = execute!(stdout, EnterAlternateScreen, Hide) {
            let _ = terminal::disable_raw_mode();
            return Err(e);
        }
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(stdout, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut stdout = io::stdout();
        let _ = execute!(stdout, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
        default_hook(info);
    }));
}

fn write_lastd(dir: &std::path::Path) {
    let lastd_path = env::var_os("DIRKEY_LASTD")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/dirkey/.lastd"))
        });

    if let Some(path) = lastd_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, dir.to_string_lossy().as_bytes());
    }
}

fn main() -> io::Result<()> {
    install_panic_hook();

    let mut args = env::args().skip(1);
    let mut picker_output: Option<String> = None;
    let mut start_dir_arg: Option<PathBuf> = None;
    let mut print_nul = false;
    let mut type_to_nav = false;
    while let Some(arg) = args.next() {
        if arg == "-p" {
            picker_output = Some(args.next().unwrap_or_else(|| "-".to_string()));
        } else if arg == "--print0" {
            print_nul = true;
        } else if arg == "-n" {
            type_to_nav = true;
        } else {
            let p = PathBuf::from(&arg);
            if p.is_dir() {
                start_dir_arg = Some(p);
            }
        }
    }

    let start_dir = start_dir_arg
        .or_else(|| env::current_dir().ok())
        .and_then(|p| fs::canonicalize(&p).ok().or(Some(p)))
        .unwrap_or_else(|| PathBuf::from("/"));

    let _guard = TerminalGuard::new()?;
    let mut out = BufWriter::new(io::stdout());
    let mut app = App::new(start_dir);
    app.picker_output = picker_output.clone();
    app.print_nul = print_nul;
    app.type_to_nav = type_to_nav;
    if type_to_nav {
        app.mode = InputMode::Filter;
    }
    let mut previewer: Option<preview::Previewer> = None;
    let mut last_dir_mtime = fs::metadata(&app.tabs[app.active_tab].current_dir)
        .and_then(|m| m.modified())
        .ok();

    let (du_tx, du_rx) = std::sync::mpsc::channel::<(std::path::PathBuf, std::path::PathBuf, u64)>();
    let mut du_in_flight: Option<std::path::PathBuf> = None;

    loop {
        while let Ok((dir, path, sz)) = du_rx.try_recv() {
            for tab in &mut app.tabs {
                if tab.current_dir == dir {
                    tab.apply_disk_usage_result(&dir, path.clone(), sz);
                }
            }
        }
        if app.tabs[app.active_tab].disk_usage {
            let cur_dir = app.tabs[app.active_tab].current_dir.clone();
            if du_in_flight.as_ref() != Some(&cur_dir) {
                let missing = app.tabs[app.active_tab].uncached_dirs();
                du_in_flight = Some(cur_dir.clone());
                if !missing.is_empty() {
                    let tx = du_tx.clone();
                    std::thread::spawn(move || {
                        for p in missing {
                            let sz = fs_ops::dir_size_bytes(&p);
                            if tx.send((cur_dir.clone(), p, sz)).is_err() {
                                break;
                            }
                        }
                    });
                }
            }
        } else {
            du_in_flight = None;
        }
        if let Some(prev) = &mut previewer {
            let tab = &app.tabs[app.active_tab];
            if let Some(item) = tab.entries.get(tab.cursor) {
                prev.notify(&item.path);
            }
        }
        ui::render(&mut app, &mut out)?;
        out.flush()?;

        if !event::poll(std::time::Duration::from_millis(100))? {
            let cur_dir = app.tabs[app.active_tab].current_dir.clone();
            let cur_mtime = fs::metadata(&cur_dir).and_then(|m| m.modified()).ok();
            if cur_mtime != last_dir_mtime {
                last_dir_mtime = cur_mtime;
                let tab = app.current();
                let keep = tab.entries.get(tab.cursor).map(|e| e.path.clone());
                tab.refresh();
                if let Some(p) = keep
                    && let Some(i) = tab.entries.iter().position(|e| e.path == p)
                {
                    tab.cursor = i;
                }
            }
            continue;
        }

        let mut should_quit = false;
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if handle_key(&mut app, key, &mut out, &mut previewer)? {
                    should_quit = true;
                }
            }
            Event::Resize(_, _) => {}
            _ => {}
        }

        if should_quit {
            break;
        }

        // Drain queued key-repeat events before re-rendering to prevent lag on long lists
        while event::poll(std::time::Duration::ZERO)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if handle_key(&mut app, key, &mut out, &mut previewer)? {
                        should_quit = true;
                        break;
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }

        if should_quit {
            break;
        }
    }

    drop(_guard);
    finish_picker(&app, picker_output)
}

fn finish_picker(app: &App, picker_output: Option<String>) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    if let Some(target) = picker_output {
        let picked: Vec<PathBuf> = if !app.selection.is_empty() {
            app.selection.iter().cloned().collect()
        } else if let Some(item) = app.tabs[app.active_tab].entries.get(app.tabs[app.active_tab].cursor) {
            vec![item.path.clone()]
        } else {
            Vec::new()
        };
        if !picked.is_empty() {
            let mut buf = Vec::new();
            let sep = if app.print_nul { b'\0' } else { b'\n' };
            for (i, p) in picked.iter().enumerate() {
                if i > 0 {
                    buf.push(sep);
                }
                buf.extend_from_slice(p.as_os_str().as_bytes());
            }
            buf.push(sep);
            if target == "-" {
                let mut stdout = io::stdout();
                stdout.write_all(&buf)?;
                stdout.flush()?;
            } else {
                fs::write(target, buf)?;
            }
        }
    }

    Ok(())
}

fn handle_key(
    app: &mut App,
    key: KeyEvent,
    out: &mut BufWriter<io::Stdout>,
    previewer: &mut Option<preview::Previewer>,
) -> io::Result<bool> {
    match app.mode {
        InputMode::Normal => handle_normal(app, key, out, previewer),
        InputMode::Filter => {
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('n') {
                app.type_to_nav = false;
                app.mode = InputMode::Normal;
                app.current().status_msg = "Type-to-nav: OFF".to_string();
                return Ok(false);
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('g') {
                let dir = app.tabs[app.active_tab].current_dir.clone();
                write_lastd(&dir);
                return Ok(true);
            }
            match key.code {
                KeyCode::Esc => {
                    if !app.current().filter_query.is_empty() {
                        app.current().filter_query.clear();
                        app.current().apply_filter();
                        if !app.type_to_nav {
                            app.mode = InputMode::Normal;
                        }
                    } else {
                        app.type_to_nav = false;
                        app.mode = InputMode::Normal;
                        app.current().status_msg = "Type-to-nav: OFF".to_string();
                    }
                }
                KeyCode::Enter => {
                    if app.type_to_nav {
                        app.enter_or_open(out)?;
                    } else {
                        app.mode = InputMode::Normal;
                    }
                }
                KeyCode::Up => app.current().move_up(),
                KeyCode::Down => app.current().move_down(),
                KeyCode::Left => {
                    if app.type_to_nav {
                        app.current().go_parent();
                    }
                }
                KeyCode::Right => {
                    if app.type_to_nav {
                        app.enter_or_open(out)?;
                    }
                }
                KeyCode::Backspace => {
                    if app.current().filter_query.is_empty() {
                        if app.type_to_nav {
                            app.current().go_parent();
                        }
                    } else {
                        app.current().filter_query.pop();
                        app.current().apply_filter();
                    }
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.current().filter_query.push(c);
                    app.current().apply_filter();
                    if app.type_to_nav {
                        let tab = &app.tabs[app.active_tab];
                        if tab.entries.len() == 1 && tab.entries[0].is_dir {
                            app.enter_or_open(out)?;
                        }
                    }
                }
                _ => {}
            }
            Ok(false)
        }
        InputMode::NewItemType => {
            match key.code {
                KeyCode::Esc => {
                    app.mode = InputMode::Normal;
                }
                KeyCode::Char('f') | KeyCode::Enter => {
                    app.new_item_kind = NewItemKind::File;
                    app.input_buffer.clear();
                    app.mode = InputMode::NewItem;
                }
                KeyCode::Char('d') => {
                    app.new_item_kind = NewItemKind::Dir;
                    app.input_buffer.clear();
                    app.mode = InputMode::NewItem;
                }
                KeyCode::Char('s') => {
                    app.new_item_kind = NewItemKind::Symlink;
                    app.input_buffer.clear();
                    app.mode = InputMode::NewItem;
                }
                KeyCode::Char('h') => {
                    app.new_item_kind = NewItemKind::Hardlink;
                    app.input_buffer.clear();
                    app.mode = InputMode::NewItem;
                }
                _ => {
                    app.mode = InputMode::Normal;
                }
            }
            Ok(false)
        }
        InputMode::NewItem => {
            match key.code {
                KeyCode::Esc => {
                    app.input_buffer.clear();
                    app.mode = InputMode::Normal;
                }
                KeyCode::Enter => app.create_new_item(),
                KeyCode::Backspace => {
                    app.input_buffer.pop();
                }
                KeyCode::Char(c) => app.input_buffer.push(c),
                _ => {}
            }
            Ok(false)
        }
        InputMode::Rename => {
            match key.code {
                KeyCode::Esc => {
                    app.input_buffer.clear();
                    app.input_cursor = 0;
                    app.mode = InputMode::Normal;
                }
                KeyCode::Enter => app.rename_current_item(),
                code => handle_text_edit(&mut app.input_buffer, &mut app.input_cursor, code),
            }
            Ok(false)
        }
        InputMode::ConfirmTrashScope => {
            match key.code {
                KeyCode::Char('c') | KeyCode::Char('C') => {
                    app.trash_sel = false;
                    app.mode = InputMode::ConfirmTrash;
                }
                KeyCode::Char('s') | KeyCode::Char('S') => {
                    app.trash_sel = true;
                    app.mode = InputMode::ConfirmTrash;
                }
                _ => {
                    app.mode = InputMode::Normal;
                    app.current().status_msg = "Trash cancelled".to_string();
                }
            }
            Ok(false)
        }
        InputMode::ConfirmTrash => {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => app.trash_targets(),
                _ => {
                    app.mode = InputMode::Normal;
                    app.current().status_msg = "Trash cancelled".to_string();
                }
            }
            Ok(false)
        }
        InputMode::ConfirmPermDelete => {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => app.perm_delete_targets(),
                _ => {
                    app.mode = InputMode::Normal;
                    app.current().status_msg = "Delete cancelled".to_string();
                }
            }
            Ok(false)
        }
        InputMode::PasteConflict => {
            match key.code {
                KeyCode::Char('o') | KeyCode::Char('O') => app.resolve_paste_conflict('o'),
                KeyCode::Char('r') | KeyCode::Char('R') => app.resolve_paste_conflict('r'),
                KeyCode::Char('s') | KeyCode::Char('S') => app.resolve_paste_conflict('s'),
                KeyCode::Esc => {
                    app.pending_paste.clear();
                    app.mode = InputMode::Normal;
                    app.refresh_all_tabs();
                    app.current().status_msg = "Paste cancelled".to_string();
                }
                _ => {}
            }
            Ok(false)
        }
        InputMode::Bookmark => {
            app.mode = InputMode::Normal;
            if let KeyCode::Char(c) = key.code
                && let Some((_, dest)) = app.bookmarks.iter().find(|(k, _)| *k == c).cloned() {
                    if dest.is_dir() {
                        let tab = app.current();
                        tab.prev_dir = Some(tab.current_dir.clone());
                        tab.current_dir = dest;
                        tab.filter_query.clear();
                        tab.cursor = 0;
                        tab.scroll_offset = 0;
                        tab.refresh();
                    } else {
                        app.current().status_msg = format!("Bookmark '{}' not found", c);
                    }
                }
            Ok(false)
        }
        InputMode::AddBookmark => {
            app.mode = InputMode::Normal;
            if let KeyCode::Char(c) = key.code {
                app.add_bookmark(c);
            }
            Ok(false)
        }
        InputMode::ShellCmd => {
            match key.code {
                KeyCode::Esc => {
                    app.input_buffer.clear();
                    app.mode = InputMode::Normal;
                }
                KeyCode::Enter => {
                    let cmd = app.input_buffer.trim().to_string();
                    app.input_buffer.clear();
                    app.mode = InputMode::Normal;
                    if !cmd.is_empty() {
                        let dir = app.tabs[app.active_tab].current_dir.clone();
                        let hovered = app.tabs[app.active_tab]
                            .entries
                            .get(app.tabs[app.active_tab].cursor)
                            .map(|e| e.name.clone())
                            .unwrap_or_default();
                        let _ = execute!(out, Show, LeaveAlternateScreen);
                        let _ = terminal::disable_raw_mode();
                        let _ = std::process::Command::new("sh")
                            .arg("-c")
                            .arg(&cmd)
                            .env("dirkey", &hovered)
                            .env("nnn", &hovered)
                            .current_dir(&dir)
                            .status();
                        let _ = terminal::enable_raw_mode();
                        let _ = execute!(out, EnterAlternateScreen, Hide);
                        app.refresh_all_tabs();
                    }
                }
                KeyCode::Backspace => {
                    app.input_buffer.pop();
                }
                KeyCode::Char(c) => app.input_buffer.push(c),
                _ => {}
            }
            Ok(false)
        }
        InputMode::OpenWithApp => {
            match key.code {
                KeyCode::Esc => {
                    app.input_buffer.clear();
                    app.mode = InputMode::Normal;
                }
                KeyCode::Enter => {
                    if app.input_buffer.trim().is_empty() {
                        app.mode = InputMode::Normal;
                    } else {
                        app.mode = InputMode::OpenWithType;
                    }
                }
                KeyCode::Backspace => {
                    app.input_buffer.pop();
                }
                KeyCode::Char(c) => app.input_buffer.push(c),
                _ => {}
            }
            Ok(false)
        }
        InputMode::OpenWithType => {
            let cmd_name = app.input_buffer.trim().to_string();
            app.input_buffer.clear();
            app.mode = InputMode::Normal;
            if let Some(item) = app.tabs[app.active_tab]
                .entries
                .get(app.tabs[app.active_tab].cursor)
                .cloned()
            {
                match key.code {
                    KeyCode::Char('g') | KeyCode::Enter => {
                        if let Err(e) = std::process::Command::new(&cmd_name)
                            .arg(&item.path)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                        {
                            app.current().status_msg = format!("Open failed: {}", e);
                        }
                    }
                    KeyCode::Char('c') => {
                        let _ = execute!(out, Show, LeaveAlternateScreen);
                        let _ = terminal::disable_raw_mode();
                        let _ = std::process::Command::new(&cmd_name).arg(&item.path).status();
                        let _ = terminal::enable_raw_mode();
                        let _ = execute!(out, EnterAlternateScreen, Hide);
                        app.refresh_all_tabs();
                    }
                    _ => {}
                }
            }
            Ok(false)
        }
        InputMode::ArchiveAction => {
            app.mode = InputMode::Normal;
            let item = app.tabs[app.active_tab]
                .entries
                .get(app.tabs[app.active_tab].cursor)
                .cloned();
            if let Some(item) = item {
                let name = item.name.to_ascii_lowercase();
                let dir = app.tabs[app.active_tab].current_dir.clone();
                match key.code {
                    KeyCode::Char('l') | KeyCode::Enter => {
                        let cmd_str = if name.ends_with(".zip") {
                            "unzip -l \"$1\" | ${PAGER:-less}"
                        } else if name.ends_with(".7z") {
                            "7z l \"$1\" | ${PAGER:-less}"
                        } else if name.ends_with(".rar") {
                            "unrar l \"$1\" | ${PAGER:-less}"
                        } else {
                            "tar -tvf \"$1\" | ${PAGER:-less}"
                        };
                        let _ = execute!(out, Show, LeaveAlternateScreen);
                        let _ = terminal::disable_raw_mode();
                        let _ = std::process::Command::new("sh")
                            .arg("-c")
                            .arg(cmd_str)
                            .arg("sh")
                            .arg(&item.path)
                            .current_dir(&dir)
                            .status();
                        let _ = terminal::enable_raw_mode();
                        let _ = execute!(out, EnterAlternateScreen, Hide);
                    }
                    KeyCode::Char('o') => {
                        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                        let _ = std::process::Command::new(opener)
                            .arg(&item.path)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn();
                    }
                    KeyCode::Char('x') => {
                        let _ = execute!(out, Show, LeaveAlternateScreen);
                        let _ = terminal::disable_raw_mode();
                        let res = if name.ends_with(".zip") {
                            std::process::Command::new("unzip").arg("-q").arg(&item.path).current_dir(&dir).status()
                        } else if name.ends_with(".7z") {
                            std::process::Command::new("7z").arg("x").arg("-y").arg(&item.path).current_dir(&dir).status()
                        } else if name.ends_with(".rar") {
                            std::process::Command::new("unrar").arg("x").arg("-o+").arg(&item.path).current_dir(&dir).status()
                        } else {
                            std::process::Command::new("tar").arg("-xf").arg(&item.path).current_dir(&dir).status()
                        };
                        let _ = terminal::enable_raw_mode();
                        let _ = execute!(out, EnterAlternateScreen, Hide);
                        app.refresh_all_tabs();
                        app.current().status_msg = match res {
                            Ok(s) if s.success() => format!("Extracted: {}", item.name),
                            Ok(s) => format!("Extract exited with {}", s),
                            Err(e) => format!("Extract failed: {}", e),
                        };
                    }
                    KeyCode::Char('m') => {
                        app.current().status_msg = "Mount not supported (use extract 'x' or list 'l')".to_string();
                    }
                    _ => {}
                }
            }
            Ok(false)
        }
        InputMode::FileInfo => {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => {
                    app.mode = InputMode::Normal;
                }
                KeyCode::Down => {
                    if app.file_info_scroll + 1 < app.file_info_lines.len() {
                        app.file_info_scroll += 1;
                    }
                }
                KeyCode::Up => {
                    app.file_info_scroll = app.file_info_scroll.saturating_sub(1);
                }
                KeyCode::Char('n') | KeyCode::Char('j') => {
                    app.current().move_down();
                    app.open_file_info();
                }
                KeyCode::Char('p') | KeyCode::Char('k') => {
                    app.current().move_up();
                    app.open_file_info();
                }
                _ => {}
            }
            Ok(false)
        }
        InputMode::Help => {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Esc => {
                    app.mode = InputMode::Normal;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if app.file_info_scroll + 1 < app.file_info_lines.len() {
                        app.file_info_scroll += 1;
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    app.file_info_scroll = app.file_info_scroll.saturating_sub(1);
                }
                _ => {}
            }
            Ok(false)
        }
        InputMode::SelectionView => {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('V') | KeyCode::Esc => {
                    app.mode = InputMode::Normal;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if app.file_info_scroll + 1 < app.file_info_lines.len() {
                        app.file_info_scroll += 1;
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    app.file_info_scroll = app.file_info_scroll.saturating_sub(1);
                }
                _ => {}
            }
            Ok(false)
        }
        InputMode::PluginSelect => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    app.mode = InputMode::Normal;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    if app.plugin_cursor + 1 < app.plugins.len() {
                        app.plugin_cursor += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    app.plugin_cursor = app.plugin_cursor.saturating_sub(1);
                }
                KeyCode::Enter => {
                    if let Some((_, path)) = app.plugins.get(app.plugin_cursor).cloned() {
                        app.mode = InputMode::Normal;
                        app.run_plugin(&path, out)?;
                    } else {
                        app.mode = InputMode::Normal;
                    }
                }
                KeyCode::Char(c @ '1'..='9') => {
                    let idx = (c as usize) - ('1' as usize);
                    if let Some((_, path)) = app.plugins.get(idx).cloned() {
                        app.mode = InputMode::Normal;
                        app.run_plugin(&path, out)?;
                    } else {
                        app.mode = InputMode::Normal;
                    }
                }
                _ => {}
            }
            Ok(false)
        }
    }
}

fn handle_normal(
    app: &mut App,
    key: KeyEvent,
    out: &mut BufWriter<io::Stdout>,
    previewer: &mut Option<preview::Previewer>,
) -> io::Result<bool> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('g') => {
                let dir = app.tabs[app.active_tab].current_dir.clone();
                write_lastd(&dir);
                return Ok(true);
            }
            KeyCode::Char('a') => {
                app.selection.clear();
                app.current().status_msg = "Selection cleared".to_string();
                return Ok(false);
            }
            KeyCode::Char('x') => {
                if !app.selection.is_empty() {
                    app.mode = InputMode::ConfirmTrashScope;
                } else if !app.tabs[app.active_tab].entries.is_empty() {
                    app.trash_sel = false;
                    app.mode = InputMode::ConfirmTrash;
                }
                return Ok(false);
            }
            KeyCode::Char('d') => {
                let tab = app.current();
                let len = tab.entries.len();
                if len > 0 {
                    tab.cursor = (tab.cursor + 10).min(len - 1);
                }
                return Ok(false);
            }
            KeyCode::Char('u') => {
                let tab = app.current();
                tab.cursor = tab.cursor.saturating_sub(10);
                return Ok(false);
            }
            KeyCode::Char('l') => {
                let tab = app.current();
                let keep = tab.entries.get(tab.cursor).map(|e| e.path.clone());
                tab.status_msg.clear();
                tab.invalidate_size_cache();
                tab.refresh();
                if let Some(p) = keep
                    && let Some(i) = tab.entries.iter().position(|e| e.path == p)
                {
                    tab.cursor = i;
                }
                if !tab.status_msg.starts_with("Error:") {
                    tab.status_msg = "Refreshed".to_string();
                }
                return Ok(false);
            }
            KeyCode::Char('n') => {
                app.type_to_nav = !app.type_to_nav;
                if app.type_to_nav {
                    app.mode = InputMode::Filter;
                    app.current().status_msg = "Type-to-nav: ON".to_string();
                } else {
                    app.current().status_msg = "Type-to-nav: OFF".to_string();
                }
                return Ok(false);
            }
            KeyCode::Char('r') => {
                app.batch_rename(out)?;
                return Ok(false);
            }
            _ => {}
        }
    }

    match key.code {
        KeyCode::Char('q') if key.modifiers == KeyModifiers::NONE => {
            return Ok(app.close_active_tab());
        }
        KeyCode::Char('Q') => {
            let dir = app.tabs[app.active_tab].current_dir.clone();
            write_lastd(&dir);
            return Ok(true);
        }
        KeyCode::Char(c @ '1'..='8') => {
            let idx = (c as usize) - ('1' as usize);
            app.switch_to_tab(idx);
        }
        KeyCode::Tab => {
            app.switch_to_tab((app.active_tab + 1) % MAX_TABS);
        }
        KeyCode::BackTab => {
            app.switch_to_tab((app.active_tab + MAX_TABS - 1) % MAX_TABS);
        }
        KeyCode::Char('d') => {
            let tab = app.current();
            tab.detail_mode = !tab.detail_mode;
        }
        KeyCode::Char('t') => {
            let tab = app.current();
            tab.sort_mode = tab.sort_mode.next();
            let label = tab.sort_mode.label();
            tab.refresh();
            tab.status_msg = format!("Sort: {}", label);
        }
        KeyCode::Char('z') => {
            let tab = app.current();
            tab.sort_reverse = !tab.sort_reverse;
            let rev = tab.sort_reverse;
            tab.refresh();
            tab.status_msg = if rev { "Sort: reversed".to_string() } else { "Sort: normal".to_string() };
        }
        KeyCode::Char('S') => {
            let tab = app.current();
            tab.disk_usage = !tab.disk_usage;
            let on = tab.disk_usage;
            tab.refresh();
            tab.status_msg = if on { "Disk Usage: ON".to_string() } else { "Disk Usage: OFF".to_string() };
        }
        KeyCode::Char('m') => {
            let dir = app.tabs[app.active_tab].current_dir.clone();
            app.mark_dir = Some(dir.clone());
            app.current().status_msg = format!("Marked: {}", dir.display());
        }
        KeyCode::Char('\'') => {
            if let Some(dest) = app.mark_dir.clone() {
                if dest.is_dir() {
                    let tab = app.current();
                    tab.prev_dir = Some(tab.current_dir.clone());
                    tab.current_dir = dest;
                    tab.filter_query.clear();
                    tab.cursor = 0;
                    tab.scroll_offset = 0;
                    tab.refresh();
                }
            } else {
                app.current().status_msg = "No mark set (press m)".to_string();
            }
        }
        KeyCode::Char('b') => {
            app.mode = InputMode::Bookmark;
        }
        KeyCode::Char('B') => {
            app.mode = InputMode::AddBookmark;
        }
        KeyCode::Char('f') => {
            app.open_file_info();
        }
        KeyCode::Char('?') => {
            app.open_help();
        }
        KeyCode::Char('R') => {
            app.batch_rename(out)?;
        }
        KeyCode::Char('P') => {
            if previewer.is_some() {
                *previewer = None;
                app.current().status_msg = "Preview closed".to_string();
            } else {
                let hovered = app.tabs[app.active_tab]
                    .entries
                    .get(app.tabs[app.active_tab].cursor)
                    .map(|e| e.path.clone());
                match preview::Previewer::start(hovered.as_deref()) {
                    Ok(p) => {
                        *previewer = Some(p);
                        app.current().status_msg = "Preview started".to_string();
                    }
                    Err(e) => app.current().status_msg = e,
                }
            }
        }
        KeyCode::Char('c') => {
            app.duplicate_current();
        }
        KeyCode::Char('*') => {
            app.toggle_executable();
        }
        KeyCode::Char(':') => {
            app.input_buffer.clear();
            app.mode = InputMode::ShellCmd;
        }
        KeyCode::Char('X') => {
            if !app.selection.is_empty() {
                app.trash_sel = true;
                app.mode = InputMode::ConfirmPermDelete;
            } else if !app.tabs[app.active_tab].entries.is_empty() {
                app.trash_sel = false;
                app.mode = InputMode::ConfirmPermDelete;
            }
        }
        KeyCode::Char('y') => {
            let paths: Vec<String> = if !app.selection.is_empty() {
                app.selection
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect()
            } else if let Some(item) = app.tabs[app.active_tab]
                .entries
                .get(app.tabs[app.active_tab].cursor)
            {
                vec![item.path.to_string_lossy().into_owned()]
            } else {
                Vec::new()
            };
            if !paths.is_empty() {
                let text = paths.join("\n");
                let copied = ["wl-copy", "xclip -selection clipboard", "xsel -b", "pbcopy"]
                    .iter()
                    .any(|cmd| {
                        let mut parts = cmd.split_whitespace();
                        if let Some(bin) = parts.next()
                            && let Ok(mut child) = std::process::Command::new(bin)
                                .args(parts)
                                .stdin(std::process::Stdio::piped())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn()
                            {
                                if let Some(mut stdin) = child.stdin.take() {
                                    let _ = stdin.write_all(text.as_bytes());
                                }
                                return child.wait().map(|s| s.success()).unwrap_or(false);
                            }
                        false
                    });
                app.current().status_msg = if copied {
                    format!("Yanked {} path(s)", paths.len())
                } else {
                    "Clipboard tool not found (wl-copy/xclip/xsel/pbcopy)".to_string()
                };
            }
        }
        KeyCode::Char('j') | KeyCode::Down => app.current().move_down(),
        KeyCode::Char('k') | KeyCode::Up => app.current().move_up(),
        KeyCode::Char('h') | KeyCode::Left => app.current().go_parent(),
        KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter => app.enter_or_open(out)?,
        KeyCode::Char('e') => {
            if let Some(item) = app.tabs[app.active_tab]
                .entries
                .get(app.tabs[app.active_tab].cursor)
                .cloned()
                && !item.is_dir {
                    plugin::open_in_editor(out, &item.path)?;
                    app.current().refresh();
                }
        }
        KeyCode::Char('g') | KeyCode::Home => {
            app.current().cursor = 0;
        }
        KeyCode::Char('G') | KeyCode::End => {
            let len = app.current().entries.len();
            if len > 0 {
                app.current().cursor = len - 1;
            }
        }
        KeyCode::Char('~') => {
            if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
                let tab = app.current();
                tab.prev_dir = Some(tab.current_dir.clone());
                tab.current_dir = home;
                tab.filter_query.clear();
                tab.cursor = 0;
                tab.scroll_offset = 0;
                tab.refresh();
            }
        }
        KeyCode::Char('-') => {
            let tab = app.current();
            if let Some(prev) = tab.prev_dir.take() {
                tab.prev_dir = Some(tab.current_dir.clone());
                tab.current_dir = prev;
                tab.filter_query.clear();
                tab.cursor = 0;
                tab.scroll_offset = 0;
                tab.refresh();
            }
        }
        KeyCode::Char('o') => {
            if !app.tabs[app.active_tab].entries.is_empty() {
                app.input_buffer.clear();
                app.mode = InputMode::OpenWithApp;
            }
        }
        KeyCode::Char('O') => {
            let dir = app.tabs[app.active_tab].current_dir.clone();
            let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
            match std::process::Command::new(opener).arg(&dir).spawn() {
                Ok(_) => {
                    app.current().status_msg = format!("Opened in file manager: {}", dir.display());
                }
                Err(e) => {
                    app.current().status_msg = format!("Open failed: {}", e);
                }
            }
        }
        KeyCode::Char('!') => {
            let dir = app.tabs[app.active_tab].current_dir.clone();
            let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
            let _ = execute!(out, Show, LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
            let _ = std::process::Command::new(&shell).current_dir(&dir).status();
            let _ = terminal::enable_raw_mode();
            let _ = execute!(out, EnterAlternateScreen, Hide);
            app.current().refresh();
        }
        KeyCode::Char('J') => {
            let custom_cmd = env::var("DIRKEY_JUMP_CMD")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let is_default_jkey = custom_cmd.is_none();

            let _ = execute!(out, Show, LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
            let output = match custom_cmd {
                Some(ref cmd) => std::process::Command::new("/bin/sh")
                    .args(["-c", cmd])
                    .stdin(std::process::Stdio::inherit())
                    .stderr(std::process::Stdio::inherit())
                    .output(),
                None => std::process::Command::new("jkey")
                    .args(["query", "-i"])
                    .stdin(std::process::Stdio::inherit())
                    .stderr(std::process::Stdio::inherit())
                    .output(),
            };
            let _ = terminal::enable_raw_mode();
            let _ = execute!(out, EnterAlternateScreen, Hide);

            match output {
                Ok(res) if res.status.success() => {
                    let selected = String::from_utf8_lossy(&res.stdout).trim().to_string();
                    if !selected.is_empty() {
                        let dest = PathBuf::from(&selected);
                        if dest.is_dir() {
                            let tab = app.current();
                            tab.prev_dir = Some(tab.current_dir.clone());
                            tab.current_dir = dest.clone();
                            tab.filter_query.clear();
                            tab.cursor = 0;
                            tab.scroll_offset = 0;
                            tab.refresh();
                            if is_default_jkey {
                                let _ = std::process::Command::new("jkey")
                                    .arg("add")
                                    .arg(&dest)
                                    .stdin(std::process::Stdio::null())
                                    .stdout(std::process::Stdio::null())
                                    .stderr(std::process::Stdio::null())
                                    .spawn();
                            }
                        } else {
                            app.current().status_msg = format!("Not a directory: {}", selected);
                        }
                    }
                }
                Ok(_) => {
                    app.current().refresh();
                }
                Err(e) => {
                    app.current().status_msg = format!("Jump failed: {}", e);
                }
            }
        }
        KeyCode::Char('.') => {
            let tab = app.current();
            tab.show_hidden = !tab.show_hidden;
            tab.refresh();
        }
        KeyCode::Char('/') => {
            app.mode = InputMode::Filter;
        }
        KeyCode::Char(' ') => app.toggle_select(),
        KeyCode::Char('M') => app.select_range(),
        KeyCode::Char('V') => app.open_selection_viewer(),
        KeyCode::Char('a') => {
            let paths: Vec<PathBuf> = app.tabs[app.active_tab]
                .entries
                .iter()
                .map(|e| e.path.clone())
                .collect();
            for p in paths {
                app.selection.insert(p);
            }
            app.current().status_msg = format!("Selected {} item(s)", app.selection.len());
        }
        KeyCode::Char('A') => {
            let paths: Vec<PathBuf> = app.tabs[app.active_tab]
                .entries
                .iter()
                .map(|e| e.path.clone())
                .collect();
            for p in paths {
                if !app.selection.remove(&p) {
                    app.selection.insert(p);
                }
            }
            app.current().status_msg = format!("Selected {} item(s)", app.selection.len());
        }
        KeyCode::Char('n') => {
            app.input_buffer.clear();
            app.mode = InputMode::NewItemType;
        }
        KeyCode::Char('r') => {
            if let Some(item) = app.tabs[app.active_tab]
                .entries
                .get(app.tabs[app.active_tab].cursor)
                .cloned()
            {
                app.input_cursor = item.name.chars().count();
                app.input_buffer = item.name;
                app.mode = InputMode::Rename;
            }
        }
        KeyCode::Char('x') => {
            if !app.selection.is_empty() {
                app.mode = InputMode::ConfirmTrashScope;
            } else if !app.tabs[app.active_tab].entries.is_empty() {
                app.trash_sel = false;
                app.mode = InputMode::ConfirmTrash;
            }
        }
        KeyCode::Char('p') => app.paste_selection(false),
        KeyCode::Char('v') => app.paste_selection(true),
        KeyCode::Char('u') => app.undo_last_action(),
        KeyCode::Char(';') => {
            app.plugins = plugin::load_plugins();
            if app.plugins.is_empty() {
                app.current().status_msg =
                    "No plugins found in ~/.config/dirkey/plugins".to_string();
            } else {
                app.plugin_cursor = 0;
                app.plugin_scroll = 0;
                app.mode = InputMode::PluginSelect;
            }
        }
        _ => {}
    }

    Ok(false)
}

fn handle_text_edit(buf: &mut String, cursor: &mut usize, code: KeyCode) {
    let char_len = buf.chars().count();
    *cursor = (*cursor).min(char_len);
    match code {
        KeyCode::Left => *cursor = cursor.saturating_sub(1),
        KeyCode::Right => {
            if *cursor < char_len {
                *cursor += 1;
            }
        }
        KeyCode::Home => *cursor = 0,
        KeyCode::End => *cursor = char_len,
        KeyCode::Backspace => {
            if *cursor > 0 {
                let byte_idx = buf
                    .char_indices()
                    .nth(*cursor - 1)
                    .map(|(i, _)| i)
                    .unwrap_or(buf.len());
                buf.remove(byte_idx);
                *cursor -= 1;
            }
        }
        KeyCode::Delete => {
            if *cursor < char_len {
                let byte_idx = buf
                    .char_indices()
                    .nth(*cursor)
                    .map(|(i, _)| i)
                    .unwrap_or(buf.len());
                buf.remove(byte_idx);
            }
        }
        KeyCode::Char(c) => {
            let byte_idx = buf
                .char_indices()
                .nth(*cursor)
                .map(|(i, _)| i)
                .unwrap_or(buf.len());
            buf.insert(byte_idx, c);
            *cursor += 1;
        }
        _ => {}
    }
}
