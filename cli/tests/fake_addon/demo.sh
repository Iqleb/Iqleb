#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
iqleb=$(realpath "${1:?usage: demo.sh <path to iqleb>}")
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
export XDG_DATA_HOME=$home/data
folder=$XDG_DATA_HOME/iqleb/addons/example-photo
hello='say {"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}'
mkdir -p "$folder"
cd "$home"

rustc --edition 2021 "$here/main.rs" -o "$folder/fake"
printf input > photo.heic
printf 'P6\n2 1\n255\nabcdef' > good.ppm
"$iqleb" convert good.ppm -o "$folder/good.png" > /dev/null
head -c 40 "$folder/good.png" > "$folder/cut.png"

install() {
  printf '%s\n' "$1" > "$folder/script"
  local files
  files=$(cd "$folder" && sha256sum fake script good.png cut.png | awk '{printf "%s\"%s\": \"%s\"", (NR > 1 ? ", " : ""), $2, $1}')
  cat > "$folder/addon.json" <<JSON
{"manifest": 1, "id": "example-photo", "name": "Example", "publisher": "Nobody",
 "version": "1.0.0", "protocol": [1], "executable": {"linux-x86_64": "fake"},
 "files": {$files},
 "routes": [{"input": "heic", "output": "png", "inspect": true}],
 "licence": "MIT", "licenceFile": "script", "patentNote": "None known.",
 "permissions": {"network": false}, "deterministic": true}
JSON
  echo yes | "$iqleb" addons enable example-photo > enabled.txt 2>&1
}

refused() {
  printf '\n== %s\n' "$1"
  if "$iqleb" convert photo.heic -o bad.png < /dev/null; then
    echo "NOT REFUSED: $1"
    exit 1
  fi
  if [ -e bad.png ]; then
    echo "A REFUSED FILE WAS PUBLISHED: $1"
    exit 1
  fi
}

refused "Add-ons are off, which is the default"

printf '\n== Turn add-ons on, enable the fake add-on, convert one file\n'
"$iqleb" addons on
install "author good"
cat enabled.txt
"$iqleb" convert photo.heic -o photo.png < /dev/null
cmp photo.png "$folder/good.png"

install "author cut-output"
refused "Bad add-on 1: its output is cut off"

install "hear hello
$hello
hear convert
say {\"type\":\"done\"}"
refused "Bad add-on 2: it says done and wrote nothing"

install "author good"
printf 'changed\n' >> "$folder/script"
refused "Bad add-on 3: its files changed after it was enabled"

printf '\nDone: one file converted, three bad add-ons refused.\n'
