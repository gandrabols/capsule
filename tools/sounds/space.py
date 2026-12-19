# Binaural "8D" versions: every part of a sound gets a path around the head.
# Per ear: interaural time delay (Woodworth), level difference, head shadow (far ear loses highs),
# a pinna-like notch that grows behind the head, plus early reflections from other directions.
import numpy as np, os
src = open('tools/sounds/make.py').read().split('order = ')[0]
exec(src)
R_HEAD, C = 0.0875, 343.0

def itd(az):            # seconds, + means the right ear hears first
    a = np.clip(az, -np.pi / 2, np.pi / 2)
    return R_HEAD / C * (a + np.sin(a))

def lp_arr(x, fc):      # one-pole low-pass with a per-sample cutoff
    y = np.empty_like(x); z = 0.0
    a = np.exp(-2 * np.pi * np.asarray(fc) / SR)
    a = np.broadcast_to(a, x.shape)
    for i in range(len(x)): z = (1 - a[i]) * x[i] + a[i] * z; y[i] = z
    return y

def binaural(x, az, el=0.0, dist=1.0):
    """x mono, az array/scalar radians (0 front, +right, ±pi behind)."""
    n = len(x); az = np.broadcast_to(np.asarray(az, float), (n,))
    s = np.sin(az); back = np.clip(-np.cos(az), 0, 1)        # 0 in front, 1 straight behind
    t = np.arange(n, dtype=float)
    d = itd(np.where(np.abs(az) > np.pi / 2, np.sign(az) * (np.pi - np.abs(az)), az)) * SR
    out = []
    for side in (-1, 1):                                   # left, right
        near = np.clip(side * s, 0, 1); far = np.clip(-side * s, 0, 1)
        delay = np.where(side * d < 0, np.abs(d), 0.0)       # the far ear waits
        e = np.interp(t - delay, t, x, left=0)
        shadow = lp_arr(e, 12000 - 9500 * far - 4000 * back)  # head shadow + behind = darker
        g = (1 + 0.25 * near - 0.45 * far) * (1 - 0.18 * back)
        out.append(g * shadow / dist)
    return np.stack(out, 1)

def spatial_room(st, amount=0.22, seed=3):
    # early reflections, each arriving from its own direction around the listener
    r = np.random.default_rng(seed); mono = st.mean(1); y = st.copy()
    for k in range(9):
        dt = 0.004 + 0.0035 * k + r.uniform(0, 0.002)
        az = r.uniform(-np.pi, np.pi); g = amount * 0.8 ** k
        o = int(SR * dt); e = np.zeros_like(mono); e[o:] = mono[:-o]
        y += g * binaural(lp_arr(e, 7000 - 450 * k), az)
    # soft diffuse tail, different in each ear so it feels wide
    for ch in (0, 1):
        tail = np.zeros_like(mono)
        for k in range(6):
            o = int(SR * (0.03 + 0.011 * k + 0.0017 * ch * k)); e = np.zeros_like(mono); e[o:] = mono[:-o]
            tail += (0.55 ** k) * e
        y[:, ch] += amount * 0.35 * lp_arr(tail, 3500)
    return y

def path(a, b, n, ease=True):
    u = np.linspace(0, 1, n); u = u * u * (3 - 2 * u) if ease else u
    return np.radians(a + (b - a) * u)

def put(total, parts):
    y = np.zeros((int(SR * total), 2))
    for at, st in parts:
        i = int(SR * at); m = min(len(st), len(y) - i); y[i:i + m] += st[:m]
    return y

def N(mat, f, dur, g=1.0, h=None, az0=0, az1=None):
    x = note(mat, f, dur, g, h); az1 = az0 if az1 is None else az1
    return binaural(x, path(az0, az1, len(x)))

def A(dur, f0, f1, g, az0, az1):
    x = air(dur, f0, f1, g); return binaural(x, path(az0, az1, len(x)))

def pack3d(m):
    E5, Gs5, B5, E6, B4, A4 = 659.25, 830.61, 987.77, 1318.5, 493.88, 440.0
    S = {}
    # open: a breath swings from behind-left round the front, the note lands just right of centre
    S["open"]   = (put(0.30, [(0, A(0.16, 700, 2800, 0.14, -150, 20)), (0.06, N(m, B5, 0.2, .45, None, 25, 8))]), -17)
    # close: the mirror — note on the right, breath leaves round to the back-left
    S["close"]  = (put(0.30, [(0.0, N(m, E5, 0.2, .4, None, 10, 25)), (0.02, A(0.16, 2400, 700, 0.12, 20, -150))]), -18)
    # done: two notes that open outward, each drifting a little as it rings
    S["done"]   = (put(0.50, [(0, N(m, E5, 0.38, .8, None, -35, -55)), (0.09, N(m, B5, 0.36, .7, None, 35, 60))]), -12)
    # poke: three taps hopping left → centre → right
    S["poke"]   = (put(0.36, [(0, N(m, Gs5, 0.14, .6, .4, -70)), (0.06, N(m, B5, 0.14, .6, .4, 0)), (0.12, N(m, E6, 0.2, .5, .4, 70, 85))]), -13)
    # ask: a knock behind the right shoulder that answers in front-left
    S["ask"]    = (put(0.55, [(0, N(m, B5, 0.35, .7, None, 120, 100)), (0.14, N(m, E6, 0.37, .6, None, -40, -60))]), -12)
    # listen / stop: right in front, very close
    S["listen"] = (put(0.10, [(0, N(m, E6, 0.08, .6, .5, 0))]), -18)
    S["stop"]   = (put(0.10, [(0, N(m, B5, 0.08, .6, .5, 0))]), -18)
    # error: two low notes, one from each side, slightly behind
    S["error"]  = (put(0.34, [(0, N(m, B4, 0.16, .8, .15, -110)), (0.09, N(m, A4, 0.2, .8, .15, 110))]), -13)
    S["tick"]   = (put(0.06, [(0, N(m, E6 * 1.5, 0.04, .5, .6, 30))]), -22)
    return S

def fin(y, peak_db):
    y = y - y.mean(0); f = int(SR * 0.01); y[-f:] *= np.linspace(1, 0, f)[:, None]
    return y / (np.abs(y).max() or 1) * 10 ** (peak_db / 20)

order = ["open", "close", "done", "poke", "ask", "listen", "stop", "error", "tick"]
for m in MAT:
    os.makedirs(f"/tmp/snd/3d-{m}", exist_ok=True); S = pack3d(m); seq = []
    for k in order:
        y, pk = S[k]; st = fin(spatial_room(y), pk); save(f"/tmp/snd/3d-{m}/{k}.wav", st)
        seq += [st, np.zeros((int(SR * 0.65), 2))]
    save(f"/tmp/snd/preview3d-{m}.wav", np.concatenate(seq))
print("ok")
