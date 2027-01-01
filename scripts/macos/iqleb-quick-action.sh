#!/usr/bin/env bash
set -uo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

show_alert() {
    local title="$1"
    local message="$2"
    if command -v osascript >/dev/null 2>&1; then
        printf '%s\n' \
            'on run argv' \
            '    activate' \
            '    set dialogTitle to item 1 of argv' \
            '    set dialogMessage to item 2 of argv' \
            '    display alert dialogTitle message dialogMessage as warning buttons {"OK"} default button "OK"' \
            'end run' | osascript - "$title" "$message" >/dev/null 2>&1 || true
    else
        printf '%s: %s\n' "$title" "$message" >&2
    fi
}

show_notification() {
    local title="$1"
    local message="$2"
    if command -v osascript >/dev/null 2>&1; then
        osascript - "$title" "$message" >/dev/null 2>&1 <<'EOF' || true
on run argv
    set noteTitle to item 1 of argv
    set noteMessage to item 2 of argv
    display notification noteMessage with title noteTitle
end run
EOF
    else
        printf '%s: %s\n' "$title" "$message"
    fi
}

choose_target() {
    local err_out="$1"
    shift
    if ! command -v osascript >/dev/null 2>&1; then
        return 2
    fi
    osascript - "$@" 2>"$err_out" <<'EOF'
on run argv
    activate
    set chosen to choose from list argv with title "Convert with Iqleb" with prompt "Choose target format:" OK button name "Convert" cancel button name "Cancel"
    if chosen is false then
        return ""
    end if
    return item 1 of chosen
end run
EOF
}

recorded_cli=""
if [ -r "$script_dir/iqleb-cli-path" ]; then
    IFS= read -r recorded_cli < "$script_dir/iqleb-cli-path"
fi

