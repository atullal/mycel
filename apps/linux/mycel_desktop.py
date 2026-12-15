"""Desktop integration for the GTK client: the Inter font, translations, the XDG
appearance and accessibility settings, background running, autostart, ringtones
and saved window state. Nothing here builds widgets, so it is imported before
the first widget exists."""

import ctypes
import ctypes.util
import gettext
import json
import locale
import os
import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Gio, GLib, Gtk, Pango, PangoCairo

APP_ID = "com.atullal.mycel.nativeapp"
DOMAIN = "mycel"
PORTAL = "org.freedesktop.portal.Desktop"
PORTAL_PATH = "/org/freedesktop/portal/desktop"


def sandboxed():
    return Path("/.flatpak-info").exists() or "SNAP" in os.environ


# ---- Translations ---------------------------------------------------------------


def translations(roots):
    """Bind the "mycel" domain to the first locale folder that exists: the installed
    share/locale beside bin/, then apps/linux/locale when running from the tree."""
    try:
        locale.setlocale(locale.LC_ALL, "")
    except locale.Error:
        pass
    folder = next((str(p) for p in roots if p.is_dir()), None)
    if folder:
        gettext.bindtextdomain(DOMAIN, folder)
        if hasattr(locale, "bindtextdomain"):
            locale.bindtextdomain(DOMAIN, folder)
    gettext.textdomain(DOMAIN)
    return gettext.gettext, gettext.ngettext


# ---- Inter -----------------------------------------------------------------------


def register_font(paths):
    """Make Inter available to this process before any widget exists (DESIGN.md §3).
    Pango 1.56 and later register the file on the font map; older ones go through
    fontconfig's application fonts. Returns the registered path, or None."""
    path = next((p for p in paths if p.is_file()), None)
    if not path:
        return None
    fontmap = PangoCairo.FontMap.get_default()
    if Pango.version_check(1, 56, 0) is None and hasattr(fontmap, "add_font_file"):
        try:
            if fontmap.add_font_file(str(path)):
                return path
        except GLib.Error:
            pass
    name = ctypes.util.find_library("fontconfig")
    try:
        fontconfig = ctypes.CDLL(name or "libfontconfig.so.1")
    except OSError:
        return None
    fontconfig.FcConfigAppFontAddFile.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    fontconfig.FcConfigAppFontAddFile.restype = ctypes.c_int
    if fontconfig.FcConfigAppFontAddFile(None, os.fsencode(str(path))):
        # fontconfig's set changed under Pango: make the font map read it again.
        if hasattr(fontmap, "changed"):
            fontmap.changed()
        return path
    return None


def font_match(widget):
    """Report the face Pango actually uses, including process-private fonts."""
    layout = widget.create_pango_layout("Mycel")
    iterator = layout.get_iter()
    run = iterator.get_run_readonly()
    if run is None:
        return "unknown"
    item = run.item  # The analysis borrows its parent item.
    font = item.analysis.font
    return font.describe().get_family() if font else "unknown"


# ---- GSettings ---------------------------------------------------------------------


def gsetting(schema, key):
    """A GNOME setting, or None where the schema or key isn't installed."""
    source = Gio.SettingsSchemaSource.get_default()
    found = source.lookup(schema, True) if source else None
    if not found or not found.has_key(key):
        return None
    return Gio.Settings.new(schema)


def screen_reader_on():
    settings = gsetting("org.gnome.desktop.a11y.applications", "screen-reader-enabled")
    return bool(settings and settings.get_boolean("screen-reader-enabled"))


def banners_on():
    """False while GNOME's Do Not Disturb is on: calls then stay silent (SCREENS.md §7.2)."""
    settings = gsetting("org.gnome.desktop.notifications", "show-banners")
    return settings.get_boolean("show-banners") if settings else True


# ---- Appearance --------------------------------------------------------------------


