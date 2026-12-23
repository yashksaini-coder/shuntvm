"""Lays the narration onto the silent cuts and writes the finished films to dist/.

audio/voiceover.mp3 is one continuous read. Each "cuts" entry in timeline.json is
[start, end, film time]: a phrase in that read and the moment it should land.
"""

import json
import re
import shutil
import subprocess
from pathlib import Path

HERE = Path(__file__).parent
READ = HERE / "audio/voiceover.mp3"
timeline = json.loads((HERE / "timeline.json").read_text())
dist = HERE / "dist"
dist.mkdir(exist_ok=True)


def ffmpeg(*cmd):
    run = subprocess.run(["ffmpeg", "-y", "-hide_banner", *map(str, cmd)], capture_output=True, text=True)
    if run.returncode:
        raise SystemExit(run.stderr[-1500:])
    return run.stderr


if not READ.exists():
    raise SystemExit(f"missing {READ}: record the lines in timeline.json, then set their cuts")

cuts = [cut for line in timeline["vo"] for cut in line["cuts"]]
labels = "".join(f"[r{i}]" for i in range(len(cuts)))
graph = [f"[0:a]aresample=48000,aformat=channel_layouts=stereo,asplit={len(cuts)}{labels}"]
for i, (start, end, at) in enumerate(cuts):
    # Keep a little breath around each phrase; 8 ms ramps stop clicks at the cuts.
    head, tail = min(0.05, start), 0.09
    size = end - start + head + tail
    graph.append(
        f"[r{i}]atrim={start - head:.3f}:{end + tail:.3f},asetpts=PTS-STARTPTS,"
        f"afade=t=in:d=0.008,afade=t=out:st={size - 0.008:.3f}:d=0.008,"
        f"adelay={round((at - head) * 1000)}:all=1[p{i}]"
    )
phrases = "".join(f"[p{i}]" for i in range(len(cuts)))
length = timeline["duration"]
graph.append(f"{phrases}amix=inputs={len(cuts)}:normalize=0,apad=whole_dur={length},atrim=duration={length}[mix]")

raw, voice = HERE / "out/voice-raw.wav", HERE / "out/voice.wav"
ffmpeg("-i", READ, "-filter_complex", ";".join(graph), "-map", "[mix]", "-c:a", "pcm_f32le", raw)

# Two passes: measure, then correct to -14 LUFS, the usual level for online video.
target = "loudnorm=I=-14:TP=-1:LRA=11"
report = ffmpeg("-i", raw, "-af", f"{target}:print_format=json", "-f", "null", "-")
stats = json.loads(re.findall(r"\{[^{}]*\}", report)[-1])
measured = ":".join(f"measured_{k}={stats['input_' + k.lower()]}" for k in ("I", "TP", "LRA", "thresh"))
ffmpeg("-i", raw, "-af", f"{target}:{measured}:offset={stats['target_offset']}", "-ar", 48000, voice)

for cut, name in (("captioned", "shuntvm-demo"), ("clean", "shuntvm-demo-no-captions")):
    ffmpeg("-i", HERE / f"out/{cut}.mp4", "-i", voice, "-map", "0:v", "-map", "1:a", "-c:v", "copy",
           "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart", dist / f"{name}.mp4")
shutil.copy(HERE / "out/captions.srt", dist / "shuntvm-demo.srt")
print("wrote", ", ".join(sorted(p.name for p in dist.glob("shuntvm-demo*"))))
