from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent / 'out'
OUT.mkdir(exist_ok=True)

INK = '#080A0F'
PANEL = '#0F121A'
ASH = '#F4F1EA'
MUTED = '#8D96A6'
LAVA = '#FF5A1F'
AMBER = '#FFB347'
DIM = '#262B36'


def symbol_peak(size=320, mono=False, bg=None, light=False):
    grad = ASH if mono else (INK if light else 'url(#peakGrad)')
    ember = ASH if mono else 'url(#emberGrad)'
    ember_core = '#0B0D12' if mono else '#FFE3A6'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{size}" height="{size}">
  <defs>
    <linearGradient id="peakGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#CFC8BB"/>
    </linearGradient>
    <radialGradient id="emberGrad" cx="50%" cy="42%" r="65%">
      <stop offset="0" stop-color="#FFE3A6"/>
      <stop offset="0.48" stop-color="{AMBER}"/>
      <stop offset="1" stop-color="{LAVA}"/>
    </radialGradient>
  </defs>
  <circle cx="256" cy="198" r="58" fill="{ember}"/>
  <circle cx="242" cy="180" r="18" fill="{ember_core}" opacity="0.78"/>
  <path d="M 108 404 L 108 152 L 256 312 L 404 152 L 404 404"
        fill="none" stroke="{grad}" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>
  <path d="M 108 404 L 108 152 L 256 312 L 404 152 L 404 404"
        fill="none" stroke="#FFFFFF" stroke-opacity="0.10" stroke-width="18"/>
</svg>'''


def symbol_brace(size=320, mono=False, bg=None, light=False):
    brace = ASH if mono else 'url(#braceGrad)'
    mcol = ASH if mono else (INK if light else '#F4F1EA')
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{size}" height="{size}">
  <defs>
    <linearGradient id="braceGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{AMBER}"/>
      <stop offset="1" stop-color="{LAVA}"/>
    </linearGradient>
  </defs>
  <path d="M 150 124 C 122 124 122 150 122 182 L 122 218 C 122 238 108 246 86 246 C 108 246 122 254 122 274 L 122 310 C 122 342 122 368 150 368"
        fill="none" stroke="{brace}" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M 362 124 C 390 124 390 150 390 182 L 390 218 C 390 238 404 246 426 246 C 404 246 390 254 390 274 L 390 310 C 390 342 390 368 362 368"
        fill="none" stroke="{brace}" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M 190 356 L 190 166 L 256 258 L 322 166 L 322 356"
        fill="none" stroke="{mcol}" stroke-width="48" stroke-linejoin="miter" stroke-linecap="butt"/>
</svg>'''


def symbol_ember(size=320, mono=False, bg=None, light=False):
    fill = ASH if mono else 'url(#flameGrad)'
    core = '#0B0D12' if mono else '#FFF0C9'
    streak = ASH if mono else 'url(#streakGrad)'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{size}" height="{size}">
  <defs>
    <linearGradient id="flameGrad" x1="0.15" y1="0.1" x2="0.85" y2="0.95">
      <stop offset="0" stop-color="{AMBER}"/>
      <stop offset="0.52" stop-color="{LAVA}"/>
      <stop offset="1" stop-color="#E63C0C"/>
    </linearGradient>
    <linearGradient id="streakGrad" gradientUnits="userSpaceOnUse" x1="58" y1="0" x2="178" y2="0">
      <stop offset="0" stop-color="{LAVA}" stop-opacity="0"/>
      <stop offset="1" stop-color="{AMBER}" stop-opacity="0.95"/>
    </linearGradient>
  </defs>
  <path d="M 88 244 L 178 244" stroke="{streak}" stroke-width="18" stroke-linecap="round"/>
  <path d="M 58 304 L 174 304" stroke="{streak}" stroke-width="18" stroke-linecap="round"/>
  <path d="M 104 364 L 178 364" stroke="{streak}" stroke-width="18" stroke-linecap="round"/>
  <path d="M 330 74 C 326 142 292 182 258 220 C 218 264 194 306 200 356 C 208 418 260 454 326 450 C 392 446 440 398 436 336 C 432 288 404 256 374 228 C 362 272 340 290 314 294 C 328 236 342 148 330 74 Z"
        fill="{fill}"/>
  <path d="M 326 246 C 314 296 274 320 274 362 C 276 400 306 420 338 416 C 372 410 398 384 392 350 C 388 322 368 302 348 282 C 346 306 336 322 320 330 C 330 300 336 272 326 246 Z"
        fill="{core}"/>
