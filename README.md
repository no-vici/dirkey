<p align="center">
  <img src="assets/dirkey.svg" width="96" alt="dirkey logo">
</p>

# dirkey

A minimal, keyboard-first terminal file manager for Linux and macOS, inspired by `nnn`.

## Features

- **Instant startup & tiny footprint**: Pure Rust + `crossterm`, no async runtime bloat.
- **8 Tab Contexts**: Switch with `1`–`8` or `Tab` / `Shift+Tab`.
- **Natural Sort & Detail Mode**: `t` cycles `Name` (natural sort) → `Time` → `Size` → `Ext`; `d` toggles file sizes.
- **Live Filter & Batch Selection**: `/` to filter, `Space` to mark, `a` to select all, `A` to invert, `Ctrl+a` to clear.
- **Safe File Ops**: `n` (`['f'ile]/'d'ir/'s'ym/'h'ard?`), `r` (rename), `x` (trash), `p` (copy), `v` (move), `y` (yank path to clipboard).
- **External Tools & Subshell**: `J` (fuzzy jump via `jkey query -i`, overridable with `$DIRKEY_JUMP_CMD`), `P` (live preview pane via `preview-tui`), `e` (edit in `$EDITOR`), `o` (open with… prompts app + `[g]ui`/`[c]li`), `!` (subshell).
- **CD-on-Quit**: `Q` or `Ctrl+g` writes `$DIRKEY_LASTD` for seamless shell directory switching.
- **Plugins (partial nnn compatibility)**: `;` lists all plugins (j/k + Enter) (`~/.config/dirkey/plugins`).

## Installation

### macOS (Homebrew)

```bash
brew tap no-vici/dirkey https://github.com/no-vici/dirkey
brew install --cask dirkey
```

### Arch Linux / Manjaro (`makepkg`)

```bash
git clone https://github.com/no-vici/dirkey.git
cd dirkey
./scripts/arch-install.sh
```

### Shell Integration (`cd`-on-quit)

Add to your `~/.bashrc` or `~/.zshrc`:

```bash
# Use the `d` wrapper for cd-on-quit (Ctrl+G or Q)
d ()
{
    # Block nesting of dirkey in subshells
    [ "${DIRKEY_LVL:-0}" -eq 0 ] || {
        echo "dirkey is already running"
        return
    }

    export DIRKEY_LASTD="${XDG_CONFIG_HOME:-$HOME/.config}/dirkey/.lastd"
    rm -f -- "$DIRKEY_LASTD"

    DIRKEY_LVL=1 command dirkey "$@"

    if [ -s "$DIRKEY_LASTD" ]; then
        local target
        target="$(cat "$DIRKEY_LASTD")"
        [ -d "$target" ] && cd -- "$target"
    fi
    rm -f -- "$DIRKEY_LASTD" > /dev/null
}
```

Or on Arch/Manjaro (installed via `arch-install.sh`):

```bash
source /usr/share/dirkey/dirkey-cd.sh
```

Then launch with `d`. Pressing `Q` or `Ctrl+g` will `cd` your shell into the active directory.
