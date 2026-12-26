"""Bundle one verified native artifact on a macOS packaging host."""
import hashlib, os, plistlib, shutil, subprocess, sys, tarfile, tempfile, zipfile
from pathlib import Path
from models import prepare

target, src, models, notices, out = sys.argv[1:]
src, models, notices, out = map(Path, (src, models, notices, out))
expected={'macos-arm64':'Mach-O 64-bit executable arm64',
          'linux-x86_64':'ELF 64-bit LSB pie executable, x86-64',
          'windows-x86_64':'PE32+'}
arch=subprocess.check_output(['file','-b',str(src)],text=True)
if expected[target] not in arch or (target.startswith('windows') and 'x86-64' not in arch):
    raise SystemExit('Unexpected binary: '+arch)
print(arch.strip())
if not target.startswith('macos'):prepare(models)
out.mkdir(exist_ok=True,parents=True)
name="PinLite-"+target
with tempfile.TemporaryDirectory() as temp:
    root=Path(temp)/"PinLite"
    mac=target.startswith('macos')
    win=target.startswith('windows')
    dest=root/'PinLite.app/Contents/MacOS' if mac else root
    dest.mkdir(parents=True)
    binary=dest/('PinLite.exe' if win else 'pinlite')
    shutil.copyfile(src,binary)
    binary.chmod(0o755)
    for kind in ([] if mac else ['det','rec']):
        m=dest/'models'/kind
        m.mkdir(parents=True)
        for f in ['inference.yml','inference.onnx']:
            shutil.copyfile(models/kind/f,m/f)
    for f in ['LICENSE','capabilities.json','README.md','README.zh-CN.md']:
        if Path(f).is_file():shutil.copyfile(f,root/f)
    if not mac:
        import json
        shutil.copyfile(notices,root/'THIRD-PARTY.txt')
        folder=root/'translation'
        folder.mkdir()
        shutil.copyfile('scripts/MPL-2.0.txt',folder/'LICENSE')
        shutil.copyfile('src/models.json',folder/'models.json')
        (folder/'NOTICE').write_text('Mozilla Firefox Translations models and vocabularies, unmodified, MPL-2.0. See LICENSE and models.json for sources and hashes. https://github.com/mozilla/translations\n')
        for pair,files in json.loads(Path('src/models.json').read_text()).items():
            (folder/pair).mkdir()
            for filename,spec in files.items():
                data=(models.parent/'translation-models'/pair/filename).read_bytes()
                if hashlib.sha256(data).hexdigest()!=spec['expanded']:raise ValueError(filename)
                (folder/pair/filename).write_bytes(data)
                print(pair,filename,'OK')
    if mac:
        import json
        version=json.loads(Path('capabilities.json').read_text())['version']
        app=root/'PinLite.app'
        (app/'Contents/Info.plist').write_bytes(plistlib.dumps(dict(
            CFBundleExecutable='pinlite',CFBundleName='PinLite',CFBundleIdentifier='io.github.ikcv.pinlite',
            CFBundleIconFile='PinLite.icns',CFBundlePackageType='APPL',CFBundleVersion=version,CFBundleShortVersionString=version,
            NSHighResolutionCapable=True,LSUIElement=True,LSMinimumSystemVersion="15.0",NSPrincipalClass='NSApplication')))
        resources=app/'Contents/Resources'
        resources.mkdir(exist_ok=True)
        shutil.copyfile('assets/PinLite.icns',resources/'PinLite.icns')
        subprocess.run(['codesign','--force','--sign','-',str(app)],check=True)
        subprocess.run(['codesign','--verify','--strict','--deep',str(app)],check=True)
    if target.startswith('linux'):
        archive=out/(name+'.tar.gz')
        raw=Path(temp)/'PinLite.tar'
        with tarfile.open(raw,'w') as f:
            def clean(t):
                t.uid=t.gid=0
                t.uname=t.gname='root'
                return t
            f.add(root,arcname=root.name,filter=clean)
        packed=Path(temp)/'packed.gz'
        subprocess.run(['7zz','a','-tgzip','-mx=9',str(packed),str(raw)],check=True,stdout=subprocess.DEVNULL)
        shutil.copyfile(packed,archive)
    elif win:
        archive=out/(name+'.zip')
        packed=Path(temp)/'packed.zip'
        subprocess.run(['7zz','a','-tzip','-mm=Deflate','-mx=9',str(packed),root.name],cwd=temp,check=True,stdout=subprocess.DEVNULL)
        shutil.copyfile(packed,archive)
    else:
        archive=out/(name+'.zip')
        with zipfile.ZipFile(archive,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as f:
            for p in sorted(root.rglob('*')):
                if p.is_file():f.write(p,p.relative_to(root.parent))
    print(hashlib.sha256(archive.read_bytes()).hexdigest(),archive)
