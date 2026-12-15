import sys, math
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'scripts'))
(HERE / 'out').mkdir(exist_ok=True)
from geom import *
INK='#080A0F'; ASH='#F4F1EA'; LAVA='#FF5A1F'; AMBER='#FFB347'

def down_off(p, q, d):
    a = offset(p, q, d)
    return a if a[0][1] > p[1] or (a[0][1]==p[1] and False) else offset(p, q, -d)

def orb_fit(g, r, gap):
    AL, VT = g['AL'], g['VT']
    v = norm(sub(VT, AL)); s = abs(v[0])  # distance factor = |n.y|
    n_y = abs(v[0])
    return VT[1] - (r + gap) / n_y

def common_defs(u, cy):
    return f'''<defs>
<linearGradient id="ash{u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#E4DED2"/></linearGradient>
<radialGradient id="ember{u}" cx="0.42" cy="0.36" r="0.7"><stop offset="0" stop-color="#FFF0C8"/><stop offset="0.3" stop-color="#FFC266"/><stop offset="0.72" stop-color="{LAVA}"/><stop offset="1" stop-color="#E23A0B"/></radialGradient>
<radialGradient id="halo{u}" cx="256" cy="{cy}" r="190" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="{LAVA}" stop-opacity="0.55"/><stop offset="0.45" stop-color="{LAVA}" stop-opacity="0.12"/><stop offset="1" stop-color="{LAVA}" stop-opacity="0"/></radialGradient>
<radialGradient id="warm{u}" cx="256" cy="{cy}" r="230" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FF9A4D"/><stop offset="0.45" stop-color="#FFC9A0"/><stop offset="1" stop-color="#F4F1EA"/></radialGradient>
<linearGradient id="flow{u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFD58A"/><stop offset="0.4" stop-color="{AMBER}"/><stop offset="1" stop-color="{LAVA}"/></linearGradient>
</defs>'''

def concept1(u, g, mono=False, r=58, gap=12, facet=True, halo=True):
    P = path(m_polygon(g)); cy = orb_fit(g, r, gap)
    out = common_defs(u, cy)
    if mono:
        return out + f'<circle cx="256" cy="{cy:.1f}" r="{r}" fill="{ASH}"/><path d="{P}" fill="{ASH}"/>'
    if halo: out += f'<circle cx="256" cy="{cy:.1f}" r="190" fill="url(#halo{u})"/>'
    out += f'<path d="{P}" fill="url(#ash{u})"/>'
    if facet:
        # diagonal faces (apex -> V) lit warm by the ember
        AL, CL, VT, VB = g['AL'], g['CL'], g['VT'], g['VB']
        f = path([AL, VT, VB, CL]); fr = path([mirror(AL), VT, VB, mirror(CL)])
        out += f'<path d="{f}" fill="url(#warm{u})"/><path d="{fr}" fill="url(#warm{u})"/>'
    out += f'<circle cx="256" cy="{cy:.1f}" r="{r}" fill="url(#ember{u})"/>'
    return out

def concept2(u, g, mono=False, frac=0.5, orb=0, gap=12):
    P = path(m_polygon(g)); AL, VT = g['AL'], g['VT']
    mid = down_off(AL, VT, g['wd']*frac)
    Mc = inter(mid, ((256,0),(256,600)))
    ch = path([AL, VT, mirror(AL), Mc])
    cy = orb_fit(g, orb, gap) if orb else 0
    out = common_defs(u, cy or 200)
    if mono:
        cut = path([AL, Mc, mirror(AL)], close=False)
        out += f'<path d="{P}" fill="{ASH}"/><path d="{cut}" fill="none" stroke="{INK}" stroke-width="{gap}" stroke-linejoin="miter"/>'
        if orb: out += f'<circle cx="256" cy="{cy:.1f}" r="{orb}" fill="{ASH}"/>'
        return out
    out += f'<path d="{P}" fill="url(#ash{u})"/><path d="{ch}" fill="url(#flow{u})"/>'
    if orb: out += f'<circle cx="256" cy="{cy:.1f}" r="{orb}" fill="url(#ember{u})"/>'
    return out

def G(splay=0, vt=262, ws=78, wd=74, apex_y=92, ax=104):
    g = m_geometry(apex=(ax+splay, apex_y), base_outer=(ax-splay, 420), vtop_y=vt, ws=ws, wd=wd)
    g['wd'] = wd; return g

gV = G(); gS = G(splay=10); gD = G(vt=290)
if __name__ == '__main__':
  variants = [
   ('1 vert', lambda u,m=False: concept1(u,gV,m)),
   ('1 splay', lambda u,m=False: concept1(u,gS,m)),
   ('1 deep r64', lambda u,m=False: concept1(u,gD,m,r=64)),
   ('2 chevron', lambda u,m=False: concept2(u,gV,m)),
   ('2 chev+orb', lambda u,m=False: concept2(u,gV,m,orb=40)),
   ('2 chev 0.62 splay', lambda u,m=False: concept2(u,gS,m,frac=0.62)),
  ]
  cells = ''
  for i,(name,fn) in enumerate(variants):
      x = 20 + i*262
      cells += f'<text x="{x}" y="24" fill="#8D96A6" font-family="Ubuntu Mono" font-size="16">{name}</text>'
      cells += f'<svg x="{x}" y="36" width="240" height="240" viewBox="0 0 512 512">{fn(f"a{i}")}</svg>'
      cells += f'<svg x="{x}" y="290" width="110" height="110" viewBox="0 0 512 512">{fn(f"m{i}",True)}</svg>'
      cells += f'<rect x="{x+118}" y="290" width="110" height="110" rx="22" fill="{ASH}"/><svg x="{x+128}" y="300" width="90" height="90" viewBox="0 0 512 512">{fn(f"l{i}").replace("url(#ash", "#1A1D24;x(").replace(";x(l"+str(i)+")","")}</svg>'
      for j,s in enumerate((32,16)):
          cells += f'<svg x="{x+[0,44][j]}" y="410" width="{s}" height="{s}" viewBox="0 0 512 512">{fn(f"s{i}{j}")}</svg>'
  open(HERE / 'out' / 'explore2.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="460" viewBox="0 0 1600 460"><rect width="1600" height="460" fill="{INK}"/>{cells}</svg>')
