#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ -f "$here/../../xtask/Cargo.toml" ]; then
    (cd "$here/../.." && cargo xtask gen-linux-actions) || exit 1
elif [ ! -f "$here/xfce/iqleb-uca-fragment.xml" ]; then
    echo "error: the file-manager actions are not generated; run this from an Iqleb checkout." >&2
    exit 1
fi
installed=""
notes=""
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"

if ! command -v iqleb >/dev/null 2>&1; then
    echo "warning: 'iqleb' is not on \$PATH — the menu entries will appear but fail when clicked." >&2
    echo "         see docs/platform/linux.md for how to install the CLI." >&2
fi

parents=("$data_home/nautilus" "$data_home/nemo" "$config_home/caja")
[ "$data_home" != "$HOME/.local/share" ] && parents+=("$HOME/.local/share/nautilus")
for parent in "${parents[@]}"; do
    command -v "$(basename "$parent")" >/dev/null 2>&1 || [ -d "$parent" ] || continue
    dest="$parent/scripts/Convert with Iqleb"
    rm -rf "$dest"
    mkdir -p "$dest"
    cp "$here"/nautilus/*.sh "$dest/"
    chmod +x "$dest"/*.sh
    installed="$installed
  $dest/"
done

if [ -d "$data_home/kio" ] || command -v dolphin >/dev/null 2>&1; then
    dest="$data_home/kio/servicemenus"
    mkdir -p "$dest"
    rm -f "$dest"/iqleb-convert-*.desktop
    cp "$here"/kde/*.desktop "$dest/"
    chmod +x "$dest"/iqleb-convert-*.desktop
    installed="$installed
  $dest/"
    if command -v kbuildsycoca6 >/dev/null 2>&1; then
        kbuildsycoca6 >/dev/null 2>&1 || true
    elif command -v kbuildsycoca5 >/dev/null 2>&1; then
        kbuildsycoca5 >/dev/null 2>&1 || true
    fi
fi

if command -v thunar >/dev/null 2>&1 || [ -d "$config_home/Thunar" ]; then
    uca="$config_home/Thunar/uca.xml"
    mkdir -p "$(dirname "$uca")"
    if [ ! -f "$uca" ]; then
        defaults=""
        IFS=: read -ra config_dirs <<< "${XDG_CONFIG_DIRS:-/etc/xdg}"
        for dir in "${config_dirs[@]}"; do
            if [ -r "$dir/Thunar/uca.xml" ]; then
                defaults="$dir/Thunar/uca.xml"
                break
            fi
        done
        {
            if [ -n "$defaults" ]; then
                sed 's|</actions>.*||' "$defaults"
            else
                echo '<?xml version="1.0" encoding="UTF-8"?>'
                echo '<actions>'
            fi
            cat "$here/xfce/iqleb-uca-fragment.xml"
            echo '</actions>'
        } > "$uca"
        installed="$installed
  $uca (created)"
    else
        echo "Thunar already has $uca — not overwriting it automatically."
        echo "Paste the <action> blocks from $here/xfce/iqleb-uca-fragment.xml"
        echo "into the <actions>...</actions> element of that file, then"
        echo "reopen Thunar (or Edit > Configure Custom Actions... > close)."
        notes="$notes
  $uca (left alone — paste the <action> blocks in by hand, see above)"
    fi
fi

if [ -z "$installed" ] && [ -z "$notes" ]; then
    echo "No supported file manager (Nautilus/Nemo/Caja, Dolphin, Thunar) was found." >&2
    echo "See docs/platform/linux.md to install the files manually." >&2
    exit 1
fi

if [ -n "$installed" ]; then
    echo "Installed Iqleb's context-menu integration for:"
    echo "$installed"
    echo "Reopen the file manager (or log out/in) if the menu doesn't show up yet."
fi
if [ -n "$notes" ]; then
    echo "Found, but needs the manual step above:"
    echo "$notes"
fi
