import sys
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'scripts'))
(HERE / 'out').mkdir(exist_ok=True)
from explore3 import *
variants = [
 ('floor185', lambda u,m=False: dome(u,gV,m,185)),
 ('floor170', lambda u,m=False: dome(u,gV,m,170)),
 ('floor185 deepV', lambda u,m=False: dome(u,G(vt=300, wd=78),m,192)),
 ('floor170 cold', lambda u,m=False: dome(u,gV,m,170,warm=False)),
 ('floor185 thick', lambda u,m=False: dome(u,G(ws=86,wd=84, vt=280),m,190)),
 ('floor200 wide', lambda u,m=False: dome(u,G(ax=92, ws=82, wd=80, vt=300),m,200)),
]
cells=''
for i,(name,fn) in enumerate(variants):
    x = 20 + i*262
    cells += f'<text x="{x}" y="24" fill="#8D96A6" font-family="Ubuntu Mono" font-size="16">{name}</text>'
    cells += f'<svg x="{x}" y="36" width="240" height="240" viewBox="0 0 512 512">{fn(f"a{i}")}</svg>'
    cells += f'<svg x="{x}" y="290" width="110" height="110" viewBox="0 0 512 512">{fn(f"m{i}",True)}</svg>'
    for j,s in enumerate((48,32,16)):
        cells += f'<svg x="{x+120+[0,56,96][j]}" y="300" width="{s}" height="{s}" viewBox="0 0 512 512">{fn(f"s{i}{j}")}</svg>'
open(HERE / 'out' / 'explore4.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="420" viewBox="0 0 1600 420"><rect width="1600" height="420" fill="{INK}"/>{cells}</svg>')