class SystemLook:
    """The desktop's colour scheme and contrast, read from the XDG Settings portal
    (org.freedesktop.appearance) and kept current through SettingChanged, falling
    back to GNOME's own settings. `changed` runs on any change."""

    def __init__(self, changed):
        self.changed = changed
        self.scheme = None  # Portal: 0 no preference, 1 dark, 2 light.
        self.contrast = None  # Portal: 0 normal, 1 high.
        self.watched = []
        self.portal = None
        try:
            self.portal = Gio.DBusProxy.new_for_bus_sync(
                Gio.BusType.SESSION,
                Gio.DBusProxyFlags.DO_NOT_LOAD_PROPERTIES,
                None,
                PORTAL,
                PORTAL_PATH,
                "org.freedesktop.portal.Settings",
                None,
            )
        except GLib.Error:
            self.portal = None
        if self.portal:
            self.scheme = self.read("color-scheme")
            self.contrast = self.read("contrast")
            self.portal.connect("g-signal", self.signal)
        for schema, key in (
            ("org.gnome.desktop.interface", "color-scheme"),
            ("org.gnome.desktop.a11y.interface", "high-contrast"),
        ):
            settings = gsetting(schema, key)
            if settings:
                settings.connect("changed::" + key, lambda *_: self.changed())
                self.watched.append((key, settings))

    def read(self, key):
        for method in ("ReadOne", "Read"):
            try:
                reply = self.portal.call_sync(
                    method,
                    GLib.Variant("(ss)", ("org.freedesktop.appearance", key)),
                    Gio.DBusCallFlags.NONE,
                    500,
                    None,
                )
            except GLib.Error:
                continue
            value = reply.unpack()[0]
            # Read wraps the value in one more variant.
            while isinstance(value, GLib.Variant):
                value = value.unpack()
            return int(value)
        return None

    def signal(self, _proxy, _sender, name, parameters):
        if name != "SettingChanged":
            return
        namespace, key, value = parameters.unpack()
        if namespace != "org.freedesktop.appearance" or key not in ("color-scheme", "contrast"):
            return
        while isinstance(value, GLib.Variant):
            value = value.unpack()
        setattr(self, "scheme" if key == "color-scheme" else "contrast", int(value))
        self.changed()

    def setting(self, key):
        return next((s for k, s in self.watched if k == key), None)

    def dark(self):
        """True, False, or None when the desktop states no preference."""
        if self.scheme in (1, 2):
            return self.scheme == 1
        settings = self.setting("color-scheme")
        if settings:
            value = settings.get_string("color-scheme")
            if value in ("prefer-dark", "prefer-light"):
                return value == "prefer-dark"
        return None

    def high_contrast(self):
        if self.contrast == 1:
            return True
        settings = self.setting("high-contrast")
        if settings and settings.get_boolean("high-contrast"):
            return True
        theme = Gtk.Settings.get_default().get_property("gtk-theme-name") or ""
        return "highcontrast" in theme.lower().replace("-", "")


# ---- Background running and autostart ----------------------------------------------


def request_background(reason, autostart, commandline, done):
    """Ask the Background portal to keep Mycel running with no window. Calls
    done(background, autostart): booleans, or (None, None) when there is no portal.
    Outside a sandbox the desktop needs no permission, so this only runs inside one."""
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    except GLib.Error:
        done(None, None)
        return
    token = "mycel_%d" % GLib.random_int()
    sender = bus.get_unique_name().lstrip(":").replace(".", "_")
    handle = f"/org/freedesktop/portal/desktop/request/{sender}/{token}"
    subscription = None

    def response(_bus, _sender, _path, _iface, _signal, parameters):
        bus.signal_unsubscribe(subscription)
        code, results = parameters.unpack()
        if code != 0:
            done(False, False)
            return
        done(bool(results.get("background")), bool(results.get("autostart")))

    subscription = bus.signal_subscribe(
        PORTAL,
        "org.freedesktop.portal.Request",
        "Response",
        handle,
        None,
        Gio.DBusSignalFlags.NO_MATCH_RULE,
        response,
    )
    options = {
        "handle_token": GLib.Variant("s", token),
        "reason": GLib.Variant("s", reason),
        "autostart": GLib.Variant("b", autostart),
        "commandline": GLib.Variant("as", commandline),
        "dbus-activatable": GLib.Variant("b", False),
    }

    def called(connection, result):
        try:
            connection.call_finish(result)
        except GLib.Error:
            bus.signal_unsubscribe(subscription)
            done(None, None)

    bus.call(
        PORTAL,
        PORTAL_PATH,
        "org.freedesktop.portal.Background",
        "RequestBackground",
        GLib.Variant("(sa{sv})", ("", options)),
        None,
        Gio.DBusCallFlags.NONE,
        -1,
        None,
        called,
    )


