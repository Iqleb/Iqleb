#!/usr/bin/env bash
set -uo pipefail

removed=""
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"

for parent in "$data_home"/{nautilus,nemo,caja} "$HOME"/.local/share/{nautilus,nemo,caja} "$config_home/caja"; do
    dest="$parent/scripts/Convert with Iqleb"
    if [ -d "$dest" ]; then
        rm -rf "$dest"
        removed="$removed
  $dest/"
    fi
done

for kio_dir in "$data_home/kio/servicemenus" "$HOME/.local/share/kio/servicemenus"; do
    [ -d "$kio_dir" ] || continue
    any=0
    for f in "$kio_dir"/iqleb-convert-*.desktop; do
        [ -e "$f" ] || continue
        rm -f "$f"
        any=1
    done
    [ "$any" -eq 1 ] && removed="$removed
  $kio_dir/iqleb-convert-*.desktop"
done
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 >/dev/null 2>&1 || true
fi

if [ -z "$removed" ]; then
    echo "Nothing to remove (Nautilus/Nemo/Caja scripts and Dolphin service menus were already absent)."
else
    echo "Removed:"
    echo "$removed"
fi

uca="$config_home/Thunar/uca.xml"
if grep -qs 'com\.iqleb\.desktop\.convert\.' "$uca"; then
    echo
    echo "$uca still holds Iqleb's Thunar actions, and they"
    echo "fail once iqleb is gone. That file can hold actions of your own, so it is"
    echo "not changed here: remove the actions named 'Convert with Iqleb' in Thunar"
    echo "under Edit > Configure Custom Actions..."
fi
