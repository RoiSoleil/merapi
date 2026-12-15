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
    <linearGradient id="lavaGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{AMBER}"/><stop offset="0.55" stop-color="{LAVA}"/><stop offset="1" stop-color="#E63C0C"/>
    </linearGradient>
    <radialGradient id="emberGrad-{uid}" cx="42%" cy="35%" r="70%">
      <stop offset="0" stop-color="#FFF1C7"/><stop offset="0.35" stop-color="{AMBER}"/><stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="#EE430D"/>
    </radialGradient>
  </defs>'''


M_PATH = 'M 108 404 L 108 152 L 256 312 L 404 152 L 404 404'


def m_base(uid, solid_v=False, stripe=False):
    s = f'<path d="{M_PATH}" fill="none" stroke="url(#peakGrad-{uid})" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>'
    if solid_v:
        s += f'<path d="M 158 206 L 256 312 L 354 206" fill="none" stroke="url(#lavaGrad-{uid})" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>'
        s += '<path d="M 158 206 L 256 312 L 354 206" fill="none" stroke="#FFFFFF" stroke-opacity="0.12" stroke-width="18"/>'
    elif stripe:
        s += f'<path d="M 160 210 L 256 312 L 352 210" fill="none" stroke="url(#lavaGrad-{uid})" stroke-width="20" stroke-linejoin="miter" stroke-linecap="round"/>'
        s += '<path d="M 160 210 L 256 312 L 352 210" fill="none" stroke="#FFF2C8" stroke-opacity="0.45" stroke-width="5" stroke-linecap="round"/>'
    else:
        s += '<path d="%s" fill="none" stroke="#FFFFFF" stroke-opacity="0.10" stroke-width="18"/>' % M_PATH
    return s


def orb(uid, front=False, cy=199, r=57):
    return f'<circle cx="256" cy="{cy}" r="{r}" fill="url(#emberGrad-{uid})"/><circle cx="240" cy="181" r="17" fill="#FFF4D4" opacity="0.82"/>'


def channels(uid, kind='a'):
    if kind == 'a':
        paths = ['M 150 198 L 174 218 L 170 244 L 198 262 L 194 286 L 222 300',
                 'M 346 190 L 326 214 L 332 236 L 306 250 L 310 274 L 284 288']
        w = 15
    else:
        paths = ['M 154 202 L 180 228 L 176 254 L 204 276 L 202 296',
                 'M 342 194 L 322 220 L 326 242 L 300 258 L 304 282 L 278 294']
        w = 13
    return ''.join(f'<path d="{p}" fill="none" stroke="url(#lavaGrad-{uid})" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>' for p in paths)


def sparks(uid):
    return (f'<path d="M 256 58 L 264 80 L 248 80 Z" fill="{AMBER}"/>'
            f'<circle cx="218" cy="94" r="7" fill="{LAVA}"/>'
            f'<circle cx="295" cy="98" r="6" fill="{AMBER}"/>'
            f'<circle cx="256" cy="103" r="4.5" fill="{LAVA}"/>'
            f'<circle cx="194" cy="132" r="4" fill="{AMBER}" opacity="0.9"/>'
            f'<circle cx="318" cy="130" r="4" fill="{LAVA}" opacity="0.85"/>')


def craters(uid):
    return (f'<path d="M 78 142 L 108 110 L 136 144 L 108 152 Z" fill="{INK}"/>'
            f'<path d="M 92 132 L 108 114 L 122 132 L 108 140 Z" fill="url(#lavaGrad-{uid})"/>'
            f'<path d="M 434 142 L 404 110 L 376 144 L 404 152 Z" fill="{INK}"/>'
            f'<path d="M 420 132 L 404 114 L 390 132 L 404 140 Z" fill="url(#lavaGrad-{uid})"/>')


def variant(uid, kind):
    if kind == 'F':
        body = m_base(uid) + orb(uid) + channels(uid, 'b') + sparks(uid)
        body += f'<path d="M 160 210 L 256 312 L 352 210" fill="none" stroke="url(#lavaGrad-{uid})" stroke-width="18" stroke-linejoin="miter" stroke-linecap="round"/>'
        body += '<path d="M 160 210 L 256 312 L 352 210" fill="none" stroke="#FFF2C8" stroke-opacity="0.4" stroke-width="4" stroke-linecap="round"/>'
    elif kind == 'G':
        body = m_base(uid) + orb(uid) + sparks(uid) + channels(uid, 'b')
    elif kind == 'H':
        body = m_base(uid) + orb(uid) + sparks(uid) + channels(uid, 'b') + craters(uid)
    elif kind == 'I':
        body = m_base(uid, solid_v=True) + orb(uid) + sparks(uid)
        # add small ember sparks only, and a palm/lava? no
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{body}</svg>'


items = [('F', 'Coulée centrale + flux'), ('G', 'Flux de lave affinés'), ('H', 'Cratères + flux'), ('I', 'Cône de lave')]
W, H = 1800, 1200
parts = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035"/></pattern>
<radialGradient id="bg" cx="50%" cy="20%" r="80%"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="{W}" height="{H}" fill="{INK}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#bg)"/>
<text x="70" y="74" font-family="'Ubuntu Mono', monospace" font-size="22" fill="{MUTED}" letter-spacing="3">THE PEAK / REFINEMENTS 2</text>
<line x1="70" y1="98" x2="{W-70}" y2="98" stroke="#FFFFFF" stroke-opacity="0.10"/>''']
for i, (k, label) in enumerate(items):
    col = i % 2; row = i // 2
    x = 90 + col * 860; y = 140 + row * 520
    inner = variant(f'q{i}', k).split('>', 1)[1].rsplit('</svg>', 1)[0]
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
svg = OUT / 'peak-refinements2.svg'; svg.write_text(''.join(parts))
png = OUT / 'peak-refinements2.png'
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={W},{H}', f'--screenshot={png}', f'file://{svg}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(png)
