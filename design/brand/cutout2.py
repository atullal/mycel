"""Cut the mark out of its white ground with a real soft matte.

The first cut-out's alpha came out binary (the signed-distance ramp only ever
saw whole-pixel distances), so edge pixels kept the white they were blended
with: invisible on pale grounds, a pale rim on black. Here each edge pixel is
treated as a mix of the nearest solid mark colour F and the nearest clean
ground colour W; alpha is its position along W→F, and the colour is unmixed.
"""
import sys
import numpy as np
from PIL import Image
from scipy import ndimage as nd

src, out = sys.argv[1], sys.argv[2]
im = np.asarray(Image.open(src).convert("RGB")).astype(float)
d = 255 - im.min(axis=2)
core = d > 16
core = nd.binary_closing(nd.binary_opening(core, iterations=1), iterations=4)
lab, n = nd.label(core)
sizes = nd.sum(core, lab, range(1, n + 1))
core = lab == (np.argmax(sizes) + 1)
holes = nd.binary_fill_holes(core) & ~core
hl, hn = nd.label(holes)
hs = nd.sum(holes, hl, range(1, hn + 1))
for i, s in enumerate(hs, 1):
    if s < 600:
        core |= hl == i

# a round closing smooths shallow nicks in the outline (highlights near white
# fell under the threshold) without filling the real loops
yy, xx = np.mgrid[-5:6, -5:6]
core = nd.binary_closing(core, structure=(xx * xx + yy * yy) <= 25)
solid = nd.binary_erosion(core, iterations=3)
clean = ~nd.binary_dilation(core, iterations=3)
band = ~solid & ~clean

_, fi = nd.distance_transform_edt(~solid, return_indices=True)
F = im[fi[0], fi[1]]
_, wi = nd.distance_transform_edt(~clean, return_indices=True)
W = im[wi[0], wi[1]]

fw = F - W
den = np.maximum((fw * fw).sum(-1), 1.0)
a = np.clip(((im - W) * fw).sum(-1) / den, 0, 1)
a = np.where(solid, 1.0, np.where(clean, 0.0, a))
# drop the faint floor shadow: anything outside the dilated shape stays clear,
# and very faint alpha in the band is noise
a[~nd.binary_dilation(core, iterations=1)] = 0   # the floor shadow and specks stay out
a = np.where(band, nd.median_filter(a, size=3), a)  # no lone pixels along the edge
# near-white highlights at the rim look like ground to the projection; the
# shape itself (closed above) says they are mark
a = np.maximum(a, nd.binary_erosion(core, iterations=1).astype(float))
a = nd.grey_closing(a, size=(3, 3))                 # no notches where strands meet
a = np.clip(nd.gaussian_filter(a, 0.6), 0, 1)       # an even, anti-aliased rim
a[a < 0.06] = 0

safe = np.maximum(a, 1e-3)[..., None]
rgb = (im - (1 - a[..., None]) * W) / safe
rgb = np.where((a < 0.6)[..., None], F, rgb)    # too thin to unmix reliably: use the nearest solid colour
rgb = np.clip(rgb, 0, 255)
# The render has a sandy grain across the surface. Smooth it away, weighted by
# alpha so no outside colour bleeds in; the shading is broad and survives.
SIGMA = float(sys.argv[3]) if len(sys.argv) > 3 else 1.6
w = nd.gaussian_filter(a, SIGMA)
sm = np.stack([nd.gaussian_filter(rgb[..., c] * a, SIGMA) for c in range(3)], -1) / np.maximum(w, 1e-3)[..., None]
rgb = np.where((a > 0)[..., None], np.clip(sm, 0, 255), rgb)
rgba = np.dstack([rgb, a * 255]).round().astype(np.uint8)
img = Image.fromarray(rgba, "RGBA")
img = img.crop(img.getbbox())
w, h = img.size; side = max(w, h)
sq = Image.new("RGBA", (side, side), (0, 0, 0, 0))
sq.paste(img, ((side - w) // 2, (side - h) // 2))
sq.save(out)
al = np.asarray(sq)[..., 3]
print("size", sq.size, "partial", int(((al > 0) & (al < 255)).sum()))
