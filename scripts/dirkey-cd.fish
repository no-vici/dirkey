# Fish shell integration for dirkey cd-on-quit (Ctrl+G or Q)
# Source this file in ~/.config/fish/config.fish:
#   source /usr/share/dirkey/dirkey-cd.fish

function d --description "dirkey file manager with cd-on-quit"
    if set -q DIRKEY_LVL; and test "$DIRKEY_LVL" -ge 1
        echo "dirkey is already running"
        return 1
    end

    set -l config_dir (set -q XDG_CONFIG_HOME; and echo $XDG_CONFIG_HOME; or echo "$HOME/.config")
    set -gx DIRKEY_LASTD "$config_dir/dirkey/.lastd"
    rm -f "$DIRKEY_LASTD"

    DIRKEY_LVL=1 command dirkey $argv

    if test -f "$DIRKEY_LASTD"
        set -l target (string replace -r "^cd '(.*)'\$" '$1' (cat "$DIRKEY_LASTD"))
        set target (string replace -a "'\\''" "'" "$target")
        if test -d "$target"
            cd "$target"
        end
        rm -f "$DIRKEY_LASTD"
    end
end
