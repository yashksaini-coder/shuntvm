# Demo video progress

| Step | Status | Artifact |
| --- | --- | --- |
| 1. Script and timings | done (approved) | `timeline.json` |
| 2. Manim scenes (lexer, yard, vm) | done | `manim/scenes.py` |
| 3. Terminal scenes (problem, drop, proof) | done | `terminal/` |
| 4. Silent cut + captions | done, awaiting feedback | `assemble.sh` -> `out/captioned.mp4`, `out/clean.mp4` |
| 5. Voiceover (ElevenLabs, calm narrator) | blocked 2026-12-22: speech generation returns a server error (QueryRejectedBySettings) for every voice and model tried, nothing charged. Voice: Caspian, `aYBKsdaXKq5dP7nn6PMg`. Sample first, then one file per line as `audio/vo/00.mp3` to `16.mp3`; write shuntvm as "shunt V M" | `audio/vo/` |
| 6. Sound effects | cue list done, 8 sounds to generate as `audio/sfx/NAME.mp3` | `sfx-cues.json` |
| 7. Music | deferred by choice | |
| 8. Final masters | mixer ready and tested with placeholder audio: `python3 mix.py [--music FILE]` | `out/` |

Manim setup: `uv venv --python 3.13 demo/manim/.venv && uv pip install --python demo/manim/.venv/bin/python manim==0.22.1`
