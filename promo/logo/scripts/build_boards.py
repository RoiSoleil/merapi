"""Build the Merapi logo assets: the final 'Molten Walls' kit and the two concept boards."""
import pathlib
import subprocess
import tempfile

from merapi_marks import *
import wordmark as wm

LOGO = pathlib.Path(__file__).resolve().parent.parent
W, H = 1600, 1000
SANS = "'Ubuntu Sans', sans-serif"; MONO = "'Ubuntu Mono', monospace"

CONCEPTS = {
    'A': dict(slug='concept-A-lava-dome', name='LAVA DOME', fn=mark_a,
              story=['Twin peaks, one crater. A molten dome swells from the',
                     'caldera floor — Merapi’s own lava dome, in two shapes.'],
              accent='The M is the volcano. The ember is the eruption.'),
    'B': dict(slug='concept-B-molten-walls', name='MOLTEN WALLS', fn=mark_b,
              story=['Lava pours from both summits down the inner crater walls',
                     'and meets in the vent — the M glows from within.'],
              accent='One cut, one flow. Still just an M.'),
}

_uid = [0]
def uid(p):
    _uid[0] += 1; return f'{p}{_uid[0]}'

def sym(c, x, y, size, mode='color', ink=ASH, scale=1.0):
    fn = CONCEPTS[c]['fn']; u = uid(c.lower())
    inner = fn(u, mode, ink)
    if scale != 1.0:
        inner = f'<g transform="translate(256 256) scale({scale}) translate(-256 -256)">{inner}</g>'
    return f'<svg x="{x}" y="{y}" width="{size}" height="{size}" viewBox="0 0 512 512" overflow="visible">{inner}</svg>'

def app_icon(c, x, y, size, theme='dark', mode=None, scale=0.70):
    u = uid('ic')
    rx = 512 * 0.225
    if theme == 'dark':
        bg = f'''<defs><linearGradient id="bg-{u}" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#171B25"/><stop offset="1" stop-color="#07090D"/></linearGradient>
<radialGradient id="wg-{u}" cx="0.5" cy="0.42" r="0.6"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.22"/>
<stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient></defs>
<rect width="512" height="512" rx="{rx}" fill="url(#bg-{u})"/>
<rect width="512" height="512" rx="{rx}" fill="url(#wg-{u})"/>
<rect x="3" y="3" width="506" height="506" rx="{rx-3}" fill="none" stroke="#FFFFFF" stroke-opacity="0.09" stroke-width="6"/>'''
        inner = CONCEPTS[c]['fn'](uid('m'), mode or 'color', ASH)
    else:
        bg = f'''<rect width="512" height="512" rx="{rx}" fill="{ASH}"/>'''
        inner = CONCEPTS[c]['fn'](uid('m'), mode or 'light', OBSIDIAN)
    inner = f'<g transform="translate(256 262) scale({scale}) translate(-256 -256)">{inner}</g>'
    return f'<svg x="{x}" y="{y}" width="{size}" height="{size}" viewBox="0 0 512 512">{bg}{inner}</svg>'

def wordmark(x, base, size, color=ASH, dot=LAVA, dot_shape='chevron'):
    d, ix, width = wm.wordmark(x, base, size)
    t = f'<path d="{d}" fill="{color}"/>'
    dy = base - wm.DOT_Y * size; r = wm.DOT_R * size
    if dot_shape == 'dome':
        R = r * 1.12
        t += f'<path d="M {ix - R:.2f} {dy + R*0.5:.2f} A {R:.2f} {R:.2f} 0 0 1 {ix + R:.2f} {dy + R*0.5:.2f} Z" fill="{dot}"/>'
    else:
        t += f'<path d="{wm.chevron(ix, base, size)}" fill="{dot}"/>'
    return t, width

def label(x, y, s, anchor='start', size=14, fill=MUTED, ls=2.2):
    return (f'<text x="{x}" y="{y}" font-family="{MONO}" font-size="{size}" fill="{fill}" '
            f'letter-spacing="{ls}" text-anchor="{anchor}">{s}</text>')

def mbox(c):
    """x0, x1, y0, y1 of the M in grid units."""
    import re
    pts = [tuple(map(float, m)) for m in re.findall(r'([\d.]+) ([\d.]+)', (path(a_geometry()[0]) if c == 'A' else b_geometry()[0]))]
    xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
    return min(xs), max(xs), min(ys), max(ys)

def lockup(c, x, base, mheight, wsize, color=ASH, mode='color', ink=ASH, dot=LAVA, dot_shape='chevron', gapk=0.34):
    x0, x1, y0, y1 = mbox(c)
    s = mheight / (y1 - y0); size = 512 * s
    sx = x - x0 * s; sy = base - y1 * s
    out = sym(c, f'{sx:.2f}', f'{sy:.2f}', f'{size:.2f}', mode, ink)
    wx = x + (x1 - x0) * s + mheight * gapk
    t, w = wordmark(wx, base, wsize, color, dot, dot_shape=dot_shape)
    return out + t, wx, (wx + w) - x

