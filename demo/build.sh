#!/usr/bin/env bash
# Builds the demo film into dist/. Scenes already in out/ are reused; delete one to re-render it.
#
# Manim writes untagged BT.601, the terminal renderer BT.709, so every clip is normalised to BT.709.
set -euo pipefail
cd "$(dirname "$0")"

renders=()
if ! ls out/manim/{lexer,yard,vm}.mp4 >/dev/null 2>&1; then
  manim/render.sh & renders+=($!)
fi
if ! ls out/terminal/{problem,drop,proof}.mp4 >/dev/null 2>&1; then
  node terminal/render.mjs & renders+=($!)
fi
for pid in "${renders[@]}"; do wait "$pid"; done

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
graph+="${joins}concat=n=${#scenes[@]}:v=1:a=0,split[clean][c];[c]ass=out/captions.ass[captioned]"
enc=(-an -c:v libx264 -preset medium -crf 14 -pix_fmt yuv420p -r 60 -movflags +faststart
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv)
ffmpeg -y -loglevel error "${inputs[@]}" -filter_complex "$graph" \
  -map "[clean]" "${enc[@]}" out/clean.mp4 -map "[captioned]" "${enc[@]}" out/captioned.mp4
python3 narrate.py
