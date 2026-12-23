# Demo film

Source for the 75-second shuntvm demo. The finished film is attached to the
[GitHub releases](https://github.com/yashksaini-coder/shuntvm/releases).

| Path | What it is |
| --- | --- |
| `timeline.json` | Single source of truth: scene lengths, palette, script and phrase timings |
| `manim/` | The lexer, shunting-yard and stack machine scenes, drawn with Manim |
| `terminal/` | The opening, error and closing scenes, drawn in a browser one frame at a time |
| `captions.py` | Turns the script into captions |
| `narrate.py` | Places each spoken phrase on its moment and writes the films |
| `build.sh` | Runs everything |

## Build

Needs `ffmpeg`, `uv`, Node 22 or later, Chromium at `/usr/bin/chromium`, and the
JetBrains Mono Nerd Font.

```bash
uv venv --python 3.13 manim/.venv
uv pip install --python manim/.venv/bin/python manim==0.22.1
npm ci --prefix terminal
./build.sh
```

The narration is not in the repository. Record the lines in `timeline.json` as
`audio/voiceover.mp3`, then update each phrase's `cuts`: start and end in the
recording, and the film time where it should land.

The films are written to `dist/`:

- `shuntvm-demo.mp4`, with captions
- `shuntvm-demo-no-captions.mp4`
- `shuntvm-demo.srt`, captions as a separate file
