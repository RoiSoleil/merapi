import sys
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'scripts'))
(HERE / 'out').mkdir(exist_ok=True)
from geom import *
from explore2 import common_defs, down_off, G, INK, ASH, LAVA, AMBER

def notch_trunc_poly(g, floor_y):
    """M polygon whose V notch is truncated by a flat crater floor at floor_y."""
    AL, VT = g['AL'], g['VT']
    f = inter((AL, VT), ((0, floor_y), (600, floor_y)))
    poly = m_polygon(g)
    i = poly.index(VT)
    return poly[:i] + [f, mirror(f)] + poly[i+1:], f

def dome(u, g, mono=False, floor_y=230, gap=12, rpad=0, warm=True):
    poly, f = notch_trunc_poly(g, floor_y)
    P = path(poly)
    halfw = 256 - f[0]
    # dome radius: fits in notch with gap from the slanted walls
    AL = g['AL']; v = norm(sub(g['VT'], AL)); ny = abs(v[0]); nx = abs(v[1])
    # semicircle centered at (256, floor_y - gap). distance to wall line must be >= r+gap
    cy = floor_y - gap
    # wall line through f with direction v; distance from (256,cy) = |(256-f.x)*nx' ...|
    d = abs((256 - f[0]) * v[1] - (cy - f[1]) * v[0])
    r = d - gap + rpad
    out = common_defs(u, cy)
    domep = f'M {256-r:.1f} {cy:.1f} A {r:.1f} {r:.1f} 0 0 1 {256+r:.1f} {cy:.1f} Z'
    if mono:
        return out + f'<path d="{P}" fill="{ASH}"/><path d="{domep}" fill="{ASH}"/>'
    out += f'<circle cx="256" cy="{cy}" r="200" fill="url(#halo{u})"/>'
    out += f'<path d="{P}" fill="url(#ash{u})"/>'
    if warm:
        CL, VB = g['CL'], g['VB']
        out += f'<path d="{path([AL, f, mirror(f), mirror(AL), mirror(CL), VB, CL])}" fill="url(#warm{u})"/>'
    out += f'<path d="{domep}" fill="url(#ember{u})"/>'
    return out

def sunset(u, g, mono=False, r=80, cy=196, gap=12):
    P = path(m_polygon(g))
    out = common_defs(u, cy)
    mk = f'<mask id="mk{u}" maskUnits="userSpaceOnUse" x="0" y="0" width="512" height="512"><rect width="512" height="512" fill="#fff"/><path d="{P}" fill="#000" stroke="#000" stroke-width="{2*gap}"/></mask>'
    fill = ASH if mono else f'url(#ember{u})'
    out += mk + ('' if mono else f'<circle cx="256" cy="{cy}" r="200" fill="url(#halo{u})"/>')
    out += f'<circle cx="256" cy="{cy}" r="{r}" fill="{fill}" mask="url(#mk{u})"/><path d="{P}" fill="{ASH if mono else "url(#ash%s)" % u}"/>'
    return out

gV = G(); gW = G(wd=82, vt=270)
variants = [
 ('dome floor230', lambda u,m=False: dome(u,gV,m,230)),
 ('dome floor205', lambda u,m=False: dome(u,gV,m,205)),
 ('dome 245 wd82', lambda u,m=False: dome(u,gW,m,245)),
 ('dome cold', lambda u,m=False: dome(u,gV,m,222, warm=False)),
 ('sunset r80', lambda u,m=False: sunset(u,gV,m)),
 ('sunset r96', lambda u,m=False: sunset(u,gV,m,r=96,cy=180)),
]
if __name__ == '__main__':
    cells=''
    for i,(name,fn) in enumerate(variants):
        x = 20 + i*262
        cells += f'<text x="{x}" y="24" fill="#8D96A6" font-family="Ubuntu Mono" font-size="16">{name}</text>'
        cells += f'<svg x="{x}" y="36" width="240" height="240" viewBox="0 0 512 512">{fn(f"a{i}")}</svg>'
        cells += f'<svg x="{x}" y="290" width="110" height="110" viewBox="0 0 512 512">{fn(f"m{i}",True)}</svg>'
        for j,s in enumerate((48,32,16)):
            cells += f'<svg x="{x+120+[0,56,96][j]}" y="300" width="{s}" height="{s}" viewBox="0 0 512 512">{fn(f"s{i}{j}")}</svg>'
    open(HERE / 'out' / 'explore3.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="420" viewBox="0 0 1600 420"><rect width="1600" height="420" fill="{INK}"/>{cells}</svg>')
