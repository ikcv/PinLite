"""Build-time only. Python 3.14+ and Mozilla's original model attachments."""
from compression import zstd
from pathlib import Path
import hashlib,json,sys,urllib.request
root=Path(sys.argv[1])
manifest=json.loads((Path(__file__).resolve().parents[1]/"src/models.json").read_text())
def digest(data):
    return hashlib.sha256(data).hexdigest()
for pair,files in manifest.items():
    for name,spec in files.items():
        path=root/pair/name
        if not path.exists() or digest(path.read_bytes())!=spec["expanded"]:
            with urllib.request.urlopen(spec["url"],timeout=150) as response:
                compressed=response.read(spec["size"]+1)
            if digest(compressed)!=spec["sha256"]:raise ValueError("download checksum mismatch")
            data=zstd.decompress(compressed)
            if digest(data)!=spec["expanded"]:raise ValueError("model checksum mismatch")
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(data)
        print(pair,name,"OK")
