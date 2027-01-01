#!/bin/bash
# No `set -e`: this image carries third-party PPAs that 403, and a partial
# bootstrap that warns is better than one that aborts the session start.
set -uo pipefail

payload="$(cat)"
session_id="$(printf '%s' "$payload" | node -e '
let input = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => { input += chunk; });
process.stdin.on("end", () => {
  try {
    const value = JSON.parse(input).session_id || "";
    if (/^[a-zA-Z0-9_-]+$/.test(value)) process.stdout.write(value);
  } catch {}
});
' 2>/dev/null)"

repo="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
cd "$repo" || exit 0

say()  { printf 'session-start: %s\n' "$1"; }
bootstrap_complete=1
warn() { bootstrap_complete=0; printf 'session-start: %s\n' "$1" >&2; }
note() { printf 'session-start: %s\n' "$1" >&2; }

# gate-changed.mjs diffs against this marker, on every machine. Without it, it
# falls back to the merge-base with origin/main, which in a fresh clone is
# often far behind HEAD, and blames the session for that whole backlog.
git_dir="$(git rev-parse --git-dir 2>/dev/null)"
if [ -n "$git_dir" ]; then
  head="$(git rev-parse HEAD 2>/dev/null)"
  marker="claude-session-base"
  [ -n "$session_id" ] && marker="claude-session-base-$session_id"
  [ -n "$head" ] && printf '%s\n' "$head" > "$git_dir/$marker"

  find "$git_dir" -maxdepth 1 -type f \
    \( -name 'claude-session-base-*' -o -name 'claude-stop-gate-*' \) \
    -mtime +7 -delete 2>/dev/null || true
fi

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
  exit 0
fi

if git config --get core.hooksPath >/dev/null 2>&1; then
  say "Git hooks path already configured; leaving it unchanged"
else
  hooks_path_status=$?
  if [ "$hooks_path_status" -eq 1 ]; then
    if git config --local core.hooksPath .githooks; then
      say "Git hooks path set to .githooks"
    else
      warn "could not set Git hooks path to .githooks — pre-commit gate will not run"
    fi
  else
    warn "could not read Git hooks path; leaving it unchanged"
  fi
fi

# Same apt list as .github/actions/setup-rust/action.yml. Change one, change
# the other.
if pkg-config --exists gdk-3.0 webkit2gtk-4.1 2>/dev/null; then
  say "GTK/WebKit dev libraries already present"
else
  say "installing the GTK/WebKit dev libraries src-tauri needs…"
  sudo -n apt-get update -qq >/dev/null 2>&1 \
    || note "apt-get update reported errors; continuing to the install"
  if sudo -n apt-get install -y -qq \
      libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
      libsoup-3.0-dev libjavascriptcoregtk-4.1-dev patchelf xdg-utils >/dev/null 2>&1; then
    say "GTK/WebKit dev libraries installed"
  else
    warn "could not install the GTK/WebKit dev libraries — cargo clippy/test/build will fail on src-tauri and everything downstream of it"
  fi
fi

if [ -d node_modules ]; then
  say "node_modules already present"
elif command -v pnpm >/dev/null 2>&1; then
  say "installing frontend dependencies…"
  if pnpm install --frozen-lockfile >/dev/null 2>&1; then
    say "node_modules installed"
  else
    warn "pnpm install failed — pnpm typecheck / build / gui-smoke will fail"
  fi
else
  warn "pnpm is not on PATH — pnpm typecheck / build / gui-smoke will fail"
fi

CARGO_DENY_VERSION="0.20.2"
CARGO_DENY_SHA256="9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f"
if [ "$(cargo-deny --version 2>/dev/null)" = "cargo-deny ${CARGO_DENY_VERSION}" ]; then
  say "cargo-deny ${CARGO_DENY_VERSION} already present"
else
  say "installing cargo-deny ${CARGO_DENY_VERSION}…"
  tarball="cargo-deny-${CARGO_DENY_VERSION}-x86_64-unknown-linux-musl"
  url="https://github.com/EmbarkStudios/cargo-deny/releases/download/${CARGO_DENY_VERSION}/${tarball}.tar.gz"
  tmp="$(mktemp -d)"
  if ! curl -sSfL --max-time 120 "$url" -o "$tmp/deny.tar.gz"; then
    warn "could not download cargo-deny — run preflight with --skip deny"
  elif ! printf '%s  %s\n' "$CARGO_DENY_SHA256" "$tmp/deny.tar.gz" | sha256sum -c --status; then
    warn "cargo-deny download failed its sha256 check — run preflight with --skip deny"
  elif tar -xzf "$tmp/deny.tar.gz" -C "$tmp" && mkdir -p "$HOME/.cargo/bin" \
     && install -m 0755 "$tmp/$tarball/cargo-deny" "$HOME/.cargo/bin/cargo-deny" 2>/dev/null; then
    say "cargo-deny ${CARGO_DENY_VERSION} installed"
  else
    warn "could not place cargo-deny on PATH — run preflight with --skip deny"
  fi
  rm -rf "$tmp"
