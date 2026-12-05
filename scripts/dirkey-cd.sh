# POSIX shell integration for dirkey cd-on-quit (Ctrl+G or Q)
# Source this file in your ~/.bashrc or ~/.zshrc:
#   source /usr/share/dirkey/dirkey-cd.sh

unalias d 2>/dev/null || true

d() {
    # Block nesting of dirkey in subshells
    if [ -n "$DIRKEY_LVL" ] && [ "$DIRKEY_LVL" -ge 1 ]; then
        echo "dirkey is already running"
        return 1
    fi

    DIRKEY_LASTD="$(mktemp)"
    export DIRKEY_LASTD

    DIRKEY_LVL=1 dirkey "$@"

    if [ -s "$DIRKEY_LASTD" ]; then
        target="$(cat "$DIRKEY_LASTD")"
        [ -d "$target" ] && cd -- "$target"
    fi
    rm -f -- "$DIRKEY_LASTD"
    unset DIRKEY_LASTD
}
