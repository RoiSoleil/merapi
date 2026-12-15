"""Tiny 2D helpers for building the Merapi M as crisp filled polygons."""
import math

def sub(a, b): return (a[0]-b[0], a[1]-b[1])
def add(a, b): return (a[0]+b[0], a[1]+b[1])
def mul(a, k): return (a[0]*k, a[1]*k)
def norm(v):
    l = math.hypot(*v); return (v[0]/l, v[1]/l)

def offset(p, q, d):
    """Offset line p->q by d along its left normal (screen coords: (dy,-dx)... we use (-dy,dx))."""
    v = norm(sub(q, p)); n = (-v[1], v[0])
    return add(p, mul(n, d)), add(q, mul(n, d))

def inter(l1, l2):
    (x1, y1), (x2, y2) = l1; (x3, y3), (x4, y4) = l2
    den = (x1-x2)*(y3-y4) - (y1-y2)*(x3-x4)
    t = ((x1-x3)*(y3-y4) - (y1-y3)*(x3-x4)) / den
    return (x1 + t*(x2-x1), y1 + t*(y2-y1))

def mirror(p, cx=256): return (2*cx - p[0], p[1])

def path(pts, close=True):
    s = 'M ' + ' L '.join(f'{x:.2f} {y:.2f}' for x, y in pts)
    return s + (' Z' if close else '')

def m_geometry(apex=(118, 92), base_outer=(96, 420), vtop_y=262, ws=78, wd=74,
               base_y=420, inner_vertical=False, cx=256):
    """Return named points of the left half of the M (right half = mirror)."""
    AL, BLo = apex, base_outer
    VT = (cx, vtop_y)
    # inner stem edge: offset of the outer flank towards the inside
    if inner_vertical:
        xi = BLo[0] + ws
        stem_in = ((xi, 0), (xi, 600))
    else:
        stem_in = offset(BLo, AL, ws)    # inward (left normal of an upward line points right)
    diag_lo = offset(AL, VT, ws * 0 + wd)  # below the top diagonal
    # pick offset direction that goes *down*
    if diag_lo[0][1] < AL[1]:
        diag_lo = offset(AL, VT, -wd)
    CL = inter(stem_in, diag_lo)
    VB = inter(diag_lo, ((cx, 0), (cx, 600)))
    BLi = inter(stem_in, ((0, base_y), (600, base_y)))
    diag_mid = offset(AL, VT, wd / 2 if offset(AL, VT, wd)[0][1] > AL[1] else -wd / 2)
    return dict(AL=AL, BLo=BLo, VT=VT, CL=CL, VB=VB, BLi=BLi,
                diag_mid=diag_mid, stem_in=stem_in, diag_lo=diag_lo)

def m_polygon(g):
    L = [g['BLo'], g['AL'], g['VT']]
    R = [mirror(g['AL']), mirror(g['BLo']), mirror(g['BLi']), mirror(g['CL']), g['VB'], g['CL'], g['BLi']]
    return L + R