</svg>'''


def board(num, name, subtitle, symbol_svg, idea, anim, accent, mono_symbol, light_symbol):
    # the symbol_svg is standalone; embed via nested svg by reusing content minus outer tag
    def inner(svg):
        body = svg.split('>', 1)[1].rsplit('</svg>', 1)[0]
        return body

    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="1000" viewBox="0 0 1600 1000">
  <defs>
    <radialGradient id="bgGlow" cx="18%" cy="38%" r="62%">
      <stop offset="0" stop-color="{accent}" stop-opacity="0.16"/>
      <stop offset="0.45" stop-color="{accent}" stop-opacity="0.05"/>
      <stop offset="1" stop-color="{accent}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="panelGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#121622"/>
      <stop offset="1" stop-color="#0B0E15"/>
    </linearGradient>
    <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse">
      <path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.035" stroke-width="1"/>
    </pattern>
  </defs>
  <rect width="1600" height="1000" fill="{INK}"/>
  <rect width="1600" height="1000" fill="url(#grid)"/>
  <rect width="1600" height="1000" fill="url(#bgGlow)"/>

  <g font-family="'Ubuntu Mono', monospace" font-size="20" fill="{MUTED}" letter-spacing="3">
    <text x="84" y="78">MERAPI / LOGO EXPLORATION</text>
    <text x="1516" y="78" text-anchor="end">{num} — {name.upper()}</text>
  </g>
  <line x1="84" y1="104" x2="1516" y2="104" stroke="#FFFFFF" stroke-opacity="0.10"/>

  <!-- HERO LOCKUP -->
  <g transform="translate(130, 168)">
    <svg x="0" y="0" width="300" height="300" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>
    <text x="325" y="156" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="118" fill="{ASH}" letter-spacing="-5">merapi</text>
    <text x="330" y="208" font-family="'Ubuntu Mono', monospace" font-size="21" fill="{MUTED}" letter-spacing="2.4">{subtitle.upper()}</text>
    <text x="0" y="386" font-family="'Ubuntu Sans', sans-serif" font-size="28" fill="{ASH}" opacity="0.86">{idea}</text>
    <text x="0" y="428" font-family="'Ubuntu Sans', sans-serif" font-size="28" fill="{accent}">{anim}</text>
  </g>

  <!-- RIGHT SPEC PANEL -->
  <rect x="1000" y="140" width="520" height="760" rx="30" fill="url(#panelGrad)" stroke="#FFFFFF" stroke-opacity="0.09"/>
  <g font-family="'Ubuntu Mono', monospace" fill="{MUTED}" font-size="16" letter-spacing="2">
    <text x="1040" y="192">APP ICON / DARK</text>
    <text x="1228" y="192">LIGHT</text>
    <text x="1400" y="192">MONO</text>
  </g>
  <rect x="1040" y="216" width="154" height="154" rx="34" fill="#0A0D14" stroke="{accent}" stroke-opacity="0.38" stroke-width="2"/>
  <svg x="1065" y="241" width="104" height="104" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>

  <rect x="1228" y="216" width="136" height="136" rx="28" fill="{ASH}"/>
  <svg x="1250" y="238" width="92" height="92" viewBox="0 0 512 512">{inner(light_symbol)}</svg>

  <rect x="1400" y="216" width="80" height="80" rx="18" fill="#11151F" stroke="#FFFFFF" stroke-opacity="0.15"/>
  <svg x="1414" y="230" width="52" height="52" viewBox="0 0 512 512">{inner(mono_symbol)}</svg>

  <line x1="1040" y1="398" x2="1480" y2="398" stroke="#FFFFFF" stroke-opacity="0.09"/>
  <g font-family="'Ubuntu Mono', monospace" fill="{MUTED}" font-size="16" letter-spacing="2">
    <text x="1040" y="438">FAVICON SIZES</text>
    <text x="1040" y="578">PALETTE</text>
    <text x="1040" y="744">LOCKUP</text>
  </g>
  <g>
    <rect x="1040" y="460" width="56" height="56" rx="12" fill="#0B0E15" stroke="{accent}" stroke-opacity="0.35"/>
    <svg x="1050" y="470" width="36" height="36" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>
    <rect x="1114" y="472" width="32" height="32" rx="8" fill="#0B0E15" stroke="{accent}" stroke-opacity="0.35"/>
    <svg x="1120" y="478" width="20" height="20" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>
    <rect x="1162" y="480" width="16" height="16" rx="4" fill="#0B0E15" stroke="{accent}" stroke-opacity="0.35"/>
    <svg x="1165" y="483" width="10" height="10" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>
    <rect x="1200" y="460" width="140" height="56" rx="12" fill="#0B0E15" stroke="#FFFFFF" stroke-opacity="0.12"/>
    <text x="1216" y="495" font-family="'Ubuntu Mono', monospace" font-size="20" fill="{MUTED}">$ merapi</text>
  </g>
  <g>
    <circle cx="1058" cy="616" r="16" fill="{INK}" stroke="#FFFFFF" stroke-opacity="0.15"/>
    <text x="1086" y="622" font-family="'Ubuntu Mono', monospace" font-size="17" fill="{ASH}">#080A0F</text>
    <circle cx="1290" cy="616" r="16" fill="{ASH}"/>
    <text x="1318" y="622" font-family="'Ubuntu Mono', monospace" font-size="17" fill="{ASH}">#F4F1EA</text>
    <circle cx="1058" cy="656" r="16" fill="{LAVA}"/>
    <text x="1086" y="662" font-family="'Ubuntu Mono', monospace" font-size="17" fill="{ASH}">#FF5A1F</text>
    <circle cx="1290" cy="656" r="16" fill="{AMBER}"/>
    <text x="1318" y="662" font-family="'Ubuntu Mono', monospace" font-size="17" fill="{ASH}">#FFB347</text>
    <circle cx="1058" cy="696" r="16" fill="#4DA3FF"/>
    <text x="1086" y="702" font-family="'Ubuntu Mono', monospace" font-size="17" fill="{ASH}">#4DA3FF</text>
  </g>
  <g transform="translate(1040, 770)">
    <svg x="0" y="0" width="40" height="40" viewBox="0 0 512 512">{inner(symbol_svg)}</svg>
    <text x="52" y="32" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="38" fill="{ASH}" letter-spacing="-1.7">merapi</text>
    <text x="226" y="31" font-family="'Ubuntu Mono', monospace" font-size="15" fill="{MUTED}" letter-spacing="1.5">JAVA COMPILER</text>
  </g>

  <g font-family="'Ubuntu Mono', monospace" font-size="17" fill="{MUTED}" letter-spacing="1.5">
    <text x="84" y="932">CONCEPT {num} / {name.upper()}</text>
    <text x="1516" y="932" text-anchor="end">MERAPI · MOCKUP v0.1</text>
  </g>
</svg>'''


