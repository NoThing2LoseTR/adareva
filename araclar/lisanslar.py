#!/usr/bin/env python3
import json
import pathlib
import re
import subprocess
import sys

def topla(klasor, hedef):
    m = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', hedef], cwd=klasor, capture_output=True, text=True, check=True).stdout)
    paket = {p['id']: p for p in m['packages']}
    dugum = {n['id']: n for n in m['resolve']['nodes']}
    gorulen, atla, sira = set(), set(), [m['resolve']['root']]
    while sira:
        i = sira.pop()
        if i in gorulen or i in atla:
            continue
        gorulen.add(i)
        if any('proc-macro' in t['kind'] for t in paket[i]['targets']):
            gorulen.discard(i)
            atla.add(i)
            continue
        sira += [d['pkg'] for d in dugum[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
    gorulen.discard(m['resolve']['root'])
    return sorted((paket[i] for i in gorulen), key=lambda p: (p['name'], p['version']))

def metinler(p):
    kok = pathlib.Path(p['manifest_path']).parent
    ad = [f for f in sorted(kok.iterdir()) if f.is_file() and re.match(r'(?i)(licen[cs]e|copying|copyright|unlicense|notice)', f.name)]
    mit = [f for f in ad if 'mit' in f.name.lower()]
    if mit and re.search(r'\bMIT\b', p.get('license') or ''):
        ad = mit
    if not ad:
        ust = re.match(r'\s*/\*(.*?)\*/', (kok / 'src/lib.rs').read_text(encoding='utf-8', errors='replace'), re.S) if (kok / 'src/lib.rs').is_file() else None
        if ust and 'Permission is hereby granted' in ust[1]:
            return ['\n'.join(re.sub(r'^\s*\* ?', '', l).rstrip() for l in ust[1].splitlines()).strip()]
    return ['\n'.join(l.rstrip() for l in f.read_text(encoding='utf-8', errors='replace').strip().splitlines()) for f in ad]

def main():
    klasor, hedef, cikti = sys.argv[1:4]
    gruplar, eksik = {}, []
    for p in topla(klasor, hedef):
        ad = f"{p['name']} {p['version']} ({p.get('license') or 'licence file'})"
        if p.get('repository'):
            ad += f" · {p['repository']}"
        t = metinler(p)
        if not t:
            eksik.append(ad)
        for x in t:
            gruplar.setdefault(x, []).append(ad)
    s = 'Rust libraries inside this program, and their licences.\nBu programın içindeki Rust kütüphaneleri ve lisansları.\n\nThe Rust standard library is in it too (MIT OR Apache-2.0) · https://github.com/rust-lang/rust\n'
    for x, adlar in sorted(gruplar.items(), key=lambda g: g[1][0]):
        s += '\n' + '=' * 78 + '\n' + '\n'.join(adlar) + '\n' + '-' * 78 + '\n' + x + '\n'
    if eksik:
        s += '\n' + '=' * 78 + '\nTheir packages carry no licence text; it is named beside them:\n' + '\n'.join(eksik) + '\n'
    pathlib.Path(cikti).write_text(s, encoding='utf-8')
    print(f'{cikti}: {sum(len(a) for a in gruplar.values())} kayıt, {len(gruplar)} metin, metinsiz {len(eksik)}')

main()
