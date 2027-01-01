#!/bin/sh
set -eu
deb=$1
version=$2
fail() {
  echo "install-check: $1" >&2
  exit 1
}
apt-get install -y "$deb" man-db
for binary in /usr/bin/iqleb /usr/bin/iqleb-app; do
  links=$(LC_ALL=C ldd -r "$binary" 2>&1) || fail "$links"
  case "$links" in
    *"not found"*|*"undefined symbol"*) fail "$links" ;;
  esac
done
printed=$(iqleb --version)
case "$printed" in
  *"$version"*) echo "iqleb --version: $printed" ;;
  *) fail "iqleb --version printed '$printed', not $version" ;;
esac
work=$(mktemp -d)
printf 'id,name\n1,Ada\n2,Lin\n' > "$work/data.csv"
iqleb convert "$work/data.csv" --to parquet
[ -s "$work/data.parquet" ] || fail "iqleb convert wrote no data.parquet"
report=$(iqleb inspect "$work/data.parquet" --json)
echo "$report" | grep -q '"rowCount": 2' || fail "iqleb inspect did not read back 2 rows: $report"
echo "$report" | grep -q '"Lin"' || fail "iqleb inspect did not read back the name column: $report"
echo "iqleb inspect read data.parquet back: 2 rows"
man=$(command -v man.REAL || command -v man)
page=$("$man" -w iqleb) || fail "man iqleb does not resolve"
[ -f "$page" ] || fail "man iqleb resolved to $page, not a file"
echo "man iqleb: $page"
dpkg -L iqleb > "$work/listed"
apt-get remove -y iqleb
left=""
while IFS= read -r path; do
  [ -e "$path" ] || [ -L "$path" ] || continue
  if [ ! -d "$path" ]; then
    left="$left $path"
    continue
  fi
  case "$path" in
    *[Ii]qleb*) left="$left $path" ;;
  esac
done < "$work/listed"
[ -z "$left" ] || fail "apt remove left files of the package:$left"
echo "apt remove iqleb: no file of the package is left ($(wc -l < "$work/listed") paths checked)"
