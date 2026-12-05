# Dirkey Architecture & Design Guide (Beginner-Friendly)

This guide explains how `dirkey` works under the hood, what the technical terms mean, and why each design choice was made.

---

## 1. Terminology (Plain-English Glossary)

- **TUI (Text User Interface)**: A visual interface drawn inside a terminal window using text, colors, and box characters—no mouse or GUI window toolkit required.
- **Raw Mode**: Normally, a terminal waits for you to press `Enter` before sending your keystrokes to a program. In *raw mode*, `dirkey` receives every single key press (`j`, `k`, `/`, `Esc`) immediately.
- **Alternate Screen**: A separate, temporary terminal screen buffer. When `dirkey` exits, it switches back to your normal shell screen so your previous terminal history is untouched.
- **Symlink (Symbolic Link)**: A shortcut file that points to another file or folder. A *broken symlink* points to a target that no longer exists.
- **FIFO (Named Pipe)**: A special file on Linux/macOS that acts like a one-way tunnel between two programs: one writes paths in, the other reads them out in real time.
- **Atomic Operation**: An "all-or-nothing" action (like `create_new` or `rename`) that cannot be half-completed or hijacked by another program in the middle.
- **Race Condition**: A bug where two programs try to touch the same file at the same time, causing unexpected overwrites or crashes.
- **EXDEV (Cross-Device Error)**: Moving (`rename`) a file across two different drives/partitions (e.g. SSD to USB) fails with `EXDEV`, so `dirkey` falls back to copying the file and then deleting the original.
- **`mtime` (Modification Time)**: The timestamp of the last time a file or folder was changed.
- **Smart Case**: Searching in lowercase (`abc`) matches both `abc` and `Abc`; typing any uppercase letter (`Abc`) switches to exact case matching.
- **`mktemp`**: A system command/pattern that creates a unique, private temporary file so two running instances of `dirkey` never collide.

---

## 2. How the Code Is Organized (`src/`)

```text
src/
├── main.rs      # Starts the app, reads keyboard events, and routes keys to actions
├── app.rs       # Holds app state (tabs, cursor, selection, bookmarks, copy/move/rename)
├── ui.rs        # Draws the screen (tabs, file list, bars, popups, blinking cursor)
├── fs_ops.rs    # Talks to the filesystem (read dir, natural sort, safe copy, Trash)
├── plugin.rs    # Runs external nnn-compatible plugins via a real FIFO pipe
└── preview.rs   # Opens a side pane (WezTerm/Foot/tmux) for live file previews (P)
```

---

## 3. Design Choices: Why `dirkey` Works This Way

### 3.1 Only One Dependency (`crossterm`)
- **What we chose**: Build the entire UI directly on top of `crossterm` instead of heavy frameworks like `tokio` or `ratatui`.
- **Why**: Keeps the binary tiny (~500 KB), startup instant (< 10 ms), and memory usage under 5 MB.
- **Trade-off**: We calculate borders, padding, and scrolling ourselves in `ui.rs`.

### 3.2 Smooth Scrolling Without Lag
- **What we chose**: When you hold down `j` or `k`, `dirkey` drains all queued key presses before drawing the next frame, and wraps each frame in *Synchronized Output* (`BeginSynchronizedUpdate` / `EndSynchronizedUpdate`).
- **Why**: Prevents the screen from falling behind when scrolling through thousands of files, and stops terminal flicker.
- **Trade-off**: Older terminals that don't support synchronized output simply ignore it and still work normally.

### 3.3 Safe File Operations (Never Overwrite by Accident)
- **What we chose**:
  - Copying uses `create_new(true)` so an existing file is never silently overwritten.
  - When copying/moving (`p`/`v`) into a folder with a conflicting name, `dirkey` pauses and asks: `'o'verwrite / 'r'ename / 's'kip?`.
  - Copying a folder checks its real parent path (`canonicalize_with_nonexistent`) so you cannot accidentally copy a folder into itself—even through a symlink.
  - Batch rename (`R`) renames files in two steps (`old -> .dirkey_tmp -> new`) so swapping names (`a -> b` and `b -> a`) works safely.
- **Trade-off**: Slightly more code than a naive `fs::copy`, but protects your data from accidental loss.

### 3.4 FreeDesktop Trash (`x` / `Ctrl+x`)
- **What we chose**:
  1. Try system tools first (`trash-put` / `gio trash` on Linux, `trash` on macOS).
  2. If none are installed, move the file to `~/.local/share/Trash/files/` and write a `.trashinfo` metadata file with the original path and deletion time.
- **Why**: Deleted files can be restored with `trash-restore` or any desktop file manager.
- **Trade-off**: Moving to Trash across different drives uses copy+delete.

### 3.5 Disk Usage Mode (`S`) with `size_cache`
- **What we chose**: Calculate folder sizes when you press `S` and remember them in `size_cache` so marking files (`Space`) or switching tabs stays instant. Press `Ctrl+l` to clear the cache and recalculate.
- **Trade-off**: The very first scan on huge folders (like `/`) pauses briefly until it finishes, and sizes are apparent byte sizes (`metadata.len()`).

### 3.6 Zero-Config Customization (Environment Variables)
- **What we chose**: Instead of a TOML/YAML/Lua config parser, `dirkey` reads simple environment variables: `DIRKEY_DETAIL=1`, `DIRKEY_HIDDEN=1`, `DIRKEY_SORT=time`, `DIRKEY_REVERSE=1`, `NNN_BMS`/`DIRKEY_BMS`, and `$EDITOR`.
- **Why**: Zero startup overhead and zero extra dependencies.

### 3.7 Safe `cd`-on-Quit (`Q` / `Ctrl+g`)
- **What we chose**: `dirkey` writes only the raw folder path to a private `mktemp` file (`$DIRKEY_LASTD`). The shell wrapper (`scripts/dirkey-cd.sh` or `scripts/dirkey-cd.fish`) reads that path and runs `cd -- "$target"`.
- **Why**: Never executes file contents as shell code, preventing injection bugs and collisions between multiple open terminals.
