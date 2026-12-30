from PIL import Image, ImageDraw, ImageFilter
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
grad = Image.new("RGBA", (S, S))
gp = grad.load()
stops = [(0.0, (255, 177, 61)), (0.42, (255, 106, 61)), (0.72, (255, 61, 127)), (1.0, (139, 108, 255))]


def color_at(t):
    for i in range(len(stops) - 1):
        t0, c0 = stops[i]
        t1, c1 = stops[i + 1]
        if t <= t1:
            k = (t - t0) / (t1 - t0) if t1 > t0 else 0
            return tuple(int(c0[j] + (c1[j] - c0[j]) * k) for j in range(3)) + (255,)
    return stops[-1][1] + (255,)


for y in range(S):
    for x in range(S):
        gp[x, y] = color_at((x + y) / (2 * (S - 1)))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.24), fill=255)
img.paste(grad, (0, 0), mask)
pts = [(13, 2), (4.5, 13.5), (11, 13.5), (9.5, 22), (19.5, 9.5), (13, 9.5)]
pad = 0.19 * S
scale = (S - 2 * pad) / 24.0
poly = [(pad + x * scale, pad + y * scale) for x, y in pts]
bolt = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ImageDraw.Draw(bolt).polygon(poly, fill=(255, 255, 255, 255))
sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ImageDraw.Draw(sh).polygon([(x, y + 0.02 * S) for x, y in poly], fill=(60, 10, 40, 90))
sh = sh.filter(ImageFilter.GaussianBlur(14))
img = Image.alpha_composite(img, sh)
img = Image.alpha_composite(img, bolt)

(ROOT / "assets").mkdir(exist_ok=True)
img.resize((256, 256), Image.LANCZOS).save(ROOT / "assets" / "haylaytcs.png")
ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
img.save(ROOT / "assets" / "haylaytcs.ico", format="ICO", sizes=ico_sizes)
img.resize((64, 64), Image.LANCZOS).save(ROOT / "haylaytcs" / "static" / "favicon.ico", format="ICO", sizes=[(16, 16), (32, 32), (48, 48), (64, 64)])
print("icons ok")
