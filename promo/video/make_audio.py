import hashlib
import json
import os
import shutil
import subprocess
import wave
from pathlib import Path

BASE = Path(__file__).resolve().parent
AUDIO = BASE / 'audio'
EDGE = os.environ.get('EDGE_TTS') or shutil.which('edge-tts') or str(BASE / '.venv' / 'bin' / 'edge-tts')

VOICE = 'en-US-AndrewNeural'
RATE = '+10%'
SR = 48000

SEGMENTS = [
    dict(id='s1', scene='intro',
         text="Meet Merapi: a Java compiler written in Rust, built as a drop-in replacement for javac."),
    dict(id='s2', scene='easy',
         text="No rewrites, no migration. Keep your build as it is."),
    dict(id='s3', scene='easy',
         text="Same command line, equivalent class files, diagnostics in the same format."),
    dict(id='s4', scene='easy',
         text="Use the javac alias, point Maven or Gradle at it, or try one module first."),
    dict(id='s5', scene='speed',
         text="On real projects, Merapi compiles four point three times faster than javac at the median. The full build is one point three six times faster.",
         caption="On real projects, Merapi compiles 4.3 times faster than javac at the median. The full build is 1.36 times faster."),
    dict(id='s6', scene='compat', rate='+20%',
         text="Java eight through twenty-seven, plus twenty-eight EA: modules, generics, lambdas, records, sealed types, switch patterns.",
         caption="Java 8 through 27, plus 28 EA: modules, generics, lambdas, records, sealed types, switch patterns."),
    dict(id='s7', scene='compat',
         text="Annotation processors like MapStruct and Lombok, and plug-ins like Error Prone, run in an embedded javac. Then Merapi compiles the result."),
    dict(id='s8', scene='compat',
         text="It also plugs into Maven in-process, and exposes a standard Java compiler API."),
    dict(id='s9', scene='tested',
         text="Compatibility is tested differentially against javac twenty-one, twenty-five, twenty-six, twenty-seven and twenty-eight EA, with the jtreg and JDT Core suites.",
         caption="Compatibility is tested differentially against javac 21, 25, 26, 27 and 28 EA, with the jtreg and JDT Core suites."),
    dict(id='s10', scene='tested',
         text="On Linux, all nine hundred and ninety-nine real projects build with both compilers.",
         caption="On Linux, all 999 real projects build with both compilers."),
    dict(id='s11', scene='outro',
         text="Merapi one point zero is available now. Try it on your next Java build, and tell me what breaks.",
         caption="Merapi 1.0 is available now. Try it on your next Java build, and tell me what breaks."),
]

LEAD = {'intro': 1.0, 'easy': 0.8, 'speed': 0.75, 'compat': 0.85, 'tested': 0.8, 'outro': 1.0}
GAP_AFTER = {'s1': 0.7, 's2': 0.25, 's3': 0.25, 's4': 0.7, 's5': 0.7, 's6': 0.154,
             's7': 0.25, 's8': 0.7, 's9': 0.25, 's10': 0.7, 's11': 1.4}


def tts_path(s):
    key = '\n'.join([VOICE, s.get('rate', RATE), s['text']]).encode()
    return AUDIO / f"tts-{s['id']}-{hashlib.sha1(key).hexdigest()[:10]}.mp3"


def synthesize(s):
    mp3 = tts_path(s)
    if os.environ.get('FORCE_TTS') or not mp3.exists():
        subprocess.run([EDGE, '--voice', VOICE, f"--rate={s.get('rate', RATE)}",
                        '--text', s['text'], '--write-media', str(mp3)], check=True)
    return mp3


def decode(mp3):
    pcm = subprocess.run(['ffmpeg', '-v', 'error', '-i', str(mp3), '-ar', str(SR), '-ac', '1',
                          '-f', 's16le', '-'], check=True, capture_output=True).stdout
    return pcm


def main():
    AUDIO.mkdir(exist_ok=True)
    t = 0.0
    scenes = {}
    segments = []
    narration = bytearray()
    for s in SEGMENTS:
        pcm = decode(synthesize(s))
        duration = round(len(pcm) / 2 / SR, 3)
        if s['scene'] not in scenes:
            t += LEAD[s['scene']]
            scenes[s['scene']] = round(t, 3)
        start = round(t, 3)
        offset = int(round(start * SR)) * 2
        narration.extend(b'\0' * (offset - len(narration)))
        narration.extend(pcm)
        segments.append(dict(id=s['id'], scene=s['scene'], text=s['text'],
                             caption=s.get('caption', s['text']),
                             duration=duration, start=start, end=round(start + duration, 3)))
        print(f"{s['id']:>4} {start:7.3f} {duration:6.3f}  {segments[-1]['caption']}")
        t = start + duration + GAP_AFTER[s['id']]
    total = round(t, 3)
    narration.extend(b'\0' * (int(round(total * SR)) * 2 - len(narration)))
    with wave.open(str(AUDIO / 'narration.wav'), 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(bytes(narration))

    timeline = json.dumps(dict(total=total, scenes=scenes, segments=segments), indent=2)
    (BASE / 'timeline.json').write_text(timeline + '\n')
    (BASE / 'timeline.js').write_text(f'window.TIMELINE = {timeline};\n')
    print(f'total {total} s')


if __name__ == '__main__':
    main()