def board(c, final=False):
    C = CONCEPTS[c]; dshape = 'dome' if c == 'A' else 'chevron'
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">',
         f'''<defs>
<pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M 40 0 L 0 0 0 40" fill="none" stroke="#FFFFFF" stroke-opacity="0.028"/></pattern>
<radialGradient id="heroGlow" cx="290" cy="330" r="620" gradientUnits="userSpaceOnUse">
  <stop offset="0" stop-color="{LAVA}" stop-opacity="0.15"/><stop offset="0.4" stop-color="{LAVA}" stop-opacity="0.045"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient>
<linearGradient id="panel" x1="0" y1="0" x2="0.4" y2="1"><stop offset="0" stop-color="#121621"/><stop offset="1" stop-color="#0B0E15"/></linearGradient>
<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#11151E"/><stop offset="1" stop-color="#0B0E14"/></linearGradient>
<linearGradient id="ramp" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{CORE}"/><stop offset="0.33" stop-color="{AMBER}"/><stop offset="0.72" stop-color="{LAVA}"/><stop offset="1" stop-color="{DEEP}"/></linearGradient>
<linearGradient id="lavaTile" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{AMBER}"/><stop offset="0.55" stop-color="{LAVA}"/><stop offset="1" stop-color="{DEEP}"/></linearGradient>
</defs>''',
         f'<rect width="{W}" height="{H}" fill="{OBSIDIAN}"/><rect width="{W}" height="{H}" fill="url(#grid)"/><rect width="{W}" height="{H}" fill="url(#heroGlow)"/>',
         label(84, 72, 'MERAPI  /  BRAND BOARD' if final else 'MERAPI  /  BRAND EXPLORATION  /  THE PEAK', size=17, ls=3),
         label(1516, 72, C['name'] if final else f'CONCEPT {c}  ·  {C["name"]}', 'end', size=17, ls=3, fill='#C9CED8'),
         '<line x1="84" y1="100" x2="1516" y2="100" stroke="#FFFFFF" stroke-opacity="0.09"/>']

    # ---------- hero lockup
    lk, wx, _ = lockup(c, 112, 388, 168, 168, dot_shape=dshape)
    o.append(lk)
    o.append(label(wx + 6, 450, 'JAVA COMPILER  ·  WRITTEN IN RUST  ·  DROP-IN JAVAC', size=17, ls=2.6))
    o.append(f'<text font-family="{SANS}" font-size="25" fill="{ASH}" fill-opacity="0.88">'
             f'<tspan x="112" y="540">{C["story"][0]}</tspan><tspan x="112" y="574">{C["story"][1]}</tspan></text>')
    o.append(f'<text x="112" y="616" font-family="{SANS}" font-size="25" font-weight="500" fill="{LAVA}">{C["accent"]}</text>')

    # ---------- bottom row: mono / reversed / on lava / stacked
    ty, th, tw, gap = 664, 226, 196, 20
    tiles = [('MONO · ASH', 'url(#tile)', ASH, True), ('MONO · OBSIDIAN', ASH, OBSIDIAN, False),
             ('ON LAVA', 'url(#lavaTile)', OBSIDIAN, False), ('STACKED', 'url(#tile)', None, True)]
    for i, (name, bg, ink, stroke) in enumerate(tiles):
        tx = 84 + i * (tw + gap)
        o.append(f'<rect x="{tx}" y="{ty}" width="{tw}" height="{th}" rx="22" fill="{bg}"' +
                 (' stroke="#FFFFFF" stroke-opacity="0.08"/>' if stroke else '/>'))
        lf = MUTED if stroke else ('#5B4A3A' if bg == ASH else '#3A1405')
        if ink:
            o.append(sym(c, tx + 33, ty + 22, 130, 'mono', ink))
        else:
            o.append(sym(c, tx + 63, ty + 26, 70))
            t, w = wordmark(0, 0, 40, ASH, LAVA, dot_shape=dshape)
            o.append(f'<g transform="translate({tx + tw/2 - w/2:.1f} {ty + 150})">{t}</g>')
        o.append(label(tx + 18, ty + th - 18, name, size=12, fill=lf, ls=1.8))

    # ---------- right panel
    px, py, pw, ph = 1000, 140, 516, 750
    o.append(f'<rect x="{px}" y="{py}" width="{pw}" height="{ph}" rx="28" fill="url(#panel)" stroke="#FFFFFF" stroke-opacity="0.08"/>')
    cx = px + 40
    o.append(label(cx, 186, 'APP ICON  ·  DARK / LIGHT'))
    o.append(app_icon(c, cx, 206, 200, 'dark'))
    o.append(app_icon(c, cx + 236, 206, 200, 'light'))
    o.append(f'<line x1="{cx}" y1="446" x2="{cx+436}" y2="446" stroke="#FFFFFF" stroke-opacity="0.08"/>')
    o.append(label(cx, 482, 'FAVICON  ·  64 / 32 / 16 PX'))
    o.append(app_icon(c, cx, 502, 64, 'dark', mode='flat', scale=0.78))
    o.append(app_icon(c, cx + 84, 518, 32, 'dark', mode='flat', scale=0.84))
    o.append(app_icon(c, cx + 136, 526, 16, 'dark', mode='flat', scale=0.88))
    o.append(app_icon(c, cx + 172, 518, 32, 'light', mode='flat', scale=0.84))
    o.append(app_icon(c, cx + 220, 526, 16, 'light', mode='flat', scale=0.88))
    # browser tab mock
    bx = cx + 256
    o.append(f'<path d="M {bx} 566 L {bx} 518 Q {bx} 506 {bx+12} 506 L {bx+168} 506 Q {bx+180} 506 {bx+180} 518 L {bx+180} 566 Z" fill="#1A1F2B" stroke="#FFFFFF" stroke-opacity="0.08"/>')
    o.append(sym(c, bx + 12, 528, 20, 'flat', ASH, scale=1.25))
    o.append(f'<text x="{bx+42}" y="543" font-family="{SANS}" font-size="15" fill="#C9CED8">merapi · docs</text>')
    o.append(f'<path d="M {bx+154} 532 l 8 8 m 0 -8 l -8 8" stroke="{MUTED}" stroke-width="1.6"/>')
    o.append(f'<line x1="{cx}" y1="596" x2="{cx+436}" y2="596" stroke="#FFFFFF" stroke-opacity="0.08"/>')

    o.append(label(cx, 632, 'PALETTE'))
    sw = [('Obsidian', OBSIDIAN, ASH), ('Ash', ASH, OBSIDIAN), ('Lava', LAVA, OBSIDIAN), ('Amber', AMBER, OBSIDIAN)]
    for i, (n, col, tc) in enumerate(sw):
        sx = cx + i * 112
        o.append(f'<rect x="{sx}" y="650" width="100" height="132" rx="16" fill="{col}"' +
                 (' stroke="#FFFFFF" stroke-opacity="0.16"/>' if col == OBSIDIAN else '/>'))
        o.append(f'<text x="{sx+14}" y="750" font-family="{SANS}" font-weight="700" font-size="16" fill="{tc}">{n}</text>')
        o.append(f'<text x="{sx+14}" y="769" font-family="{MONO}" font-size="13" fill="{tc}" fill-opacity="0.75">{col}</text>')
    o.append(label(cx, 820, 'MOLTEN RAMP'))
    o.append(f'<rect x="{cx}" y="834" width="436" height="16" rx="8" fill="url(#ramp)"/>')
    for i, col in enumerate([CORE, AMBER, LAVA, DEEP]):
        o.append(label(cx + i * 145.3 + (0 if i < 3 else 0), 870, col, 'start' if i < 3 else 'end', size=12, ls=1) if i < 3
                 else label(cx + 436, 870, col, 'end', size=12, ls=1))

    o.append(label(84, 940, 'THE PEAK  /  MOLTEN WALLS' if final else f'CONCEPT {c}  /  {C["name"]}', size=15, ls=2))
    o.append(label(1516, 940, 'MERAPI  ·  BRAND BOARD  v1.0', 'end', size=15, ls=2))
    o.append('</svg>\n')
    return '\n'.join(o)

