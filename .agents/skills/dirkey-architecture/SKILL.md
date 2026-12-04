---
name: dirkey-architecture
description: Technical architecture, TUI rendering, multi-tab contexts, and nnn-compatible plugin implementation guide for the dirkey Rust file manager. Use when designing, scaffolding, or coding core features of dirkey.
---

# TECHNICAL SKILLS & ARCHITECTURE GUIDE

## 1. Terminal UI & Event Loop (No Heavy Frameworks)
- **Raw Mode Management:** Implement a `TerminalGuard` struct using RAII (`Drop` trait) to guarantee terminal restoration on normal exit or panic.
- **Rendering:** Write directly to `Stdout` wrapped in a `BufWriter` using ANSI escape sequences. Avoid full-screen redraws; only redraw dirty lines or changed regions for maximum speed.
- **Input Handling:** Support Vim-style navigation (`h`, `j`, `k`, `l`), arrow keys, `/` for instant type-to-nav filtering, and `q` to quit.

## 2. Multi-Tab Management (Contexts)
- **Data Structure:** Maintain a fixed or dynamic array of `Context` structs (e.g., 4 to 8 tabs, switchable via `1`-`8` or `Tab`).
- **Context State:** Each tab must independently store:
  - `current_dir: PathBuf`
  - `entries: Vec<DirEntry>`
  - `cursor_index: usize`
  - `scroll_offset: usize`
  - `filter_query: String`
- **Cross-Tab Operations:** Maintain a global `selection: HashSet<PathBuf>` across all tabs so users can select files in Tab 1 and copy/move them into Tab 2.

## 3. `nnn`-Compatible Plugin Architecture
- **Language-Agnostic Execution:** Plugins are standalone executables (POSIX shell, Python, Rust, etc.) stored in `${XDG_CONFIG_HOME:-$HOME/.config}/<app_name>/plugins`.
- **Context Passing (Environment Variables):** Before spawning a plugin via `std::process::Command`, export state to the child process:
  - `NNN_PIPE`: Path to a named pipe (FIFO) or temporary file so the plugin can send commands back to the file manager (e.g., change directory, reload, clear selection).
  - Selection list: Write selected file paths (null-separated `\0` or newline-separated) to a temporary selection file (e.g., `/tmp/<app>-sel`).
  - Pass the currently hovered file path as `$1` and working directory as `PWD`.
- **Terminal Handover:** Suspend raw mode and restore normal terminal state before running interactive plugins (like `fzf` or `$EDITOR`), then re-enter raw mode and refresh directory state upon plugin exit.

## 4. Shell Integration (`cd` on Quit)
- **Mechanism:** Never modify the parent shell's working directory directly (impossible in Unix). Instead:
  - Accept a CLI flag `-p <file>` (or environment variable) specifying an output file path.
  - On quit, write the active tab's `current_dir` to that file.
  - Provide a lightweight POSIX shell wrapper function (`n() { app -p /tmp/lastd "$@"; cd "$(cat /tmp/lastd)"; }`) for `.bashrc` / `.zshrc`.

## 5. Core Filesystem Operations
- **Sorting:** Implement natural/version sorting (handling numeric filenames like `file2` before `file10`) alongside standard sort modes (modification time, size, extension, directories first).
- **Safe Deletion:** Default to moving files to the system trash (`~/.local/share/Trash` on Linux, `~/.Trash` on macOS) or invoking an external trash utility, with permanent `rm` requiring explicit confirmation.
