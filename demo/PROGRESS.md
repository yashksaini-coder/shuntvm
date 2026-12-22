# Demo video progress

| Step | Status | Artifact |
| --- | --- | --- |
| 1. Script and timings | done (approved) | `timeline.json` |
| 2. Manim scenes (lexer, yard, vm) | done | `manim/scenes.py` |
| 3. Terminal scenes (problem, drop, proof) | done | `terminal/` |
| 4. Silent cut + captions | done, awaiting feedback | `assemble.sh` -> `out/captioned.mp4`, `out/clean.mp4` |
| 5. Voiceover (ElevenLabs, calm narrator) | next: needs a session where the ElevenLabs tools load; send a voice sample before the full read | `audio/` |
| 6. Sound effects | cue list drafted, sounds todo | `sfx-cues.json` |
| 7. Music | deferred by choice | |
| 8. Final masters | todo | `out/` |

Manim setup: `uv venv --python 3.13 demo/manim/.venv && uv pip install --python demo/manim/.venv/bin/python manim==0.22.1`
