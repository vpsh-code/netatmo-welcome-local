#!/bin/bash
# Build the isolated Linux inference experiment without changing checkout inputs.
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(realpath -m "${1:?new output filename}")
test ! -e "$out"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp"/{scripts,vendor-src,patches}
cp -R vendor-src/compact-audio "$tmp/vendor-src/"
cp -R patches/deepfilternet "$tmp/patches/"
cp scripts/build-df-plugin.sh "$tmp/scripts/"
cd "$tmp"
ca=vendor-src/compact-audio
curl --fail --silent --show-error https://static.crates.io/crates/ladspa/ladspa-0.3.4.crate -o ladspa.crate
echo "6197e2fb8a3da99eca216e9689b47465b23cfe09e1a1ddc720fa1acdd54aa267  ladspa.crate" | sha256sum -c -
tar -xzf ladspa.crate
python3 - <<'PY'
from pathlib import Path
import re
def replace(file, old, new):
    p=Path(file)
    s=p.read_text()
    if s.count(old)!=1:
        raise ValueError(f'unexpected input in {p}')
    p.write_text(s.replace(old,new))
replace('ladspa-0.3.4/src/ffi.rs', '(*DESCRIPTORS)[index as usize]', '(&*DESCRIPTORS)[index as usize]')
# Reclaim the outer Box after the crate releases its descriptor fields.
replace('ladspa-0.3.4/src/ffi.rs', 'drop_descriptor(mem::transmute(*desc));',
        'let mut owned = Box::from_raw(*desc);\n            drop_descriptor(&mut owned);')
ca=Path('vendor-src/compact-audio')
replace(ca/'adapter/Cargo.toml','ladspa = "0.3.4"',f'ladspa = {{ path = "{Path.cwd()}/ladspa-0.3.4" }}')
lock=ca/'Cargo.lock'
s=lock.read_text()
start=s.index('source =',s.index('name = "ladspa"'))
lock.write_text(s[:start]+s[s.index('dependencies =',start):])
for graph in (ca/'graph').glob('*.c'):
    text=graph.read_text()
    for line in text.splitlines():
        if line.startswith('conv('):
            out=line.split(',')[-2]
            if 'union ' in text or not re.fullmatch(r's->v\d+_0',out) or line.count(out)!=1 or 'float '+out[3:]+'[' not in text:
                raise ValueError('check output tensor aliasing')
replace(ca/'kernels/conv-depthwise.c','float *y,const int *d','float * restrict y,const int *d')
PY
# Keep the locked dependency graph and use the exact upstream revision.
sed -i 's|^git clone -q https://github.com/Rikorose/DeepFilterNet .*|git init -q "$work/src"\ngit -C "$work/src" fetch -q --depth=1 https://github.com/Rikorose/DeepFilterNet "$(cat patches/deepfilternet/upstream.commit)"|' scripts/build-df-plugin.sh
bash scripts/build-df-plugin.sh "$out"
