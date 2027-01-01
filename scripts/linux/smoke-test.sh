#!/usr/bin/env bash
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ -f "$here/../../xtask/Cargo.toml" ]; then
    (cd "$here/../.." && cargo xtask gen-linux-actions) || exit 1
elif [ ! -f "$here/xfce/iqleb-uca-fragment.xml" ]; then
    echo "error: the file-manager actions are not generated; run this from an Iqleb checkout." >&2
    exit 1
fi
iqleb_bin="${IQLEB_BIN:-$(command -v iqleb || true)}"
if [ -z "$iqleb_bin" ]; then
    echo "error: no iqleb binary found — build one (cargo build -p iqleb-cli) and" >&2
    echo "       pass it via IQLEB_BIN=/path/to/iqleb, or put it on \$PATH." >&2
    exit 1
fi
# Absolute, so a relative IQLEB_BIN still resolves from the fixture directory.
iqleb_dir="$(cd "$(dirname "$iqleb_bin")" && pwd)"

pass=0
fail=0
skipped=0

fixtures="$(mktemp -d)"
trap 'rm -rf "$fixtures"' EXIT
printf 'a\tb\n1\t2\n' > "$fixtures/sample.tsv"
printf 'a,b\n1,2\n' > "$fixtures/sample.csv"
printf 'Sample text.\n' > "$fixtures/sample.md"
printf '1\n00:00:01,000 --> 00:00:02,000\nHi\n' > "$fixtures/sample.srt"
printf '{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"name":"a"},"geometry":{"type":"Point","coordinates":[1,2]}}]}\n' > "$fixtures/sample.geojson"
printf 'solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n' > "$fixtures/sample.stl"
printf 'v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n' > "$fixtures/sample.obj"
printf 'Title\n=====\n\nSample text.\n' > "$fixtures/sample.rst"
printf '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>\n' > "$fixtures/sample.svg"
python3 - "$fixtures" <<'PY'
import struct, sys, tarfile, wave, zipfile, zlib
d = sys.argv[1]
def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
rows = b"".join(b"\x00" + b"\xff\x00\x00" * 16 for _ in range(16))
with open(d + "/sample.png", "wb") as f:
    f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 16, 16, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
with zipfile.ZipFile(d + "/sample.zip", "w") as z:
    z.write(d + "/sample.tsv", "sample.tsv")
with tarfile.open(d + "/sample.tar", "w") as t:
    t.add(d + "/sample.tsv", "sample.tsv")
with wave.open(d + "/sample.wav", "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(8000)
    w.writeframes(struct.pack("<800h", *([0, 1000] * 400)))
with open(d + "/sample.psd", "wb") as f:
    f.write(b"8BPS" + struct.pack(">H6xHIIHHIIIH", 1, 3, 16, 16, 8, 3, 0, 0, 0, 0) + bytes([255] * 256) + bytes(512))
PY
for pair in md:docx png:gif wav:aiff wav:flac srt:vtt geojson:gpx tsv:pdf pdf:pptx; do
    if ! "$iqleb_bin" convert "$fixtures/sample.${pair%%:*}" --to "${pair##*:}" > /dev/null 2>&1; then
        echo "error: $iqleb_bin could not make the ${pair##*:} fixture from ${pair%%:*}" >&2
        exit 1
    fi
done

run_case() {
    local label="$1" to="$2" cmd_template="$3" inputs="${4:-}"
    local from ext tmp work input expected cmd beta=
    case "$to" in *-beta) beta=1 to=${to%-beta} ;; esac
    case "$to" in
        tsv) from=csv ext=tsv ;;
        csv | parquet | arrow | psv | json | jsonl | msgpack | bson | cbor | xlsx | ods) from=tsv ext="$to" ;;
        delimited-text) from=tsv ext=txt ;;
        docx | html | epub | odt) from=md ext="$to" ;;
        md | markdown) from=docx ext=md ;;
        txt | plain-text) from=md ext=txt ;;
        png) from=gif ext=png ;;
        jpg | bmp | tiff | webp | gif | tga | qoi | ico | icns | pdf) from=png ext="$to" ;;
        pnm) from=png ext=ppm ;;
        pptx) from=pdf ext=pptx ;;
        zip) from=tar ext=zip ;;
        7z | tar | tar.gz | tar.bz2 | tar.xz | tar.zst | gz | zst | xz | bz2 | lz4) from=zip ext="$to" ;;
        wav) from=aiff ext=wav ;;
        aiff | flac | m4a | caf | au) from=wav ext="$to" ;;
        srt) from=vtt ext=srt ;;
        ass | ssa | sbv | ttml | vtt | lrc) from=srt ext="$to" ;;
        geojson) from=gpx ext=geojson ;;
        stl) from=obj ext=stl ;;
        obj | ply) from=stl ext="$to" ;;
        gpx | kml | kmz) from=geojson ext="$to" ;;
        3g2 | 3gp | m4v | mkv | mov | mp4 | webm) echo "  skip  $label — no offline video fixture"; skipped=$((skipped + 1)); return ;;
        otf | ttf | woff | woff2) echo "  skip  $label — no offline font fixture"; skipped=$((skipped + 1)); return ;;
        *) echo "  FAIL  $label — no fixture mapped for target '$to'"; fail=$((fail + 1)); return ;;
    esac
    if [ -n "$beta" ]; then
        case "$to" in
            parquet | arrow | csv | tsv | psv | delimited-text | json | jsonl | msgpack | bson | cbor | xlsx | ods) from=geojson ;;
            docx | md | txt | html) from=rst ;;
            png) from=svg ;;
            jpg) from=pptx ;;
            bmp | tiff | webp | gif | tga | pnm | qoi | ico | icns) from=psd ;;
            pdf) from=csv ;;
            epub) from=pdf ;;
            wav | aiff) from=flac ;;
            zip | tar | tar.gz | 7z) echo "  skip  $label — no offline CAB or ISO fixture"; skipped=$((skipped + 1)); return ;;
        esac
    fi
    if [ -n "$inputs" ] && ! printf '%s\n' $inputs | grep -qxF "$from"; then
        echo "  FAIL  $label — its source .$from is not among the action's inputs"
        fail=$((fail + 1))
        return
    fi
    tmp="$(mktemp -d)"
    work="$tmp/dir with space"
    mkdir -p "$work"
    input="$work/my sample.$from"
    cp "$fixtures/sample.$from" "$input"
    expected="$work/my sample.$ext"
    cmd="${cmd_template//__FIXTURE__/\'$input\'}"

    if PATH="$iqleb_dir:$PATH" eval "$cmd" >"$tmp/out.log" 2>&1 && [ -f "$expected" ]; then
        echo "  ok    $label"
        pass=$((pass + 1))
    else
        echo "  FAIL  $label"
        sed 's/^/        /' "$tmp/out.log"
        fail=$((fail + 1))
    fi
    rm -rf "$tmp"
}

