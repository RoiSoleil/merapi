from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent / 'out'
OUT.mkdir(exist_ok=True)
INK = '#080A0F'; PANEL = '#0F121A'; ASH = '#F4F1EA'; MUTED = '#8D96A6'; LAVA = '#FF5A1F'; AMBER = '#FFB347'


def peak_v2(uid, mode='dark', size=300):
    mono = mode == 'mono'
    light = mode == 'light'
    mfill = ASH if mono else (INK if light else f'url(#peakGrad-{uid})')
    spark_a = ASH if mono else AMBER
    spark_b = ASH if mono else LAVA
    crater_cut = ASH if light else INK
    channel = ASH if mono else f'url(#lavaGrad-{uid})'

    defs = f'''<defs>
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

    if mono:
        orb = f'<circle cx="256" cy="199" r="57" fill="{ASH}" stroke="{INK}" stroke-width="10"/>'
    else:
        orb = f'''<circle cx="256" cy="199" r="57" fill="url(#emberGrad-{uid})"/>
  <circle cx="240" cy="181" r="17" fill="#FFF4D4" opacity="0.82"/>'''

    channels = ''
    paths = [
        'M 154 202 L 180 228 L 176 254 L 204 276 L 202 296',
        'M 342 194 L 322 220 L 326 242 L 300 258 L 304 282 L 278 294',
    ]
    for p in paths:
        channels += f'<path d="{p}" fill="none" stroke="{channel}" stroke-width="13" stroke-linecap="round" stroke-linejoin="round"/>'

    sparks = f'''<path d="M 256 58 L 264 80 L 248 80 Z" fill="{spark_a}"/>
  <circle cx="218" cy="94" r="7" fill="{spark_b}"/>
  <circle cx="295" cy="98" r="6" fill="{spark_a}"/>
  <circle cx="256" cy="103" r="4.5" fill="{spark_b}"/>
  <circle cx="194" cy="132" r="4" fill="{spark_a}" opacity="0.9"/>
  <circle cx="318" cy="130" r="4" fill="{spark_b}" opacity="0.85"/>'''

    craters = f'''<path d="M 78 142 L 108 110 L 136 144 L 108 152 Z" fill="{crater_cut}"/>
  <path d="M 92 132 L 108 114 L 122 132 L 108 140 Z" fill="{channel}"/>
  <path d="M 434 142 L 404 110 L 376 144 L 404 152 Z" fill="{crater_cut}"/>
  <path d="M 420 132 L 404 114 L 390 132 L 404 140 Z" fill="{channel}"/>'''

    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{size}" height="{size}">
  {defs}
  {orb}
  <path d="M 108 404 L 108 152 L 256 312 L 404 152 L 404 404" fill="none" stroke="{mfill}" stroke-width="72" stroke-linejoin="miter" stroke-linecap="butt"/>
  {'' if mono or light else '<path d="M 108 404 L 108 152 L 256 312 L 404 152 L 404 404" fill="none" stroke="#FFFFFF" stroke-opacity="0.10" stroke-width="18"/>'}
  {channels}
  {sparks}
  {craters}
</svg>'''


def inner(svg):
    return svg.split('>', 1)[1].rsplit('</svg>', 1)[0]


