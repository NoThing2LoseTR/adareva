#!/usr/bin/env python3
import io
import pathlib
import struct
import subprocess
import tempfile

from PIL import Image

KOK = pathlib.Path(__file__).resolve().parent.parent

RENK = '''<defs>
<linearGradient id="z" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4425a0"/><stop offset=".5" stop-color="#20145c"/><stop offset="1" stop-color="#0a0826"/></linearGradient>
<radialGradient id="g" gradientUnits="userSpaceOnUse" cx="256" cy="262" r="250"><stop offset="0" stop-color="#8a6bff" stop-opacity=".55"/><stop offset="1" stop-color="#7a5cff" stop-opacity="0"/></radialGradient>
<linearGradient id="k" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".32"/><stop offset=".5" stop-color="#fff" stop-opacity=".05"/><stop offset="1" stop-color="#fff" stop-opacity=".10"/></linearGradient>
<linearGradient id="a" gradientUnits="userSpaceOnUse" x1="0" y1="96" x2="0" y2="424"><stop offset="0" stop-color="#ffffff"/><stop offset=".45" stop-color="#eee8ff"/><stop offset="1" stop-color="#a893ff"/></linearGradient>
<linearGradient id="r" gradientUnits="userSpaceOnUse" x1="62" y1="0" x2="450" y2="0"><stop offset="0" stop-color="#63f5d6"/><stop offset=".55" stop-color="#4fcdf4"/><stop offset="1" stop-color="#5b9dff"/></linearGradient>
<radialGradient id="p" cx=".34" cy=".28" r=".95"><stop offset="0" stop-color="#fff0be"/><stop offset=".55" stop-color="#ffc566"/><stop offset="1" stop-color="#ff8a4c"/></radialGradient>
<radialGradient id="ph"><stop offset=".3" stop-color="#ffbf66" stop-opacity=".55"/><stop offset="1" stop-color="#ffbf66" stop-opacity="0"/></radialGradient>
</defs>'''

def yildiz(l):
    return ''.join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="#fff" opacity="{o}"/>' for x, y, r, o in l)

def harf(renk, kalin, ust=124, alt=394, en=106):
    return f'<path d="M{256 - en} {alt} 256 {ust} {256 + en} {alt}" fill="none" stroke="{renk}" stroke-width="{kalin}" stroke-linecap="round" stroke-linejoin="round"/>'

def yay(on, rx, ry, renk, kalin, ek='', y=306):
    return f'<path d="M{256 - rx} {y}a{rx} {ry} 0 0 {0 if on else 1} {2 * rx} 0" fill="none" stroke="{renk}" stroke-width="{kalin}" stroke-linecap="round" {ek}/>'

def buyuk():
    D = 'transform="rotate(-16 256 306)"'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{RENK}
<mask id="m">{harf('#fff', 64)}</mask>
<rect x="16" y="16" width="480" height="480" rx="116" fill="url(#z)"/><rect x="16" y="16" width="480" height="480" rx="116" fill="url(#g)"/>
<rect x="19" y="19" width="474" height="474" rx="113" fill="none" stroke="url(#k)" stroke-width="6"/>
{yildiz([(112, 124, 5.5, .95), (404, 150, 4.5, .8), (150, 200, 3, .6), (392, 92, 3, .55), (96, 400, 3, .5), (424, 404, 3.5, .5)])}
<g {D}>{yay(False, 192, 62, 'url(#r)', 24, 'opacity=".5"')}</g>
{harf('url(#a)', 64)}
<g mask="url(#m)"><g {D}>{yay(True, 192, 62, '#1c1154', 54, 'opacity=".62"')}</g></g>
<g {D}>{yay(True, 192, 62, 'url(#r)', 30)}<circle cx="352" cy="360" r="62" fill="url(#ph)"/><circle cx="352" cy="360" r="33" fill="url(#p)"/></g></svg>'''

def kucuk():
    D = 'transform="rotate(-14 256 276)"'
    a = dict(ust=92, alt=440, en=128)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{RENK}
<mask id="m">{harf('#fff', 84, **a)}</mask>
<rect x="0" y="0" width="512" height="512" rx="120" fill="url(#z)"/><rect x="0" y="0" width="512" height="512" rx="120" fill="url(#g)"/>
{harf('url(#a)', 84, **a)}
<g mask="url(#m)"><g {D}>{yay(True, 214, 50, '#1c1154', 72, 'opacity=".7"', 276)}</g></g>
<g {D}>{yay(True, 214, 50, 'url(#r)', 42, '', 276)}<circle cx="398" cy="314" r="56" fill="url(#p)"/></g></svg>'''

def ciz(svg, px):
    with tempfile.NamedTemporaryFile('w', suffix='.svg', encoding='utf-8') as f:
        f.write(svg)
        f.flush()
        png = subprocess.run(['rsvg-convert', '-w', str(px), '-h', str(px), f.name], capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(png)).convert('RGBA')

def ico(resimler):
    parca = []
    for r in resimler:
        px = r.width
        if px >= 96:
            b = io.BytesIO()
            r.save(b, 'PNG')
            veri = b.getvalue()
        else:
            kirmizi, yesil, mavi, saydam = r.transpose(Image.FLIP_TOP_BOTTOM).split()
            veri = struct.pack('<IiiHHIIiiII', 40, px, px * 2, 1, 32, 0, 0, 0, 0, 0, 0)
            veri += Image.merge('RGBA', (mavi, yesil, kirmizi, saydam)).tobytes() + bytes(((px + 31) // 32) * 4 * px)
        parca.append((px, veri))
    yer = 6 + 16 * len(parca)
    bas = struct.pack('<HHH', 0, 1, len(parca))
    for px, veri in parca:
        bas += struct.pack('<BBBBHHII', px % 256, px % 256, 0, 0, 1, 32, len(veri), yer)
        yer += len(veri)
    return bas + b''.join(v for _, v in parca)

def main():
    res, parca = KOK / 'windows/res', KOK / 'windows/package/content/Assets'
    kde = KOK / 'cachyos/kde'
    for d in (res, parca, kde):
        d.mkdir(parents=True, exist_ok=True)
    (res / 'adareva.ico').write_bytes(ico([ciz(kucuk() if px <= 24 else buyuk(), px) for px in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)]))
    ciz(buyuk(), 150).save(parca / 'logo.png')
    ciz(buyuk(), 256).save(parca / 'logo44.png')
    (kde / 'adareva.svg').write_text(buyuk(), encoding='utf-8')
    (kde / 'adareva-kucuk.svg').write_text(kucuk(), encoding='utf-8')

if __name__ == '__main__':
    main()
