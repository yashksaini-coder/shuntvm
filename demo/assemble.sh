#!/usr/bin/env bash
# Joins the six scene clips into out/clean.mp4 and out/captioned.mp4 in one pass.
# Manim writes untagged BT.601, the terminal renderer BT.709, so every clip is normalised to BT.709.
set -euo pipefail
cd "$(dirname "$0")"
python3 captions.py
mapfile -t scenes < <(python3 -c '
import json
for s in json.load(open("timeline.json"))["scenes"]: print(s["engine"] + "/" + s["id"])')

inputs=() graph="" joins=""
for i in "${!scenes[@]}"; do
  inputs+=(-i "out/${scenes[$i]}.mp4")
  [[ ${scenes[$i]} == manim/* ]] && matrix=bt601 || matrix=bt709
  graph+="[$i:v]scale=in_color_matrix=$matrix:out_color_matrix=bt709:in_range=tv:out_range=tv,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv,setsar=1[v$i];"
  joins+="[v$i]"
done
graph+="${joins}concat=n=${#scenes[@]}:v=1:a=0,split[clean][c];[c]ass=out/demo.ass[captioned]"
enc=(-an -c:v libx264 -preset medium -crf 14 -pix_fmt yuv420p -r 60 -movflags +faststart
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv)
ffmpeg -y -loglevel error "${inputs[@]}" -filter_complex "$graph" \
  -map "[clean]" "${enc[@]}" out/clean.mp4 -map "[captioned]" "${enc[@]}" out/captioned.mp4
for f in clean captioned; do
  echo "$f $(ffprobe -v error -select_streams v -show_entries stream=nb_frames,color_space:format=duration -of csv=p=0 out/$f.mp4 | tr '\n' ' ')"
done
