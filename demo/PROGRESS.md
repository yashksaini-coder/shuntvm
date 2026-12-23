# Demo video progress

| Step | Status | Artifact |
| --- | --- | --- |
| 1. Script and timings | done (approved) | `timeline.json` |
| 2. Manim scenes (lexer, yard, vm) | done | `manim/scenes.py` |
| 3. Terminal scenes (problem, drop, proof) | done | `terminal/` |
| 4. Silent cut + captions | done, awaiting feedback | `assemble.sh` -> `out/captioned.mp4`, `out/clean.mp4` |
| 5. Voiceover (ElevenLabs, Caspian) | done, awaiting feedback; recorded on the website because the connector fails with QueryRejectedBySettings | `audio/voiceover.mp3` (not in git), phrase cuts in `timeline.json` |
| 6. Sound effects | optional: 8 sounds to generate from `sfx-prompts.txt` as `audio/sfx/NAME.mp3` | `sfx-cues.json` |
| 7. Music | build version chosen, level approved; "Fragment" by Lennon Hutton came from YouTube, so it needs a licence before publishing | `python3 mix.py --music audio/music.mp3 --music-start 7.45` |
| 8. Final masters | approved; music licence is the only blocker. `voice-only-*.mp4` is the same film without music | `out/final-captioned.mp4`, `out/final-clean.mp4` |

Manim setup: `uv venv --python 3.13 demo/manim/.venv && uv pip install --python demo/manim/.venv/bin/python manim==0.22.1`
