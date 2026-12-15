import sys, subprocess
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'scripts'))
(HERE / 'out').mkdir(exist_ok=True)
from geom import *
INK='#080A0F'; ASH='#F4F1EA'; LAVA='#FF5A1F'; AMBER='#FFB347'

def defs(u):
    return f'''<defs>
<linearGradient id="ash{u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#DDD6C9"/></linearGradient>
<radialGradient id="dome{u}" cx="50%" cy="30%" r="75%"><stop offset="0" stop-color="#FFE6B0"/><stop offset="0.38" stop-color="{AMBER}"/><stop offset="0.85" stop-color="{LAVA}"/><stop offset="1" stop-color="#E8400E"/></radialGradient>
<linearGradient id="flow{u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFD27A"/><stop offset="0.45" stop-color="{AMBER}"/><stop offset="1" stop-color="{LAVA}"/></linearGradient>
<linearGradient id="lit{u}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="#FFC48A"/><stop offset="1" stop-color="#F4F1EA" stop-opacity="0"/></linearGradient>
</defs>'''

def A(u, g, mono=False, gap=12, r=70, cy=None):
    poly = m_polygon(g); P = path(poly)
    cy = cy if cy is not None else g['VT'][1] - 30
    fill_m = ASH if mono else f'url(#ash{u})'
    dome = ASH if mono else f'url(#dome{u})'
    s = defs(u) + f'''<mask id="mk{u}" maskUnits="userSpaceOnUse" x="0" y="0" width="512" height="512"><rect width="512" height="512" fill="#fff"/>
<path d="{P}" fill="#000" stroke="#000" stroke-width="{2*gap}" stroke-linejoin="round"/></mask>
<circle cx="256" cy="{cy}" r="{r}" fill="{dome}" mask="url(#mk{u})"/>
<path d="{P}" fill="{fill_m}"/>'''
    return s

def chevron(g):
    AL = g['AL']; AR = mirror(AL); VT = g['VT']
    Mc = inter(g['diag_mid'], ((256,0),(256,600)))
    return [AL, VT, AR, Mc]

def B(u, g, mono=False, frac=0.5):
    poly = m_polygon(g); P = path(poly)
    AL = g['AL']; VT = g['VT']
    mid = offset(AL, VT, -g_wd*frac) if offset(AL,VT,10)[0][1] < AL[1] else offset(AL, VT, g_wd*frac)
    Mc = inter(mid, ((256,0),(256,600)))
    ch = path([AL, VT, mirror(AL), Mc])
    if mono:
        return f'<path d="{P}" fill="{ASH}"/><path d="{ch}" fill="none" stroke="{INK}" stroke-width="10" stroke-linejoin="round"/>'
    return defs(u) + f'<path d="{P}" fill="url(#ash{u})"/><path d="{ch}" fill="url(#flow{u})"/>'

def C(u, g, mono=False, lake_y=200, gap=12):
    poly = m_polygon(g); P = path(poly)
    AL=g['AL']; VT=g['VT']
    # lake inside the V notch, below lake_y, inset by gap
    top = offset(AL, VT, gap if offset(AL,VT,10)[0][1] > AL[1] else -gap)
    a = inter(top, ((0,lake_y),(600,lake_y)))
    v = inter(top, ((256,0),(256,600)))
    lake = path([a, mirror(a), v])
    return defs(u) + f'<path d="{P}" fill="{ASH if mono else "url(#ash%s)" % u}"/><path d="{lake}" fill="{ASH if mono else "url(#flow%s)" % u}"/>'

g_wd = 74
variants = []
gA = m_geometry(apex=(122,90), base_outer=(92,420), vtop_y=262, ws=80, wd=74)
gV = m_geometry(apex=(104,92), base_outer=(104,420), vtop_y=262, ws=78, wd=74)
variants.append(('A dome splay', lambda u, m=False: A(u, gA, m)))
variants.append(('A dome vert', lambda u, m=False: A(u, gV, m)))
variants.append(('A dome low', lambda u, m=False: A(u, gA, m, r=84, cy=262-8)))
variants.append(('B chevron', lambda u, m=False: B(u, gV, m)))
variants.append(('B chevron splay', lambda u, m=False: B(u, gA, m, 0.55)))
variants.append(('C lake', lambda u, m=False: C(u, gA, m, lake_y=170)))

cells = ''
for i, (name, fn) in enumerate(variants):
    x = 20 + i*260
    cells += f'<text x="{x}" y="24" fill="#8D96A6" font-family="Ubuntu Mono" font-size="16">{name}</text>'
    cells += f'<svg x="{x}" y="36" width="240" height="240" viewBox="0 0 512 512">{fn(f"a{i}")}</svg>'
    cells += f'<svg x="{x}" y="290" width="120" height="120" viewBox="0 0 512 512">{fn(f"m{i}", True)}</svg>'
    for j, s in enumerate((48, 32, 16)):
        cells += f'<svg x="{x+130+j*0}" y="{290 + [0,56,96][j]}" width="{s}" height="{s}" viewBox="0 0 512 512">{fn(f"s{i}{j}")}</svg>'
    cells += f'<rect x="{x}" y="430" width="240" height="240" rx="40" fill="{ASH}"/>'
open(HERE / 'out' / 'explore.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="440" viewBox="0 0 1600 440"><rect width="1600" height="440" fill="{INK}"/>{cells}</svg>')
