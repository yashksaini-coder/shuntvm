# Demo video progress

| Step | Status | Artifact |
| --- | --- | --- |
| 1. Script and timings | done (approved) | `timeline.json` |
| 2. Manim scenes (lexer, yard, vm) | in progress | `manim/scenes.py` |
| 3. Terminal scenes (problem, drop, proof) | in progress | `terminal/` |
| 4. Silent cut + captions | todo | `out/` |
| 5. Voiceover (ElevenLabs, calm narrator) | todo | `audio/` |
| 6. Sound effects | todo | `sfx-cues.json` |
| 7. Music | deferred by choice | |
| 8. Final masters | todo | `out/` |

Manim setup: `uv venv --python 3.13 demo/manim/.venv && uv pip install --python demo/manim/.venv/bin/python manim==0.22.1`
