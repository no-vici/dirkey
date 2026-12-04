# Changelog

## [0.2.0] - 2026-12-04

### Added
- Mark & Jump (`m` to pin current directory, `'` to jump back).
- Disk Usage Mode (`S`) with recursive folder sizing, size-descending sort, and ASCII usage bars.
- Live Preview (`P`) via FIFO pipe with WezTerm / Foot / tmux auto-split.
- Executable highlighting (`*`, green) and per-extension file colors.
- Help popup (`?`), Batch Rename (`R` / `Ctrl+r`), and Fish wrapper (`scripts/dirkey-cd.fish`).
- Selection viewer (`V`), range selection (`M`), manual refresh (`Ctrl+l`), and `--print0` picker output.
- `nnn`-style Open With (`o`: `Open with:` + `['g'ui] 'c'li?`) and real FIFO `NNN_PIPE` for plugins.
- GitHub Actions CI workflow (`.github/workflows/ci.yml`) for Linux and macOS.

## [0.1.0] - 2026-12-04

### Added
- 8 independent tab contexts (`1`–`8`, `Tab` / `Shift+Tab`).
- Natural sort (`file2` before `file10`) and 4 sort modes (`t`: `Name` → `Time` → `Size` → `Ext`).
- Detail mode (`d`) displaying permissions (`drwxr-xr-x`), modification time, and file sizes.
- Reverse sort toggle (`z`), bookmarks (`b` via `NNN_BMS` / `DIRKEY_BMS`), permanent delete (`X`), duplicate (`c`), quick shell command (`:`), executable toggle (`*`), and file info popup (`f`).
- File picker mode (`dirkey -p -` / `dirkey -p <file>`).
- Live filter (`/`), batch selection (`Space`, `a`, `A`, `Ctrl+a`), and yank path to clipboard (`y`).
- `nnn`-style creation prompt (`n`: `['f'ile]/'d'ir/'s'ym/'h'ard?`) for files, directories, symlinks, and hardlinks.
- `nnn`-style trash scope prompt (`x` / `Ctrl+x`: `'c'urrent/'s'el?` + `(y/n)`) and archive action prompt (`['l's]/'o'pen/e'x'tract/'m'nt?`).
- Safe trash-first deletion (`x`), rename (`r`), copy (`p`), and move (`v`).
- External editor (`e`), system opener (`o`), interactive subshell (`!`), and previous directory (`-`).
- `cd`-on-quit (`Q` / `Ctrl+g`) with POSIX shell wrapper (`scripts/dirkey-cd.sh`).
- `nnn`-compatible plugin menu (`;`, `1`–`9`).
- Arch Linux / Manjaro `makepkg` packaging (`PKGBUILD`, `scripts/arch-install.sh`, `scripts/arch-uninstall.sh`).
- ConTeXt Lua manual in `docs/dirkey-manual/dirkey-manual.tex` with keystroke-framed page numbers.
