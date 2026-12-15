"""Outlined 'merapı' wordmark set in Ubuntu Sans Bold, with the lava chevron as the dot of the i."""
import functools
import os

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FONT = os.environ.get('MERAPI_WORDMARK_FONT', '/usr/share/fonts/truetype/ubuntu/UbuntuSans[wdth,wght].ttf')
TEXT = 'merapı'
DOT_Y = 0.71
DOT_R = 0.096


@functools.lru_cache(maxsize=None)
def _font():
    return instantiateVariableFont(TTFont(FONT), {'wght': 700, 'wdth': 100})


def wordmark(x, base, size, letter_spacing=None):
    """Return (path_d, i_center_x, width) for the wordmark with its baseline at `base`."""
    font = _font()
    glyphs = font.getGlyphSet()
    cmap = font.getBestCmap()
    hmtx = font['hmtx']
    k = size / font['head'].unitsPerEm
    ls = -0.022 * size if letter_spacing is None else letter_spacing
    pen = SVGPathPen(glyphs, ntos=lambda v: f'{v:.2f}')
    pen_x = x
    i_center = None
    for n, ch in enumerate(TEXT):
        name = cmap[ord(ch)]
        glyphs[name].draw(TransformPen(pen, (k, 0, 0, -k, pen_x, base)))
        if ch == 'ı':
            bp = BoundsPen(glyphs)
            glyphs[name].draw(bp)
            xmin, _, xmax, _ = bp.bounds
            i_center = pen_x + (xmin + xmax) / 2 * k
        advance = hmtx[name][0] * k
        pen_x += advance + (ls if n < len(TEXT) - 1 else 0)
    return pen.getCommands(), i_center, pen_x - x


def chevron(cx, base, size):
    r = DOT_R * size
    dy = base - DOT_Y * size
    w = r * 0.95
    return (f'M {cx - w:.2f} {dy - r * 0.7:.2f} L {cx + w:.2f} {dy - r * 0.7:.2f} '
            f'L {cx:.2f} {dy + r * 0.95:.2f} Z')


def wordmark_svg(x, base, size, color, dot):
    d, cx, width = wordmark(x, base, size)
    return f'<path d="{d}" fill="{color}"/><path d="{chevron(cx, base, size)}" fill="{dot}"/>', width
