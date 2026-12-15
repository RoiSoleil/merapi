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
      <stop offset="0" stop-color="#FFD27A"/><stop offset="0.35" stop-color="{AMBER}"/><stop offset="0.72" stop-color="{LAVA}"/><stop offset="1" stop-color="#E63C0C"/>
    </linearGradient>
    <radialGradient id="emberGrad-{uid}" cx="42%" cy="35%" r="70%">
      <stop offset="0" stop-color="#FFF4D4"/><stop offset="0.35" stop-color="{AMBER}"/><stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="#EE430D"/>
    </radialGradient>
    <linearGradient id="coneGrad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FF8A3D"/><stop offset="0.5" stop-color="{LAVA}"/><stop offset="1" stop-color="#D9360A"/>
    </linearGradient>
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


def smooth_flows(uid, width=22, start_shift=0, end_shift=0):
    # smooth cubic channels along the two inner slopes
    l = 'M 146 192 C 166 214 170 236 190 258 C 204 274 208 290 226 306'
    r = 'M 366 192 C 346 214 342 236 322 258 C 308 274 304 290 286 306'
    out = ''
    for p in (l, r):
        out += f'<path d="{p}" fill="none" stroke="url(#lavaGrad-{uid})" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>'
        out += f'<path d="{p}" fill="none" stroke="#FFE0A0" stroke-opacity="0.5" stroke-width="{max(3,width*0.22)}" stroke-linecap="round" stroke-linejoin="round" transform="translate(-3 -2)"/>'
    return out


def tapered_flows(uid):
    # filled smooth tapered tongues
    l = f'''<path d="M 142 184 C 160 190 170 202 174 216 C 178 232 184 246 196 260 C 208 274 216 290 224 308 C 214 300 200 294 190 280 C 176 262 164 248 160 230 C 156 212 148 198 142 184 Z" fill="url(#lavaGrad-{uid})"/>'''
    r = f'''<path d="M 370 184 C 352 190 342 202 338 216 C 334 232 328 246 316 260 C 304 274 296 290 288 308 C 298 300 312 294 322 280 C 336 262 348 248 352 230 C 356 212 364 198 370 184 Z" fill="url(#lavaGrad-{uid})"/>'''
    return l + r


def variant(uid, kind):
    if kind == 'J':
        body = base_m(uid) + orb(uid) + smooth_flows(uid, 22) + embers(uid)
    elif kind == 'K':
        body = base_m(uid) + orb(uid)
        body += f'<path d="M 166 214 L 256 312 L 346 214" fill="none" stroke="url(#coneGrad-{uid})" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>'
        body += '<path d="M 166 214 L 256 312 L 346 214" fill="none" stroke="#FFFFFF" stroke-opacity="0.16" stroke-width="16"/>'
        body += embers(uid)
    elif kind == 'L':
        body = base_m(uid) + orb(uid) + smooth_flows(uid, 20)
        body += f'<circle cx="256" cy="316" r="19" fill="url(#lavaGrad-{uid})"/>'
        body += '<circle cx="250" cy="310" r="6" fill="#FFE3A6" opacity="0.7"/>'
        body += embers(uid)
    elif kind == 'N':
        body = base_m(uid) + orb(uid) + tapered_flows(uid) + embers(uid)
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{body}</svg>'


items = [('J', 'Couler fluide'), ('K', 'V en lave'), ('L', 'Coulées + bassin'), ('N', 'Langues effilées')]
W, H = 1800, 1200
parts = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035"/></pattern>
<radialGradient id="bg" cx="50%" cy="20%" r="80%"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="{W}" height="{H}" fill="{INK}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#bg)"/>
<text x="70" y="74" font-family="'Ubuntu Mono', monospace" font-size="22" fill="{MUTED}" letter-spacing="3">THE PEAK / LAVA REWORK</text>
<line x1="70" y1="98" x2="{W-70}" y2="98" stroke="#FFFFFF" stroke-opacity="0.10"/>''']
for i, (k, label) in enumerate(items):
    col = i % 2; row = i // 2
    x = 90 + col * 860; y = 140 + row * 520
    inner = variant(f'r{i}', k).split('>', 1)[1].rsplit('</svg>', 1)[0]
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
svg = OUT / 'peak-lava-rework.svg'; svg.write_text(''.join(parts))
png = OUT / 'peak-lava-rework.png'
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={W},{H}', f'--screenshot={png}', f'file://{svg}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(png)
