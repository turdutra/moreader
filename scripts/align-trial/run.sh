#!/usr/bin/env bash
# Trial only: aligns every recording, with time and peak memory. $1 = data folder, $2 = binary.
set -euo pipefail
d=$1
bin=$2
r=$d/results
mkdir -p "$r"
a=$d/audio
run() { # name model epub threads audio...
  local name=$1 model=$2 epub=$3 threads=$4
  shift 4
  echo "== $name (threads $threads)"
  /usr/bin/time -f "$name $threads %e %U %M" -a -o "$r/time.txt" \
    "$bin" align --model "$d/$model" --epub "$d/books/$epub" --threads "$threads" \
    --out "$r/$name.json" --audio "$@" 2> "$r/$name.log" || { cat "$r/$name.log"; return 1; }
  cat "$r/$name.log"
}
# An intro of foreign audio, three minutes of something else inside, a minute missing.
ffmpeg -loglevel error -y -i "$a/dom_01.mp3" -i "$a/alice_04.mp3" -filter_complex \
  "[1:a]atrim=60:240,asetpts=PTS-STARTPTS[x];[0:a]atrim=0:400,asetpts=PTS-STARTPTS[p];[0:a]atrim=400:800,asetpts=PTS-STARTPTS[q];[0:a]atrim=860,asetpts=PTS-STARTPTS[s];[p][x][q][s]concat=n=4:v=0:a=1[o]" \
  -map "[o]" -ac 1 -ar 44100 -b:a 64k "$a/dom_mangled.mp3"
ffmpeg -loglevel error -y -i "$a/brad_02.mp3" "$a/brad_02.flac"

for t in 1 4; do run "one_chapter_t$t" en alice.epub $t "$a/alice_01.mp3"; done
run alice_book en alice.epub 4 "$a"/alice_??.mp3
run brad_02 en alice.epub 4 "$a/brad_02.mp3"
run brad_flac en alice.epub 4 "$a/brad_02.flac"
run raven en raven.epub 4 "$a/raven.m4b"
for i in 01 02 03; do run "dom_$i" pt dom.epub 4 "$a/dom_$i.mp3"; done
run dom_mangled pt dom.epub 4 "$a/dom_mangled.mp3"
echo "== one chapter under a limit of 700 MB"
/usr/bin/time -f "limit_700 4 %e %U %M" -a -o "$r/time.txt" "$bin" align --model "$d/en" \
  --epub "$d/books/alice.epub" --memory-mb 700 --out "$d/limit.json" --audio "$a/alice_01.mp3"
cat "$r/time.txt"
