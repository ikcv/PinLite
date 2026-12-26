"""Collect dependency license texts from Cargo metadata plus supplemental notices."""
import json,sys,hashlib
from pathlib import Path
packages=json.loads(Path(sys.argv[1]).read_text())['packages']
supplement=Path(sys.argv[2])
texts={}
rows=["PinLite third-party notices. Each component retains its original terms.",
      "PaddlePaddle PP-OCRv6 tiny det + rec ONNX, unmodified, Apache-2.0.",
      "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx",
      "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx"]
def include(path):
    text=path.read_text(errors="replace").strip()
    code=hashlib.sha256(text.encode()).hexdigest()[:16]
    texts[code]=text
    return code
for p in packages:
    if p['name']=='pinlite':continue
    root=Path(p['manifest_path']).parent
    files=[f for f in root.iterdir() if f.is_file() and f.name.lower().startswith(('license','licence','notice','copying','copyright'))]
    files.extend((root/'LICENSES').glob('*.txt'))
    if p['name']=='epaint_default_fonts':files.extend((root/'fonts').glob('*.txt'))
    repo=p['repository'] or ''
    if not files and 'github.com/' in repo:
        extra=supplement/('_'.join(repo.split('github.com/')[1].split('/')[:2])+'.txt')
        if extra.is_file():files.append(extra)
    authors=', '.join(x.split('<')[0].strip() for x in p['authors'])
    refs=' '.join(include(f) for f in sorted(files))
    rows.append(f"{p['name']} {p['version']} | {p['license']} | {authors} | {repo} | {refs}")
for extra in sorted(supplement.glob('*.txt')):include(extra)
rows.extend(f'\n--- {code} ---\n{body}' for code,body in sorted(texts.items()))
Path(sys.argv[3]).write_text('\n'.join(rows)+'\n')
print(len(packages)-1,'packages,',len(texts),'distinct notice texts')
