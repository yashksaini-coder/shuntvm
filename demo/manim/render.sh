#!/usr/bin/env bash
# Renders the three finals in parallel to ../out/manim, then checks size, fps and frame count.
set -euo pipefail
cd "$(dirname "$0")"
out=../out/manim; mkdir -p "$out"
pids=()
for s in Lexer Yard Vm; do
  .venv/bin/manim render -r 1920,1080 --fps 60 --disable_caching --progress_bar none \
    --media_dir media scenes.py "$s" >"$out/${s,,}.log" 2>&1 & pids+=($!)
done
for p in "${pids[@]}"; do wait "$p"; done
for s in Lexer Yard Vm; do
  id=${s,,}
  cp "media/videos/scenes/1080p60/$s.mp4" "$out/$id.mp4"
  want=$(python3 -c "import json;t=json.load(open('../timeline.json'));print(next(s['secs'] for s in t['scenes'] if s['id']=='$id')*t['fps'])")
  got=$(ffprobe -v error -count_frames -select_streams v -of csv=p=0 \
    -show_entries stream=width,height,r_frame_rate,nb_read_frames "$out/$id.mp4")
  echo "$id $got"
  [[ $got == "1920,1080,60/1,$want" ]] || { echo "$id: expected $want frames" >&2; exit 1; }
  grep -aE "HIT|LATE" "$out/$id.log"
done
