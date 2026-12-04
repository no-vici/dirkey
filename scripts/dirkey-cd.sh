# POSIX shell integration for dirkey cd-on-quit (Ctrl+G or Q)
# Source this file in your ~/.bashrc or ~/.zshrc:
#   source /path/to/dirkey-cd.sh

d() {
    # Block nesting of dirkey in subshells
    if [ -n "$DIRKEY_LVL" ] && [ "$DIRKEY_LVL" -ge 1 ]; then
        echo "dirkey is already running"
        return 1
    fi

    export DIRKEY_LASTD="${XDG_CONFIG_HOME:-$HOME/.config}/dirkey/.lastd"
    rm -f "$DIRKEY_LASTD"

    DIRKEY_LVL=1 dirkey "$@"

    if [ -f "$DIRKEY_LASTD" ]; then
        target="$(cat "$DIRKEY_LASTD")"
        rm -f "$DIRKEY_LASTD"
        [ -d "$target" ] && cd -- "$target"
    fi
}
