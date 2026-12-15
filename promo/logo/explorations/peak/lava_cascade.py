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
      <stop offset="0" stop-color="#FFD27A"/><stop offset="0.4" stop-color="{AMBER}"/><stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="#D9360A"/>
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


def cascade(uid, kind):
    main = f'<path d="M 232 244 C 226 272 224 294 236 320 C 243 336 249 350 256 366 C 263 350 269 336 276 320 C 288 294 286 272 280 244 Z" fill="url(#flowGrad-{uid})"/>'
    highlight = '<path d="M 246 258 C 242 282 242 300 250 324 C 254 336 255 346 256 354 C 257 346 258 336 262 324 C 270 300 270 282 266 258 Z" fill="#FFE3A6" opacity="0.45"/>'
    if kind == 'O':
        return main + highlight
    side_l = f'<path d="M 212 260 C 196 278 184 300 188 326 C 190 340 198 344 204 333 C 212 318 216 294 224 274 Z" fill="url(#sideGrad-{uid})"/>'
    side_r = f'<path d="M 300 260 C 316 278 328 300 324 326 C 322 340 314 344 308 333 C 300 318 296 294 288 274 Z" fill="url(#sideGrad-{uid})"/>'
    if kind == 'P':
        return side_l + side_r + main + highlight
    if kind == 'Q':
        # only one pair of shorter side drops
        side_l = f'<path d="M 214 266 C 200 282 190 300 194 320 C 196 330 202 330 206 320 C 212 306 216 286 224 274 Z" fill="url(#sideGrad-{uid})"/>'
        side_r = f'<path d="M 298 266 C 312 282 322 300 318 320 C 316 330 310 330 306 320 C 300 306 296 286 288 274 Z" fill="url(#sideGrad-{uid})"/>'
        return side_l + side_r + main + highlight
    if kind == 'R':
        # three drips from bottom of orb
        l = '<path d="M 222 252 C 214 274 204 294 206 316 C 208 328 216 328 220 316 C 226 300 230 278 238 260 Z" fill="url(#sideGrad-{uid})"/>'
        r = '<path d="M 290 252 C 298 274 308 294 306 316 C 304 328 296 328 292 316 C 286 300 282 278 274 260 Z" fill="url(#sideGrad-{uid})"/>'
        m = '<path d="M 242 252 C 238 276 238 296 246 322 C 250 336 253 348 256 360 C 259 348 262 336 266 322 C 274 296 274 276 270 252 Z" fill="url(#flowGrad-{uid})"/>'
        return l + m + r + '<path d="M 252 270 C 248 288 248 304 254 322 L 258 322 C 264 304 264 288 260 270 Z" fill="#FFE3A6" opacity="0.4"/>'
    return ''


def variant(uid, kind):
    body = base_m(uid) + cascade(uid, kind) + orb(uid) + embers(uid)
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{defs(uid)}{body}</svg>'


items = [('O', 'Cascade centrale'), ('P', 'Cascade + 2 coulées'), ('Q', 'Cascade + gouttes'), ('R', 'Triple coulée')]
W, H = 1800, 1200
parts = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035"/></pattern>
<radialGradient id="bg" cx="50%" cy="20%" r="80%"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="{W}" height="{H}" fill="{INK}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#bg)"/>
<text x="70" y="74" font-family="'Ubuntu Mono', monospace" font-size="22" fill="{MUTED}" letter-spacing="3">THE PEAK / LAVA CASCADE</text>
<line x1="70" y1="98" x2="{W-70}" y2="98" stroke="#FFFFFF" stroke-opacity="0.10"/>''']
for i, (k, label) in enumerate(items):
    col = i % 2; row = i // 2
    x = 90 + col * 860; y = 140 + row * 520
    inner = variant(f'c{i}', k).split('>', 1)[1].rsplit('</svg>', 1)[0]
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
svg = OUT / 'peak-lava-cascade.svg'; svg.write_text(''.join(parts))
png = OUT / 'peak-lava-cascade.png'
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={W},{H}', f'--screenshot={png}', f'file://{svg}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(png)
