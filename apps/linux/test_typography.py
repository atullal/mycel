"""Check GTK profile alignment and shaped text in the source tree or an installed package.

xvfb-run -a /usr/bin/python3 apps/linux/test_typography.py [path/to/mycel-gtk]
"""

import runpy
import sys
from pathlib import Path


def face(label):
    # The requested family can be correct even when the font failed to load.
    # Inspect the actual Latin glyph run, not a separate fc-match process.
    layout = label.get_layout()
    iterator = layout.get_iter()
    run = iterator.get_run_readonly()
    assert run is not None, "GTK did not shape the test label"
    # Analysis borrows its parent Pango.Item. Keep the boxed item alive.
    item = run.item
    family = item.analysis.font.describe().get_family()
    # Variable faces can report the base instance in describe(). The layout
    # context carries the weight that GTK selected for this particular role.
    weight = layout.get_context().get_font_description().get_weight()
    return family, int(weight), item.analysis.font.describe_with_absolute_size().get_size() / 1024


def check_profile(app, box):
    """Measure the inner avatar in the actual GTK button coordinate system."""
    gtk = app["Gtk"]
    for direction in (gtk.TextDirection.LTR, gtk.TextDirection.RTL):
        button = gtk.Button(css_classes=["ring", "you"])
        button.set_direction(direction)
        box.append(button)
        face = app["profile_face"]({"id": "qa", "name": "River Iris"}, 24)
        button.set_child(face)
        size = app["SIZE_RING"]
        button.allocate(size, size, -1, None)
        avatar = face.get_child()
        ok, rect = avatar.compute_bounds(button)
        assert ok and avatar.text == "RI"
        x, y = rect.get_x(), rect.get_y()
        gaps = (x, y, size - x - rect.get_width(), size - y - rect.get_height())
        print(f"Profile {direction.value_nick} insets: {gaps}")
        assert rect.get_width() == rect.get_height() == 24
        assert max(gaps) - min(gaps) <= 1 and min(gaps) > 0, f"Off-center profile: {gaps}"


def check_header(app, box):
    gtk = app["Gtk"]
    for direction in (gtk.TextDirection.LTR, gtk.TextDirection.RTL):
        actions = []
        header, compose, menu = app["sidebar_header"](lambda: actions.append("new"), lambda: actions.append("menu"))
        box.append(header)
        header.set_direction(direction)
        header.allocate(300, 52, -1, None)
        title = header.get_title_widget()
        assert title.get_text() == app["_"]("Chats")
        assert face(title)[:2] == ("Inter Variable", 700)
        for widget in (compose, title, menu):
            found, rect = widget.compute_bounds(header)
            assert found and abs(rect.get_y() + rect.get_height() / 2 - 26) <= 1
            if widget == title:
                assert abs(rect.get_x() + rect.get_width() / 2 - header.get_width() / 2) <= 1
            else:
                assert rect.get_width() == rect.get_height() == 34
                widget.emit("clicked")
        assert actions == ["new", "menu"]
        print(f"Chats toolbar {direction.value_nick} centered with two 34px controls")


def check_bubble(app, box):
    bubble = app["Bubble"](True, "single", box)
    bubble.add_css_class("mine")
    box.append(bubble)
    for bottom in (8, 6):
        if bottom == 6:
            bubble.add_css_class("with-meta")
        bubble.allocate(150, 60, -1, None)
        rect, origin = bubble.gradient_geometry()
        assert (rect.get_x(), rect.get_y(), rect.get_width(), rect.get_height()) == (-12, -8, 150, 60)
        assert origin == -8
        assert bubble.get_height() == 60 - 8 - bottom


