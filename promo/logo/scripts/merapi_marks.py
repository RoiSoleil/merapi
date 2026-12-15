"""Merapi symbol construction — two variants of 'The Peak'.

A  Lava Dome    : flat crater floor between the twin peaks; a molten dome rises from it.
B  Molten Walls : tapered lava flows line both inner crater walls and meet in the vent.

Every symbol is drawn on a 512x512 grid. Modes:
  color  – full colour, for dark backgrounds (ash M)
  light  – full colour, for light backgrounds (obsidian M)
  flat   – favicon cut: no glows/gradients, crisp flat fills
  mono   – single colour (pass `ink`), separations made with knock-out gaps
"""
from geom import *

OBSIDIAN = '#080A0F'; ASH = '#F4F1EA'; LAVA = '#FF5A1F'; AMBER = '#FFB347'
CORE = '#FFE7B0'; DEEP = '#D9360B'; MUTED = '#8D96A6'

GAP = 12  # knock-out gap between M and lava, in grid units

def _g(splay=0, vt=250, ws=82, wd=78, apex_y=96, ax=80):
    g = m_geometry(apex=(ax + splay, apex_y), base_outer=(ax - splay, 420), vtop_y=vt, ws=ws, wd=wd)
    g['wd'] = wd
    return g

def _down(p, q, d):
    a = offset(p, q, d)
    return a if a[0][1] > p[1] else offset(p, q, -d)

# ---------------------------------------------------------------- A: Lava Dome
A_G = _g()
A_FLOOR = 166

def a_geometry():
    g = A_G
    AL, VT = g['AL'], g['VT']
    f = inter((AL, VT), ((0, A_FLOOR), (600, A_FLOOR)))
    poly = m_polygon(g)
    i = poly.index(VT)
    poly = poly[:i] + [f, mirror(f)] + poly[i + 1:]
    cy = A_FLOOR - GAP
    v = norm(sub(VT, AL))
    d = abs((256 - f[0]) * v[1] - (cy - f[1]) * v[0])
    r = d - GAP
    return poly, cy, r

def mark_a(u, mode='color', ink=ASH):
    poly, cy, r = a_geometry()
    P = path(poly)
    dome = f'M {256 - r:.2f} {cy:.2f} A {r:.2f} {r:.2f} 0 0 1 {256 + r:.2f} {cy:.2f} Z'
    if mode == 'mono':
        return f'<path d="{P}" fill="{ink}"/><path d="{dome}" fill="{ink}"/>'
    if mode == 'flat':
        m = ASH if ink == ASH else ink
        return f'<path d="{P}" fill="{m}"/><path d="{dome}" fill="{LAVA}"/>'
    light = mode == 'light'
    s = f'''<defs>
  <linearGradient id="ash-{u}" x1="0" y1="92" x2="0" y2="420" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#E2DCD0"/></linearGradient>
  <linearGradient id="obs-{u}" x1="0" y1="92" x2="0" y2="420" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#1B1F29"/><stop offset="1" stop-color="{OBSIDIAN}"/></linearGradient>
  <radialGradient id="dome-{u}" cx="256" cy="{cy:.2f}" r="{r:.2f}" fx="256" fy="{cy:.2f}" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="{CORE}"/><stop offset="0.38" stop-color="{AMBER}"/>
    <stop offset="0.86" stop-color="{LAVA}"/><stop offset="1" stop-color="{DEEP}"/></radialGradient>
  <radialGradient id="glow-{u}" cx="256" cy="{cy:.2f}" r="170" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="{AMBER if not light else LAVA}" stop-opacity="{0.62 if not light else 0.55}"/>
    <stop offset="0.5" stop-color="{LAVA}" stop-opacity="{0.16 if not light else 0.12}"/>
    <stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient>
  <radialGradient id="halo-{u}" cx="256" cy="{cy:.2f}" r="200" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="{LAVA}" stop-opacity="0.42"/><stop offset="0.4" stop-color="{LAVA}" stop-opacity="0.10"/>
    <stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient>
  <clipPath id="clip-{u}"><path d="{P}"/></clipPath>
</defs>'''
    if not light:
        s += f'<circle cx="256" cy="{cy:.2f}" r="200" fill="url(#halo-{u})"/>'
    s += f'<path d="{P}" fill="url(#{"obs" if light else "ash"}-{u})"/>'
    # ember light spilling onto the crater rim (clipped to the M — no seams)
    s += f'<g clip-path="url(#clip-{u})"><circle cx="256" cy="{cy:.2f}" r="170" fill="url(#glow-{u})"/></g>'
    s += f'<path d="{dome}" fill="url(#dome-{u})"/>'
    return s

# ------------------------------------------------------------- B: Molten Walls
B_G = _g(splay=10)
B_FRAC = 0.58

def b_geometry():
    g = B_G
    AL, VT = g['AL'], g['VT']
    mid = _down(AL, VT, g['wd'] * B_FRAC)
    Mc = inter(mid, ((256, 0), (256, 600)))
    return path(m_polygon(g)), [AL, VT, mirror(AL), Mc], Mc

def mark_b(u, mode='color', ink=ASH):
    P, ch, Mc = b_geometry()
    C = path(ch)
    AL = B_G['AL']
    if mode == 'mono':
        # true one-colour: the flow edge is a knock-out (mask), not a painted line
        cut = path([AL, Mc, mirror(AL)], close=False)
        return (f'<mask id="ko-{u}" maskUnits="userSpaceOnUse" x="0" y="0" width="512" height="512">'
                f'<rect width="512" height="512" fill="#fff"/>'
                f'<path d="{cut}" fill="none" stroke="#000" stroke-width="{GAP + 2}" stroke-linejoin="miter" stroke-miterlimit="20"/></mask>'
                f'<path d="{P}" fill="{ink}" mask="url(#ko-{u})"/>')
    if mode == 'flat':
        return f'<path d="{P}" fill="{ink}"/><path d="{C}" fill="{LAVA}"/>'
    light = mode == 'light'
    vt = B_G['VT'][1]
    s = f'''<defs>
  <linearGradient id="ash-{u}" x1="0" y1="92" x2="0" y2="420" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#E2DCD0"/></linearGradient>
  <linearGradient id="obs-{u}" x1="0" y1="92" x2="0" y2="420" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#1B1F29"/><stop offset="1" stop-color="{OBSIDIAN}"/></linearGradient>
  <linearGradient id="flow-{u}" x1="0" y1="92" x2="0" y2="{Mc[1]:.1f}" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="{CORE}"/><stop offset="0.28" stop-color="{AMBER}"/>
    <stop offset="0.78" stop-color="{LAVA}"/><stop offset="1" stop-color="{DEEP}"/></linearGradient>
  <radialGradient id="halo-{u}" cx="256" cy="{vt - 40}" r="190" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="{LAVA}" stop-opacity="0.34"/><stop offset="0.45" stop-color="{LAVA}" stop-opacity="0.08"/>
    <stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient>
</defs>'''
    if not light:
        s += f'<circle cx="256" cy="{vt - 40}" r="190" fill="url(#halo-{u})"/>'
    s += f'<path d="{P}" fill="url(#{"obs" if light else "ash"}-{u})"/>'
    s += f'<path d="{C}" fill="url(#flow-{u})"/>'
    return s

MARKS = {'A': mark_a, 'B': mark_b}

def standalone(fn, mode='color', size=512, ink=ASH, uid='s'):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 512 512">'
            f'{fn(uid, mode, ink)}</svg>\n')
