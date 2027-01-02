#!/usr/bin/env bash
# Trial only: the models, books and recordings, into $1. Nothing of it belongs in the repository.
set -euo pipefail
out=$1
mkdir -p "$out"/{en,pt,books,audio}
get() { curl -fsSL --retry 5 --retry-delay 10 -o "$2" "$1"; }
hf=https://huggingface.co/OpenVoiceOS-Model-Exports
get $hf/stt_en_quartznet15x5_onnx/resolve/7a983936e91e5b23d0cf08ddedfad1ab0cbcf5cb/model.onnx "$out/en/model.onnx"
get $hf/stt_en_quartznet15x5_onnx/resolve/7a983936e91e5b23d0cf08ddedfad1ab0cbcf5cb/vocab.txt "$out/en/vocab.txt"
pt=$hf/dominguesm-stt_pt_quartznet15x5_ctc_small_onnx/resolve/f05e27624aa963455755dcecd0e134ab88b450ce
get $pt/model.onnx "$out/pt/model.onnx"
get $pt/vocab.txt "$out/pt/vocab.txt"
echo '{"language":"en"}' > "$out/en/voice.json"
echo '{"language":"pt"}' > "$out/pt/voice.json"
sha256sum -c <<SUMS
a8e0a53087cb5deacc90653f186e774906bdee7c54d58f6e0656816f3e571d12  $out/en/model.onnx
fdfa875c79770d7b552cb60a30942848f6ffbcef6ea4586cf9c49ab160e68639  $out/pt/model.onnx
SUMS
get https://www.gutenberg.org/ebooks/11.epub3.images "$out/books/alice.epub"
get https://www.gutenberg.org/ebooks/55752.epub3.images "$out/books/dom.epub"
get https://www.gutenberg.org/ebooks/17192.epub3.images "$out/books/raven.epub"
ia=https://www.archive.org/download
for i in $(seq -w 1 12); do
  get "$ia/alice_wonderland_0711_librivox/alice_${i}_carroll_64kb.mp3" "$out/audio/alice_$i.mp3"
done
get $ia/alice_in_wonderland_librivox/wonderland_ch_02_64kb.mp3 "$out/audio/brad_02.mp3"
for i in 01 02 03; do
  get "$ia/dom_casmurro_2102_librivox/domcasmurro_${i}_assis_64kb.mp3" "$out/audio/dom_$i.mp3"
done
python3 fixtures/fetch.py
cp fixtures/library/the_raven_librivox.m4b "$out/audio/raven.m4b"
du -sh "$out/audio"