def autostart_file():
    return Path(GLib.get_user_config_dir()) / "autostart" / f"{APP_ID}.desktop"


def set_autostart(on, name, command):
    """Start Mycel in the background at sign-in, through the XDG autostart folder."""
    path = autostart_file()
    if not on:
        path.unlink(missing_ok=True)
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        f"Name={name}\n"
        f"Exec={command}\n"
        f"Icon={APP_ID}\n"
        "Terminal=false\n"
        "NoDisplay=true\n"
        "X-GNOME-Autostart-enabled=true\n"
    )


def autostart_on():
    return autostart_file().is_file()


# ---- Sounds --------------------------------------------------------------------------


class Ringer:
    """Loops a sound-theme event (phone-incoming-call, phone-outgoing-calling) until
    stopped, through GSound or libcanberra; silent where neither is installed."""

    def __init__(self):
        self.event = None
        self.gsound = self.canberra = self.context = None
        self.cancellable = None
        self.timer = None
        try:
            gi.require_version("GSound", "1.0")
            from gi.repository import GSound

            self.context = GSound.Context()
            self.context.init()
            self.gsound = GSound
        except (ImportError, ValueError, GLib.Error):
            self.gsound = None
        if not self.gsound:
            name = ctypes.util.find_library("canberra")
            try:
                library = ctypes.CDLL(name or "libcanberra.so.0")
                context = ctypes.c_void_p()
                if library.ca_context_create(ctypes.byref(context)) == 0:
                    self.canberra, self.context = library, context
            except (OSError, AttributeError):
                self.canberra = None

    @property
    def available(self):
        return bool(self.gsound or self.canberra)

    def start(self, event):
        if self.event == event:
            return
        self.stop()
        if not self.available:
            return
        self.event = event
        self.play()

    def play(self):
        event = self.event
        if not event:
            return
        if self.gsound:
            self.cancellable = Gio.Cancellable()

            def finished(context, result, _data=None):
                try:
                    context.play_full_finish(result)
                except GLib.Error:
                    return
                if self.event == event:
                    self.timer = GLib.timeout_add(600, lambda: (self.play(), False)[1])

            self.context.play_full(
                {"event.id": event, "media.role": "event", "application.id": APP_ID},
                self.cancellable,
                finished,
                None,
            )
            return
        play = self.canberra.ca_context_play
        play.restype = ctypes.c_int
        code = play(
            self.context, ctypes.c_uint32(1), b"event.id", event.encode(), b"media.role", b"event", None
        )
        if code != 0:
            self.event = None
            return

        def poll():
            if self.event != event:
                return False
            playing = ctypes.c_int(0)
            self.canberra.ca_context_playing(self.context, ctypes.c_uint32(1), ctypes.byref(playing))
            if not playing.value:
                self.timer = GLib.timeout_add(600, lambda: (self.play(), False)[1])
                return False
            return True

        self.timer = GLib.timeout_add(300, poll)

    def stop(self):
        self.event = None
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = None
        if self.cancellable:
            self.cancellable.cancel()
            self.cancellable = None
        if self.canberra:
            self.canberra.ca_context_cancel(self.context, ctypes.c_uint32(1))


# ---- Window state --------------------------------------------------------------------


def state_file():
    return Path(GLib.get_user_config_dir()) / "mycel-native" / "window.json"


def load_window_state():
    try:
        value = json.loads(state_file().read_text())
        return value if isinstance(value, dict) else {}
    except (OSError, ValueError):
        return {}


def save_window_state(state):
    path = state_file()
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(state))
    except OSError as error:
        print("Mycel: couldn’t save the window size: " + str(error), file=sys.stderr)
