"""Photo handling for the GTK client: decoding at the display's scale with the
EXIF orientation applied, metadata-free re-encoding, the 512 × 512 profile photo
(DESIGN.md §7.21) and the circular crop it is chosen with (SCREENS.md §9)."""

import math
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gsk", "4.0")
gi.require_version("Graphene", "1.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Graphene, Gsk, Gtk

PROFILE_SIZE = 512
PROFILE_LIMIT = 262144  # set_photo refuses anything larger (RUNTIME_API.md).
MAX_DECODE = 4096


def texture_of(pixbuf):
    """A GdkTexture holding the pixbuf's pixels, without the deprecated pixbuf path."""
    fmt = Gdk.MemoryFormat.R8G8B8A8 if pixbuf.get_has_alpha() else Gdk.MemoryFormat.R8G8B8
    return Gdk.MemoryTexture.new(
        pixbuf.get_width(), pixbuf.get_height(), fmt, pixbuf.read_pixel_bytes(), pixbuf.get_rowstride()
    )


def oriented(path, longest=MAX_DECODE):
    """The image upright (its EXIF orientation applied), no longer than `longest` px."""
    pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(str(path), longest, longest, True)
    return pixbuf.apply_embedded_orientation() or pixbuf


def fitted(path, width, height, scale):
    """(texture, logical width, logical height) fitting `width` × `height` logical px,
    decoded at `scale` device px per logical px so HiDPI stays sharp (L-M3)."""
    pixbuf = oriented(path, max(width, height) * scale)
    w, h = pixbuf.get_width(), pixbuf.get_height()
    fit = min(width * scale / w, height * scale / h, 1.0)
    if fit < 1.0:
        pixbuf = pixbuf.scale_simple(max(1, round(w * fit)), max(1, round(h * fit)), GdkPixbuf.InterpType.HYPER)
        w, h = pixbuf.get_width(), pixbuf.get_height()
    return texture_of(pixbuf), w / scale, h / scale


def flattened(pixbuf):
    """The pixbuf on white with no alpha channel, for JPEG."""
    if not pixbuf.get_has_alpha():
        return pixbuf
    w, h = pixbuf.get_width(), pixbuf.get_height()
    ground = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, w, h)
    ground.fill(0xFFFFFFFF)
    pixbuf.composite(ground, 0, 0, w, h, 0, 0, 1, 1, GdkPixbuf.InterpType.BILINEAR, 255)
    return ground


def without_metadata(source, directory):
    """Rewrite a photo from its pixels alone, so no EXIF (location, camera) leaves the
    device: PNG when it has transparency, else JPEG. Returns the new path."""
    pixels = oriented(source)
    kind = "png" if pixels.get_has_alpha() else "jpeg"
    suffix = ".png" if kind == "png" else ".jpg"
    stem = Path(source).stem or "Photo"
    output = Path(directory) / (stem + suffix)
    count = 2
    while output.exists():
        output = Path(directory) / f"{stem} {count}{suffix}"
        count += 1
    pixels.savev(str(output), kind, ["quality"] if kind == "jpeg" else [], ["90"] if kind == "jpeg" else [])
    return str(output)


def profile_jpeg(pixbuf, crop, output):
    """Crop `crop` (x, y, side in the pixbuf's px) to a 512 × 512 JPEG at about 0.8
    quality, lowering it until the file is at most 256 KB. GdkPixbuf writes no EXIF."""
    x, y, side = (int(round(v)) for v in crop)
    side = max(1, min(side, pixbuf.get_width() - x, pixbuf.get_height() - y))
    square = pixbuf.new_subpixbuf(max(0, x), max(0, y), side, side)
    square = flattened(square).scale_simple(PROFILE_SIZE, PROFILE_SIZE, GdkPixbuf.InterpType.HYPER)
    for quality in (80, 72, 64, 56, 48, 40, 30):
        square.savev(str(output), "jpeg", ["quality"], [str(quality)])
        if Path(output).stat().st_size <= PROFILE_LIMIT:
            return str(output)
    raise ValueError("The photo is too large: it can be at most 256 KB")


