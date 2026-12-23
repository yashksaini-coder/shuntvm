"""Mixes voiceover, sound effects and optional music onto the silent cuts.

usage: python3 mix.py [--music FILE] [--music-start SECONDS] [--name NAME]
  audio/voiceover.mp3   the full read; timeline.json "cuts" are [start, end, film time] per phrase
  audio/sfx/NAME.mp3    one file per sound named in sfx-cues.json
Missing files are reported and skipped, so a partial mix still previews.
Writes out/NAME-captioned.mp4 and out/NAME-clean.mp4 (NAME defaults to final) at -14 LUFS.
"""

import argparse
import json
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).parent
args = argparse.ArgumentParser()
args.add_argument("--music", type=Path)
args.add_argument("--music-start", type=float, default=0, help="where in the track the film begins")
args.add_argument("--name", default="final")
opts = args.parse_args()
music = opts.music
tl = json.loads((HERE / "timeline.json").read_text())
cues = json.loads((HERE / "sfx-cues.json").read_text())["cues"]
length = tl["duration"]


def ffmpeg(*cmd):
    run = subprocess.run(["ffmpeg", "-y", "-hide_banner", *map(str, cmd)], capture_output=True, text=True)
    if run.returncode:
        raise SystemExit(run.stderr[-1500:])
    return run.stderr


def peak(path):
    """Returns (peak dB, seconds to the loudest 10 ms window), so hits land on the cue."""
    levels = "asetnsamples=441,astats=metadata=1:reset=1,ametadata=print:key=lavfi.astats.Overall.Peak_level"
    log = ffmpeg("-i", path, "-af", f"aresample=44100,{levels}", "-f", "null", "-")
    found = re.findall(r"pts_time:([\d.]+).*?Peak_level=(-?[\d.]+|-inf)", log, re.S)
    at, db = max(found, key=lambda pair: float(pair[1]))
    return float(db), float(at)


def seconds(path):
    probe = ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(path)]
    return float(subprocess.check_output(probe, text=True))


inputs, chains, voice, effects, missing = [], [], [], [], []


def place(path, start, gain, group, cut=None):
    n = len(inputs) // 2
    inputs.extend(["-i", path])
    if cut:  # keep breath around the phrase; 8 ms ramps stop clicks at the cut
        head, tail = min(0.05, cut[0]), 0.09
        size = cut[1] - cut[0] + head + tail
        chains.append(
            f"[{n}:a]aresample=48000,aformat=channel_layouts=stereo,atrim={cut[0] - head:.3f}:{cut[1] + tail:.3f},"
            f"asetpts=PTS-STARTPTS,afade=t=in:d=0.008,afade=t=out:st={size - 0.008:.3f}:d=0.008,"
            f"volume={gain:.2f}dB,adelay={round((start - head) * 1000)}:all=1[a{n}]"
        )
        group.append(f"[a{n}]")
        return
    trim = f"atrim=start={-start:.3f},asetpts=PTS-STARTPTS," if start < 0 else ""
    chains.append(
        f"[{n}:a]aresample=48000,aformat=channel_layouts=stereo,{trim}"
        f"volume={gain:.2f}dB,adelay={max(0, round(start * 1000))}:all=1[a{n}]"
    )
    group.append(f"[a{n}]")


read = HERE / "audio/voiceover.mp3"
if read.exists():
    gain = -3 - peak(read)[0]
    for line in tl["vo"]:
        for start, end, at in line["cuts"]:
            place(read, at, gain, voice, cut=(start, end))
else:
    missing.append(read.name)

for cue in cues:
    path = HERE / f"audio/sfx/{cue['sound']}.mp3"
    if not path.exists():
        missing.append(path.name)
        continue
    db, hit = peak(path)
    place(path, cue["t"] - hit, cue["db"] - db, effects)

if missing:
    print("missing:", ", ".join(sorted(set(missing))))
if not voice and not effects:
    raise SystemExit("nothing to mix")


def bus(group, name):
    if group:
        chains.append(f"{''.join(group)}amix=inputs={len(group)}:normalize=0,apad=whole_dur={length}[{name}]")
        return [f"[{name}]"]
    return []


stems = bus(effects, "fx")
speech = bus(voice, "vo")
if music:
    n = len(inputs) // 2
    inputs.extend(["-i", music])
    # -11 dB sits well under the read; the 2.8 kHz dip leaves room for consonants.
    bed = (
        f"[{n}:a]aresample=48000,aformat=channel_layouts=stereo,"
        f"atrim={opts.music_start}:{opts.music_start + length},asetpts=PTS-STARTPTS,volume=-11dB,"
        f"equalizer=f=2800:t=q:w=1:g=-4,afade=t=in:d=0.4,afade=t=out:st={length - 2}:d=2"
    )
    if speech:  # the bed ducks whenever the narrator speaks
        chains.append("[vo]asplit[vox][key]")
        chains.append(f"{bed}[bed];[bed][key]sidechaincompress=threshold=0.03:ratio=3:attack=60:release=700[bgm]")
        speech = ["[vox]"]
    else:
        chains.append(f"{bed}[bgm]")
    stems.append("[bgm]")
stems += speech
chains.append(f"{''.join(stems)}amix=inputs={len(stems)}:normalize=0,atrim=duration={length}[mix]")

raw, final = HERE / f"out/{opts.name}-raw.wav", HERE / f"out/{opts.name}.wav"
ffmpeg(*inputs, "-filter_complex", ";".join(chains), "-map", "[mix]", "-c:a", "pcm_f32le", raw)
target = "loudnorm=I=-14:TP=-1:LRA=11"
stats = json.loads(re.findall(r"\{[^{}]*\}", ffmpeg("-i", raw, "-af", f"{target}:print_format=json", "-f", "null", "-"))[-1])
measured = ":".join(f"measured_{k}={stats['input_' + v]}" for k, v in (("I", "i"), ("TP", "tp"), ("LRA", "lra"), ("thresh", "thresh")))
ffmpeg("-i", raw, "-af", f"{target}:{measured}:offset={stats['target_offset']}", "-ar", 48000, final)
for cut in ("captioned", "clean"):
    ffmpeg("-i", HERE / f"out/{cut}.mp4", "-i", final, "-map", "0:v", "-map", "1:a", "-c:v", "copy",
           "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart", HERE / f"out/{opts.name}-{cut}.mp4")
    print(f"{opts.name}-{cut}.mp4 {seconds(HERE / f'out/{opts.name}-{cut}.mp4'):.2f}s")
