---
name: posix-terminal-safety
description: Low-level POSIX terminal raw mode handling, panic hooks, signal handling (SIGWINCH), and clean TUI suspension when spawning external interactive tools.
---

# POSIX Terminal Safety & Handover
- Always wrap terminal raw mode in an RAII guard implementing `Drop`.
- Register a custom `std::panic::set_hook` that restores the terminal screen and cursor before printing the panic message.
- Handle `SIGWINCH` to recalculate viewport dimensions and scroll offsets without crashing.
- Before executing interactive child processes (`$EDITOR`, `fzf`, shell), exit alternate screen and raw mode; re-enter and force a full redraw immediately after the child exits.
