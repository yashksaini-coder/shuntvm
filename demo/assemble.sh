#!/usr/bin/env bash
# Joins the six scene clips into out/clean.mp4, then burns captions into out/captioned.mp4.
set -euo pipefail
cd "$(dirname "$0")"
python3 captions.py
python3 - > out/concat.txt <<'PY'
import json
for s in json.load(open("timeline.json"))["scenes"]:
    print(f"file '{s['engine']}/{s['id']}.mp4'")
PY
enc=(-c:v libx264 -preset medium -crf 14 -pix_fmt yuv420p -r 60 -movflags +faststart -loglevel error)
ffmpeg -y -f concat -i out/concat.txt -an "${enc[@]}" out/clean.mp4
ffmpeg -y -i out/clean.mp4 -vf "ass=out/demo.ass" -an "${enc[@]}" out/captioned.mp4
for f in clean captioned; do
  echo "$f $(ffprobe -v error -show_entries format=duration -of csv=p=0 out/$f.mp4)s"
done
