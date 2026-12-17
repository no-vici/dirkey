use crate::app::{App, InputMode, NewItemKind, MAX_TABS};
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetForegroundColor},
    terminal::{self, BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate},
};
use std::io::{self, BufWriter, Write};

pub fn render(app: &mut App, out: &mut BufWriter<io::Stdout>) -> io::Result<()> {
    let (cols, rows) = terminal::size()?;
    let cols = cols as usize;
    let rows = rows as usize;

    if rows < 3 {
        return Ok(());
    }

    let list_height = rows - 2;
    let active_idx = app.active_tab;
    let cur_cursor = app.tabs[active_idx].cursor;
    let dir_display = app.tabs[active_idx].current_dir.to_string_lossy().into_owned();

    queue!(out, BeginSynchronizedUpdate, MoveTo(0, 0), Clear(ClearType::CurrentLine))?;

    // 1. Thanh Tabs [1..8] + Đường dẫn hiện tại
    for (i, tab_item) in app.tabs.iter().enumerate().take(MAX_TABS) {
        if i == active_idx {
            queue!(
                out,
                SetAttribute(Attribute::Reverse),
                SetForegroundColor(Color::Cyan)
            )?;
            write!(out, " {} ", i + 1)?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        } else if tab_item.active {
            queue!(out, SetForegroundColor(Color::White))?;
            write!(out, " {} ", i + 1)?;
            queue!(out, ResetColor)?;
        } else {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            write!(out, " {} ", i + 1)?;
            queue!(out, ResetColor)?;
        }
    }
    write!(out, " ")?;
    queue!(out, SetAttribute(Attribute::Bold))?;
    let max_path_len = cols.saturating_sub(MAX_TABS * 3 + 2);
    let truncated_path: String = dir_display.chars().take(max_path_len).collect();
    write!(out, "{}", truncated_path)?;
    queue!(out, SetAttribute(Attribute::Reset))?;

    // 2. Danh sách file hoặc Menu Plugin
    let tab = &mut app.tabs[active_idx];
    tab.adjust_scroll(list_height);

    for row in 0..list_height {
        let y = (row + 1) as u16;
        queue!(out, MoveTo(0, y), Clear(ClearType::CurrentLine))?;

        if app.mode == InputMode::PluginSelect {
            let rows_avail = list_height.saturating_sub(1).max(1);
            if app.plugin_cursor < app.plugin_scroll {
                app.plugin_scroll = app.plugin_cursor;
            } else if app.plugin_cursor >= app.plugin_scroll + rows_avail {
                app.plugin_scroll = app.plugin_cursor + 1 - rows_avail;
            }
            if row == 0 {
                queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
                write!(out, "  Plugins ({}) - ~/.config/dirkey/plugins", app.plugins.len())?;
                queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
            } else if let Some((name, _)) = app.plugins.get(app.plugin_scroll + row - 1) {
                let idx = app.plugin_scroll + row - 1;
                let sel = idx == app.plugin_cursor;
                if sel {
                    queue!(out, SetAttribute(Attribute::Reverse))?;
                }
                let num = if idx < 9 { format!("[{}]", idx + 1) } else { "   ".to_string() };
                write!(out, " {} {} {}", if sel { ">" } else { " " }, num, name)?;
                if sel {
                    queue!(out, SetAttribute(Attribute::Reset))?;
                }
            } else if row == 1 && app.plugins.is_empty() {
                queue!(out, SetForegroundColor(Color::DarkGrey))?;
                write!(out, "  (No executable plugins found in ~/.config/dirkey/plugins)")?;
                queue!(out, ResetColor)?;
            }
            continue;
        }

        let entry_idx = tab.scroll_offset + row;
        if let Some(item) = tab.entries.get(entry_idx) {
            let is_hovered = entry_idx == tab.cursor;
            let is_marked = app.selection.contains(&item.path);

            if is_hovered {
                queue!(out, SetAttribute(Attribute::Reverse))?;
            }

            let is_exec = !item.is_dir && !item.is_symlink && (item.mode & 0o111 != 0);

            if is_marked {
                queue!(out, SetForegroundColor(Color::Yellow), SetAttribute(Attribute::Bold))?;
            } else if item.is_dir {
                queue!(out, SetForegroundColor(Color::Blue), SetAttribute(Attribute::Bold))?;
            } else if item.is_symlink {
                queue!(out, SetForegroundColor(Color::Cyan))?;
            } else if is_exec {
                queue!(out, SetForegroundColor(Color::Green), SetAttribute(Attribute::Bold))?;
            } else if let Some(ext_color) = extension_color(&item.name) {
                queue!(out, SetForegroundColor(ext_color))?;
            }

            let mark = if is_marked { "+" } else { " " };
            let cursor_char = if is_hovered { ">" } else { " " };
            let suffix = if item.is_dir {
                "/"
            } else if item.is_symlink {
                "@"
            } else if is_exec {
                "*"
            } else {
                ""
            };

            let display_line = if tab.disk_usage {
            let max_sz = tab.entries.iter().map(|e| e.size).max().unwrap_or(1).max(1);
            let filled = ((item.size as f64 / max_sz as f64) * 10.0).round() as usize;
            let bar = format!(
                "[{}{}] {:<7}",
                "█".repeat(filled.min(10)),
                "░".repeat(10usize.saturating_sub(filled.min(10))),
                crate::fs_ops::format_size(item.size)
            );
            let name_part = format!("{}{} {}{}", cursor_char, mark, sanitize_display(&item.name), suffix);
            let avail = cols.saturating_sub(bar.chars().count() + 1);
            let clipped_name: String = name_part.chars().take(avail).collect();
            let pad = avail.saturating_sub(clipped_name.chars().count());
            format!("{}{} {}", clipped_name, " ".repeat(pad), bar)
        } else if tab.detail_mode {
                let sz = if item.is_dir {
                    "  <DIR>".to_string()
                } else {
                    format!("{:>7}", crate::fs_ops::format_size(item.size))
                };
                let perm = crate::fs_ops::format_mode(item.mode, item.is_dir, item.is_symlink);
                let mtime = crate::fs_ops::format_mtime(item.modified);
                let meta_col = format!("{} {} {}", perm, mtime, sz);
                let name_part = format!("{}{} {}{}", cursor_char, mark, sanitize_display(&item.name), suffix);
                let avail = cols.saturating_sub(meta_col.len() + 1);
                let clipped_name: String = name_part.chars().take(avail).collect();
                let pad = avail.saturating_sub(clipped_name.chars().count());
                format!("{}{} {}", clipped_name, " ".repeat(pad), meta_col)
            } else {
                format!("{}{} {}{}", cursor_char, mark, sanitize_display(&item.name), suffix)
            };
            let clipped: String = display_line.chars().take(cols).collect();

            write!(out, "{}", clipped)?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
    }

    // 3. Thanh trạng thái hoặc Prompt nhập liệu
    if (app.mode == InputMode::FileInfo
        || app.mode == InputMode::Help
        || app.mode == InputMode::SelectionView)
        && cols >= 20
        && rows >= 8
    {
        let box_w = (cols.saturating_sub(12)).min(88);
        let box_h = (rows.saturating_sub(6)).min(app.file_info_lines.len() + 2).max(5);
        let start_x = ((cols - box_w) / 2) as u16;
        let start_y = ((rows - box_h) / 2) as u16;
        let inner_w = box_w.saturating_sub(4);
        let inner_h = box_h.saturating_sub(2);

        let title = match app.mode {
            InputMode::Help => "Dirkey Keybindings",
            InputMode::SelectionView => "Selection",
            _ => app.tabs[active_idx]
                .entries
                .get(cur_cursor)
                .map(|e| e.name.as_str())
                .unwrap_or("Info"),
        };
        let title_clipped: String = title.chars().take(inner_w.saturating_sub(2)).collect();
        let title_len = title_clipped.chars().count();
        let top_border = format!(
            "╭─ {} {}╮",
            title_clipped,
            "─".repeat(box_w.saturating_sub(5 + title_len))
        );
        queue!(out, MoveTo(start_x, start_y), SetForegroundColor(Color::Cyan))?;
        write!(out, "{}", top_border)?;
        queue!(out, ResetColor)?;

        for i in 0..inner_h {
            let line = app
                .file_info_lines
                .get(app.file_info_scroll + i)
                .map(|s| s.as_str())
                .unwrap_or("");
            let clipped: String = line.chars().take(inner_w).collect();
            let pad = inner_w.saturating_sub(clipped.chars().count());
            queue!(out, MoveTo(start_x, start_y + 1 + i as u16))?;
            write!(out, "│ {}{} │", clipped, " ".repeat(pad))?;
        }

        let bot_border = format!("╰{}╯", "─".repeat(box_w.saturating_sub(2)));
        queue!(out, MoveTo(start_x, start_y + 1 + inner_h as u16), SetForegroundColor(Color::Cyan))?;
        write!(out, "{}", bot_border)?;
        queue!(out, ResetColor)?;
    }

    let status_y = (rows - 1) as u16;
    queue!(out, MoveTo(0, status_y), Clear(ClearType::CurrentLine))?;

    let tab = &app.tabs[active_idx];
    let mut text_cursor_x: Option<u16> = None;
    match app.mode {
        InputMode::Filter => {
            queue!(out, SetForegroundColor(Color::Green), SetAttribute(Attribute::Bold))?;
            let line = format!("/{}", tab.filter_query);
            let clipped: String = line.chars().take(cols).collect();
            text_cursor_x = Some(clipped.chars().count() as u16);
            write!(out, "{}", clipped)?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::NewItemType => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            let line = "['f'ile]/'d'ir/'s'ym/'h'ard?";
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::NewItem => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            let prefix = match app.new_item_kind {
                NewItemKind::File => "File name: ",
                NewItemKind::Dir => "Dir name: ",
                NewItemKind::Symlink => "Symlink name: ",
                NewItemKind::Hardlink => "Hardlink name: ",
            };
            let line = format!("{}{}", prefix, app.input_buffer);
            let clipped: String = line.chars().take(cols).collect();
            text_cursor_x = Some(clipped.chars().count() as u16);
            write!(out, "{}", clipped)?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::Rename => {
            queue!(out, SetForegroundColor(Color::Yellow), SetAttribute(Attribute::Bold))?;
            let prefix = "Rename to: ";
            let line = format!("{}{}", prefix, app.input_buffer);
            let clipped: String = line.chars().take(cols).collect();
            let cur = prefix.chars().count() + app.input_cursor.min(app.input_buffer.chars().count());
            text_cursor_x = Some(cur.min(cols.saturating_sub(1)) as u16);
            write!(out, "{}", clipped)?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::ConfirmTrashScope => {
            queue!(out, SetForegroundColor(Color::Red), SetAttribute(Attribute::Bold))?;
            write!(out, "'c'urrent/'s'el?")?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::ConfirmTrash => {
            queue!(out, SetForegroundColor(Color::Red), SetAttribute(Attribute::Bold))?;
            let line = if app.trash_sel {
                format!("Move {} selected item(s) to Trash? (y/n)", app.selection.len())
            } else {
                "Move current item to Trash? (y/n)".to_string()
            };
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::ConfirmPermDelete => {
            queue!(out, SetForegroundColor(Color::Red), SetAttribute(Attribute::Bold))?;
            let count = if app.trash_sel { app.selection.len() } else { 1 };
            let line = format!("PERMANENTLY delete {} item(s)? (y/n)", count);
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::PasteConflict => {
            queue!(out, SetForegroundColor(Color::Yellow), SetAttribute(Attribute::Bold))?;
            let name = app
                .pending_paste
                .first()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let line = format!("Exists '{}': 'o'verwrite / 'r'ename / 's'kip?", name);
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::Bookmark => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            let keys: String = app
                .bookmarks
                .iter()
                .map(|(k, p)| format!("{}:{}", k, p.file_name().and_then(|n| n.to_str()).unwrap_or("/")))
                .collect::<Vec<_>>()
                .join("  ");
            let line = if keys.is_empty() {
                "No bookmarks (set DIRKEY_BMS)".to_string()
            } else {
                format!("Bookmark: {}", keys)
            };
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::AddBookmark => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            write!(out, "Add bookmark key (1 char, Esc to cancel): ")?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::ShellCmd => {
            queue!(out, SetForegroundColor(Color::Yellow), SetAttribute(Attribute::Bold))?;
            let line = format!(":{}", app.input_buffer);
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::OpenWithApp => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            let line = format!("Open with: {}", app.input_buffer);
            write!(out, "{}", line.chars().take(cols).collect::<String>())?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::OpenWithType => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            write!(out, "['g'ui] 'c'li?")?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::ArchiveAction => {
            queue!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold))?;
            write!(out, "['l's]/'o'pen/e'x'tract/'m'nt?")?;
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        InputMode::FileInfo => {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            write!(out, "q/Esc:close  Up/Down:scroll  n/j:next  p/k:prev")?;
            queue!(out, ResetColor)?;
        }
        InputMode::Help => {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            write!(out, "q/Esc/?:close  j/k or Up/Down:scroll")?;
            queue!(out, ResetColor)?;
        }
        InputMode::SelectionView => {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            write!(out, "q/Esc/V:close  j/k or Up/Down:scroll")?;
            queue!(out, ResetColor)?;
        }
        InputMode::PluginSelect => {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            write!(out, "j/k:move  Enter:run  1-9:quick  Esc:cancel")?;
            queue!(out, ResetColor)?;
        }
        InputMode::Normal => {
            queue!(out, SetForegroundColor(Color::DarkGrey))?;
            let counter = if tab.entries.is_empty() {
                "0/0".to_string()
            } else {
                format!("{}/{}", tab.cursor + 1, tab.entries.len())
            };
            let sel_info = if app.selection.is_empty() {
                String::new()
            } else {
                format!(" [{} sel]", app.selection.len())
            };
            let filter_info = if tab.filter_query.is_empty() {
                String::new()
            } else {
                format!(" [/{}]", tab.filter_query)
            };

            let left_footer = format!(
                "[{}{}{}] {} | n:new r/R:ren x:del ?:help q:quit",
                counter, sel_info, filter_info, tab.status_msg
            );
            let free_info = crate::fs_ops::free_disk_space(&tab.current_dir)
                .map(|s| format!("Free: {}", s))
                .unwrap_or_default();

            if !free_info.is_empty() && cols > free_info.len() + 2 {
                let max_left = cols - free_info.len() - 1;
                let clipped_left: String = left_footer.chars().take(max_left).collect();
                let pad = max_left.saturating_sub(clipped_left.chars().count()) + 1;
                write!(out, "{}{}{}", clipped_left, " ".repeat(pad), free_info)?;
            } else {
                let clipped_footer: String = left_footer.chars().take(cols).collect();
                write!(out, "{}", clipped_footer)?;
            }
            queue!(out, ResetColor)?;
        }
    }

    if let Some(cx) = text_cursor_x {
        queue!(out, MoveTo(cx, status_y), Show, SetCursorStyle::BlinkingBlock)?;
    } else {
        queue!(out, Hide)?;
    }

    queue!(out, EndSynchronizedUpdate)?;
    out.flush()
}

fn extension_color(name: &str) -> Option<Color> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    if ext == name.to_ascii_lowercase() {
        return None;
    }
    match ext.as_str() {
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" => Some(Color::Red),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "mp4" | "mkv" | "mp3" | "flac"
        | "wav" => Some(Color::Magenta),
        "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "go" | "lua" | "sh" | "zsh" | "fish"
        | "toml" | "yaml" | "yml" | "json" => Some(Color::Cyan),
        "pdf" | "md" | "txt" | "tex" | "doc" | "docx" | "epub" => Some(Color::Yellow),
        _ => None,
    }
}

fn sanitize_display(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