class CropView(Gtk.Widget):
    """Move and scale a photo under a circle (SCREENS.md §9): drag to move, scroll or
    +/- to zoom, arrow keys to move. Outside the circle the photo is dimmed."""

    __gtype_name__ = "MycelCropView"

    def __init__(self, pixbuf, dim, label):
        super().__init__(accessible_role=Gtk.AccessibleRole.IMG)
        self.pixbuf = pixbuf
        # Shown from a copy no longer than 1024 px; the crop is taken from the original.
        longest = max(pixbuf.get_width(), pixbuf.get_height())
        shown = pixbuf
        if longest > 1024:
            ratio = 1024 / longest
            shown = pixbuf.scale_simple(
                max(1, round(pixbuf.get_width() * ratio)), max(1, round(pixbuf.get_height() * ratio)), GdkPixbuf.InterpType.BILINEAR
            )
        self.texture = texture_of(shown)
        self.ratio = pixbuf.get_width() / shown.get_width()
        self.zoom = 1.0
        self.dx = self.dy = 0.0
        self.dim = dim
        self.set_focusable(True)
        self.set_size_request(360, 360)
        self.set_hexpand(True)
        self.set_vexpand(True)
        self.update_property([Gtk.AccessibleProperty.LABEL], [label])
        drag = Gtk.GestureDrag()
        drag.connect("drag-begin", lambda *_: setattr(self, "start", (self.dx, self.dy)))
        drag.connect("drag-update", self.dragged)
        self.add_controller(drag)
        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        scroll.connect("scroll", lambda _c, _x, y: (self.zoom_by(0.92 if y > 0 else 1.08), True)[1])
        self.add_controller(scroll)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.key)
        self.add_controller(keys)
        self.set_cursor_from_name("grab")

    def circle(self):
        w, h = self.get_width(), self.get_height()
        return w / 2, h / 2, min(320, min(w, h) - 48) / 2

    def scale(self):
        _, _, r = self.circle()
        return 2 * r / min(self.texture.get_width(), self.texture.get_height()) * self.zoom

    def clamp(self):
        _, _, r = self.circle()
        s = self.scale()
        limit_x = max(0.0, self.texture.get_width() * s / 2 - r)
        limit_y = max(0.0, self.texture.get_height() * s / 2 - r)
        self.dx = max(-limit_x, min(limit_x, self.dx))
        self.dy = max(-limit_y, min(limit_y, self.dy))
        self.queue_draw()

    def dragged(self, _gesture, x, y):
        self.dx, self.dy = self.start[0] + x, self.start[1] + y
        self.clamp()

    def zoom_by(self, factor):
        self.zoom = max(1.0, min(6.0, self.zoom * factor))
        self.clamp()

    def key(self, _controller, key, _code, _state):
        step = 12
        moves = {
            Gdk.KEY_Left: (step, 0), Gdk.KEY_Right: (-step, 0), Gdk.KEY_Up: (0, step), Gdk.KEY_Down: (0, -step),
        }
        if key in moves:
            self.dx += moves[key][0]
            self.dy += moves[key][1]
            self.clamp()
            return True
        if key in (Gdk.KEY_plus, Gdk.KEY_equal, Gdk.KEY_KP_Add):
            self.zoom_by(1.15)
            return True
        if key in (Gdk.KEY_minus, Gdk.KEY_KP_Subtract):
            self.zoom_by(1 / 1.15)
            return True
        return False

    def do_size_allocate(self, width, height, baseline):
        self.clamp()

    def do_snapshot(self, snapshot):
        cx, cy, r = self.circle()
        s = self.scale()
        tw, th = self.texture.get_width() * s, self.texture.get_height() * s
        left, top = cx + self.dx - tw / 2, cy + self.dy - th / 2
        snapshot.append_texture(self.texture, Graphene.Rect().init(left, top, tw, th))
        builder = Gsk.PathBuilder.new()
        builder.add_rect(Graphene.Rect().init(0, 0, self.get_width(), self.get_height()))
        builder.add_circle(Graphene.Point().init(cx, cy), r)
        snapshot.append_fill(builder.to_path(), Gsk.FillRule.EVEN_ODD, self.dim)
        ring = Gsk.PathBuilder.new()
        ring.add_circle(Graphene.Point().init(cx, cy), r)
        edge = Gdk.RGBA()
        edge.parse("rgba(255,255,255,0.6)")
        snapshot.append_stroke(ring.to_path(), Gsk.Stroke.new(1), edge)
        if self.has_focus() and self.get_focus_child() is None:
            focus = Gsk.PathBuilder.new()
            focus.add_circle(Graphene.Point().init(cx, cy), r + 4)
            snapshot.append_stroke(focus.to_path(), Gsk.Stroke.new(2), self.get_color())

    def crop(self):
        """(x, y, side) of the circle's square in the original pixbuf's pixels."""
        cx, cy, r = self.circle()
        s = self.scale()
        left = cx + self.dx - self.texture.get_width() * s / 2
        top = cy + self.dy - self.texture.get_height() * s / 2
        x = (cx - r - left) / s * self.ratio
        y = (cy - r - top) / s * self.ratio
        side = 2 * r / s * self.ratio
        return max(0.0, x), max(0.0, y), math.floor(side)
