"""Fetch immutable PaddleOCR models, or verify files already present."""
from pathlib import Path
import hashlib, sys, urllib.request

PINS = {
 "det": ("2ba1506c0380b8f0b03dd142459aac66d4421f6c",
         "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8",
         "3ac018be6f97499a08faa3bbdeb33640968d9307f6736d152902747a9f259593"),
 "rec": ("2612ab37152ae0a677521bae4e1e3d4fb4cf7c30",
         "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6",
         "66170210bad538e83fff3c4a3867e547d6bf20b50d64b20347c4b913f3034ea1"),
}
def prepare(base):
    for kind, (rev, onnx, yml) in PINS.items():
        for name, digest in [('inference.onnx',onnx),('inference.yml',yml)]:
            dest=base/kind/name
            if dest.is_file():
                data=dest.read_bytes()
            else:
                url=f'https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_{kind}_onnx/resolve/{rev}/{name}'
                with urllib.request.urlopen(url, timeout=90) as response:
                    data=response.read(45000000)
            if hashlib.sha256(data).hexdigest()!=digest:
                raise ValueError(f"Model integrity error: {dest}")
            if not dest.exists():
                dest.parent.mkdir(parents=True,exist_ok=True)
                dest.write_bytes(data)
            print(kind, name, 'OK')
if __name__=='__main__':
    prepare(Path(sys.argv[1] if len(sys.argv)>1 else 'models'))