def overview(all_items):
    cols = []
    for i, (num, name, symbol_svg, accent) in enumerate(all_items):
        x = 80 + i * 590
        body = symbol_svg.split('>', 1)[1].rsplit('</svg>', 1)[0]
        cols.append(f'''
  <g>
    <rect x="{x}" y="190" width="540" height="720" rx="34" fill="#0F121A" stroke="#FFFFFF" stroke-opacity="0.09"/>
    <text x="{x+40}" y="258" font-family="'Ubuntu Mono', monospace" font-size="19" fill="{MUTED}" letter-spacing="2.5">{num} — {name.upper()}</text>
    <svg x="{x+50}" y="300" width="250" height="250" viewBox="0 0 512 512">{body}</svg>
    <text x="{x+40}" y="642" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="88" fill="{ASH}" letter-spacing="-4">merapi</text>
    <text x="{x+43}" y="682" font-family="'Ubuntu Mono', monospace" font-size="18" fill="{MUTED}" letter-spacing="2">JAVA COMPILER WRITTEN IN RUST</text>
    <line x1="{x+40}" y1="730" x2="{x+500}" y2="730" stroke="#FFFFFF" stroke-opacity="0.10"/>
    <circle cx="{x+58}" cy="786" r="16" fill="{INK}" stroke="#FFFFFF" stroke-opacity="0.16"/>
    <circle cx="{x+100}" cy="786" r="16" fill="{ASH}"/>
    <circle cx="{x+142}" cy="786" r="16" fill="{LAVA}"/>
    <circle cx="{x+184}" cy="786" r="16" fill="{AMBER}"/>
    <rect x="{x+40}" y="838" width="70" height="42" rx="9" fill="#0B0E15" stroke="{accent}" stroke-opacity="0.32"/>
    <svg x="{x+51}" y="849" width="22" height="22" viewBox="0 0 512 512">{body}</svg>
  </g>''')
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1800" height="1000" viewBox="0 0 1800 1000">
  <defs>
    <radialGradient id="ovGlow" cx="50%" cy="25%" r="70%">
      <stop offset="0" stop-color="{LAVA}" stop-opacity="0.14"/>
      <stop offset="1" stop-color="{LAVA}" stop-opacity="0"/>
    </radialGradient>
    <pattern id="ovGrid" width="40" height="40" patternUnits="userSpaceOnUse">
      <path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.03"/>
    </pattern>
  </defs>
  <rect width="1800" height="1000" fill="{INK}"/>
  <rect width="1800" height="1000" fill="url(#ovGrid)"/>
  <rect width="1800" height="1000" fill="url(#ovGlow)"/>
  <text x="80" y="90" font-family="'Ubuntu Mono', monospace" font-size="21" fill="{MUTED}" letter-spacing="3">MERAPI / LOGO CONCEPTS</text>
  <text x="1720" y="90" text-anchor="end" font-family="'Ubuntu Mono', monospace" font-size="21" fill="{MUTED}" letter-spacing="3">3 DIRECTIONS</text>
  <line x1="80" y1="120" x2="1720" y2="120" stroke="#FFFFFF" stroke-opacity="0.10"/>
  {''.join(cols)}
