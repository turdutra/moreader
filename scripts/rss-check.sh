#!/usr/bin/env bash
# The server's memory budget (ADR 0018, "Memory"): start a release build on a fresh config folder
# with the fixtures library, wait for the startup scan, use it a little (sign in, list the books,
# fetch every cover), and fail if the resident memory is above the limits. Run by
# `just rss-check` and in CI.
#
# Usage: rss-check.sh <moreader binary>
#   RSS_PEAK_MAX_MB  VmHWM when the startup scan has finished (default 80)
#   RSS_IDLE_MAX_MB  VmRSS a few seconds after the server was used (default 45)
#   RSS_PORT         the local port the server listens on (default 18099)
#   MALLOC_ENV       allocator settings, "NAME=value ..." (default: the MALLOC_* lines of the
#                    Dockerfile; empty leaves glibc's defaults)
set -euo pipefail

bin=${1:?usage: rss-check.sh <moreader binary>}
peak_max=${RSS_PEAK_MAX_MB:-80}
idle_max=${RSS_IDLE_MAX_MB:-45}
port=${RSS_PORT:-18099}
root=$(cd "$(dirname "$0")/.." && pwd)
malloc_env=${MALLOC_ENV-$(grep -oE '\bMALLOC_[A-Z_]+=[0-9]+' "$root/Dockerfile" | xargs)}

if [ ! -d "$root/fixtures/library" ]; then
    echo "fixtures/library is missing: run 'just fixtures'" >&2
    exit 1
fi

work=$(mktemp -d)
pid=
cleanup() {
    if [ -n "$pid" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

fail() {
    echo "rss-check: $1" >&2
    cat "$work/server.log" >&2
    exit 1
}

# A copy with old modification times: the scanner skips files changed in the last minute, and a
# fresh checkout is exactly that.
mkdir "$work/config" "$work/library"
cp -r "$root/fixtures/library/." "$work/library/"
if [ -d "$root/fixtures/formats" ]; then
    cp -r "$root/fixtures/formats" "$work/library/formats"
fi
find "$work/library" -exec touch -d '2 hours ago' {} +

read -ra memory_env <<<"$malloc_env"
password=rss-check-password
# `env -i`: nothing of the caller's environment (provider tokens, other settings) reaches it.
env -i PATH="$PATH" NO_COLOR=1 RUST_LOG=info "${memory_env[@]}" \
    MOREADER_BIND="127.0.0.1:$port" \
    MOREADER_CONFIG_DIR="$work/config" \
    MOREADER_LIBRARIES="Fixtures=$work/library" \
    MOREADER_AUTO_MATCH=0 \
    MOREADER_ADMIN_USER=rss \
    MOREADER_ADMIN_PASSWORD="$password" \
    "$bin" >"$work/server.log" 2>&1 &
pid=$!

for _ in $(seq 1 300); do
    grep -q 'scan finished' "$work/server.log" && break
    kill -0 "$pid" 2>/dev/null || fail "the server stopped before the startup scan finished"
    sleep 0.2
done
grep 'scan finished' "$work/server.log" || fail "the startup scan did not finish within 60 s"

field() { awk -v key="$1:" '$1 == key { print $2 }' "/proc/$pid/status"; }
peak=$(($(field VmHWM) / 1024))

api="http://127.0.0.1:$port/api/v1"
token=$(curl -sSf -H 'content-type: application/json' \
    -d "{\"username\":\"rss\",\"password\":\"$password\"}" "$api/auth/login" |
    sed -n 's/.*"token":"\([^"]*\)".*/\1/p') || fail "cannot sign in"
[ -n "$token" ] || fail "cannot sign in"
get() { curl -sS -o /dev/null -w '%{http_code}\n' -H "authorization: Bearer $token" "$api/$1"; }
[ "$(get works)" = 200 ] || fail "cannot list the works"
covers=0
for id in $(seq 1 20); do
    for size in thumb full; do
        if [ "$(get "works/$id/cover?size=$size")" = 200 ]; then
            covers=$((covers + 1))
        fi
    done
done
[ "$covers" -gt 0 ] || fail "no cover was served"
sleep 5
idle=$(($(field VmRSS) / 1024))

echo "rss-check: ${malloc_env:-glibc defaults} threads=$(field Threads) covers=$covers"
echo "rss-check: scan peak VmHWM ${peak} MB (limit ${peak_max}), idle VmRSS after use ${idle} MB (limit ${idle_max})"

if [ "$idle" -gt "$idle_max" ] || [ "$peak" -gt "$peak_max" ]; then
    echo "rss-check: FAILED" >&2
    exit 1
fi
