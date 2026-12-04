# Fish shell integration for dirkey cd-on-quit (Ctrl+G or Q)
# Source this file in ~/.config/fish/config.fish:
#   source /usr/share/dirkey/dirkey-cd.fish

function d --description "dirkey file manager with cd-on-quit"
    if set -q DIRKEY_LVL; and test "$DIRKEY_LVL" -ge 1
        echo "dirkey is already running"
        return 1
    end

    set -l tmp_lastd (mktemp)
    set -gx DIRKEY_LASTD "$tmp_lastd"

    DIRKEY_LVL=1 command dirkey $argv

    if test -s "$tmp_lastd"
        set -l target (string collect < "$tmp_lastd")
        if test -d "$target"
            cd -- "$target"
        end
    end
    rm -f -- "$tmp_lastd"
    set -e DIRKEY_LASTD
end
