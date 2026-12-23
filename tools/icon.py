"""Рисует значок проекта: три полоски громкости складываются в кнопку «играть».
Новогодний вариант: те же три полоски, повёрнутые в ёлку. Запуск: python tools/icon.py"""
import math, os
from PIL import Image, ImageDraw, ImageFilter
OUT = os.path.join(os.path.dirname(__file__), "..", "assets")
S = 2048

def base(top, bottom):
    grad = Image.new("RGB", (1, S))
    for y in range(S):
        t = y / S
        grad.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((64, 64, S - 64, S - 64), radius=450, fill=255)
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    im.paste(grad.resize((S, S)), (0, 0), mask)
    return im

def bars(im, color, upright):
    d = ImageDraw.Draw(im)
    w, gap = 250, 110
    lengths = (1060, 700, 340)
    total = 3 * w + 2 * gap
    start = (S - total) / 2 + (30 if upright else 0)
    for i, l in enumerate(lengths):
        a = start + i * (w + gap)
        if upright:
            d.rounded_rectangle((a, S / 2 - l / 2, a + w, S / 2 + l / 2), radius=w / 2, fill=color)
        else:
            a = S - start - (i + 1) * w - i * gap + 90
            d.rounded_rectangle((S / 2 - l / 2, a, S / 2 + l / 2, a + w), radius=w / 2, fill=color)

def star(im, x, y, r, color):
    p = []
    for k in range(10):
        a, q = -math.pi / 2 + k * math.pi / 5, r if k % 2 == 0 else r * 0.46
        p.append((x + q * math.cos(a), y + q * math.sin(a)))
    ImageDraw.Draw(im).polygon(p, fill=color)

plain = base((217, 204, 255), (203, 186, 252))
bars(plain, (33, 24, 58, 255), True)
winter = base((226, 239, 250), (203, 224, 242))
d = ImageDraw.Draw(winter)
for x, y, r in ((420, 520, 34), (1600, 430, 44), (1700, 960, 28), (330, 1040, 26), (560, 300, 24), (1420, 250, 26)):
    d.ellipse((x - r, y - r, x + r, y + r), fill=(255, 255, 255, 255))
bars(winter, (20, 62, 60, 255), False)
star(winter, S / 2, 392, 178, (240, 160, 38, 255))

for name, im in (("icon", plain), ("icon-ny", winter)):
    im.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, name + ".png"), optimize=True)
    im.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, name + ".ico"), sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
