# Interface sounds by modal synthesis: a struck object = a few decaying partials at the object's own ratios,
# excited by a short filtered noise "strike"; air = band-passed noise with a moving centre; a small stereo room.
import numpy as np, wave, sys
SR = 48000
rng = np.random.default_rng(7)

def svf_bp(x, fc, q):
    # state-variable band-pass, fc may be an array
    fc = np.broadcast_to(np.asarray(fc, float), x.shape)
    lp = bp = 0.0; y = np.empty_like(x)
    for i in range(len(x)):
        f = 2 * np.sin(np.pi * min(fc[i], SR / 6) / SR)
        hp = x[i] - lp - bp / q
        bp += f * hp; lp += f * bp
        y[i] = bp
    return y

def onepole_lp(x, fc):
    a = np.exp(-2 * np.pi * fc / SR); y = np.empty_like(x); z = 0.0
    for i in range(len(x)): z = (1 - a) * x[i] + a * z; y[i] = z
    return y

def strike(n_ms, hard, f0):
    n = int(SR * n_ms / 1000)
    w = rng.standard_normal(n) * np.exp(-np.linspace(0, 6, n))
    return svf_bp(w, f0 * (1.5 + 3 * hard), 0.9) * (0.4 + hard)

def body(f0, ratios, decays, amps, dur, hard=0.3, detune=0.0):
    n = int(SR * dur); t = np.arange(n) / SR; y = np.zeros(n)
    for r, d, a in zip(ratios, decays, amps):
        f = f0 * r * (1 + detune * rng.uniform(-1, 1))
        ph = rng.uniform(0, 2 * np.pi)
        # brighter strikes wake the upper modes more
        y += a * (0.6 + hard * (r > 1.5)) * np.sin(2 * np.pi * f * t + ph) * np.exp(-t / d)
    att = np.minimum(1, t / 0.0015)
    # every note ends at silence: a short cosine fade so nothing clicks
    rel = np.ones(n); f = min(int(SR * 0.012), n); rel[-f:] = 0.5 + 0.5 * np.cos(np.linspace(0, np.pi, f))
    y *= att * rel
    s = strike(6 + 6 * (1 - hard), hard, f0)
    y[:len(s)] += 0.08 * onepole_lp(s, f0 * 4)
    return y

MAT = {
    # glass: bright, slightly inharmonic, clean ring
    "glass": dict(ratios=[1, 2.32, 4.25, 6.63], decays=[0.16, 0.07, 0.035, 0.02], amps=[1, .35, .16, .07], hard=.35),
    # wood / marimba: warm, the 4th overtone dies almost at once
    "wood": dict(ratios=[1, 3.93, 9.2], decays=[0.10, 0.018, 0.006], amps=[1, .28, .06], hard=.2),
    # soft: rounded like a muted kalimba, very little top
    "soft": dict(ratios=[1, 2.0, 5.4], decays=[0.12, 0.03, 0.01], amps=[1, .12, .05], hard=.08),
}

def note(mat, f0, dur, gain=1.0, hard=None):
    m = MAT[mat]; h = m["hard"] if hard is None else hard
    return gain * body(f0, m["ratios"], m["decays"], m["amps"], dur, h, 0.0005)

def air(dur, f_from, f_to, gain):
    n = int(SR * dur); w = rng.standard_normal(n)
    fc = np.geomspace(f_from, f_to, n)
    y = svf_bp(w, fc, 1.6)
    env = np.sin(np.linspace(0, np.pi, n)) ** 1.8
    return gain * y * env

def place(total, parts):
    y = np.zeros(int(SR * total))
    for at, x in parts:
        i = int(SR * at); y[i:i + len(x)] += x[:len(y) - i]
    return y

def room(mono, wet=0.12):
    # tiny stereo room: two sets of short comb echoes, low-passed, a hair apart left and right
    L = mono.copy(); R = mono.copy()
    for ch, delays in ((L, [0.0071, 0.0113, 0.0179, 0.0257]), (R, [0.0083, 0.0127, 0.0191, 0.0271])):
        tail = np.zeros_like(mono)
        for k, d in enumerate(delays):
            o = int(SR * d); g = 0.55 * (0.72 ** k)
            e = np.zeros_like(mono); e[o:] = mono[:-o]
            for rep in range(3):
                sh = int(SR * d) * rep
                if sh: e2 = np.zeros_like(e); e2[sh:] = e[:-sh]
                else: e2 = e
                tail += g * (0.5 ** rep) * e2
        ch += wet * onepole_lp(tail, 4500)
    return np.stack([L, R], 1)

def finish(y, peak_db):
    y = y - np.mean(y)
    n = len(y); f = int(SR * 0.01); y[-f:] *= np.linspace(1, 0, f)[:, None] if y.ndim > 1 else np.linspace(1, 0, f)
    pk = np.abs(y).max() or 1
    return y / pk * 10 ** (peak_db / 20)

def save(path, y):
    d = (np.clip(y, -1, 1) * 32767).astype('<i2')
    w = wave.open(path, 'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes(d.tobytes()); w.close()

def pack(mat):
    # pitches: E/B/E family for a calm major sound; quiet ones 5 dB under
    E5, Gs5, B5, E6, B4, A4, Cs6 = 659.25, 830.61, 987.77, 1318.5, 493.88, 440.0, 1108.7
    S = {}
    S["open"]   = (place(0.22, [(0, air(0.10, 900, 2600, 0.10)), (0.03, note(mat, B5, 0.18, 0.45))]), -18)
    S["close"]  = (place(0.22, [(0, air(0.09, 2200, 800, 0.08)), (0.02, note(mat, E5, 0.18, 0.4))]), -19)
    S["done"]   = (place(0.42, [(0, note(mat, E5, 0.35, 0.8)), (0.085, note(mat, B5, 0.33, 0.7))]), -12)
    S["poke"]   = (place(0.34, [(0, note(mat, Gs5, 0.14, 0.6, 0.4)), (0.06, note(mat, B5, 0.14, 0.6, 0.4)), (0.12, note(mat, E6, 0.2, 0.5, 0.4))]), -13)
    S["ask"]    = (place(0.50, [(0, note(mat, B5, 0.35, 0.7)), (0.13, note(mat, E6, 0.37, 0.6))]), -12)
    S["listen"] = (place(0.09, [(0, note(mat, E6, 0.08, 0.6, 0.5))]), -18)
    S["stop"]   = (place(0.09, [(0, note(mat, B5, 0.08, 0.6, 0.5))]), -18)
    S["error"]  = (place(0.30, [(0, note(mat, B4, 0.16, 0.8, 0.15)), (0.09, note(mat, A4, 0.2, 0.8, 0.15))]), -13)
    S["tick"]   = (place(0.05, [(0, note(mat, E6 * 1.5, 0.04, 0.5, 0.6))]), -22)
    return S

order = ["open", "close", "done", "poke", "ask", "listen", "stop", "error", "tick"]
for mat in MAT:
    import os; os.makedirs(f"/tmp/snd/{mat}", exist_ok=True)
    S = pack(mat); seq = []
    for k in order:
        y, pk = S[k]; st = finish(room(y), pk); save(f"/tmp/snd/{mat}/{k}.wav", st)
        seq += [st, np.zeros((int(SR * 0.65), 2))]
    save(f"/tmp/snd/preview-{mat}.wav", np.concatenate(seq))
print("ok")