def check_scale(app, dpi):
    gtk = app["Gtk"]
    gtk.Settings.get_default().set_property("gtk-xft-dpi", dpi * 1024)

    def system_face():
        window = gtk.Window()
        label = gtk.Label(label="Mycel")
        window.set_child(label)
        try:
            return face(label)
        finally:
            window.destroy()

    before = system_face()
    providers = []
    directory = next(d for d in app["support_dirs"]() if (d / "mycel-tokens.css").is_file())
    tokens = (directory / "mycel-tokens.css").read_text(encoding="utf-8")
    display = app["Gdk"].Display.get_default()
    priority = gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    for css, offset in [(tokens, 0), (app["app_css"](tokens), 2)]:
        provider = gtk.CssProvider()
        providers.append(provider)
        app["load_css"](provider, css)
        gtk.StyleContext.add_provider_for_display(display, provider, priority + offset)

    expected = {"": ("Inter Variable", None, None)}
    for role, style in app["TOKENS"].TYPE_DESKTOP.items():
        family = "Inter Display" if style.family == "display" else "Inter Variable"
        expected["t-" + role.replace("_", "-")] = (family, style.weight, style.size * dpi / 96)
    expected["code"] = expected["t-code"]
    window = gtk.Window()
    window.add_css_class("mycel")
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL)
    window.set_child(box)
    try:
        check_profile(app, box)
        check_header(app, box)
        check_bubble(app, box)
        for role, (family, weight, size) in expected.items():
            label = app["label"]("Mycel", role)
            box.append(label)
            actual, selected, pixels = face(label)
            name = role or "plain"
            print(f"{name}: {actual} {selected} {pixels:g}px")
            assert actual == family, f"{name} resolved to {actual}, expected {family}"
            assert weight is None or selected == weight, f"{name} weight {selected}, expected {weight}"
            assert size is None or abs(pixels - size) < 0.1, f"{name} size {pixels}, expected {size}"
        assert app["DESKTOP"].font_match(window) == "Inter Variable"
        after = system_face()
        assert after == before, f"System label changed from {before} to {after}"
    finally:
        window.destroy()
        for provider in providers:
            gtk.StyleContext.remove_provider_for_display(display, provider)


