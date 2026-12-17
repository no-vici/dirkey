use crate::{
    fs_ops::{self, FileItem, SortMode},
    plugin,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufWriter},
    path::{Path, PathBuf},
};

pub const MAX_TABS: usize = 8;

#[derive(PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filter,
    NewItemType,
    NewItem,
    Rename,
    ConfirmTrashScope,
    ConfirmTrash,
    ConfirmPermDelete,
    PasteConflict,
    Bookmark,
    AddBookmark,
    ShellCmd,
    OpenWithApp,
    OpenWithType,
    ArchiveAction,
    FileInfo,
    Help,
    SelectionView,
    PluginSelect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NewItemKind {
    File,
    Dir,
    Symlink,
    Hardlink,
}

pub struct TabContext {
    pub active: bool,
    pub current_dir: PathBuf,
    pub prev_dir: Option<PathBuf>,
    pub all_entries: Vec<FileItem>,
    pub entries: Vec<FileItem>,
    pub cursor: usize,
    pub scroll_offset: usize,
    pub show_hidden: bool,
    pub detail_mode: bool,
    pub disk_usage: bool,
    pub size_cache: HashMap<PathBuf, u64>,
    pub dir_history: HashMap<PathBuf, PathBuf>,
    pub sort_mode: SortMode,
    pub sort_reverse: bool,
    pub filter_query: String,
    pub status_msg: String,
}

impl TabContext {
    pub fn new(dir: PathBuf) -> Self {
        let show_hidden = std::env::var("DIRKEY_HIDDEN").is_ok_and(|v| v == "1" || v == "true");
        let detail_mode = std::env::var("DIRKEY_DETAIL").is_ok_and(|v| v == "1" || v == "true");
        let sort_reverse = std::env::var("DIRKEY_REVERSE").is_ok_and(|v| v == "1" || v == "true");
        let sort_mode = match std::env::var("DIRKEY_SORT").unwrap_or_default().to_ascii_lowercase().as_str() {
            "time" | "mtime" => SortMode::Modified,
            "size" => SortMode::Size,
            "ext" | "extension" => SortMode::Extension,
            _ => SortMode::Name,
        };
        let mut ctx = Self {
            active: false,
            current_dir: dir,
            prev_dir: None,
            all_entries: Vec::new(),
            entries: Vec::new(),
            cursor: 0,
            scroll_offset: 0,
            show_hidden,
            detail_mode,
            disk_usage: false,
            size_cache: HashMap::new(),
            dir_history: HashMap::new(),
            sort_mode,
            sort_reverse,
            filter_query: String::new(),
            status_msg: String::new(),
        };
        ctx.refresh();
        ctx
    }

    pub fn refresh(&mut self) {
        let sort = if self.disk_usage { SortMode::Size } else { self.sort_mode };
        match fs_ops::read_directory(&self.current_dir, self.show_hidden, sort, self.sort_reverse) {
            Ok(mut items) => {
                if self.disk_usage {
                    for item in &mut items {
                        if item.is_dir {
                            item.size = self.size_cache.get(&item.path).copied().unwrap_or(0);
                        }
                    }
                    items.sort_by_key(|a| std::cmp::Reverse(a.size));
                }
                self.all_entries = items;
                self.apply_filter();
            }
            Err(e) => {
                self.all_entries.clear();
                self.entries.clear();
                self.status_msg = format!("Error: {}", e);
            }
        }
    }

    pub fn invalidate_size_cache(&mut self) {
        self.size_cache.clear();
    }

    pub fn uncached_dirs(&self) -> Vec<PathBuf> {
        self.all_entries
            .iter()
            .filter(|item| item.is_dir && !self.size_cache.contains_key(&item.path))
            .map(|item| item.path.clone())
            .collect()
    }

    pub fn apply_disk_usage_result(&mut self, dir: &Path, path: PathBuf, size: u64) {
        self.size_cache.insert(path.clone(), size);
        if self.disk_usage && self.current_dir == dir {
            for item in &mut self.all_entries {
                if item.path == path {
                    item.size = size;
                    break;
                }
            }
            self.all_entries.sort_by_key(|a| std::cmp::Reverse(a.size));
            self.apply_filter();
        }
    }