CHROME = ['google-chrome', '--headless=new', '--no-sandbox', '--hide-scrollbars',
          '--force-device-scale-factor=1', '--default-background-color=00000000']


def screenshot(url, png_path, w, h):
    with tempfile.TemporaryDirectory(prefix='merapi-logo-chrome-') as profile:
        subprocess.run(CHROME + [f'--user-data-dir={profile}', f'--window-size={w},{h}',
                                 f'--screenshot={png_path}', url],
                       check=True, stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL)


def render(svg_path, png_path, w=W, h=H):
    screenshot(f'file://{svg_path}', png_path, w, h)


def render_png(svg_path, png_path, size):
    with tempfile.NamedTemporaryFile('w', suffix='.html') as page:
        page.write(f'<html><body style="margin:0"><img src="file://{svg_path}" '
                   f'width="{size}" height="{size}" style="display:block"></body></html>')
        page.flush()
        screenshot(f'file://{page.name}', png_path, size, size)


def svg_doc(w, h, body, viewbox=None):
    vb = viewbox or f'0 0 {w} {h}'
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{vb}">{body}</svg>\n'


def lockup_doc(theme):
    mh, ws = 168, 168
    if theme == 'dark':
        body, wx, width = lockup('B', 0, 0, mh, ws, ASH)
    else:
        x0, x1, y0, y1 = mbox('B')
        s = mh / (y1 - y0)
        body = sym('B', f'{-x0 * s:.2f}', f'{-y1 * s:.2f}', f'{512 * s:.2f}', 'light')
        t, w = wordmark((x1 - x0) * s + mh * 0.34, 0, ws, OBSIDIAN, LAVA)
        body += t
        width = (x1 - x0) * s + mh * 0.34 + w
    x0, x1, y0, y1 = mbox('B')
    s = mh / (y1 - y0)
    pad_x = (x0 - 66) * s if theme == 'dark' else 0
    top = (y1 - 20) * s if theme == 'dark' else mh
    left, right, bottom = -pad_x - 8, width + 8, 0.24 * ws
    vw, vh = right - left, top + bottom
    return svg_doc(f'{vw:.0f}', f'{vh:.0f}', body, f'{left:.2f} {-top:.2f} {vw:.2f} {vh:.2f}')


