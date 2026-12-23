"""Projects timeline.json voiceover lines into captions: out/captions.srt and out/captions.ass."""

import json
from pathlib import Path

HERE = Path(__file__).parent
tl = json.loads((HERE / "timeline.json").read_text())
out = HERE / "out"
out.mkdir(exist_ok=True)


def ass_color(hex_rgb: str) -> str:
    r, g, b = hex_rgb[1:3], hex_rgb[3:5], hex_rgb[5:7]
    return f"&H00{b}{g}{r}".upper()


def stamp(t: float, sep: str, digits: int) -> str:
    units = round(t * 10**digits)
    s, frac = divmod(units, 10**digits)
    h, m, s = s // 3600, s // 60 % 60, s % 60
    hours = f"{h:02d}" if digits == 3 else f"{h}"
    return f"{hours}:{m:02d}:{s:02d}{sep}{frac:0{digits}d}"


lines = tl["vo"]
srt, events = [], []
for i, line in enumerate(lines):
    start = line["t"]
    following = lines[i + 1]["t"] if i + 1 < len(lines) else tl["duration"]
    # Hold briefly after the last phrase, never touching the next line.
    cut_in, cut_out, at = line["cuts"][-1]
    end = min(at + cut_out - cut_in + 0.5, following - 0.05)
    srt.append(f"{i + 1}\n{stamp(start, ',', 3)} --> {stamp(end, ',', 3)}\n{line['text']}\n")
    events.append(f"Dialogue: 0,{stamp(start, '.', 2)},{stamp(end, '.', 2)},Cap,,0,0,0,,{line['text']}")

(out / "captions.srt").write_text("\n".join(srt))
p = tl["palette"]
(out / "captions.ass").write_text(
    f"""[Script Info]
ScriptType: v4.00+
PlayResX: {tl['width']}
PlayResY: {tl['height']}

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV
Style: Cap,{tl['font']},60,{ass_color(p['text'])},{ass_color(p['bg'])},{ass_color(p['bg'])},-1,1,4,0,2,100,100,54

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
    + "\n".join(events)
    + "\n"
)
print(f"{len(lines)} captions")
