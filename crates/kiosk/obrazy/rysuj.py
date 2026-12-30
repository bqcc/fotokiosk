"""Rysuje krajobraz z ekranu startowego. Powstaje z liczb, więc nie ma tu cudzych zdjęć.

Uruchomienie: python rysuj.py            (zapisuje obok siebie)
"""
import os
import numpy as np
from PIL import Image

TU = os.path.dirname(os.path.abspath(__file__))


def kolor(h):
    return np.array([(h >> 16) & 255, (h >> 8) & 255, h & 255], float) / 255


def gradient(t, stopnie):
    """t: tablica 0..1, stopnie: [(miejsce, 0xRRGGBB)]."""
    xs = [s[0] for s in stopnie]
    ks = np.array([kolor(s[1]) for s in stopnie])
    return np.stack([np.interp(t, xs, ks[:, i]) for i in range(3)], -1)


def szum(x, ziarno, oktawy=6, ostrosc=0.5):
    los = np.random.RandomState(ziarno)
    y, skala, amp, suma = np.zeros_like(x), 1.0, 1.0, 0.0
    for _ in range(oktawy):
        w = los.rand(int(x.max() * skala) + 3)
        i = np.floor(x * skala).astype(int)
        f = x * skala - i
        f = f * f * (3 - 2 * f)
        y += amp * (w[i] * (1 - f) + w[i + 1] * f)
        suma += amp
        amp *= ostrosc
        skala *= 2.03
    return y / suma


def krajobraz(szer, wys, niebo, grzbiety, ziarno, horyzont, skala):
    """Warstwy gór we mgle. grzbiety: kolory od najdalszego do najbliższego."""
    s = 2
    W, H = szer * s, wys * s
    y, x = np.mgrid[0:H, 0:W].astype(float)
    y /= H
    x = x / H  # ta sama jednostka w obu osiach
    prop = W / H
    o = gradient(y / horyzont, niebo)
    n = len(grzbiety)
    osx = x[0]
    for i, k in enumerate(grzbiety):
        t = i / max(n - 1, 1)
        podstawa = horyzont - 0.17 * (1 - t) + 0.20 * t
        amp = 0.26 * (1 - 0.45 * t)
        g = podstawa - amp * (szum(osx * skala * (0.8 + 0.5 * t) + 7 * i, ziarno + i * 13) - 0.42)
        maska = np.clip((y - g[None, :]) * H / 1.5 + 0.5, 0, 1)
        glebokosc = np.clip((y - g[None, :]) / 0.32, 0, 1)
        mgla = kolor(grzbiety[0] if i == 0 else grzbiety[i - 1])
        k_w = kolor(k) + (mgla - kolor(k)) * (glebokosc * (0.55 if i + 1 < n else 0.12))[..., None]
        o += (k_w - o) * maska[..., None]
    o = o.reshape(wys, s, szer, s, 3).mean((1, 3))
    # Delikatne ziarno jak na odbitce. Ukrywa też schodki w gradientach.
    o += np.random.RandomState(ziarno).normal(0, 0.006, o.shape[:2])[..., None]
    return np.clip(o, 0, 1)


def zapisz(a, nazwa, **k):
    Image.fromarray((np.clip(a, 0, 1) * 255 + np.random.RandomState(1).rand(*a.shape)).clip(0, 255).astype(np.uint8)).save(nazwa, **k)


LAKA = dict(niebo=[(0, 0x4E9BDC), (0.7, 0xBFE1F3), (1, 0xEAF6F2)],
            grzbiety=[0xA7C8D6, 0x7FB3A4, 0x68A368, 0x4B8A3F, 0x2F6A2C])


if __name__ == "__main__":
    laka = krajobraz(960, 1080, ziarno=23, skala=2.2, horyzont=0.66, **LAKA)
    zapisz(laka, os.path.join(TU, "panel-start.webp"), quality=92)
