# Merapi promo assets

Sources and build scripts for the Merapi logo and promo video.

## Logo: "Molten Walls"

The final kit is in `logo/final/`:

| File | Use |
|---|---|
| `merapi-mark.svg` | Symbol, full colour, for dark backgrounds |
| `merapi-mark-light.svg` | Symbol, full colour, for light backgrounds |
| `merapi-mark-flat.svg`, `merapi-mark-flat-light.svg` | Flat cut (no gradients), for dark and light backgrounds |
| `merapi-mark-mono.svg`, `merapi-mark-mono-dark.svg` | One colour: ash for dark backgrounds, obsidian for light ones |
| `merapi-lockup.svg`, `merapi-lockup-light.svg` | Symbol and wordmark, for dark and light backgrounds (text as outlines) |
| `merapi-app-icon-dark.svg`, `merapi-app-icon-light.svg` | App icons |
| `merapi-favicon.svg`, `favicon.ico`, `png/` | Favicon and PNG exports (16, 32, 180, 512 px) |
| `merapi-brand-board.svg`, `merapi-brand-board.png` | Brand board |

`logo/design-brief.txt` is the brief. `logo/explorations/` keeps the earlier rounds and the two shortlisted concepts.

Rebuild the kit and the concept boards (needs `google-chrome`, `ffmpeg` and the Ubuntu Sans font; set
`MERAPI_WORDMARK_FONT` to its path if it is not `/usr/share/fonts/truetype/ubuntu/UbuntuSans[wdth,wght].ttf`):

```sh
cd promo/logo
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
cd scripts && ../.venv/bin/python build_boards.py
```

## Video

The video (1920x1080, 30 fps, about 74 s) is published with the v0.1.0-preview.1 release:
[merapi-promo.mp4](https://github.com/RoiSoleil/merapi/releases/download/v0.1.0-preview.1/merapi-promo.mp4).
`./build_video.sh` writes it to `video/merapi-promo.mp4`, which is not tracked; the poster `video/poster.png` is.

- [script.md](video/script.md): storyboard, narration and sources for the preview.1 video. Its benchmark and compatibility figures are historical. See the [current performance results](../README.md#performance-on-real-projects) for the larger corpus.
- `video.html`, `video.css`, `video.js`: the animation, rendered frame by frame in headless Chrome. Open
  `video.html?t=12.5` in a browser to see the frame at 12.5 s.
- `make_audio.py`: narration text, Edge TTS voice-over and `timeline.json`/`timeline.js` (segment timings that drive
  the animation and the captions). Voice clips are cached in `audio/tts-<segment>-<hash>.mp3`, keyed on voice, rate and text.
- `make_music.py`: synthesized music bed and sound effects, cued on the narration.
- `render_video.mjs`: drives Chrome through the DevTools protocol and streams PNG frames to standard output.
- `build_video.sh`: audio, mix (narration at -16 LUFS), frames piped into `ffmpeg`, MP4 and poster.

Rebuild (needs `python3`, `node` 22+, `google-chrome`, `ffmpeg` and `ffprobe`):

```sh
cd promo/video
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
./build_video.sh
```

Only narration segments whose text changed are sent to Edge TTS (an online Microsoft service); `FORCE_TTS=1`
regenerates all of them. `EDGE_TTS` overrides the path of the `edge-tts` command.