def build_concepts():
    for c, C in CONCEPTS.items():
        d = LOGO / 'explorations' / C['slug']
        d.mkdir(parents=True, exist_ok=True)
        fn = C['fn']
        files = {
            f'merapi-{c}-symbol-color.svg': standalone(fn, 'color', uid='c'),
            f'merapi-{c}-symbol-light.svg': standalone(fn, 'light', uid='l'),
            f'merapi-{c}-symbol-flat.svg': standalone(fn, 'flat', uid='f'),
            f'merapi-{c}-symbol-mono.svg': standalone(fn, 'mono', ink=ASH, uid='m'),
            f'merapi-{c}-app-icon-dark.svg': svg_doc(512, 512, app_icon(c, 0, 0, 512, 'dark')),
            f'merapi-{c}-app-icon-light.svg': svg_doc(512, 512, app_icon(c, 0, 0, 512, 'light')),
        }
        for n, text in files.items():
            (d / n).write_text(text)
        bp = d / f'merapi-{c}-{C["slug"].split("-", 2)[2]}-board.svg'
        bp.write_text(board(c))
        render(bp, bp.with_suffix('.png'))
        print('wrote', bp.relative_to(LOGO))


def build_final():
    d = LOGO / 'final'
    png = d / 'png'
    png.mkdir(parents=True, exist_ok=True)
    files = {
        'merapi-mark.svg': standalone(mark_b, 'color', uid='c'),
        'merapi-mark-light.svg': standalone(mark_b, 'light', uid='l'),
        'merapi-mark-flat.svg': standalone(mark_b, 'flat', ink=ASH, uid='f'),
        'merapi-mark-flat-light.svg': standalone(mark_b, 'flat', ink=OBSIDIAN, uid='f'),
        'merapi-mark-mono.svg': standalone(mark_b, 'mono', ink=ASH, uid='m'),
        'merapi-mark-mono-dark.svg': standalone(mark_b, 'mono', ink=OBSIDIAN, uid='m'),
        'merapi-app-icon-dark.svg': svg_doc(512, 512, app_icon('B', 0, 0, 512, 'dark')),
        'merapi-app-icon-light.svg': svg_doc(512, 512, app_icon('B', 0, 0, 512, 'light')),
        'merapi-favicon.svg': svg_doc(512, 512, app_icon('B', 0, 0, 512, 'dark', mode='flat', scale=0.84)),
        'merapi-lockup.svg': lockup_doc('dark'),
        'merapi-lockup-light.svg': lockup_doc('light'),
    }
    for n, text in files.items():
        (d / n).write_text(text)
    for size in (16, 32):
        render_png(d / 'merapi-favicon.svg', png / f'merapi-favicon-{size}.png', size)
    for size in (180, 512):
        render_png(d / 'merapi-app-icon-dark.svg', png / f'merapi-app-icon-dark-{size}.png', size)
        render_png(d / 'merapi-app-icon-light.svg', png / f'merapi-app-icon-light-{size}.png', size)
    subprocess.run(['ffmpeg', '-y', '-v', 'error', '-i', str(png / 'merapi-favicon-32.png'), str(d / 'favicon.ico')],
                   check=True)
    bp = d / 'merapi-brand-board.svg'
    bp.write_text(board('B', final=True))
    render(bp, bp.with_suffix('.png'))
    print('wrote', d.relative_to(LOGO))


if __name__ == '__main__':
    build_final()
    build_concepts()
