#!/usr/bin/env bash
set -uo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
services_dir="$HOME/Library/Services"
workflow_dir="$here/Convert with Iqleb.workflow"
workflow_dir_explicit=0

strip_trailing_slashes() {
    local val="$1"
    while [ "${#val}" -gt 1 ] && [ "${val%/}" != "$val" ]; do
        val="${val%/}"
    done
    printf '%s\n' "$val"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --services-dir)
            if [ "$#" -lt 2 ]; then
                echo "error: --services-dir needs a value" >&2
                exit 2
            fi
            services_dir="$2"
            shift 2
            ;;
        --workflow-dir)
            if [ "$#" -lt 2 ]; then
                echo "error: --workflow-dir needs a value" >&2
                exit 2
            fi
            workflow_dir="$2"
            workflow_dir_explicit=1
            shift 2
            ;;
        *)
            echo "error: unknown flag '$1'" >&2
            echo "usage: $0 [--services-dir <dir>] [--workflow-dir <dir>]" >&2
            exit 2
            ;;
    esac
done

services_dir="$(strip_trailing_slashes "$services_dir")"
workflow_dir="$(strip_trailing_slashes "$workflow_dir")"

if [ "$workflow_dir_explicit" -eq 0 ] && [ -f "$here/../../xtask/Cargo.toml" ]; then
    (cd -- "$here/../.." && cargo xtask gen-macos-actions) || exit 1
fi

for required in \
    "Contents/Info.plist" \
    "Contents/document.wflow" \
    "Contents/Resources/formats.tsv" \
    "Contents/Resources/iqleb-quick-action.sh"
do
    if [ ! -f "$workflow_dir/$required" ]; then
        echo "error: missing $workflow_dir/$required; run this from an Iqleb checkout or pass --workflow-dir." >&2
        exit 1
    fi
done

found_cli=0
if [ -n "${IQLEB_CLI:-}" ] && [ -f "${IQLEB_CLI}" ] && [ -x "${IQLEB_CLI}" ]; then
    found_cli=1
else
    from_path="$(command -v iqleb 2>/dev/null || true)"
    if [ -n "$from_path" ] && [ -f "$from_path" ] && [ -x "$from_path" ]; then
        found_cli=1
    else
        for candidate in \
            /usr/local/bin/iqleb \
            /opt/homebrew/bin/iqleb \
            /Applications/Iqleb.app/Contents/MacOS/iqleb \
            "$HOME/Applications/Iqleb.app/Contents/MacOS/iqleb"
        do
            if [ -f "$candidate" ] && [ -x "$candidate" ]; then
                found_cli=1
                break
            fi
        done
    fi
fi

if [ "$found_cli" -eq 0 ]; then
    echo "warning: 'iqleb' CLI was not found on PATH or standard install locations." >&2
    echo "         see docs/platform/macos.md for offline CLI setup." >&2
fi

mkdir -p -- "$services_dir" || exit 1
dest="$services_dir/Convert with Iqleb.workflow"

src_real="$(cd -- "$workflow_dir" && pwd -P)" || exit 1
dest_real=""
if [ -d "$dest" ]; then
    dest_real="$(cd -- "$dest" && pwd -P)" || exit 1
fi

if [ -n "$dest_real" ] && [ "$src_real" = "$dest_real" ]; then
    chmod 0755 "$dest/Contents/Resources/iqleb-quick-action.sh" || exit 1
else
    stage="$(mktemp -d "$services_dir/.iqleb-workflow-stage.XXXXXX")" || exit 1
    cleanup() {
        rm -rf -- "$stage"
    }
    trap cleanup EXIT
    cp -RL -- "$workflow_dir" "$stage/workflow" || exit 1
    chmod 0755 "$stage/workflow/Contents/Resources/iqleb-quick-action.sh" || exit 1
    rm -rf -- "$dest" || exit 1
    mv -- "$stage/workflow" "$dest" || exit 1
    trap - EXIT
    rm -rf -- "$stage"
fi

if [ -x /System/Library/CoreServices/pbs ]; then
    /System/Library/CoreServices/pbs -update >/dev/null 2>&1 || true
fi

echo "Installed Convert with Iqleb Quick Action to:"
echo "  $dest"
echo "Enable it in System Settings > Privacy & Security > Extensions > Finder if it does not appear right away."
