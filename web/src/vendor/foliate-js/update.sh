#!/usr/bin/env bash
# Re-vendor foliate-js at a pinned commit:  ./update.sh [commit-sha]
# Without an argument it re-vendors the commit in COMMIT (a repeatable check: `git diff` must be
# empty). With a new SHA it vendors that one; then read the diff, run `npm run check`, `npm test`
# and open an EPUB, and write the new SHA into COMMIT and README.md.
set -euo pipefail
cd "$(dirname "$0")"
sha="${1:-$(cat COMMIT)}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
git clone --quiet https://github.com/johnfactotum/foliate-js.git "$tmp/src"
git -C "$tmp/src" checkout --quiet "$sha"
full="$(git -C "$tmp/src" rev-parse HEAD)"

# The library modules view.js can load (everything except the demo reader, its UI, tests and the
# bundled pdf.js build) plus the two bundled helpers (zip.js, fflate).
files="comic-book epubcfi epub fb2 fixed-layout mobi overlayer paginator pdf progress search text-walker tts view"
for f in $files; do cp "$tmp/src/$f.js" "./$f.js"; done
mkdir -p vendor/pdfjs
cp "$tmp/src/vendor/zip.js" "$tmp/src/vendor/fflate.js" vendor/
cp "$tmp/src/LICENSE" LICENSE
cat > vendor/pdfjs/pdf.mjs <<'STUB'
// Not part of foliate-js. foliate's own PDF adapter (`pdf.js`) imports this file, but moreader
// reads PDFs with `pdfjs-dist` from npm (see src/lib/reader/pdf.ts) and never opens a PDF
// through foliate. The empty file only keeps the bundler happy; `update.sh` recreates it.
export {};
STUB
echo "$full" > COMMIT
echo "vendored foliate-js $full"
