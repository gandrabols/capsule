# Second generation: physically modelled sounds.
#  - struck objects: 20–40 modes, each a close pair that beats (shimmer of real glass),
#    frequency-dependent damping, mallet contact spectrum, random strike position
#  - liquid: Minnaert bubbles with the rising chirp of a real air bubble (van den Doel)
#  - space: binaural placement + a real stereo impulse response (no comb echoes)
import numpy as np, os, wave
from scipy.signal import fftconvolve, butter, sosfilt
SR = 48000
rng = np.random.default_rng(11)
exec(open('tools/sounds/space.py').read().split('def spatial_room')[0].split("exec(src)")[1])  # itd, lp_arr, binaural

def T(d): return np.arange(int(SR * d)) / SR

def mallet(f, contact):            # spectrum of a half-sine contact force
    return 1 / np.sqrt(1 + (2 * f * contact) ** 4)

def struck(f0, dur, shape, contact=0.0006, tau=0.5, damp=1.4, gain=1.0, nmodes=30, beat=1.2, pos=None):
    t = T(dur); y = np.zeros_like(t); r = np.random.default_rng(int(f0 * 7) % 9999)
    ratios = shape(nmodes, r); pos = r.uniform(0.15, 0.45) if pos is None else pos
    for i, q in enumerate(ratios):
        f = f0 * q
        if f > 19000: break
        a = mallet(f, contact) * abs(np.sin(np.pi * (i + 1) * pos)) / (1 + 0.15 * i) * r.uniform(0.6, 1.0)
        td = tau / (1 + damp * max(q - 1, 0) ** 1.2) * r.uniform(0.8, 1.2)
        df = beat * r.uniform(0.3, 1.0) * (1 + 0.2 * q)                 # the two halves of a mode beat
        ph = r.uniform(0, 2 * np.pi, 2)
        env = np.exp(-t / td) * (0.85 + 0.15 * np.exp(-t / (td * 0.15)))  # quick first drop, then a long tail
        y += a * env * (np.sin(2 * np.pi * (f - df / 2) * t + ph[0]) + 0.8 * np.sin(2 * np.pi * (f + df / 2) * t + ph[1]))
    # contact noise: the tiny "t" of the touch, shaped by the mallet
    n = int(SR * contact * 6) + 8; tick = r.standard_normal(n) * np.hanning(n)
    tick = sosfilt(butter(2, min(0.95, 1 / (contact * SR * 1.2)), output='sos'), tick)
    y[:n] += 0.05 * tick
    y *= np.minimum(1, t / 0.0006)
    f = min(len(y), int(SR * 0.02)); y[-f:] *= 0.5 + 0.5 * np.cos(np.linspace(0, np.pi, f))
    return gain * y / (np.abs(y).max() + 1e-9)

# object shapes (mode ratios)
glass = lambda n, r: np.array([1, 2.32, 2.36, 4.25, 4.31, 6.63, 6.7, 9.38, 9.5, 12.6, 16.2, 20.1, 24.3])[:n] * (1 + r.uniform(-0.004, 0.004, min(n, 13)))
bowl  = lambda n, r: np.array([1, 2.71, 5.1, 8.2, 11.9, 16.1, 20.9])[:n] * (1 + r.uniform(-0.003, 0.003, min(n, 7)))
wood  = lambda n, r: np.array([1, 2.57, 4.06, 6.3, 9.1, 12.4])[:n] * (1 + r.uniform(-0.01, 0.01, min(n, 6)))

def bubble(radius_mm, dur, gain=1.0, rise=0.11, extra_d=1.0):
    # Minnaert frequency, damping, and the rising pitch a real bubble has as it nears the surface
    f0 = 3.26 / (radius_mm / 1000); d = (0.043 * f0 + 0.0014 * f0 ** 1.5) * extra_d
    t = T(dur); f = f0 * (1 + rise * d * t)
    ph = 2 * np.pi * np.cumsum(f) / SR
    y = np.sin(ph) * np.exp(-d * t) * np.minimum(1, t / 0.0004)
    f = min(len(y), int(SR * 0.01)); y[-f:] *= np.linspace(1, 0, f)
    return gain * y

def thump(f0=140, dur=0.08, gain=0.3):        # a soft low body under a gesture
    t = T(dur); f = f0 * (1 + 0.6 * np.exp(-t / 0.01))
    return gain * np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.025) * np.minimum(1, t / 0.002)

