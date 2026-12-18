# Packs what the installer carries: the program (zlib) and the logo (raw premultiplied BGRA with its size).
import zlib, struct, os
from PIL import Image
import numpy as np
os.makedirs('target/payload', exist_ok=True)
exe = open('target/x86_64-pc-windows-gnu/release/Ostrov.exe', 'rb').read()
open('target/payload/capsule.z', 'wb').write(zlib.compress(exe, 9))
im = Image.open('assets/logo.png').convert('RGBA')
h = 120; im = im.resize((round(im.width * h / im.height), h), Image.LANCZOS)
a = np.asarray(im).astype(np.float32); al = a[..., 3:4] / 255
bgra = np.concatenate([a[..., 2:3] * al, a[..., 1:2] * al, a[..., 0:1] * al, a[..., 3:4]], -1).round().astype(np.uint8)
open('target/payload/logo.bgra', 'wb').write(struct.pack('<II', im.width, im.height) + bgra.tobytes())
print('payload', len(exe), '->', os.path.getsize('target/payload/capsule.z'), 'logo', im.size)