def check_chat_appearance(app):
    import sqlite3
    import tempfile
    from types import SimpleNamespace

    shell = app["Messenger"]
    assert set(app["CHAT_COLOR_NAMES"]) == {"", *app["CHAT_COLORS"]}
    chat = {"id": "a", "threadKey": "thread-a"}
    linked = {"id": "different-id", "threadKey": "thread-a"}
    notes = {"id": "notes"}
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "preferences.sqlite"
        client = SimpleNamespace(settings=sqlite3.connect(path))
        client.app_get = lambda k: shell.app_get(client, k)
        client.app_set = lambda k, v: shell.app_set(client, k, v)
        client.settings.execute("CREATE TABLE app (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        future = app["appearance_key"](chat, "future-option")
        client.app_set(future, "preserved")
        assert shell.chat_color(client, chat) == ""
        for choice in app["CHAT_COLORS"]:
            shell.set_chat_color(client, chat, choice)
            client.settings.close()
            client.settings = sqlite3.connect(path)
            assert shell.chat_color(client, linked) == choice
            assert shell.chat_color(client, notes) == ""
            assert len(app["mine_stops"](choice)) == 9
        client.app_set(app["appearance_key"](chat, "message-color"), "unsupported")
        assert shell.chat_color(client, chat) == ""
        shell.set_chat_color(client, notes, "pine")
        shell.set_chat_color(client, chat, "")
        assert shell.chat_color(client, chat) == ""
        assert shell.chat_color(client, notes) == "pine"
        assert client.app_get(future) == "preserved"
        client.settings.close()
    print("Chat appearance survives restart, respects thread isolation and preserves other options")


def check_reaction_controls(app):
    from types import SimpleNamespace

    message = {"isMine": False, "reactions": [{"emoji": "👍", "by": ["peer"]}]}
    for entry in (None, object()):
        client = SimpleNamespace(entry=entry, profile={"id": "me"})
        chips = app["Messenger"].reaction_chips(client, message)
        assert chips.get_first_child().get_sensitive() == (entry is not None)


def check_navigation(app):
    from types import SimpleNamespace

    gtk = app["Gtk"]
    for page in (False, True):
        kwargs = {"chevron": True} if page else {}
        action = app["list_row"]("Test", "pencil", action=lambda: None, **kwargs)
        last = action.get_child().get_last_child().get_last_child()
        assert last.has_css_class("list-chevron") == page
        if not page:
            assert last.has_css_class("action-text")

    shell = app["Messenger"]
    for narrow in (True, False):
        client = SimpleNamespace(narrow=narrow, viewer=None, voice_press=None, recording=None, details=gtk.Revealer(),
                                 current={"id": "chat"}, selected="chat", details_open=True)
        client.details.set_child(gtk.Box())
        client.details.set_reveal_child(True)
        client.close_details = lambda: shell.close_details(client)
        shell.go_back(client)
        assert not client.details.get_reveal_child() and not client.details_open
        assert client.selected == "chat"
    print("Back closes Chat info first in both layouts. Only navigation rows show chevrons.")


def check_voice_input(app):
    """Exercise the composer with synthetic gestures. Never load a microphone or native node."""
    import tempfile
    from types import SimpleNamespace
    from unittest.mock import Mock, patch

    gtk = app["Gtk"]
    timers, sent = {}, []

    class Recorder:
        def __init__(self, path, done, level):
            self.duration_ms = 800
            self.done = done
            self.closed = self.finished = False
            self.file = Path(path)
            self.file.write_bytes(b"synthetic")
            level(0.2)

        def finish(self):
            self.finished = True
            return True

        def close(self):
            self.closed = True

    with tempfile.TemporaryDirectory() as directory, patch.object(app["DESKTOP"], "Ringer"), patch.dict(
        app["Messenger"].start_recording.__globals__,
        media_module=lambda: SimpleNamespace(Recorder=Recorder),
        GLib=SimpleNamespace(timeout_add=lambda ms, cb: timers.update({ms: cb}), Error=app["GLib"].Error),
    ):
        client = app["Messenger"]()
        client.window = SimpleNamespace(is_active=lambda: True)
        client.recordings = SimpleNamespace(name=directory)
        client.toast, client.dialog = Mock(), Mock()
        client.send_file = lambda chat, file: sent.append((chat, Path(file)))
        client.selected = "chat"
        bar = client.build_composer({"id": "chat"})

        def press():
            bar.allocate(360, 80, -1, None)
            mic = client.trail_slot.get_first_child()
            controllers = list(mic.observe_controllers())
            click = next(c for c in controllers if isinstance(c, gtk.GestureClick))
            drag = next(c for c in controllers if isinstance(c, gtk.GestureDrag))
            click.emit("pressed", 1, 10, 10)
            assert client.recorder is None
            return click, drag

        def hold():
            click, drag = press()
            timers[350]()
            assert client.rec_hint.get_visible() and client.recorder
            assert click.get_widget() == client.trail_slot.get_first_child()
            return click, drag, client.recorder

        # A short tap or accessible activation requires a separate Send.
        click, drag = press()
        with patch.object(click.get_widget(), "contains", return_value=True):
            click.emit("released", 1, 10, 10)
        timers[350]()
        assert client.recorder and not client.recorder.finished and not client.rec_hint.get_visible()
        client.lead_slot.get_first_child().emit("clicked")
        assert client.recorder is None
        client.trail_slot.get_first_child().get_first_child().emit("clicked")
        assert not client.recorder.finished
        client.trail_slot.get_first_child().emit("clicked")
        assert client.recorder.finished
        client.recorder.done(None)
        assert len(sent) == 1

        click, drag = press()
        drag.emit("drag-update", 52, 0)
        timers[350]()
        assert client.recorder is None
        for reason in ("drag", "cancel", "escape", "focus", "back"):
            click, drag, recorder = hold()
            if reason == "drag":
                drag.emit("drag-update", -52, 0)
            elif reason == "cancel":
                click.emit("cancel", None)
            elif reason == "escape":
                assert client.recording_key(None, app["Gdk"].KEY_Escape)
            elif reason == "back":
                client.go_back()
            else:
                client.recording_focus(SimpleNamespace(is_active=lambda: False), None)
            click.emit("released", 1, 10, 10)
            recorder.done(None)
            assert recorder.closed and not recorder.finished and not recorder.file.exists()

        click, drag, recorder = hold()
        recorder.done("input error")
        assert not client.recording and not recorder.file.exists()
        for reason in ("short", "empty", "stale", "valid"):
            click, drag, recorder = hold()
            client.send()  # Enter must not commit a held gesture.
            assert not recorder.finished
            click.emit("released", 1, 10, 10)
            assert recorder.finished
            if reason == "short":
                recorder.duration_ms = 250
            elif reason == "empty":
                recorder.file.write_bytes(b"")
            elif reason == "stale":
                client.cancel_voice()
            recorder.done(None)
            recorder.done(None)
            if reason != "valid":
                assert not recorder.file.exists() and len(sent) == 1
        assert len(sent) == 2 and sent[-1] == ("chat", recorder.file)
        client.worker.shutdown()
        client.media_worker.shutdown()
    print("Voice tap, explicit Send, hold, release, drag, interrupt, short and stale completion passed")


def main(path):
    app = runpy.run_path(str(path.resolve()), run_name="mycel_qa")
    app["Gtk"].init()
    check_chat_appearance(app)
    check_reaction_controls(app)
    check_navigation(app)
    check_voice_input(app)
    for dpi in (96, 120):
        check_scale(app, dpi)


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_name("mycel-gtk"))
