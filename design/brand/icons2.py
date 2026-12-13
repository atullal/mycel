"""Mycel icon art, black ground (2026-12-09: the pearl mark reads best on black).

Writes into OUT: full.png (1024 full-bleed), mac.png (1024, Apple's 824 px
tile), android_bg.png / android_fg.png (adaptive layers), mark-512.png,
favicon.png (64 px tile), launch-{1,2,3}x.png (iOS launch mark, 128 pt).
"""
import sys
from PIL import Image, ImageDraw, ImageFilter

mark_path, out = sys.argv[1], sys.argv[2]
mark = Image.open(mark_path).convert("RGBA")
BLACK = (0, 0, 0, 255)

def place(canvas, frac):
    s = canvas.width
    m = mark.resize((round(s * frac),) * 2, Image.LANCZOS)
    off = (s - m.width) // 2
    canvas.alpha_composite(m, (off, off))
    return canvas

def tile(size, frac, radius):
    t = place(Image.new("RGBA", (size, size), BLACK), frac)
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    t.putalpha(mask)
    return t

place(Image.new("RGBA", (1024, 1024), BLACK), 0.70).convert("RGB").save(f"{out}/full.png")

# macOS: Apple's grid puts an 824 px rounded square in a 1024 canvas
mac = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
sm = Image.new("L", (1024, 1024), 0)
ImageDraw.Draw(sm).rounded_rectangle((100, 112, 923, 935), radius=185, fill=90)
shadow = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
shadow.putalpha(sm.filter(ImageFilter.GaussianBlur(14)))
mac.alpha_composite(shadow)
mac.alpha_composite(tile(824, 0.72, 185), (100, 100))
# faint light hairline so the black tile keeps its shape on a dark Dock
edge = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
ImageDraw.Draw(edge).rounded_rectangle((101, 101, 922, 922), radius=184, outline=(255, 255, 255, 30), width=2)
mac.alpha_composite(edge)
mac.save(f"{out}/mac.png")

# Android adaptive icon: the launcher crops to the middle 66 %
Image.new("RGB", (1024, 1024), BLACK[:3]).save(f"{out}/android_bg.png")
place(Image.new("RGBA", (1024, 1024), (0, 0, 0, 0)), 0.56).save(f"{out}/android_fg.png")

mark.resize((512, 512), Image.LANCZOS).save(f"{out}/mark-512.png")
fav = tile(256, 0.80, 58)
fav.resize((64, 64), Image.LANCZOS).save(f"{out}/favicon.png")
for k in (1, 2, 3):
    mark.resize((128 * k,) * 2, Image.LANCZOS).save(f"{out}/launch-{k}x.png")
print("ok")
