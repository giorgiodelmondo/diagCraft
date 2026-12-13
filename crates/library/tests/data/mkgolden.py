# Golden batches for the ignored test golden::golden_full_library: every static symbol of <libs>
# (and the ANSI variant of those with styles) is placed through lDiagrams' `ldlib demo` by giving
# it the id of one of the demo's placements. Usage: mkgolden.py <libs> <out dir> <ldlib.exe>
import json, glob, os, sys, subprocess, shutil
libs = sys.argv[1]; out = sys.argv[2]; ldlib = sys.argv[3]
slots = ["rf:antenna","rf:limiter","rf:filter_bp","rf:lna","rf:mixer","rf:vco","rf:filter_saw","rf:amplifier",
 "rf:switch_sp4t","rf:adc","rf:attenuator","electronics:opamp","electronics:resistor","electronics:capacitor",
 "electronics:ground","electronics:vsource_ac","electronics:nand2","electronics:xor2","electronics:dff",
 "electrical:breaker","electrical:transformer_power","electrical:relay_51","electronics:nmos","electronics:led","electronics:ic_dip8"]
syms = []
for f in sorted(glob.glob(os.path.join(libs, '*', '*.json'))):
    if f.endswith('library.json'): continue
    lib = os.path.basename(os.path.dirname(f))
    for s in json.load(open(f, encoding='utf-8'))['symbols']:
        if 'generator' in s: continue
        syms.append((lib + ':' + s['id'], s))
        if 'styles' in s:
            a = dict(s); st = dict(s['styles']); st['iec'] = st['ansi']; a['styles'] = st
            syms.append((lib + ':' + s['id'] + '@ansi', a))
shutil.rmtree(out, ignore_errors=True)
k = 0
for b in range(0, len(syms), len(slots)):
    chunk = syms[b:b+len(slots)]
    d = os.path.join(out, 'batch_%02d' % k); k += 1
    bylib = {}
    mapping = {}
    for i, slot in enumerate(slots):
        real, s = chunk[i % len(chunk)]
        lib, sid = slot.split(':')
        s = dict(s); s['id'] = sid
        bylib.setdefault(lib, []).append(s)
        mapping[slot] = real
    for lib, ss in bylib.items():
        os.makedirs(os.path.join(d, 'libs', lib))
        json.dump({'id': lib, 'name': lib}, open(os.path.join(d, 'libs', lib, 'library.json'), 'w'))
        json.dump({'id': 'all', 'name': 'all', 'symbols': ss}, open(os.path.join(d, 'libs', lib, 'all.json'), 'w', encoding='utf-8'))
    json.dump(mapping, open(os.path.join(d, 'mapping.json'), 'w'), indent=1)
    r = subprocess.run([ldlib, 'demo', os.path.join(d, 'libs'), os.path.join(d, 'demo.ldgt')], capture_output=True, text=True)
    if r.returncode or r.stderr.strip(): print(d, r.stdout, r.stderr)
print(len(syms), 'symbols in', k, 'batches')