find_iqleb() {
    local candidate
    for candidate in \
        "${IQLEB_CLI:-}" \
        "$recorded_cli" \
        "$(command -v iqleb 2>/dev/null || true)" \
        /usr/local/bin/iqleb \
        /opt/homebrew/bin/iqleb \
        /Applications/Iqleb.app/Contents/MacOS/iqleb \
        "$HOME/Applications/Iqleb.app/Contents/MacOS/iqleb"
    do
        if [ -f "$candidate" ] && [ -x "$candidate" ]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

refuse_unsupported() {
    local count="$1"
    local first="$2"
    if [ "$count" -eq 1 ]; then
        show_alert "Convert with Iqleb" "Unsupported file type: $(basename -- "$first")${next_step:+.$next_step}"
    else
        show_alert "Convert with Iqleb" "None of the $count selected files are supported formats.$next_step"
    fi
}

fail_without_temp_file() {
    show_alert "Convert with Iqleb" "Could not create a temporary file. Free some disk space, then try again."
    exit 1
}

cli_messages() {
    LC_ALL=C sed '/^beta route: /d' "$err_file" | tr '\n' ' '
}

if [ "$#" -eq 0 ]; then
    exit 0
fi

iqleb_bin="$(find_iqleb || true)"
if [ -z "$iqleb_bin" ]; then
    if [ -n "$recorded_cli" ]; then
        show_alert "Convert with Iqleb" "Iqleb was moved or deleted. Quit Iqleb and open it again to repair this menu, or delete ~/Library/Services/Convert with Iqleb.workflow."
    else
        show_alert "Convert with Iqleb" "Could not find the iqleb CLI offline. Install Iqleb.app in /Applications or put iqleb on PATH, /usr/local/bin, or /opt/homebrew/bin."
    fi
    exit 1
fi

formats_tsv="${IQLEB_FORMATS_TSV:-$script_dir/formats.tsv}"
if [ ! -f "$formats_tsv" ] || [ ! -r "$formats_tsv" ]; then
    show_alert "Convert with Iqleb" "Missing format catalog at $formats_tsv. Re-run scripts/macos/install.sh to regenerate the Quick Action."
    exit 1
fi

dir_unsupported_count=0
cand_paths=()
folder_step=""
photo_step=""
for arg in "$@"; do
    if [ -d "$arg" ] && [[ "${arg%/}" != *.[rR][tT][fF][dD] ]]; then
        dir_unsupported_count=$((dir_unsupported_count + 1))
        folder_step=" To convert a folder, open Iqleb and choose Open a folder."
    else
        cand_paths+=("$arg")
        if [[ "$arg" == *.[hH][eE][iI][cCfF] ]]; then
            photo_step=" Open the photo in Preview, choose File > Export, pick JPEG, then convert that file."
        fi
    fi
done
next_step="$folder_step$photo_step"

if [ "${#cand_paths[@]}" -eq 0 ]; then
    refuse_unsupported "$dir_unsupported_count" "$1"
    exit 0
fi

plan_file="$(mktemp "${TMPDIR:-/tmp}/iqleb-qa-plan.XXXXXX")" || fail_without_temp_file
err_file="$(mktemp "${TMPDIR:-/tmp}/iqleb-qa.XXXXXX")" || { rm -f -- "$plan_file"; fail_without_temp_file; }
cleanup() {
    rm -f -- "$plan_file" "$err_file"
}
trap cleanup EXIT

plan_err=0
LC_ALL=C IQLEB_FORMATS_FILE="$formats_tsv" awk '
BEGIN {
    formats_file = ENVIRON["IQLEB_FORMATS_FILE"]
    max_rank = -1
    while ((rc = (getline line < formats_file)) > 0) {
        n = split(line, parts, "\t")
        if (n < 5) continue
        ext = tolower(parts[1])
        tok = parts[2]
        lbl = parts[3]
        mat = parts[4]
        rank = int(parts[5])
        if (ext == "" || tok == "" || rank < 0) continue
        key = ext SUBSEP tok
        if (!(key in has_target)) {
            has_target[key] = 1
            ext_present[ext] = 1
            if (!(tok in tok_seen)) {
                tok_seen[tok] = 1
                tok_label[tok] = lbl
                rank_tok[rank] = tok
                if (rank > max_rank) max_rank = rank
            }
        }
        if (mat == "beta") {
            is_beta[key] = 1
        }
    }
    close(formats_file)
    if (rc < 0) {
        print "failed to read format catalog" > "/dev/stderr"
        exit 1
    }

    supported_count = 0
    unsupported_count = 0
    for (a = 1; a < ARGC; a++) {
        path = ARGV[a]
        trimmed = path
        while (length(trimmed) > 1 && substr(trimmed, length(trimmed), 1) == "/") {
            trimmed = substr(trimmed, 1, length(trimmed) - 1)
        }
        name = trimmed
        for (i = length(trimmed); i >= 1; i--) {
            if (substr(trimmed, i, 1) == "/") {
                name = substr(trimmed, i + 1)
                break
            }
        }
        lower = tolower(name)
        best = ""
        for (i = 2; i <= length(lower); i++) {
            if (substr(lower, i, 1) == ".") {
                cand = substr(lower, i + 1)
                if ((cand in ext_present) && length(cand) > length(best)) {
                    best = cand
                }
            }
        }
        if (best == "") {
            unsupported_count++
        } else {
            supported_count++
            supported_ext[supported_count] = best
            supported_idx[supported_count] = a
        }
    }

    printf "COUNTS\t%d\t%d\n", supported_count, unsupported_count
    for (s = 1; s <= supported_count; s++) {
        printf "SUPPORTED_IDX\t%d\n", supported_idx[s]
    }
    if (supported_count > 0) {
        for (r = 0; r <= max_rank; r++) {
            if (!(r in rank_tok)) continue
            tok = rank_tok[r]
            common = 1
            beta = 0
            for (s = 1; s <= supported_count; s++) {
                ext = supported_ext[s]
                key = ext SUBSEP tok
                if (!(key in has_target)) {
                    common = 0
                    break
                }
                if (key in is_beta) {
                    beta = 1
                }
            }
            if (common) {
                display = tok_label[tok]
                if (beta) {
                    display = display " (beta)"
                }
                printf "TARGET\t%s\t%s\n", tok, display
            }
        }
    }
    exit 0
}
' "${cand_paths[@]}" > "$plan_file" 2>"$err_file" || plan_err=$?

if [ "$plan_err" -ne 0 ]; then
    show_alert "Convert with Iqleb" "Failed to inspect the selected files: $(cat "$err_file")"
    exit 1
fi

supported_count=0
awk_unsupported_count=0
target_tokens=()
target_labels=()
supported_indices=()

while IFS=$'\t' read -r kind col1 col2; do
    case "$kind" in
        COUNTS)
            case "$col1" in ''|*[!0-9]*) show_alert "Convert with Iqleb" "Invalid format plan count."; exit 1 ;; esac
            case "$col2" in ''|*[!0-9]*) show_alert "Convert with Iqleb" "Invalid format plan count."; exit 1 ;; esac
            supported_count="$col1"
            awk_unsupported_count="$col2"
            ;;
        SUPPORTED_IDX)
            case "$col1" in ''|*[!0-9]*) show_alert "Convert with Iqleb" "Invalid format plan index."; exit 1 ;; esac
            if [ "$col1" -lt 1 ] || [ "$col1" -gt "${#cand_paths[@]}" ]; then
                show_alert "Convert with Iqleb" "Format plan index out of range."
                exit 1
            fi
            supported_indices+=("$col1")
            ;;
        TARGET)
            target_tokens+=("$col1")
            target_labels+=("$col2")
            ;;
    esac