fi

rust_want="$(sed -n '1s/.*rustc \([0-9.]*\) .*/\1/p' docs/architecture/library-api-surface.tsv 2>/dev/null)"
rust_have() { rustc --version 2>/dev/null | cut -d' ' -f2; }
if [ -z "$rust_want" ]; then
  note "could not read the Rust version from docs/architecture/library-api-surface.tsv — the active Rust $(rust_have) was not checked"
elif [ "$(rust_have)" = "$rust_want" ]; then
  say "Rust $(rust_have) matches the API surface list"
else
  timeout 300 rustup update --no-self-update </dev/null >/dev/null 2>&1
  if [ "$(rust_have)" = "$rust_want" ]; then
    say "Rust updated to $rust_want"
  else
    warn "Rust $(rust_have) is not the $rust_want the API surface list was made with — preflight skips api-surface, and clippy and rustfmt can disagree with the merge gate's host"
  fi
fi

if rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu; then
  say "x86_64-pc-windows-gnu target already present"
elif rustup target add x86_64-pc-windows-gnu >/dev/null 2>&1; then
  say "x86_64-pc-windows-gnu target installed"
else
  warn "could not add the x86_64-pc-windows-gnu target — preflight will skip other-platform"
fi

if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  say "mingw-w64 already present"
elif sudo -n apt-get install -y -qq --no-install-recommends gcc-mingw-w64-x86-64 >/dev/null 2>&1; then
  say "mingw-w64 installed"
else
  warn "could not install gcc-mingw-w64-x86-64 — preflight will skip other-platform"
fi

if command -v strace >/dev/null 2>&1; then
  say "strace already present"
elif sudo -n apt-get install -y -qq --no-install-recommends strace >/dev/null 2>&1; then
  say "strace installed"
else
  warn "could not install strace — the offline socket guard test fails unless IQLEB_ALLOW_NO_STRACE=1"
fi

if cargo fetch --locked --offline </dev/null >/dev/null 2>&1; then
  say "locked crates already in the cargo cache"
elif cargo fetch --locked </dev/null >/dev/null 2>&1; then
  say "locked crates fetched into the cargo cache"
else
  warn "cargo fetch --locked failed — run it before \`cargo xtask preflight\`, whose offline steps fail on a missing crate"
fi

if [ "${IQLEB_WARM_CACHE:-1}" = "0" ]; then
  say "cargo cache warm-up is off (IQLEB_WARM_CACHE=0)"
elif [ -e target/.iqleb-warm ]; then
  say "cargo cache already warmed"
elif [ "$bootstrap_complete" -eq 1 ] && mkdir -p target 2>/dev/null; then
  warm_up() {
    exec 9>target/.iqleb-warm.lock
    flock -n 9 || exit 0
    exec >target/.iqleb-warm.log 2>&1
    export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
    local jobs="${CARGO_BUILD_JOBS:-2}" tests="test --workspace --locked --features iqleb/ts-export --no-run"
    warm_stage "${CARGO_BUILD_JOBS:-$(nproc)}" build -p xtask --locked
    warm_stage "$jobs" clippy --workspace --locked -- -D warnings
    warm_stage "$jobs" $tests --test integration
    warm_stage "$jobs" $tests --test integration_documents --test integration_columnar
    warm_stage "$jobs" $tests && touch target/.iqleb-warm
  }
  warm_stage() {
    local jobs="$1" pid
    shift
    while :; do
      CARGO_BUILD_JOBS="$jobs" setsid cargo "$@" &
      pid=$!
      while kill -0 "$pid" 2>/dev/null; do
        if blocks_a_command "$pid"; then
          echo "warm-up: stopped \`cargo $1\` for a waiting command"
          kill -TERM -- "-$pid"
          wait "$pid"
          sleep 3
          continue 2
        fi
        sleep 0.5
      done
      wait "$pid"
      return
    done
  }
  blocks_a_command() {
    awk -v group="$(pgrep -g "$1" | tr '\n' ' ')" '
      BEGIN { count = split(group, pids, " "); for (i = 1; i <= count; i++) own[pids[i]] = 1 }
      $2 == "->" { if ((held[$1] in own) && !($6 in own)) found = 1; next }
      { held[$1] = $5 }
      END { exit !found }' /proc/locks
  }
  export -f warm_up warm_stage blocks_a_command
  setsid nohup bash -c warm_up </dev/null >/dev/null 2>&1 &
  say "the cargo cache warm-up runs in the background and stops for a waiting cargo command; target/.iqleb-warm appears when it is done, target/.iqleb-warm.log has its output"
fi

if [ "$bootstrap_complete" -eq 1 ]; then
  say "ready — \`cargo xtask preflight\` can run in full"
else
  say "bootstrap incomplete — see the warnings above; \`cargo xtask preflight\` may fail or need --skip"
fi
exit 0
