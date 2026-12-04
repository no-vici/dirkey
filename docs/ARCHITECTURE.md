# Dirkey Architecture & Design Decisions

This document explains the internal architecture of `dirkey`, why each technical option was chosen, and the resulting advantages and limitations.

---

## 1. Module Structure

```
src/
├── main.rs      # CLI args (-p, --print0), TerminalGuard, event loop, key dispatch
├── app.rs       # App & TabContext state, selection, bookmarks, batch_rename, file ops
├── ui.rs        # Synchronized TUI rendering, detail/disk-usage bars, popups, blinking cursor
├── fs_ops.rs    # Directory reading, natural sort, atomic copy, FreeDesktop Trash, du
├── plugin.rs    # nnn-compatible plugin discovery & FIFO (NNN_PIPE) execution
└── preview.rs   # Live previewer (P) via FIFO + WezTerm / Foot / tmux auto-split
```

---

## 2. Core Design Choices, Advantages & Limitations

### 2.1 Minimal Dependencies (`crossterm` only, no `tokio` / `ratatui`)
- **Choice**: Use `crossterm` directly with `BufWriter<Stdout>` and `std::thread` for background I/O.
- **Advantages**:
  - Release binary stays tiny (~400–600 KB) with fast cold compile times.
  - Startup time under 10 ms and minimal resident memory (< 5 MB).
- **Limitations**:
  - Layout math (borders, column alignment, scrolling) is maintained manually in `ui.rs`.
  - No built-in widget library for complex multi-pane layouts.

### 2.2 Event Loop: Queued Key-Repeat Draining + Synchronized Output
- **Choice**: Drain pending `event::poll(Duration::ZERO)` events before calling `ui::render()`, and wrap frames in `BeginSynchronizedUpdate` / `EndSynchronizedUpdate`.
- **Advantages**:
  - Prevents key-repeat lag when holding `j`/`k` on directories with thousands of entries.
  - Eliminates terminal flicker.
- **Limitations**:
  - Terminals that do not support DEC synchronized output ignore the sequence (graceful fallback, no breakage).

### 2.3 Data-Safe File Operations (No-Overwrite by Default)
- **Choice**:
  - `copy_recursive` uses `OpenOptions::new().write(true).create_new(true)` for files and `fs::create_dir` for directories.
  - `canonicalize_with_nonexistent` resolves the deepest existing ancestor of `dest` to block copying a directory into its own subdirectory—even through symlinks.
  - `batch_rename` validates full destination paths and stages renames in two phases (`src -> .dirkey_tmp_* -> dst`) with rollback on failure.
  - `paste_selection` only falls back to copy+delete on `EXDEV` (`raw_os_error == 18`, cross-device move).
- **Advantages**:
  - Prevents accidental silent overwrites, circular rename collisions (`a -> b`, `b -> a`), and symlink-loop recursion.
- **Limitations**:
  - No interactive "Overwrite / Skip / Rename" conflict dialog yet; conflicting targets are skipped with a status error.

### 2.4 FreeDesktop.org Trash Spec (3-Tier Fallback)
- **Choice**:
  1. System tools first: `trash-put` / `gio trash` (Linux) or `trash` (macOS).
  2. Built-in fallback: move to `~/.local/share/Trash/files/` and atomically create `~/.local/share/Trash/info/<name>.trashinfo` with percent-encoded original bytes (`encode_trash_path_bytes`) and ISO-8601 UTC timestamp.
  3. Parent-only `canonicalize` so symlinks record their own path rather than their target's path.
- **Advantages**:
  - Works out of the box even without `trash-cli`, and remains 100% compatible with `trash-restore` and GUI file managers.
- **Limitations**:
  - Built-in fallback uses `EXDEV` copy+delete when trashing across mount points.

### 2.5 Disk Usage Mode (`S`) with `size_cache`
- **Choice**: Compute recursive directory sizes on demand and cache them per `TabContext` in `size_cache: HashMap<PathBuf, u64>`. Clear cache on `Ctrl+l` or mutating file operations.
- **Advantages**:
  - Subsequent `Space` marks, sorts, or tab switches are instant (0 ms).
- **Limitations**:
  - Initial scan on huge trees (e.g. `/` or `node_modules`) is synchronous and sums apparent file sizes (`metadata.len()`), not 512-byte disk blocks.

### 2.6 `nnn`-Compatible Plugin Bridge (`NNN_PIPE` FIFO)
- **Choice**: Create a private `0700` temp directory per plugin run with a real `mkfifo -m 600` named pipe. Spawn a concurrent reader thread and unblock with `O_NONBLOCK` on exit.
- **Advantages**:
  - Plugins that check `[ -p "$NNN_PIPE" ]` (like `autojump`, `fzcd`) work without hanging.
- **Limitations**:
  - Currently parses `0c` (change directory) messages; `0o` (open) and `0p` (populate selection) are not yet wired.

### 2.7 `cd`-on-Quit (`DIRKEY_LASTD`)
- **Choice**: Write the raw directory path (never shell code) to a per-session `mktemp` file pointed to by `$DIRKEY_LASTD`. Shell wrappers (`scripts/dirkey-cd.sh`, `scripts/dirkey-cd.fish`) read the path and `cd -- "$target"`.
- **Advantages**:
  - Eliminates shell injection risks and concurrent-session collisions.
- **Limitations**:
  - Requires sourcing the shell wrapper (`n` or `d`) for `cd`-on-quit to affect the parent shell.