    pub fn apply_filter(&mut self) {
        if self.filter_query.is_empty() {
            self.entries = self.all_entries.clone();
        } else {
            let (type_filter, ext_filter, name_query) = if self.filter_query == "d" {
                (Some('d'), None, "")
            } else if let Some(rest) = self.filter_query.strip_prefix("d ") {
                (Some('d'), None, rest)
            } else if self.filter_query == "f" {
                (Some('f'), None, "")
            } else if let Some(rest) = self.filter_query.strip_prefix("f ") {
                (Some('f'), None, rest)
            } else if self.filter_query == "l" {
                (Some('l'), None, "")
            } else if let Some(rest) = self.filter_query.strip_prefix("l ") {
                (Some('l'), None, rest)
            } else if let Some(rest) = self.filter_query.strip_prefix("e ") {
                let exts: Vec<String> = rest
                    .split(',')
                    .map(|s| s.trim().trim_start_matches('.').to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                (None, if exts.is_empty() { None } else { Some(exts) }, "")
            } else {
                (None, None, self.filter_query.as_str())
            };

            let has_upper = name_query.chars().any(|c| c.is_uppercase());
            let lower_q = if has_upper {
                String::new()
            } else {
                name_query.to_lowercase()
            };

            self.entries = self
                .all_entries
                .iter()
                .filter(|item| match type_filter {
                    Some('d') => item.is_dir,
                    Some('f') => !item.is_dir && !item.is_symlink,
                    Some('l') => item.is_symlink,
                    _ => true,
                })
                .filter(|item| {
                    if let Some(ref exts) = ext_filter {
                        !item.is_dir
                            && item
                                .path
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| exts.iter().any(|x| x == &e.to_lowercase()))
                                .unwrap_or(false)
                    } else {
                        true
                    }
                })
                .filter(|item| {
                    if name_query.is_empty() {
                        true
                    } else if has_upper {
                        item.name.contains(name_query)
                    } else {
                        item.name.to_lowercase().contains(&lower_q)
                    }
                })
                .cloned()
                .collect();
        }

        if self.cursor >= self.entries.len() {
            self.cursor = self.entries.len().saturating_sub(1);
        }
        self.scroll_offset = 0;
    }

    pub fn move_up(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        if self.cursor > 0 {
            self.cursor -= 1;
        } else {
            self.cursor = self.entries.len() - 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
        } else {
            self.cursor = 0;
        }
    }

    pub fn save_dir_cursor(&mut self) {
        if let Some(item) = self.entries.get(self.cursor) {
            self.dir_history
                .insert(self.current_dir.clone(), item.path.clone());
        }
    }

    pub fn restore_dir_cursor(&mut self) {
        if let Some(saved) = self.dir_history.get(&self.current_dir).cloned()
            && let Some(pos) = self.entries.iter().position(|e| e.path == saved)
        {
            self.cursor = pos;
        }
    }

    pub fn go_parent(&mut self) {
        if let Some(parent) = self.current_dir.parent().map(|p| p.to_path_buf()) {
            self.save_dir_cursor();
            let old_dir = self.current_dir.clone();
            self.prev_dir = Some(old_dir.clone());
            self.current_dir = parent;
            self.filter_query.clear();
            self.status_msg.clear();
            self.cursor = 0;
            self.scroll_offset = 0;
            self.refresh();

            if let Some(pos) = self.entries.iter().position(|e| e.path == old_dir) {
                self.cursor = pos;
            }
        }
    }

    pub fn adjust_scroll(&mut self, list_height: usize) {
        if list_height == 0 {
            return;
        }
        if self.cursor < self.scroll_offset {
            self.scroll_offset = self.cursor;
        } else if self.cursor >= self.scroll_offset + list_height {
            self.scroll_offset = self.cursor - list_height + 1;
        }
    }
}

pub struct UndoAction {
    pub src: PathBuf,
    pub dest: PathBuf,
}

pub struct App {
    pub tabs: Vec<TabContext>,
    pub active_tab: usize,
    pub mode: InputMode,
    pub new_item_kind: NewItemKind,
    pub trash_sel: bool,
    pub pending_paste: Vec<PathBuf>,
    pub paste_is_move: bool,
    pub paste_done: usize,
    pub input_buffer: String,
    pub input_cursor: usize,
    pub selection: HashSet<PathBuf>,
    pub plugins: Vec<(String, PathBuf)>,
    pub bookmarks: Vec<(char, PathBuf)>,
    pub picker_output: Option<String>,
    pub file_info_lines: Vec<String>,
    pub file_info_scroll: usize,
    pub plugin_cursor: usize,
    pub plugin_scroll: usize,
    pub mark_dir: Option<PathBuf>,
    pub select_anchor: Option<(usize, PathBuf, usize)>,
    pub print_nul: bool,
    pub type_to_nav: bool,
    pub undo_stack: Vec<UndoAction>,
}