echo "Nautilus/Nemo/Caja scripts (executed directly, shebang honoured):"
for script in "$here"/nautilus/*.sh; do
    to=$(sed -n 's/^to="\(.*\)"$/\1/p' "$script")
    if [ ! -x "$script" ]; then
        echo "  FAIL  $(basename "$script") — not executable; Nautilus only lists executable scripts"
        fail=$((fail + 1))
        continue
    fi
    run_case "$(basename "$script")" "$to" \
        "NAUTILUS_SCRIPT_SELECTED_FILE_PATHS=__FIXTURE__ '$script'"
done

echo "Dolphin service menus (desktop-file-validate):"
if command -v desktop-file-validate >/dev/null 2>&1; then
    for desktop in "$here"/kde/*.desktop; do
        if report=$(desktop-file-validate "$desktop" 2>&1 < /dev/null) && [ -z "$report" ]; then
            echo "  ok    $(basename "$desktop")"
            pass=$((pass + 1))
        else
            echo "  FAIL  $(basename "$desktop")"
            printf '%s\n' "$report" | sed 's/^/        /'
            fail=$((fail + 1))
        fi
    done
else
    echo "  skip  desktop-file-validate not installed (install desktop-file-utils)"
fi

echo "Dolphin service menus (Exec= unescaped as a desktop-entry parser would):"
for desktop in "$here"/kde/*.desktop; do
    to=$(basename "$desktop" .desktop); to=${to#iqleb-convert-}
    exec_line=$(sed -n 's/^Exec=//p' "$desktop" | sed 's/\\\\/\\/g')
    run_case "$(basename "$desktop")" "$to" "${exec_line/\%F/__FIXTURE__}"
done

echo "Dolphin service menu skipped count (dash, backslash file names):"
stub="$(mktemp -d)"
printf '#!/bin/sh\nfor f in "$@"; do case "$f" in *.tsv) printf "skipped: already exists %%s\\n" "$f";; esac; done\n' > "$stub/iqleb"
printf '#!/bin/sh\nprintf "%%s\\n" "$2" > "%s/note"\n' "$stub" > "$stub/notify-send"
chmod +x "$stub/iqleb" "$stub/notify-send"
exec_line=$(sed -n 's/^Exec=//p' "$here/kde/iqleb-convert-csv.desktop" | sed 's/\\\\/\\/g')
exec_line=${exec_line/\%F/\'a\\cb.tsv\' \'c\\nd.tsv\'}
if PATH="$stub:$PATH" eval "$exec_line" > /dev/null 2>&1 && grep -q '^Nothing converted to CSV: 2 skipped' "$stub/note"; then
    echo "  ok    backslash file names are counted as skipped"
    pass=$((pass + 1))
else
    echo "  FAIL  backslash file names are miscounted: $(cat "$stub/note" 2>/dev/null)"
    fail=$((fail + 1))
fi
rm -rf "$stub"

echo "Thunar custom actions (<command> XML-unescaped, then shell-parsed):"
while IFS= read -r id; do
    to=$id
    command_line=$(python3 - "$here/xfce/iqleb-uca-fragment.xml" "$id" <<'PY'
import sys, xml.etree.ElementTree as E
path, want = sys.argv[1], sys.argv[2]
doc = open(path, encoding="utf-8").read()
root = E.fromstring("<actions>" + doc[doc.index("  <action>"):] + "</actions>")
for a in root.findall("action"):
    if a.find("unique-id").text.removeprefix("com.iqleb.desktop.convert.") == want:
        print(a.find("command").text)
        print(" ".join(p.removeprefix("*.") for p in a.find("patterns").text.split(";")))
PY
)
    inputs=${command_line#*$'\n'}
    command_line=${command_line%%$'\n'*}
    run_case "to $id" "$to" "${command_line/\%F/__FIXTURE__}" "$inputs"
done < <(grep -o '<unique-id>[^<]*</unique-id>' "$here/xfce/iqleb-uca-fragment.xml" \
    | sed 's|<unique-id>com\.iqleb\.desktop\.convert\.||; s|</unique-id>||')

echo
echo "$pass passed, $fail failed, $skipped skipped"
[ "$fail" -eq 0 ]
