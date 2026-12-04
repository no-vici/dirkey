---
name: nnn-plugin-bridge
description: Implementing nnn-compatible plugin execution, environment variable exports, selection file serialization, and FIFO pipe communication.
---

# nnn-Compatible Plugin Bridge
- Store plugins in `${XDG_CONFIG_HOME:-$HOME/.config}/dirkey/plugins`.
- Export `DIRKEY_PIPE` (and alias `NNN_PIPE` for drop-in compatibility) pointing to a temporary FIFO pipe to read commands back from plugins (e.g., `0c` to change directory).
- Write selected paths separated by null bytes (`\0`) to a temporary selection file before invoking the plugin.
- Pass the currently hovered filename as `$1` and set the child process working directory to the active tab's `current_dir`.