impl App {
    pub fn new(start_dir: PathBuf) -> Self {
        let mut tabs = Vec::with_capacity(MAX_TABS);
        for i in 0..MAX_TABS {
            let mut tab = TabContext::new(start_dir.clone());
            tab.active = i == 0;
            tabs.push(tab);
        }
        Self {
            tabs,
            active_tab: 0,
            mode: InputMode::Normal,
            new_item_kind: NewItemKind::File,
            trash_sel: false,
            pending_paste: Vec::new(),
            paste_is_move: false,
            paste_done: 0,
            input_buffer: String::new(),
            input_cursor: 0,
            selection: HashSet::new(),
            plugins: Vec::new(),
            bookmarks: load_bookmarks(),
            picker_output: None,
            file_info_lines: Vec::new(),
            file_info_scroll: 0,
            plugin_cursor: 0,
            plugin_scroll: 0,
            mark_dir: None,
            select_anchor: None,
            print_nul: false,
            type_to_nav: false,
            undo_stack: Vec::new(),
        }
    }

    pub fn current(&mut self) -> &mut TabContext {
        &mut self.tabs[self.active_tab]
    }

    /// Closes the current tab and switches to the nearest active neighbor (left first, then right).
    /// Returns `true` if this was the last active tab (meaning the app should quit).
    pub fn close_active_tab(&mut self) -> bool {
        let active_count = self.tabs.iter().filter(|t| t.active).count();
        if active_count <= 1 {
            return true;
        }

        let closing_idx = self.active_tab;
        let next_idx = (0..closing_idx)
            .rev()
            .find(|&i| self.tabs[i].active)
            .or_else(|| ((closing_idx + 1)..MAX_TABS).find(|&i| self.tabs[i].active));

        if let Some(next) = next_idx {
            let fallback_dir = self.tabs[next].current_dir.clone();
            self.tabs[closing_idx] = TabContext::new(fallback_dir);
            self.active_tab = next;
            false
        } else {
            true
        }
    }

    pub fn switch_to_tab(&mut self, idx: usize) {
        if idx < MAX_TABS {
            if !self.tabs[idx].active {
                let inherit_dir = self.tabs[self.active_tab].current_dir.clone();
                self.tabs[idx] = TabContext::new(inherit_dir);
                self.tabs[idx].active = true;
            }
            self.active_tab = idx;
        }
    }

    pub fn refresh_all_tabs(&mut self) {
        for tab in &mut self.tabs {
            tab.refresh();
        }
    }

    pub fn toggle_select(&mut self) {
        let tab = &mut self.tabs[self.active_tab];
        if let Some(item) = tab.entries.get(tab.cursor).cloned() {
            self.select_anchor = Some((self.active_tab, tab.current_dir.clone(), tab.cursor));
            if !self.selection.remove(&item.path) {
                self.selection.insert(item.path);
            }
            tab.move_down();
        }
    }

    pub fn select_range(&mut self) {
        let tab = &self.tabs[self.active_tab];
        if tab.entries.is_empty() {
            return;
        }
        let anchor_idx = match &self.select_anchor {
            Some((t, dir, idx)) if *t == self.active_tab && *dir == tab.current_dir => *idx,
            _ => tab.cursor,
        };
        let len = tab.entries.len();
        let start = anchor_idx.min(tab.cursor).min(len - 1);
        let end = anchor_idx.max(tab.cursor).min(len - 1);
        for item in &tab.entries[start..=end] {
            self.selection.insert(item.path.clone());
        }
        self.current().status_msg = format!("Selected {} item(s)", self.selection.len());
    }

    pub fn open_selection_viewer(&mut self) {
        self.file_info_scroll = 0;
        let mut lines: Vec<String> = self
            .selection
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        lines.sort();
        if lines.is_empty() {
            lines.push("(Selection is empty)".to_string());
        }
        self.file_info_lines = lines;
        self.mode = InputMode::SelectionView;
    }

    pub fn enter_or_open(&mut self, out: &mut BufWriter<io::Stdout>) -> io::Result<()> {
        let item = match self.tabs[self.active_tab].entries.get(self.tabs[self.active_tab].cursor) {
            Some(it) => it.clone(),
            None => return Ok(()),
        };

        if item.is_dir {
            let tab = self.current();
            tab.save_dir_cursor();
            tab.prev_dir = Some(tab.current_dir.clone());
            tab.current_dir = item.path;
            tab.filter_query.clear();
            tab.status_msg.clear();
            tab.cursor = 0;
            tab.scroll_offset = 0;
            tab.refresh();
            tab.restore_dir_cursor();
        } else if is_archive(&item.path) {
            self.mode = InputMode::ArchiveAction;
        } else if is_non_text_file(&item.path) {
            let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
            if let Err(e) = std::process::Command::new(opener)
                .arg(&item.path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                self.current().status_msg = format!("Open failed: {}", e);
            }
        } else {
            plugin::open_in_editor(out, &item.path)?;
            self.current().refresh();
        }
        Ok(())
    }

