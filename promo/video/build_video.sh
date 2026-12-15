#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

EDGE_TTS="${EDGE_TTS:-.venv/bin/edge-tts}"
FPS="${FPS:-30}"

EDGE_TTS="$EDGE_TTS" python3 make_audio.py
python3 make_music.py

ffmpeg -y -v error \
  -i audio/narration.wav -i audio/music.wav -i audio/sfx_mono.wav \
  -filter_complex "[0:a]aresample=48000,pan=stereo|c0=c0|c1=c0,loudnorm=I=-16:TP=-1.5:LRA=11[v];[1:a]aresample=48000,volume=0.38[m];[2:a]aresample=48000,pan=stereo|c0=c0|c1=c0,volume=1.45[s];[v][m][s]amix=inputs=3:duration=longest:dropout_transition=0:normalize=0,volume=-0.6dB,alimiter=limit=0.79:level=false[out]" \
  -map "[out]" -ar 48000 -c:a pcm_s16le audio/mix.wav

FPS="$FPS" node render_video.mjs | ffmpeg -y -v error \
  -f image2pipe -c:v png -framerate "$FPS" -i - -i audio/mix.wav \
  -c:v libx264 -preset slow -crf 17 -pix_fmt yuv420p \
  -c:a aac -b:a 192k -movflags +faststart -shortest merapi-promo.mp4

POSTER_AT="$(python3 -c "import json; s = {x['id']: x for x in json.load(open('timeline.json'))['segments']}; print(s['s5']['end'] - 0.2)")"
ffmpeg -y -v error -ss "$POSTER_AT" -i merapi-promo.mp4 -frames:v 1 poster.png
echo "Wrote $(pwd)/merapi-promo.mp4 and poster.png"