def board():
    dark = peak_v2('d', 'dark')
    light = peak_v2('l', 'light')
    mono = peak_v2('m', 'mono')
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="1000" viewBox="0 0 1600 1000">
  <defs>
    <radialGradient id="bgGlow" cx="18%" cy="38%" r="62%">
      <stop offset="0" stop-color="{LAVA}" stop-opacity="0.16"/>
      <stop offset="0.45" stop-color="{LAVA}" stop-opacity="0.05"/>
      <stop offset="1" stop-color="{LAVA}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="panelGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#121622"/><stop offset="1" stop-color="#0B0E15"/>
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
    <text x="1516" y="78" text-anchor="end">01 — THE PEAK / V2</text>
  </g>
  <line x1="84" y1="104" x2="1516" y2="104" stroke="#FFFFFF" stroke-opacity="0.10"/>
  <g transform="translate(130, 168)">
    <svg x="0" y="0" width="300" height="300" viewBox="0 0 512 512">{inner(dark)}</svg>
    <text x="325" y="156" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="118" fill="{ASH}" letter-spacing="-5">merapi</text>
    <text x="330" y="208" font-family="'Ubuntu Mono', monospace" font-size="21" fill="{MUTED}" letter-spacing="2.4">JAVA COMPILER · RUST</text>
    <text x="0" y="386" font-family="'Ubuntu Sans', sans-serif" font-size="28" fill="{ASH}" opacity="0.86">Twin peaks, lava channels, glowing craters.</text>
    <text x="0" y="428" font-family="'Ubuntu Sans', sans-serif" font-size="28" fill="{LAVA}">Dessine le M, puis réveille le volcan.</text>
  </g>
  <rect x="1000" y="140" width="520" height="760" rx="30" fill="url(#panelGrad)" stroke="#FFFFFF" stroke-opacity="0.09"/>
  <g font-family="'Ubuntu Mono', monospace" fill="{MUTED}" font-size="16" letter-spacing="2">
    <text x="1040" y="192">APP ICON / DARK</text>
    <text x="1228" y="192">LIGHT</text>
    <text x="1400" y="192">MONO</text>
  </g>
  <rect x="1040" y="216" width="154" height="154" rx="34" fill="#0A0D14" stroke="{LAVA}" stroke-opacity="0.38" stroke-width="2"/>
  <svg x="1065" y="241" width="104" height="104" viewBox="0 0 512 512">{inner(dark)}</svg>
  <rect x="1228" y="216" width="136" height="136" rx="28" fill="{ASH}"/>
  <svg x="1250" y="238" width="92" height="92" viewBox="0 0 512 512">{inner(light)}</svg>
  <rect x="1400" y="216" width="80" height="80" rx="18" fill="#11151F" stroke="#FFFFFF" stroke-opacity="0.15"/>
  <svg x="1414" y="230" width="52" height="52" viewBox="0 0 512 512">{inner(mono)}</svg>
  <line x1="1040" y1="398" x2="1480" y2="398" stroke="#FFFFFF" stroke-opacity="0.09"/>
  <g font-family="'Ubuntu Mono', monospace" fill="{MUTED}" font-size="16" letter-spacing="2">
    <text x="1040" y="438">FAVICON SIZES</text>
    <text x="1040" y="578">PALETTE</text>
    <text x="1040" y="744">LOCKUP</text>
  </g>
  <g>
    <rect x="1040" y="460" width="56" height="56" rx="12" fill="#0B0E15" stroke="{LAVA}" stroke-opacity="0.35"/>
    <svg x="1050" y="470" width="36" height="36" viewBox="0 0 512 512">{inner(dark)}</svg>
    <rect x="1114" y="472" width="32" height="32" rx="8" fill="#0B0E15" stroke="{LAVA}" stroke-opacity="0.35"/>
    <svg x="1120" y="478" width="20" height="20" viewBox="0 0 512 512">{inner(dark)}</svg>
    <rect x="1162" y="480" width="16" height="16" rx="4" fill="#0B0E15" stroke="{LAVA}" stroke-opacity="0.35"/>
    <svg x="1165" y="483" width="10" height="10" viewBox="0 0 512 512">{inner(dark)}</svg>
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
    <svg x="0" y="0" width="40" height="40" viewBox="0 0 512 512">{inner(dark)}</svg>
    <text x="52" y="32" font-family="'Ubuntu Sans', sans-serif" font-weight="700" font-size="38" fill="{ASH}" letter-spacing="-1.7">merapi</text>
    <text x="226" y="31" font-family="'Ubuntu Mono', monospace" font-size="15" fill="{MUTED}" letter-spacing="1.5">JAVA COMPILER</text>
  </g>
  <g font-family="'Ubuntu Mono', monospace" font-size="17" fill="{MUTED}" letter-spacing="1.5">
    <text x="84" y="932">CONCEPT 01 / THE PEAK — V2</text>
    <text x="1516" y="932" text-anchor="end">MERAPI · MOCKUP v0.2</text>
  </g>
</svg>'''


(OUT / 'concept-01-peak-v2.svg').write_text(board())
(OUT / 'symbol-01-peak-v2.svg').write_text(peak_v2('s', 'dark'))
subprocess.run(['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars', '--force-device-scale-factor=1', '--window-size=1600,1000', f'--screenshot={OUT / "concept-01-peak-v2.png"}', f'file://{OUT / "concept-01-peak-v2.svg"}'], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(OUT / 'concept-01-peak-v2.png')