    pub fn create_new_item(&mut self) {
        let name = self.input_buffer.trim().to_string();
        self.input_buffer.clear();
        self.mode = InputMode::Normal;

        if name.is_empty() {
            return;
        }

        let target = self.tabs[self.active_tab].current_dir.join(&name);
        let hovered_path = self.tabs[self.active_tab]
            .entries
            .get(self.tabs[self.active_tab].cursor)
            .map(|e| e.path.clone());

        let res = match self.new_item_kind {
            NewItemKind::Dir => fs::create_dir_all(&target),
            NewItemKind::File => {
                if name.ends_with('/') {
                    fs::create_dir_all(&target)
                } else {
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)
                        .map(|_| ())
                }
            }
            NewItemKind::Symlink => {
                if let Some(src) = hovered_path {
                    std::os::unix::fs::symlink(&src, &target)
                } else {
                    Err(io::Error::new(io::ErrorKind::NotFound, "No hovered target"))
                }
            }
            NewItemKind::Hardlink => {
                if let Some(src) = hovered_path {
                    fs::hard_link(&src, &target)
                } else {
                    Err(io::Error::new(io::ErrorKind::NotFound, "No hovered target"))
                }
            }
        };

        self.refresh_all_tabs();
        self.current().status_msg = match res {
            Ok(_) => format!("Created: {}", name),
            Err(e) => format!("Create failed: {}", e),
        };
    }

    pub fn rename_current_item(&mut self) {
        let new_name = self.input_buffer.trim().to_string();
        self.input_buffer.clear();
        self.mode = InputMode::Normal;

        if new_name.is_empty() {
            return;
        }

        let tab = &self.tabs[self.active_tab];
        let Some(item) = tab.entries.get(tab.cursor).cloned() else {
            return;
        };

        let dest = tab.current_dir.join(&new_name);
        if item.path == dest {
            return;
        }

        if fs::symlink_metadata(&dest).is_ok() {
            self.current().status_msg = format!("Rename failed: {} already exists", new_name);
            return;
        }

        match fs::rename(&item.path, &dest) {
            Ok(_) => {
                self.undo_stack.push(UndoAction {
                    src: item.path.clone(),
                    dest,
                });
                self.selection.remove(&item.path);
                self.refresh_all_tabs();
                self.current().status_msg = format!("Renamed to: {}", new_name);
            }
            Err(e) => {
                self.current().status_msg = format!("Rename failed: {}", e);
            }
        }
    }

    pub fn undo_last_action(&mut self) {
        let Some(action) = self.undo_stack.pop() else {
            self.current().status_msg = "Nothing to undo".to_string();
            return;
        };

        if fs::symlink_metadata(&action.src).is_ok() {
            self.current().status_msg = format!(
                "Undo failed: {} already exists",
                action.src.file_name().and_then(|n| n.to_str()).unwrap_or("target")
            );
            return;
        }

        let res = fs::rename(&action.dest, &action.src).or_else(|e| {
            if e.raw_os_error() == Some(18) {
                fs_ops::copy_recursive(&action.dest, &action.src)?;
                fs_ops::remove_recursive(&action.dest)
            } else {
                Err(e)
            }
        });

        match res {
            Ok(_) => {
                self.refresh_all_tabs();
                let name = action.src.file_name().and_then(|n| n.to_str()).unwrap_or("item");
                self.current().status_msg = format!("Undid: restored {}", name);
            }
            Err(e) => {
                self.current().status_msg = format!("Undo failed: {}", e);
            }
        }
    }

    pub fn trash_targets(&mut self) {
        self.mode = InputMode::Normal;

        let targets: Vec<PathBuf> = if self.trash_sel && !self.selection.is_empty() {
            self.selection.iter().cloned().collect()
        } else if let Some(item) = self.tabs[self.active_tab]
            .entries
            .get(self.tabs[self.active_tab].cursor)
        {
            vec![item.path.clone()]
        } else {
            return;
        };

        let mut moved = 0;
        let mut last_err = None;

        for path in &targets {
            match fs_ops::move_to_trash(path) {
                Ok(_) => {
                    self.selection.remove(path);
                    moved += 1;
                }
                Err(e) => last_err = Some(format!("Trash failed: {}", e)),
            }
        }

        self.refresh_all_tabs();
        self.current().status_msg = match last_err {
            Some(err) => err,
            None => format!("Trashed {} item(s)", moved),
        };
    }

    pub fn paste_selection(&mut self, is_move: bool) {
        if self.selection.is_empty() {
            self.current().status_msg = "Selection is empty".to_string();
            return;
        }
        self.pending_paste = self.selection.iter().cloned().collect();
        self.paste_is_move = is_move;
        self.paste_done = 0;
        self.process_paste_queue();
    }

    pub fn process_paste_queue(&mut self) {
        self.process_paste_queue_with_error(None);
    }

    fn process_paste_queue_with_error(&mut self, mut error_msg: Option<String>) {
        let dest_dir = self.tabs[self.active_tab].current_dir.clone();

        while let Some(src) = self.pending_paste.first().cloned() {
            let Some(file_name) = src.file_name() else {
                self.pending_paste.remove(0);
                continue;
            };
            let dest = dest_dir.join(file_name);
            if fs::symlink_metadata(&dest).is_ok() {
                self.mode = InputMode::PasteConflict;
                return;
            }
            self.pending_paste.remove(0);
            if let Err(e) = self.execute_single_paste(&src, &dest) {
                error_msg = Some(format!("Failed {}: {}", file_name.to_string_lossy(), e));
            }
        }

        self.mode = InputMode::Normal;
        for tab in &mut self.tabs {
            tab.invalidate_size_cache();
        }
        self.refresh_all_tabs();
        let action = if self.paste_is_move { "Moved" } else { "Copied" };
        self.current().status_msg = match error_msg {
            Some(err) => err,
            None => format!("{} {} item(s)", action, self.paste_done),
        };
    }

    pub fn resolve_paste_conflict(&mut self, choice: char) {
        let Some(src) = self.pending_paste.first().cloned() else {
            self.mode = InputMode::Normal;
            return;
        };
        self.pending_paste.remove(0);
        let dest_dir = self.tabs[self.active_tab].current_dir.clone();
        let mut error_msg = None;
        if let Some(file_name) = src.file_name() {
            let mut dest = dest_dir.join(file_name);
            match choice {
                'o' => {
                    let same_target = match (fs::canonicalize(&src), fs::canonicalize(&dest)) {
                        (Ok(a), Ok(b)) => a == b,
                        _ => src == dest,
                    };
                    if same_target {
                        self.selection.remove(&src);
                        self.paste_done += 1;
                    } else {
                        let base = file_name.to_string_lossy();
                        let mut backup = dest_dir.join(format!(".{}.dirkey_bak", base));
                        let mut idx = 1usize;
                        while fs::symlink_metadata(&backup).is_ok() {
                            backup = dest_dir.join(format!(".{}.dirkey_bak_{}", base, idx));
                            idx += 1;
                        }
                        if let Err(e) = fs::rename(&dest, &backup) {
                            error_msg = Some(format!("Overwrite failed: {}", e));
                        } else if let Err(e) = self.execute_single_paste(&src, &dest) {
                            let _ = fs::rename(&backup, &dest);
                            error_msg = Some(format!("Overwrite failed: {}", e));
                        } else {
                            let _ = fs_ops::remove_recursive(&backup);
                        }
                    }
                }
                'r' => {
                    let base = file_name.to_string_lossy();
                    let mut idx = 1usize;
                    while fs::symlink_metadata(&dest).is_ok() {
                        dest = dest_dir.join(format!("{}_{}", base, idx));
                        idx += 1;
                    }
                    if let Err(e) = self.execute_single_paste(&src, &dest) {
                        error_msg = Some(format!("Rename paste failed: {}", e));
                    }
                }
                _ => {}
            }
        }
        self.process_paste_queue_with_error(error_msg);
    }

    fn execute_single_paste(&mut self, src: &Path, dest: &Path) -> io::Result<()> {
        if self.paste_is_move {
            fs::rename(src, dest).or_else(|e| {
                if e.raw_os_error() == Some(18) {
                    fs_ops::copy_recursive(src, dest)?;
                    fs_ops::remove_recursive(src)
                } else {
                    Err(e)
                }
            })?;
            self.undo_stack.push(UndoAction {
                src: src.to_path_buf(),
                dest: dest.to_path_buf(),
            });
        } else {
            fs_ops::copy_recursive(src, dest)?;
        }
        self.selection.remove(src);
        self.paste_done += 1;
        Ok(())
    }

    pub fn run_plugin(&mut self, plugin_path: &Path, out: &mut BufWriter<io::Stdout>) -> io::Result<()> {
        let current_dir = self.tabs[self.active_tab].current_dir.clone();
        let hovered_name = self.tabs[self.active_tab]
            .entries
            .get(self.tabs[self.active_tab].cursor)
            .map(|i| i.name.clone());

        let result = plugin::execute_plugin(
            plugin_path,
            &current_dir,
            hovered_name.as_deref(),
            &self.selection,
            out,
        );

        match result {
            Ok(Some(new_dir)) => {
                let tab = self.current();
                tab.prev_dir = Some(tab.current_dir.clone());
                tab.current_dir = new_dir;
                tab.filter_query.clear();
                tab.cursor = 0;
                tab.scroll_offset = 0;
                tab.refresh();
            }
            Ok(None) => self.refresh_all_tabs(),
            Err(e) => {
                self.current().status_msg = format!("Plugin error: {}", e);
            }
        }
        Ok(())
    }
    pub fn perm_delete_targets(&mut self) {
        self.mode = InputMode::Normal;
        let targets: Vec<PathBuf> = if self.trash_sel && !self.selection.is_empty() {
            self.selection.iter().cloned().collect()
        } else if let Some(item) = self.tabs[self.active_tab].entries.get(self.tabs[self.active_tab].cursor) {
            vec![item.path.clone()]
        } else {
            return;
        };
        let mut deleted = 0;
        let mut last_err = None;
        for path in &targets {
            match fs_ops::remove_recursive(path) {
                Ok(_) => {
                    self.selection.remove(path);
                    deleted += 1;
                }
                Err(e) => last_err = Some(format!("Delete failed: {}", e)),
            }
        }
        self.refresh_all_tabs();
        self.current().status_msg = match last_err {
            Some(err) => err,
            None => format!("Deleted {} item(s) permanently", deleted),
        };
    }

    pub fn duplicate_current(&mut self) {
        let item = match self.tabs[self.active_tab].entries.get(self.tabs[self.active_tab].cursor) {
            Some(it) => it.clone(),
            None => return,
        };
        let mut dest = item.path.with_file_name(format!("{}.copy", item.name));
        let mut idx = 1usize;
        while dest.exists() {
            dest = item.path.with_file_name(format!("{}.copy{}", item.name, idx));
            idx += 1;
        }
        let res = fs_ops::copy_recursive(&item.path, &dest);
        self.refresh_all_tabs();
        self.current().status_msg = match res {
            Ok(_) => format!("Duplicated: {}", dest.file_name().unwrap_or_default().to_string_lossy()),
            Err(e) => format!("Duplicate failed: {}", e),
        };
    }

    pub fn toggle_executable(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let item = match self.tabs[self.active_tab].entries.get(self.tabs[self.active_tab].cursor) {
            Some(it) => it.clone(),
            None => return,
        };
        match fs::metadata(&item.path) {
            Ok(meta) => {
                let mut perms = meta.permissions();
                let mode = perms.mode();
                let new_mode = if mode & 0o111 != 0 { mode & !0o111 } else { mode | 0o111 };
                perms.set_mode(new_mode);
                match fs::set_permissions(&item.path, perms) {
                    Ok(_) => {
                        self.refresh_all_tabs();
                        self.current().status_msg = if new_mode & 0o111 != 0 {
                            format!("+x: {}", item.name)
                        } else {
                            format!("-x: {}", item.name)
                        };
                    }
                    Err(e) => self.current().status_msg = format!("chmod failed: {}", e),
                }
            }
            Err(e) => self.current().status_msg = format!("chmod failed: {}", e),
        }
    }

    pub fn open_file_info(&mut self) {
        self.file_info_lines.clear();
        self.file_info_scroll = 0;
        let item = match self.tabs[self.active_tab].entries.get(self.tabs[self.active_tab].cursor) {
            Some(it) => it.clone(),
            None => return,
        };
        if let Ok(out) = std::process::Command::new("stat").arg(&item.path).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                self.file_info_lines.push(line.replace('\t', "    "));
            }
        }
        if let Ok(out) = std::process::Command::new("file").arg("-b").arg(&item.path).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                self.file_info_lines.push(line.to_string());
            }
        }
        if let Ok(out) = std::process::Command::new("file").arg("-bi").arg(&item.path).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                self.file_info_lines.push(line.to_string());
            }
        }
        if item.is_dir
            && let Ok(out) = std::process::Command::new("du").args(["-sh"]).arg(&item.path).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(sz) = text.split_whitespace().next() {
                    self.file_info_lines.push(format!("Total size: {}", sz));
                }
            }
        if self.file_info_lines.is_empty() {
            self.file_info_lines.push(format!("File: {}", item.path.display()));
        }
        self.mode = InputMode::FileInfo;
    }

    pub fn open_help(&mut self) {
        self.file_info_scroll = 0;
        self.file_info_lines = vec![
            "Navigation:   j/k/Up/Down  h/Left (parent)  l/Enter (open)  g/G  ~  -".into(),
            "Tabs (1-8):   1..8  Tab / Shift+Tab  q (close tab / quit)  Q / ^g (cd-quit)".into(),
            "View & Sort:  . (hidden)  d (detail)  t (sort)  z (reverse)  f (file info)".into(),
            "Filter/Mark:  / (filter)  Space (mark)  a (all)  A (invert)  ^a (clear)".into(),
            "File Ops:     n (new f/d/s/h)  r (rename)  R/^r (batch rename)  c (dup)".into(),
            "              x/^x (trash)  X (perm delete)  p (copy)  v (move)  y (yank)".into(),
            "              * (toggle +x)  e ($EDITOR)  o (xdg-open)  ! (shell)  : (cmd)".into(),
            "Other:        b (bookmarks)  ; (plugins)  ? (this help)".into(),
        ];
        self.mode = InputMode::Help;
    }

    pub fn batch_rename(&mut self, out: &mut BufWriter<io::Stdout>) -> io::Result<()> {
        let targets: Vec<PathBuf> = if !self.selection.is_empty() {
            let mut v: Vec<PathBuf> = self.selection.iter().cloned().collect();
            v.sort();
            v
        } else {
            self.tabs[self.active_tab]
                .entries
                .iter()
                .map(|e| e.path.clone())
                .collect()
        };
        if targets.is_empty() {
            return Ok(());
        }

        let tmp = std::env::temp_dir().join(format!("dirkey-rename-{}", std::process::id()));
        let orig_names: Vec<String> = targets
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        fs::write(&tmp, orig_names.join("\n") + "\n")?;

        plugin::open_in_editor(out, &tmp)?;

        let edited = fs::read_to_string(&tmp).unwrap_or_default();
        let _ = fs::remove_file(&tmp);

        let new_names: Vec<String> = edited.lines().map(|l| l.trim().to_string()).collect();
        if new_names.len() != targets.len() {
            self.current().status_msg = "Batch rename aborted: line count mismatch".to_string();
            return Ok(());
        }

        let mut seen = HashSet::new();
        for name in &new_names {
            if name.is_empty() || name.contains('/') {
                self.current().status_msg = "Batch rename aborted: invalid or empty name".to_string();
                return Ok(());
            }
            if !seen.insert(name) {
                self.current().status_msg = format!("Batch rename aborted: duplicate '{}'", name);
                return Ok(());
            }
        }

        let mut pairs: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (old_path, new_name) in targets.iter().zip(new_names.iter()) {
            if let Some(old_name) = old_path.file_name().and_then(|n| n.to_str())
                && old_name != new_name
            {
                pairs.push((old_path.clone(), old_path.with_file_name(new_name)));
            }
        }

        if pairs.is_empty() {
            self.current().status_msg = "No changes made".to_string();
            return Ok(());
        }

        // Check full destination paths: no duplicate dst, and no existing dst unless it is also a source being moved away
        let moving_srcs: HashSet<PathBuf> = pairs.iter().map(|(s, _)| s.clone()).collect();
        let mut seen_dsts = HashSet::new();
        for (_, dst) in &pairs {
            if !seen_dsts.insert(dst.clone()) {
                self.current().status_msg = format!("Batch rename aborted: duplicate '{}'", dst.display());
                return Ok(());
            }
            if fs::symlink_metadata(dst).is_ok() && !moving_srcs.contains(dst) {
                self.current().status_msg = format!("Batch rename aborted: '{}' already exists", dst.display());
                return Ok(());
            }
        }

        let pid = std::process::id();
        let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
        for (idx, (src, dst)) in pairs.into_iter().enumerate() {
            let mut n = 0usize;
            let mut tmp_path = src.with_file_name(format!(".dirkey_tmp_{}_{}_{}", pid, idx, n));
            while fs::symlink_metadata(&tmp_path).is_ok() {
                n += 1;
                tmp_path = src.with_file_name(format!(".dirkey_tmp_{}_{}_{}", pid, idx, n));
            }
            if let Err(e) = fs::rename(&src, &tmp_path) {
                for (orig, tmp, _) in staged {
                    let _ = fs::rename(&tmp, &orig);
                }
                self.refresh_all_tabs();
                self.current().status_msg = format!("Rename failed: {}", e);
                return Ok(());
            }
            staged.push((src, tmp_path, dst));
        }

        let mut renamed = 0usize;
        let mut last_err: Option<String> = None;
        for (orig, tmp_path, dst) in staged {
            match fs::rename(&tmp_path, &dst) {
                Ok(_) => {
                    self.selection.remove(&orig);
                    renamed += 1;
                }
                Err(e) => {
                    last_err = Some(format!("{} (left at {})", e, tmp_path.display()));
                }
            }
        }
        self.refresh_all_tabs();
        self.current().status_msg = match last_err {
            Some(err) => format!("Renamed {}, error: {}", renamed, err),
            None => format!("Batch renamed {} item(s)", renamed),
        };
        Ok(())
    }
    pub fn add_bookmark(&mut self, key: char) {
        let dir = self.tabs[self.active_tab].current_dir.clone();
        let bms_file = bookmarks_file_path();
        if let Some(parent) = bms_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut lines: Vec<String> = fs::read_to_string(&bms_file)
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.starts_with(&format!("{}:", key)))
            .map(|s| s.to_string())
            .collect();
        lines.push(format!("{}:{}", key, dir.to_string_lossy()));
        match fs::write(&bms_file, lines.join("\n") + "\n") {
            Ok(_) => {
                self.bookmarks = load_bookmarks();
                self.current().status_msg = format!("Bookmarked '{}' -> {}", key, dir.display());
            }
            Err(e) => {
                self.current().status_msg = format!("Bookmark failed: {}", e);
            }
        }
    }
}

