# PROJECT RULES & PHILOSOPHY

## 1. Core Philosophy
- **Radical Minimalism & Zero Bloat:** Do one thing and do it exceptionally well. No built-in file previewers, no heavy GUI abstractions, no background daemons, and no telemetry/network calls.
- **User Sovereignty:** The user has full control over their filesystem and workflow. Never hide file metadata, never lock the user into proprietary formats, and never impose rigid workflows.
- **0-Config First:** Sensible defaults out of the box. Customization is achieved via environment variables, CLI flags, or external scripts—not complex TOML/YAML/Lua configuration parsers.
- **Unix Interoperability:** Delegate complex tasks (file viewing, fuzzy finding, archiving, diffing) to specialized external Unix tools (`$EDITOR`, `fzf`, `rg`, `tar`, etc.) via standard I/O and environment variables.

## 2. Target Platforms
- **Supported OS:** Linux and macOS (POSIX-compliant environments only).
- **No Windows Support:** Do not add cross-platform abstractions or conditional compilation (`#[cfg(windows)]`) for Windows. Leverage Unix permissions, symlinks, signals, and POSIX standards directly.

## 3. Dependency & Performance Constraints
- **Minimal Dependency Tree:** Keep `Cargo.toml` lean to ensure fast compile times, tiny binary size, and minimal supply-chain risk.
  - Allowed core crates: `crossterm` or `termion` (terminal raw mode/events), `libc` / `nix` (POSIX syscalls), `bitflags`.
  - Avoid heavy async runtimes (`tokio`) unless strictly necessary; prefer lightweight OS threads (`std::thread`) or non-blocking polling (`poll`/`epoll`/`kqueue`) for I/O.
- **Instant Startup & Low Memory:** Startup time must be under 10ms. Resident memory usage should stay minimal (target < 5MB) by streaming directory entries and avoiding unnecessary heap allocations (`Cow<str>`, `&OsStr`).

## 4. Coding Standards (Rust)
- **Error Handling:** Never `unwrap()` or `expect()` on filesystem or I/O operations. Surface errors cleanly in the terminal status bar without crashing the TUI.
- **Terminal Safety:** Always restore terminal state (exit raw mode, show cursor, leave alternate screen) on exit, including on panics (`std::panic::set_hook`).
- **Modularity:** Keep the core binary focused strictly on navigation, tabs (contexts), selection, and basic file operations (`cp`, `mv`, `rm`, `mkdir`, `rename`).