done < "$plan_file"

unsupported_count=$((awk_unsupported_count + dir_unsupported_count))

if [ "$supported_count" -eq 0 ]; then
    refuse_unsupported "$unsupported_count" "$1"
    exit 0
fi

if [ "${#target_tokens[@]}" -eq 0 ]; then
    show_alert "Convert with Iqleb" "These files cannot all be converted to the same format. Select one kind of file at a time."
    exit 0
fi

chosen_label="$(choose_target "$err_file" "${target_labels[@]}")"
choose_rc=$?
if [ "$choose_rc" -eq 2 ]; then
    show_alert "Convert with Iqleb" "osascript is unavailable; cannot show the format picker."
    exit 1
fi
if [ "$choose_rc" -ne 0 ]; then
    err_text="$(tr '\n' ' ' < "$err_file")"
    show_alert "Convert with Iqleb" "Failed to open the format picker: ${err_text:-osascript exited with status $choose_rc}"
    exit 1
fi
if [ -z "$chosen_label" ]; then
    exit 0
fi

target_token=""
i=0
while [ "$i" -lt "${#target_labels[@]}" ]; do
    if [ "${target_labels[$i]}" = "$chosen_label" ]; then
        target_token="${target_tokens[$i]}"
        break
    fi
    i=$((i + 1))
done

if [ -z "$target_token" ]; then
    show_alert "Convert with Iqleb" "Unknown target format selection: $chosen_label"
    exit 1
fi

ok=0
skipped=0
fail=0
failure_count=0
failure_details=""
note_count=0
note_details=""

for idx in "${supported_indices[@]}"; do
    file="${cand_paths[$((idx - 1))]}"
    base="$(basename -- "$file")"
    if out="$("$iqleb_bin" convert --to "$target_token" --skip-existing -- "$file" 2>"$err_file")"; then
        case "$out" in
            *"skipped: already exists"*)
                skipped=$((skipped + 1))
                continue
                ;;
        esac
        ok=$((ok + 1))
        note_text="$(cli_messages)"
        if [ -n "$note_text" ] && [ "$note_count" -lt 3 ]; then
            note_details="${note_details:+$note_details; }$base: $note_text"
            note_count=$((note_count + 1))
        fi
    else
        fail=$((fail + 1))
        if [ "$failure_count" -lt 5 ]; then
            err_text="$(cli_messages)"
            failure_details="${failure_details:+$failure_details; }$base: ${err_text:-conversion failed}"
            failure_count=$((failure_count + 1))
        fi
    fi
done

if [ "$fail" -gt 0 ]; then
    summary="$fail failed, $ok converted, $skipped skipped (target: $chosen_label)."
    if [ "$unsupported_count" -gt 0 ]; then
        summary="$summary $unsupported_count unsupported skipped.$next_step"
    fi
    if [ -n "$failure_details" ]; then
        summary="$summary $failure_details"
    fi
    if [ "$fail" -gt 5 ]; then
        summary="$summary ($((fail - 5)) more failures omitted)"
    fi
    show_alert "Convert with Iqleb" "$summary"
    exit 1
fi

if [ "$ok" -eq 0 ] && [ "$skipped" -gt 0 ]; then
    also=""
    if [ "$unsupported_count" -gt 0 ]; then
        also=" $unsupported_count unsupported skipped."
    fi
    show_alert "Convert with Iqleb" "Nothing was converted, because the ${chosen_label% (beta)} output already exists. Move or rename it, then try again.$also$next_step"
    exit 0
fi

summary="Converted $ok file(s) to $chosen_label"
if [ "$skipped" -gt 0 ]; then
    summary="$summary, $skipped skipped (already exists)"
fi
if [ "$unsupported_count" -gt 0 ]; then
    summary="$summary, $unsupported_count unsupported skipped"
fi
summary="$summary.$next_step"
if [ -n "$note_details" ]; then
    summary="$summary $note_details"
fi
if [ "$skipped" -gt 0 ] || [ "$unsupported_count" -gt 0 ]; then
    show_alert "Convert with Iqleb" "$summary"
else
    show_notification "Convert with Iqleb" "$summary"
fi
exit 0