fn bookmarks_file_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("dirkey/bookmarks")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config/dirkey/bookmarks")
    } else {
        PathBuf::from("/tmp/dirkey-bookmarks")
    }
}

pub fn load_bookmarks() -> Vec<(char, PathBuf)> {
    let mut list = Vec::new();
    let raw = std::env::var("NNN_BMS")
        .or_else(|_| std::env::var("DIRKEY_BMS"))
        .unwrap_or_default();
    for part in raw.split(';') {
        if let Some((k, v)) = part.split_once(':')
            && let Some(ch) = k.chars().next() {
                let expanded = if let Some(rest) = v.strip_prefix("~/") {
                    if let Some(home) = std::env::var_os("HOME") {
                        PathBuf::from(home).join(rest)
                    } else {
                        PathBuf::from(v)
                    }
                } else {
                    PathBuf::from(v)
                };
                list.push((ch, expanded));
            }
    }
    if let Ok(content) = fs::read_to_string(bookmarks_file_path()) {
        for line in content.lines() {
            if let Some((k, v)) = line.split_once(':')
                && let Some(ch) = k.chars().next()
            {
                list.retain(|(existing, _)| *existing != ch);
                list.push((ch, PathBuf::from(v)));
            }
        }
    }
    list
}

pub fn is_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    [
        ".zip", ".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".tar.zst",
        ".tzst", ".7z", ".rar",
    ]
    .iter()
    .any(|ext| name.ends_with(ext))
}