</svg>'''


concepts = [
    ('01', 'The Peak', symbol_peak(), symbol_peak(mono=True), symbol_peak(light=True), LAVA,
     'Twin peaks + rising ember.',
     'Draw the M, then ignite the ember.'),
    ('02', 'Brace-M', symbol_brace(), symbol_brace(mono=True), symbol_brace(light=True), AMBER,
     'Braces around a sharp M.',
     'Braces open, M snaps in, cursor blinks.'),
    ('03', 'Ember', symbol_ember(), symbol_ember(mono=True), symbol_ember(light=True), LAVA,
     'A hot spark with speed trails.',
     'Streaks fly in, flame pulses, core glows.'),
]

for num, name, sym, monosym, lightsym, accent, idea, anim in concepts:
    svg = board(num, name, 'Java compiler · Rust', sym, idea, anim, accent, monosym, lightsym)
    p = OUT / f'concept-{num}-{name.lower()}.svg'
    p.write_text(svg)

ov = overview([(n, nm, s, a) for n, nm, s, _, _, a, _, _ in concepts])
(OUT / 'overview.svg').write_text(ov)

for svg in sorted(OUT.glob('*.svg')):
    png = svg.with_suffix('.png')
    w = '1800,1000' if svg.name == 'overview.svg' else '1600,1000'
    subprocess.run([
        'google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars',
        '--force-device-scale-factor=1', f'--window-size={w}',
        f'--screenshot={png}', f'file://{svg}'
    ], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(png)