def breath(dur, f0, f1, gain, q=0.9):
    n = int(SR * dur); w = rng.standard_normal(n)
    # sweep a gentle band-pass through pink-ish noise
    w = sosfilt(butter(1, 0.25, output='sos'), w)
    out = np.zeros(n); seg = 256; fc = np.geomspace(f0, f1, n // seg + 1)
    zi = None
    for k in range(0, n, seg):
        c = fc[k // seg]; lo, hi = c / (1 + q), c * (1 + q)
        sos = butter(2, [lo / (SR / 2), min(hi / (SR / 2), 0.99)], 'band', output='sos')
        if zi is None or zi.shape[0] != sos.shape[0]: zi = np.zeros((sos.shape[0], 2))
        out[k:k + seg], zi = sosfilt(sos, w[k:k + seg], zi=zi)
    env = np.sin(np.linspace(0, np.pi, n)) ** 2
    return gain * out * env / (np.abs(out).max() + 1e-9)

# a stereo room impulse response: dense diffuse tail, high end fading faster than the low end
def make_ir(rt=0.45, seed=5):
    r = np.random.default_rng(seed); n = int(SR * rt * 1.2); t = np.arange(n) / SR
    bands = [(150, 900, 1.0), (900, 4000, 0.7), (4000, 12000, 0.4)]
    ir = np.zeros((n, 2))
    for ch in range(2):
        w = r.standard_normal(n)
        for lo, hi, k in bands:
            b = sosfilt(butter(2, [lo / (SR / 2), hi / (SR / 2)], 'band', output='sos'), w)
            ir[:, ch] += b * np.exp(-6.9 * t / (rt * k))
        ir[:, ch] *= np.minimum(1, t / 0.008)
    pre = int(SR * 0.012); ir = np.vstack([np.zeros((pre, 2)), ir])
    return ir / np.abs(ir).max()
IR = make_ir()

def space(st, wet=0.18):
    tail = np.stack([fftconvolve(st[:, c], IR[:, c])[:len(st)] for c in (0, 1)], 1)
    tail *= wet / (np.abs(tail).max() + 1e-9) * np.abs(st).max()
    return st + tail

def path(a, b, n):
    u = np.linspace(0, 1, n); u = u * u * (3 - 2 * u); return np.radians(a + (b - a) * u)

def B(x, az0, az1=None):
    az1 = az0 if az1 is None else az1; return binaural(x, path(az0, az1, len(x)))

def put(total, parts):
    y = np.zeros((int(SR * total), 2))
    for at, st in parts:
        i = int(SR * at); m = min(len(st), len(y) - i); y[i:i + m] += st[:m]
    return y

def master(y, peak_db):
    y = y - y.mean(0)
    y = sosfilt(butter(2, 90 / (SR / 2), 'high', output='sos'), y, axis=0)   # no rumble
    y = np.tanh(1.6 * y / np.abs(y).max()) / np.tanh(1.6)                     # gentle glue, like tape
    f = int(SR * 0.012); y[-f:] *= np.linspace(1, 0, f)[:, None]
    return y / np.abs(y).max() * 10 ** (peak_db / 20)

E5, Fs5, Gs5, B5, Cs6, E6 = 659.25, 739.99, 830.61, 987.77, 1108.7, 1318.5

def set_glass():
    g = lambda f, d=0.9, c=0.00045, gain=1.0: struck(f, d, glass, contact=c * 1.6, tau=0.8, damp=2.4, gain=gain, beat=2.0)
    return {
        "open":  [(0, B(breath(0.16, 600, 3000, 0.22), -140, 15)), (0.07, B(g(B5 * 2, 0.6, 0.0003, 0.5), 20, 10))],
        "close": [(0, B(g(E5 * 2, 0.5, 0.0004, 0.45), 10, 20)), (0.03, B(breath(0.15, 2600, 600, 0.2), 20, -140))],
        "done":  [(0, B(g(E6, 1.0), -35, -50)), (0.085, B(g(B5 * 2, 1.0, 0.0004, 0.8), 35, 55))],
        "poke":  [(0, B(g(Gs5 * 2, 0.35, 0.0003, 0.6), -70)), (0.065, B(g(B5 * 2, 0.35, 0.0003, 0.6), 0)), (0.13, B(g(E6 * 2, 0.5, 0.0003, 0.55), 70, 85))],
        "ask":   [(0, B(g(B5 * 2, 0.8, 0.0004, 0.8), 120, 100)), (0.15, B(g(E6 * 2, 0.9, 0.0004, 0.7), -40, -60))],
        "listen":[(0, B(g(E6 * 2, 0.25, 0.00025, 0.6), 0))],
        "stop":  [(0, B(g(B5 * 2, 0.25, 0.00025, 0.6), 0))],
        "error": [(0, B(struck(B5 / 2, 0.35, bowl, 0.0012, 0.3, 2.0, 0.9), -100)), (0.1, B(struck(440 / 2 * 1.0, 0.4, bowl, 0.0012, 0.3, 2.0, 0.9), 100))],
        "tick":  [(0, B(struck(E6 * 3, 0.06, glass, 0.00015, 0.08, 1.0, 0.4), 30))],
    }

def set_drops():
    return {
        "open":  [(0, B(thump(120, 0.08, 0.35), 0)), (0.01, B(bubble(1.9, 0.12, 1.0, 0.18), -20, 10)), (0.05, B(bubble(1.2, 0.08, 0.45, 0.2), 30))],
        "close": [(0, B(bubble(2.6, 0.12, 1.0, 0.06), 15, -10)), (0.03, B(thump(100, 0.07, 0.25), 0))],
        "done":  [(0, B(bubble(2.4, 0.14, 0.9), -40)), (0.09, B(bubble(1.6, 0.16, 0.9), 40)), (0.11, B(struck(B5 * 2, 0.7, glass, 0.0004, 0.6, 1.0, 0.18), 45))],
        "poke":  [(0, B(bubble(1.5, 0.07, 0.8), -70)), (0.06, B(bubble(1.25, 0.07, 0.8), 0)), (0.12, B(bubble(1.0, 0.09, 0.8), 70))],
        "ask":   [(0, B(bubble(1.6, 0.12, 0.9), 110)), (0.13, B(bubble(1.15, 0.14, 0.9), -45)), (0.14, B(struck(E6 * 2, 0.8, glass, 0.0004, 0.6, 1.0, 0.2), -45))],
        "listen":[(0, B(bubble(1.0, 0.06, 0.8, 0.25), 0))],
        "stop":  [(0, B(bubble(1.5, 0.06, 0.8, 0.05), 0))],
        "error": [(0, B(bubble(4.2, 0.13, 1.0, 0.02, 1.6), -90)), (0.1, B(bubble(4.8, 0.15, 1.0, 0.0, 1.6), 90))],
        "tick":  [(0, B(bubble(0.7, 0.03, 0.6, 0.3, 2.0), 30))],
    }

def set_tap():
    # felt mallet on a small wooden box: mostly the touch and body, very little ring
    w = lambda f, d=0.18, gain=1.0, c=0.0012: struck(f, d, wood, contact=c, tau=0.12, damp=2.5, gain=gain, beat=0.6)
    return {
        "open":  [(0, B(breath(0.13, 500, 2200, 0.18, 1.2), -120, 10)), (0.06, B(w(E5, 0.2, 0.8), 10)), (0.06, B(thump(150, 0.06, 0.2), 0))],
        "close": [(0, B(w(B5 / 2 * 1.5, 0.2, 0.8), 10)), (0.02, B(breath(0.12, 2000, 500, 0.16, 1.2), 10, -120))],
        "done":  [(0, B(w(E5, 0.3), -35)), (0.08, B(w(B5, 0.3, 0.9), 35))],
        "poke":  [(0, B(w(Gs5, 0.12, 0.7, 0.0009), -70)), (0.06, B(w(B5, 0.12, 0.7, 0.0009), 0)), (0.12, B(w(E6, 0.16, 0.7, 0.0009), 70))],
        "ask":   [(0, B(w(B5, 0.3, 0.9), 110)), (0.14, B(w(E6, 0.32, 0.8), -45))],
        "listen":[(0, B(w(E6, 0.08, 0.6, 0.0007), 0))],
        "stop":  [(0, B(w(B5, 0.08, 0.6, 0.0007), 0))],
        "error": [(0, B(w(B5 / 2, 0.2, 1.0, 0.002), -90)), (0.09, B(w(220.0, 0.24, 1.0, 0.002), 90))],
        "tick":  [(0, B(w(E6 * 1.5, 0.04, 0.5, 0.0004), 30))],
    }

LEN = dict(open=0.42, close=0.4, done=0.75, poke=0.6, ask=0.8, listen=0.25, stop=0.25, error=0.55, tick=0.12)
PK = dict(open=-17, close=-18, done=-12, poke=-13, ask=-12, listen=-18, stop=-18, error=-13, tick=-22)
order = ["open", "close", "done", "poke", "ask", "listen", "stop", "error", "tick"]

def save(path, y):
    d = (np.clip(y, -1, 1) * 32767).astype('<i2')
    w = wave.open(path, 'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes(d.tobytes()); w.close()

for name, fn in (("glass", set_glass), ("drops", set_drops), ("tap", set_tap)):
    os.makedirs(f"/tmp/snd/pro-{name}", exist_ok=True); S = fn(); seq = []
    for k in order:
        st = master(space(put(LEN[k], S[k]), 0.22 if name != "tap" else 0.14), PK[k])
        save(f"/tmp/snd/pro-{name}/{k}.wav", st); seq += [st, np.zeros((int(SR * 0.6), 2))]
    save(f"/tmp/snd/pro-{name}.wav", np.concatenate(seq))
print("ok")
