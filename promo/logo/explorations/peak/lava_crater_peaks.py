from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent / 'out'
OUT.mkdir(exist_ok=True)
INK = '#080A0F'; ASH = '#F4F1EA'; MUTED = '#8D96A6'; LAVA = '#FF5A1F'; AMBER = '#FFB347'

# filled M with flat-topped volcano peaks
M_POLY = 'M 72 404 L 72 132 L 140 132 L 256 286 L 372 132 L 440 132 L 440 404 L 370 404 L 370 236 L 256 362 L 142 236 L 142 404 Z'


def defs(uid):
    return f'''<defs>
    <linearGradient id="peakGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#D4CCBE"/>
    </linearGradient>
    <linearGradient id="capGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{AMBER}"/><stop offset="0.55" stop-color="{LAVA}"/><stop offset="1" stop-color="#D9360A"/>
    </linearGradient>
    <radialGradient id="emberGrad-{uid}" cx="42%" cy="35%" r="70%">
      <stop offset="0" stop-color="#FFF4D4"/><stop offset="0.35" stop-color="{AMBER}"/><stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="#EE430D"/>
    </radialGradient>
  </defs>'''


def orb(uid, cy=202, r=52):
    return f'''<circle cx="256" cy="{cy}" r="{r}" fill="url(#emberGrad-{uid})"/>
  <circle cx="242" cy="186" r="15" fill="#FFF6DA" opacity="0.85"/>'''


def embers(uid):
    return f'''<path d="M 256 78 L 262 96 L 250 96 Z" fill="{AMBER}"/>
  <circle cx="228" cy="116" r="5.5" fill="{LAVA}"/>
  <circle cx="286" cy="119" r="4.5" fill="{AMBER}"/>'''


def variant(uid, kind):
    base = f'<path d="{M_POLY}" fill="url(#peakGrad-{uid})"/>'
    caps = f'''<path d="M 82 140 L 135 140 L 122 158 L 96 158 Z" fill="url(#capGrad-{uid})"/>
  <path d="M 377 140 L 430 140 L 406 158 L 390 158 Z" fill="url(#capGrad-{uid})"/>'''
    if kind == 'U1':
        return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{base}{caps}{orb(uid)}{embers(uid)}</svg>'
    if kind == 'U2':
        drips = f'''<path d="M 108 150 C 112 170 122 186 122 200 C 122 210 114 212 110 202 C 106 190 100 172 100 158 Z" fill="url(#capGrad-{uid})"/>
  <path d="M 404 150 C 400 170 390 186 390 200 C 390 210 398 212 402 202 C 406 190 412 172 412 158 Z" fill="url(#capGrad-{uid})"/>'''
        return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{base}{caps}{drips}{orb(uid)}{embers(uid)}</svg>'
    if kind == 'U3':
        # just rim line / smaller caps
        caps2 = f'''<rect x="82" y="132" width="58" height="16" rx="4" fill="url(#capGrad-{uid})"/>
  <rect x="372" y="132" width="58" height="16" rx="4" fill="url(#capGrad-{uid})"/>
  <ellipse cx="111" cy="136" rx="15" ry="4" fill="#FFE3A6" opacity="0.7"/>
  <ellipse cx="401" cy="136" rx="15" ry="4" fill="#FFE3A6" opacity="0.7"/>'''
        return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{base}{caps2}{orb(uid)}{embers(uid)}</svg>'
    if kind == 'U4':
        # sharp M stroke original but just cap top? keep original M
        orig = f'<path d="M 108 404 L 108 152 L 256 312 L 404 152 L 404 404" fill="none" stroke="url(#peakGrad-{uid})" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>'
        return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{orig}{orb(uid)}{embers(uid)}</svg>'
    return ''


items = [('U1', 'Pics plats + lacs'), ('U2', 'Pics plats + coulures'), ('U3', 'Bord de cratère'), ('U4', 'Référence')]
W, H = 1800, 1200
parts = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035"/></pattern>
<radialGradient id="bg" cx="50%" cy="20%" r="80%"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="{W}" height="{H}" fill="{INK}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#bg)"/>
<text x="70" y="74" font-family="'Ubuntu Mono', monospace" font-size="22" fill="{MUTED}" letter-spacing="3">THE PEAK / VOLCANO PEAKS</text>
<line x1="70" y1="98" x2="{W-70}" y2="98" stroke="#FFFFFF" stroke-opacity="0.10"/>''']
for i, (k, label) in enumerate(items):
    col = i % 2; row = i // 2
    x = 90 + col * 860; y = 140 + row * 520
    inner = variant(f'u{i}', k).split('>', 1)[1].rsplit('</svg>', 1)[0]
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
svg = OUT / 'peak-volcano-peaks.svg'; svg.write_text(''.join(parts))
png = OUT / 'peak-volcano-peaks.png'
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={W},{H}', f'--screenshot={png}', f'file://{svg}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(png)
