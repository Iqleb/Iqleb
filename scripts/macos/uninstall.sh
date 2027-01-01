#!/usr/bin/env bash
set -uo pipefail

services_dir="$HOME/Library/Services"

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
        *)
            echo "error: unknown flag '$1'" >&2
            echo "usage: $0 [--services-dir <dir>]" >&2
            exit 2
            ;;
    esac
done

while [ "${#services_dir}" -gt 1 ] && [ "${services_dir%/}" != "$services_dir" ]; do
    services_dir="${services_dir%/}"
done

dest="$services_dir/Convert with Iqleb.workflow"
if [ -e "$dest" ] || [ -L "$dest" ]; then
    rm -rf -- "$dest" || exit 1
    echo "Removed:"
    echo "  $dest"
else
    echo "Nothing to remove ($dest was already absent)."
fi

if [ -x /System/Library/CoreServices/pbs ]; then
    /System/Library/CoreServices/pbs -update >/dev/null 2>&1 || true
fi
