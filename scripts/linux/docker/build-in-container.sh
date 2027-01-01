#!/bin/sh
set -eu
version=$1
deb_name="Iqleb_${version}_amd64.deb"
cd /src
rm -rf target/release/bundle/deb
pnpm install --frozen-lockfile
pnpm build
pnpm tauri build --bundles deb
deb="target/release/bundle/deb/$deb_name"
if [ ! -f "$deb" ]; then
  echo "build-deb: the build did not produce $deb" >&2
  ls target/release/bundle/deb >&2 || true
  exit 1
fi
payload=$(mktemp -d)
dpkg-deb -x "$deb" "$payload"
cargo xtask check-release-layout --layout deb --dir "$payload"
desktop-file-validate "$payload"/usr/share/applications/*.desktop
echo "desktop-file-validate: no problems"
node scripts/linux/deb-checks.mjs --deb "$deb" --payload "$payload" --version "$version" --template src-tauri/linux/iqleb.desktop
cp "$deb" "/out/$deb_name"
cargo xtask sha256sums --out /out/SHA256SUMS "/out/$deb_name"
