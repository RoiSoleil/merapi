from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent / 'out'
OUT.mkdir(exist_ok=True)
INK = '#080A0F'; ASH = '#F4F1EA'; MUTED = '#8D96A6'; LAVA = '#FF5A1F'; AMBER = '#FFB347'


def defs(uid):
    return f'''<defs>
    <linearGradient id="peakGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#D4CCBE"/>
    </linearGradient>
    <linearGradient id="flowGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FFD27A"/><stop offset="0.36" stop-color="{AMBER}"/><stop offset="0.76" stop-color="{LAVA}"/><stop offset="1" stop-color="#D9360A"/>
    </linearGradient>
    <linearGradient id="sideGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{AMBER}"/><stop offset="0.55" stop-color="{LAVA}"/><stop offset="1" stop-color="#D9360A"/>
    </linearGradient>
    <radialGradient id="emberGrad-{uid}" cx="42%" cy="35%" r="70%">
      <stop offset="0" stop-color="#FFF4D4"/><stop offset="0.35" stop-color="{AMBER}"/><stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="#EE430D"/>
    </radialGradient>
  </defs>'''


M_PATH = 'M 108 404 L 108 152 L 256 312 L 404 152 L 404 404'


def base_m(uid):
    return f'''<path d="{M_PATH}" fill="none" stroke="url(#peakGrad-{uid})" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>
  <path d="{M_PATH}" fill="none" stroke="#FFFFFF" stroke-opacity="0.10" stroke-width="18"/>'''


def orb(uid, cy=201, r=55):
    return f'''<circle cx="256" cy="{cy}" r="{r}" fill="url(#emberGrad-{uid})"/>
  <circle cx="241" cy="184" r="16" fill="#FFF6DA" opacity="0.85"/>'''


def embers(uid):
    return f'''<path d="M 256 76 L 262 94 L 250 94 Z" fill="{AMBER}"/>
  <circle cx="226" cy="112" r="6" fill="{LAVA}"/>
  <circle cx="288" cy="116" r="5" fill="{AMBER}"/>
  <circle cx="256" cy="124" r="3.5" fill="{LAVA}"/>'''


def strokes(uid, items):
    out = ''
    for d, w, col in items:
        out += f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>'
    return out


def variant(uid, kind):
    base = base_m(uid)
    if kind == 'S':
        lava = strokes(uid, [
            ('M 256 246 L 256 326', 60, f'url(#flowGrad-{uid})'),
            ('M 256 318 L 256 350', 34, '#E8440E'),
        ])
        lava += '<path d="M 244 262 L 244 304" fill="none" stroke="#FFE8B8" stroke-opacity="0.42" stroke-width="9" stroke-linecap="round"/>'
    elif kind == 'T':
        lava = strokes(uid, [
            ('M 256 246 L 256 318', 58, f'url(#flowGrad-{uid})'),
            ('M 256 310 L 256 350', 34, '#E8440E'),
            ('M 214 252 C 202 274 196 290 198 304', 28, f'url(#sideGrad-{uid})'),
            ('M 298 252 C 310 274 316 290 314 304', 28, f'url(#sideGrad-{uid})'),
        ])
        lava += '<path d="M 244 262 L 244 300" fill="none" stroke="#FFE8B8" stroke-opacity="0.4" stroke-width="9" stroke-linecap="round"/>'
    elif kind == 'V':
        lava = f'''<path d="M 164 212 L 256 312 L 348 212" fill="none" stroke="url(#flowGrad-{uid})" stroke-width="40" stroke-linejoin="miter" stroke-linecap="round"/>
        <path d="M 164 212 L 256 312 L 348 212" fill="none" stroke="#FFFFFF" stroke-opacity="0.16" stroke-width="8"/>'''
    elif kind == 'X':
        lava = strokes(uid, [
            ('M 256 246 L 256 318', 58, f'url(#flowGrad-{uid})'),
            ('M 256 310 L 256 350', 34, '#E8440E'),
        ])
        lava += f'<circle cx="202" cy="298" r="14" fill="{LAVA}"/><circle cx="310" cy="302" r="11" fill="{AMBER}"/>'
        lava += '<path d="M 244 262 L 244 300" fill="none" stroke="#FFE8B8" stroke-opacity="0.4" stroke-width="9" stroke-linecap="round"/>'
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{base}{lava}{orb(uid)}{embers(uid)}</svg>'


items = [('S', 'Langue épaisse'), ('T', 'Langue + coulées'), ('V', 'V en fusion'), ('X', 'Langue + gouttes')]
W, H = 1800, 1200
parts = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035"/></pattern>
<radialGradient id="bg" cx="50%" cy="20%" r="80%"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="{W}" height="{H}" fill="{INK}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#bg)"/>
<text x="70" y="74" font-family="'Ubuntu Mono', monospace" font-size="22" fill="{MUTED}" letter-spacing="3">THE PEAK / LAVA TESTS 2</text>
<line x1="70" y1="98" x2="{W-70}" y2="98" stroke="#FFFFFF" stroke-opacity="0.10"/>''']
for i, (k, label) in enumerate(items):
    col = i % 2; row = i // 2
    x = 90 + col * 860; y = 140 + row * 520
    inner = variant(f't{i}', k).split('>', 1)[1].rsplit('</svg>', 1)[0]
    parts.append(f'''
<g>
  <rect x="{x}" y="{y}" width="800" height="460" rx="28" fill="#0E1119" stroke="#FFFFFF" stroke-opacity="0.08"/>
  <svg x="{x+40}" y="{y+40}" width="330" height="330" viewBox="0 0 512 512">{inner}</svg>
  <text x="{x+410}" y="{y+120}" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="68" fill="{ASH}" letter-spacing="-2.8">merapi</text>
  <text x="{x+414}" y="{y+172}" font-family="'Ubuntu Mono', monospace" font-size="19" fill="{MUTED}" letter-spacing="2.2">JAVA COMPILER · RUST</text>
  <text x="{x+414}" y="{y+238}" font-family="'Ubuntu Sans', sans-serif" font-size="24" fill="{ASH}">{label}</text>
  <rect x="{x+414}" y="{y+282}" width="72" height="72" rx="16" fill="#090C12" stroke="{LAVA}" stroke-opacity="0.35"/>
  <svg x="{x+430}" y="{y+298}" width="40" height="40" viewBox="0 0 512 512">{inner}</svg>
  <rect x="{x+502}" y="{y+294}" width="48" height="48" rx="11" fill="#090C12" stroke="{LAVA}" stroke-opacity="0.35"/>
  <svg x="{x+512}" y="{y+304}" width="28" height="28" viewBox="0 0 512 512">{inner}</svg>
  <rect x="{x+566}" y="{y+306}" width="24" height="24" rx="6" fill="#090C12" stroke="{LAVA}" stroke-opacity="0.35"/>
  <svg x="{x+571}" y="{y+311}" width="14" height="14" viewBox="0 0 512 512">{inner}</svg>
  <text x="{x+414}" y="{y+410}" font-family="'Ubuntu Mono', monospace" font-size="18" fill="{MUTED}" letter-spacing="2">VARIANT {k}</text>
</g>''')
parts.append('</svg>')
svg = OUT / 'peak-lava-tests2.svg'; svg.write_text(''.join(parts))
png = OUT / 'peak-lava-tests2.png'
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={W},{H}', f'--screenshot={png}', f'file://{svg}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(png)
