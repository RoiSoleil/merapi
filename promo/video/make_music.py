from pathlib import Path
import json, math, random, wave, array

BASE = Path(__file__).resolve().parent
AUDIO = BASE / 'audio'
TIMELINE = json.loads((BASE / 'timeline.json').read_text())
TOTAL = TIMELINE['total']
STARTS = {s['id']: s['start'] for s in TIMELINE['segments']}


def at(sid, dt):
    return STARTS[sid] + dt

SR = 48000
N = int(round(TOTAL * SR))

# simple warm synth bed + subtle UI sounds, deterministic
music_l = array.array('f', [0.0]) * N
music_r = array.array('f', [0.0]) * N
sfx = array.array('f', [0.0]) * N

rng = random.Random(20261215)

# chord progression: 2.4s each (100 bpm, 4 beats)
chords = [
    [73.42, 110.00, 174.61, 329.63],  # Dm add9
    [58.27, 87.31, 146.83, 220.00],   # Bb maj7
    [87.31, 130.81, 220.00, 329.63],  # F
    [65.41, 98.00, 164.81, 293.66],   # C add9
]
bar_len = 2.4
beat = 0.6
fade_in = 1.2
fade_out = 2.4

for i in range(N):
    t = i / SR
    bar = int(t / bar_len)
    chord = chords[bar % len(chords)]
    local = t - bar * bar_len

    # slow chord pad (sine with gentle attack/release per bar and L/R detune)
    env_bar = min(1.0, local / 0.5) * min(1.0, (bar_len - local) / 0.6)
    l = 0.0
    r = 0.0
    for idx, f in enumerate(chord):
        a = (0.052 if idx < 2 else 0.028) * env_bar
        lfo = 0.84 + 0.16 * math.sin(2 * math.pi * (0.11 + idx * 0.017) * t + idx)
        l += a * lfo * math.sin(2 * math.pi * (f - 0.17) * t + idx * 0.7)
        r += a * lfo * math.sin(2 * math.pi * (f + 0.17) * t + idx * 0.7 + 0.5)

    # gentle pulse bass on each beat
    bt = t % beat
    bass_env = math.exp(-bt * 7.5)
    if bt < 0.6:
        bf = chord[0]
        b = 0.075 * bass_env * math.sin(2 * math.pi * bf * t)
        l += b * 0.72
        r += b * 0.72
        # soft thump
        th = 0.035 * math.exp(-bt * 24) * math.sin(2 * math.pi * (52 + 20 * math.exp(-bt * 30)) * t)
        l += th
        r += th

    # airy tick on the offbeat
    ot = (t + beat / 2) % beat
    if ot < 0.045:
        nz = (rng.random() * 2 - 1) * math.exp(-ot * 90) * 0.018
        l += nz * 0.7
        r += nz * 1.0
        sh = 0.012 * math.exp(-ot * 70) * math.sin(2 * math.pi * 5200 * t)
        l += sh
        r += sh

    # master fades
    fade = 1.0
    if t < fade_in:
        fade = t / fade_in
    if t > TOTAL - fade_out:
        fade = min(fade, max(0.0, (TOTAL - t) / fade_out))
    music_l[i] = l * fade
    music_r[i] = r * fade


def add_ping(start, freq, dur, amp, decay):
    s0 = int(start * SR)
    n = int(dur * SR)
    for j in range(n):
        if s0 + j >= N:
            break
        dt = j / SR
        v = amp * math.exp(-dt * decay) * math.sin(2 * math.pi * freq * dt)
        sfx[s0 + j] += v


def add_whoosh(start, dur=0.55, amp=0.13):
    s0 = int(start * SR)
    n = int(dur * SR)
    r = random.Random(int(start * 1000) + 7)
    lp = 0.0
    for j in range(n):
        if s0 + j >= N:
            break
        p = j / n
        nz = r.random() * 2 - 1
        lp = lp * 0.86 + nz * 0.14
        env = math.sin(math.pi * p) ** 2
        sweep = 0.5 + 0.5 * math.sin(2 * math.pi * (1.6 * p) - 0.6)
        v = (nz * 0.45 + lp * 1.7) * env * sweep * amp
        sfx[s0 + j] += v


def add_boom(start, amp=0.14):
    s0 = int(start * SR)
    n = int(0.55 * SR)
    for j in range(n):
        if s0 + j >= N:
            break
        dt = j / SR
        v = amp * math.exp(-dt * 10) * math.sin(2 * math.pi * (54 * dt + 8 * dt * dt))
        sfx[s0 + j] += v


for st in [at('s2', -1.434), at('s5', -1.164), at('s6', -1.386), at('s9', -1.198), at('s11', -1.228)]:
    add_whoosh(st, 0.55, 0.11)
    add_boom(st + 0.32, 0.10)
pings = [
    at('s3', -0.026), at('s3', 1.054), at('s3', 2.304),
    at('s4', -0.018), at('s4', 0.632), at('s4', 1.282), at('s4', 2.532),
    at('s5', 2.036),
    at('s7', 0.87), at('s7', 3.1), at('s7', 5.95), at('s7', 7.2),
    at('s8', 0.038), at('s8', 0.738), at('s8', 1.538),
    at('s9', 2.75), at('s9', 3.48), at('s9', 4.25), at('s9', 5.01), at('s9', 5.76), at('s9', 6.9), at('s9', 7.5),
    at('s11', -0.828), at('s11', 0.272), at('s11', 1.972),
]
for k, t0 in enumerate(pings):
    add_ping(t0, 1480.0 if k % 2 else 1240.0, 0.14, 0.017, 36.0)
for k, f in enumerate([880.0, 1108.73, 1318.5]):
    add_ping(at('s10', 0.018 + 0.1 * k), f, 0.5, 0.0225, 8.0)


def write_mono(path, data):
    with wave.open(str(path), 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        frames = bytearray()
        for v in data:
            s = int(max(-1.0, min(1.0, v)) * 32767)
            frames += int(s).to_bytes(2, 'little', signed=True)
        w.writeframes(frames)


def write_stereo(path, left, right):
    with wave.open(str(path), 'wb') as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        frames = bytearray()
        for l, r in zip(left, right):
            sl = int(max(-1.0, min(1.0, l)) * 32767)
            sr = int(max(-1.0, min(1.0, r)) * 32767)
            frames += int(sl).to_bytes(2, 'little', signed=True)
            frames += int(sr).to_bytes(2, 'little', signed=True)
        w.writeframes(frames)


write_stereo(AUDIO / 'music.wav', music_l, music_r)
write_mono(AUDIO / 'sfx_mono.wav', sfx)
print('wrote music.wav and sfx_mono.wav', TOTAL)
