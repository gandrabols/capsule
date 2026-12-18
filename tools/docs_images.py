# Builds the pictures for the README from self-check renders (the island's alpha layers placed on one wallpaper).
import glob, re, numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
MK, SS, OUT = '/tmp/mk', '/tmp/ss2', 'docs/img'
F = lambda n, s: ImageFont.truetype(f'assets/{n}.otf', s)

def wallpaper(W, H, seed=0):
    y, x = np.mgrid[0:H, 0:W] / np.array([H, W])[:, None, None]
    def blob(cx, cy, rx, ry, c): return np.exp(-(((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2))[..., None] * np.array(c, float)
    im = np.zeros((H, W, 3)) + [14, 16, 28]
    im += blob(.15, .2, .45, .6, [255, 94, 58]) * .95 + blob(.8, .15, .42, .5, [64, 140, 255]) + blob(.55, .9, .55, .45, [170, 70, 255]) * .9
    im += blob(.97, .8, .3, .45, [0, 200, 190]) * .7 + blob(.4, .02, .3, .25, [255, 190, 90]) * .6
    return Image.fromarray(np.clip(im, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(6))

def layer(path):
    w, h = map(int, re.search(r'_(\d+)x(\d+)\.', path).groups())
    return np.frombuffer(open(path, 'rb').read(), np.uint8).reshape(h, w, 4).astype(float)

def over(base, lay, x, y, box=None):
    """premultiplied BGRA layer (optionally a crop of it) onto an RGB image at x,y"""
    if box: l, t, r, b = box; lay = lay[t:b, l:r]
    h, w = lay.shape[:2]
    a = np.asarray(base).astype(float).copy()
    reg = a[y:y + h, x:x + w]
    reg[:] = lay[..., [2, 1, 0]] + reg * (1 - lay[..., 3:4] / 255)
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8))

def bbox(lay, pad=40):
    al = lay[..., 3] > 6; ys, xs = np.where(al)
    return (max(xs.min() - pad, 0), max(ys.min() - pad, 0), min(xs.max() + pad, lay.shape[1]), min(ys.max() + pad, lay.shape[0]))

def mk(n): return layer(sorted(glob.glob(f'{MK}/[0-9][0-9]_{n.split("_",1)[1]}_[0-9]*.bgra'))[-1])

# ---- banner
W, H = 1600, 620
img = wallpaper(W, H)
peek = mk('03_peek'); bx = bbox(peek, 60)
img = over(img, peek, (W - (bx[2] - bx[0])) // 2, -bx[1] + 8, bx)
logo = Image.open('assets/logo.png'); lh = 120; logo = logo.resize((round(logo.width * lh / logo.height), lh), Image.LANCZOS)
sh = Image.new('RGBA', (logo.width + 80, logo.height + 80), (0, 0, 0, 0)); sh.paste(Image.new('RGBA', logo.size, (0, 0, 0, 110)), (40, 52), logo.split()[3]); sh = sh.filter(ImageFilter.GaussianBlur(18))
img.paste(sh, ((W - sh.width) // 2, 250 - 40), sh); img.paste(logo, ((W - logo.width) // 2, 250), logo)
d = ImageDraw.Draw(img)
for txt, f, y, c in [("Dynamic Island for Windows", F('OsS', 44), 410, (255, 255, 255)), ("Динамический остров для Windows", F('OsM', 28), 470, (255, 255, 255, 200))]:
    tw = d.textlength(txt, font=f); d.text(((W - tw) / 2 + 1, y + 2), txt, font=f, fill=(0, 0, 0, 90)); d.text(((W - tw) / 2, y), txt, font=f, fill=c[:3])
img.save(f'{OUT}/banner.png')

# ---- the small states, all on one wallpaper
names = [('00_idle', 'Clock & weather'), ('02_media_timer', 'Now playing + timer'), ('03_peek', 'Hover: controls'), ('04_volume', 'Volume'),
         ('05_lang', 'Keyboard layout'), ('08_done', 'Timer done'), ('25_tip1', 'First-run tips'), ('28_upd_toast', 'Update available')]
W, H = 1800, 760; img = wallpaper(W, H); col = [W // 4, 3 * W // 4]
for i, (n, cap) in enumerate(names):
    L = mk(n); b = bbox(L, 34); w = b[2] - b[0]
    cx, cy = col[i % 2], 40 + (i // 2) * 180
    img = over(img, L, cx - w // 2, cy, b)
img.save(f'{OUT}/states.png')

# ---- open panels
def panel(n, out, pad=50, scale=1.0):
    L = mk(n); b = bbox(L, pad); w, h = b[2] - b[0], b[3] - b[1]
    img = wallpaper(w, h); img = over(img, L, 0, 0, b)
    if scale != 1: img = img.resize((round(w * scale), round(h * scale)), Image.LANCZOS)
    img.save(f'{OUT}/{out}.png')
for n, o in [('09_home', 'home'), ('15_desk', 'desktop'), ('18_shelf', 'shelf'), ('21_tools_run', 'tools'), ('23_settings_upd', 'settings'), ('29_translate', 'translate'), ('37_search', 'search')]: panel(n, o)

# ---- the container on its own wallpaper
L = mk('93_stash_many'); img = wallpaper(L.shape[1] + 120, L.shape[0] + 60); img = over(img, L, 60, 30); img.save(f'{OUT}/container.png')

# ---- YouTube download: the choice, the live progress, done
W, H = 1500, 560; img = wallpaper(W, H)
for n, y in [('23_dl_kind', 10), ('27_dl_progress', 255), ('29_dl_saved', 395)]:
    L = mk(n); b = bbox(L, 30); img = over(img, L, (W - (b[2] - b[0])) // 2, y, b)
img.save(f'{OUT}/download.png')

# ---- installer
for n, o in [('s1_welcome', 'setup'), ('s4_done', 'setup_done'), ('s6_uninstall', 'uninstall')]:
    L = layer(glob.glob(f'{SS}/{n}_*.bgra')[0]); b = bbox(L, 50)
    bg = Image.fromarray(np.frombuffer(open(f'{SS}/bg.bgra', 'rb').read(), np.uint8).reshape(705, 900, 4)[..., [2, 1, 0]].copy())
    img = over(bg, L, 0, 0).crop(b); img.save(f'{OUT}/{o}.png')

# ---- the opening, as an animated GIF
frames = []
base = wallpaper(1350, 870)
for f in sorted(glob.glob(f'{MK}/m*_open_*.bgra')):
    L = layer(f); fr = over(base, L, 0, 0).crop((65, 0, 1285, 640)).resize((800, 420), Image.LANCZOS); frames.append(fr)
idle = over(base, mk("00_idle"), 0, 0).crop((65, 0, 1285, 640)).resize((800, 420), Image.LANCZOS)
seq = [idle] + frames
dur = [700] + [33] * (len(frames) - 1) + [2200]
# animated WebP keeps the smooth gradients that a 256-colour GIF bands
seq[0].save(f'{OUT}/opening.webp', save_all=True, append_images=seq[1:], duration=dur, loop=0, quality=82, method=6)
print('ok')