pub fn is_non_text_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "pdf"
            | "epub"
            | "djvu"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "ico"
            | "mp4"
            | "mkv"
            | "webm"
            | "avi"
            | "mov"
            | "mp3"
            | "flac"
            | "wav"
            | "ogg"
            | "m4a"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "odt"
            | "ods"
            | "odp"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_close_tab_selects_nearest_neighbor_and_quits_on_last() {
        let mut app = App::new(PathBuf::from("/tmp"));

        assert_eq!(app.active_tab, 0);
        assert!(app.close_active_tab());

        app.switch_to_tab(2);
        app.switch_to_tab(4);
        assert_eq!(app.active_tab, 4);
        assert_eq!(app.tabs.iter().filter(|t| t.active).count(), 3);

        assert!(!app.close_active_tab());
        assert_eq!(app.active_tab, 2);
        assert!(!app.tabs[4].active);

        app.switch_to_tab(0);
        assert_eq!(app.active_tab, 0);
        assert!(!app.close_active_tab());
        assert_eq!(app.active_tab, 2);
        assert!(!app.tabs[0].active);

        assert!(app.close_active_tab());
    }

    #[test]
    fn test_reopened_tab_inherits_current_directory() {
        let mut app = App::new(PathBuf::from("/"));
        app.switch_to_tab(1);
        app.tabs[1].current_dir = PathBuf::from("/tmp");

        assert!(!app.close_active_tab());
        assert_eq!(app.active_tab, 0);
        app.tabs[0].current_dir = PathBuf::from("/var");

        app.switch_to_tab(1);
        assert_eq!(app.tabs[1].current_dir, PathBuf::from("/var"));
    }
}
