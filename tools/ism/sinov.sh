#!/usr/bin/env bash
# "Veluna" hech aytilmagan soatlab haqiqiy gapda ism necha marta eshitiladi.
set -euo pipefail
for til in uz_uz ru_ru tr_tr; do
  mkdir -p "gap/$til"
  curl -sSfL "https://huggingface.co/datasets/google/fleurs/resolve/main/data/$til/audio/test.tar.gz" | tar xz -C "gap/$til"
  # 16 bitli WAV: o'qiydigan dastur shuni kutadi.
  find "gap/$til" -name '*.wav' | while read -r f; do ffmpeg -nostdin -loglevel error -y -i "$f" -map_metadata -1 -fflags +bitexact -ac 1 -ar 16000 -c:a pcm_s16le "gap/$til/$(basename "$f" .wav).16.wav"; done
  cargo run -q --release -p veluna-voice --example ism -- "gap/$til"/*.16.wav > "$til.txt"
  grep wav "$til.txt" | sort -r > saralangan.txt; head -n 12 saralangan.txt
  echo "== $til: $(tail -n 1 "$til.txt")"
done
