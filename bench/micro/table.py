import re, sys, collections
BASE = {'hex': 29.0, 'go': 18.3, 'node': 245.0, 'rust+chk': 14.3, 'rust': 14.3}
rows = collections.OrderedDict()
for d in ['str', 'arr', 'cow', 'map', 'lang', 'json', 'html', 'conc']:
    try: lines = open(f'{d}/results.txt').read().splitlines()
    except FileNotFoundError: continue
    for ln in lines:
        m = re.match(r'(hex|go|node|rust\+chk|rust)\s+(.*?)\s+instr=\s*([\d.]+)M', ln)
        if not m: continue
        lang, name, ins = m.group(1), m.group(2).strip(), float(m.group(3))
        key = (d, name)
        r = rows.setdefault(key, {})
        if lang in r and d == 'lang': continue   # interp ran twice; keep the first
        r[lang] = ins
        if lang == 'hex':
            a = re.search(r'allocated=(\d+)', ln)
            r['alloc'] = int(a.group(1)) if a else None
            w = re.search(r'wall=([\d.]+)', ln); r['wall'] = w.group(1) if w else ''
        if lang == 'go':
            w = re.search(r'wall=([\d.]+)', ln); r['gowall'] = w.group(1) if w else ''
def net(lang, v): return max(v - BASE[lang], 0.1)
def fmt(v): return f'{v:,.0f}' if v is not None else '-'
print('| benchmark | Hex M instr | Go | Node | Rust chk/plain | Hex/Go | Hex/Node | Hex allocs |')
print('|---|---:|---:|---:|---:|---:|---:|---:|')
for (d, name), r in rows.items():
    if 'hex' not in r: continue
    h = r['hex']
    g = r.get('go'); n = r.get('node'); rc = r.get('rust+chk'); rp = r.get('rust')
    if d == 'json' and name.split()[0] in ('parse', 'print'): g = None
    rg = f"{net('hex', h) / net('go', g):.1f}" if g else '-'
    rn = f"{net('hex', h) / net('node', n):.1f}" if n else '-'
    rr = f"{fmt(rc)}/{fmt(rp)}" if rc else '-'
    print(f"| {d}/{name} | {fmt(h)} | {fmt(g)} | {fmt(n)} | {rr} | {rg} | {rn} | {r.get('alloc'):,} |")
