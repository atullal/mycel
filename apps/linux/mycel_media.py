"""GTK call video, voice recording and voice-note waveforms using GStreamer and the binary Mycel bridge."""

import ctypes
import struct
import threading
import time

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gst", "1.0")
gi.require_version("GstVideo", "1.0")
gi.require_version("GstApp", "1.0")
from gi.repository import Gdk, GLib, Gst, GstApp, GstVideo, Gtk

Gst.init(None)
HEADER = struct.Struct("<BBBB32sIQHHH")


def contents(buffer):
    return buffer.extract_dup(0, buffer.get_size())


def waveform(path, count=96):
    """Peaks (0-1, count of them) and duration in seconds of an audio file, decoded
    with GStreamer. Runs off the main thread; the voice note draws its bars from it."""
    pipeline = Gst.parse_launch(
        "filesrc name=src ! decodebin ! audioconvert ! audioresample "
        "! audio/x-raw,format=S16LE,channels=1,rate=8000 ! appsink name=sink sync=false"
    )
    pipeline.get_by_name("src").set_property("location", path)
    sink = pipeline.get_by_name("sink")
    pipeline.set_state(Gst.State.PLAYING)
    samples = bytearray()
    try:
        while True:
            sample = sink.emit("pull-sample")
            if sample is None:
                break
            samples += contents(sample.get_buffer())
            if len(samples) > 8000 * 2 * 60 * 20:
                break
    finally:
        pipeline.set_state(Gst.State.NULL)
    values = struct.unpack("<%dh" % (len(samples) // 2), bytes(samples[: len(samples) // 2 * 2]))
    seconds = len(values) / 8000
    if not values:
        return [], 0
    size = max(1, len(values) // count)
    peaks = [max(abs(v) for v in values[i : i + size]) / 32768 for i in range(0, size * count, size) if values[i : i + size]]
    top = max(peaks) or 1
    return [min(1.0, (p / top) ** 0.8) for p in peaks], seconds


class Recorder:
    def __init__(self, filename, finished, level=None):
        self.pipeline = Gst.parse_launch(
            "autoaudiosrc ! level name=level interval=100000000 post-messages=true "
            "! audioconvert ! audioresample ! opusenc ! oggmux ! filesink name=file"
        )
        self.pipeline.get_by_name("file").set_property("location", filename)
        self.finished = finished
        self.level = level
        self.duration_ms = 0
        self.bus = self.pipeline.get_bus()
        self.bus.add_signal_watch()
        self.handler = self.bus.connect("message", self.on_message)
        if self.pipeline.set_state(Gst.State.PLAYING) == Gst.StateChangeReturn.FAILURE:
            self.close(wait=False)
            raise ValueError("The microphone could not start.")

    def on_message(self, _, message):
        if message.type == Gst.MessageType.ELEMENT and self.level:
            structure = message.get_structure()
            if structure and structure.get_name() == "level":
                duration = structure.get_value("duration")
                if duration and 0 < duration <= Gst.SECOND:
                    self.duration_ms += duration / Gst.MSECOND
                rms = structure.get_value("rms")
                if rms:
                    # dBFS to 0-1 over the last 50 dB.
                    self.level(max(0.0, min(1.0, (rms[0] + 50) / 50)))
            return
        if message.type in (Gst.MessageType.ERROR, Gst.MessageType.EOS):
            error = message.parse_error()[0].message if message.type == Gst.MessageType.ERROR else None
            self.close()
            self.finished(error)

    def finish(self):
        return bool(self.handler and self.pipeline.send_event(Gst.Event.new_eos()))

    def close(self, wait=True):
        if self.handler:
            self.bus.disconnect(self.handler)
            self.bus.remove_signal_watch()
            self.handler = None
        if wait:
            self.pipeline.set_state(Gst.State.NULL)
        else:
            # A source that failed to start can block its own teardown; never on the UI thread.
            threading.Thread(target=self.pipeline.set_state, args=(Gst.State.NULL,), daemon=True).start()


def h264_codec(preferred, fallback):
    for name in (preferred, fallback):
        if Gst.ElementFactory.find(name):
            return name
    raise ValueError("Install a GStreamer H.264 codec, such as OpenH264, to use video calls.")


def encoder_bitrate(codec, bits_per_second):
    # x264enc expects kilobits per second. OpenH264 expects bits per second.
    bits = max(16_000, min(8_000_000, bits_per_second))
    return bits // 1000 if codec == "x264enc" else bits


def camera_encoding(width, height, fps, bitrate):
    codec = h264_codec("x264enc", "openh264enc")
    options = (
        f"tune=zerolatency speed-preset=ultrafast key-int-max={fps * 2}"
        if codec == "x264enc"
        else f"rate-control=bitrate enable-frame-skip=true gop-size={fps * 2}"
    )
    return (
        f"video/x-raw,format=I420,width={width},height={height},framerate={fps}/1 ! "
        f"{codec} name=encoder {options} bitrate={encoder_bitrate(codec, bitrate)} ! "
        "h264parse ! video/x-h264,profile=constrained-baseline,stream-format=avc,alignment=au"
    )


class Video:
    def __init__(self, node, call, parent, closed):
        self.node, self.call, self.closed = node, call, closed
        self.decoder = h264_codec("avdec_h264", "openh264dec")
        self.cid = call.encode()
        self.readers = {}
        self.capture = self.want = None
        self.number = self.next_targets = 0
        self.window = Gtk.Window(
            title="Call video", transient_for=parent, default_width=520, default_height=350
        )
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self.tiles = Gtk.FlowBox(selection_mode=Gtk.SelectionMode.NONE, homogeneous=True, vexpand=True)
        box.append(self.tiles)
        self.status = Gtk.Label(label="Waiting for video")
        box.append(self.status)
        self.toggle = Gtk.ToggleButton(label="Camera")
        self.toggle.connect("toggled", self.camera)
        box.append(self.toggle)
        self.window.set_child(box)
        self.window.connect("close-request", self.stop)
        node.call("native_video_subscribe", call=call)
        node.call("video_keyframe", call=call, source="remote")
        self.timer = GLib.timeout_add(30, self.tick)
        self.window.present()

    def camera(self, button):
        enabled = button.get_active()
        try:
            self.node.call("set_camera", call=self.call, on=enabled)
            if enabled:
                self.start_capture(640, 360, 15, 450000)
            else:
                self.end_capture()
        except Exception as error:
            self.status.set_text(str(error))
            if enabled:
                button.set_active(False)

    def start_capture(self, width, height, fps, bitrate):
        self.end_capture()
        self.capture = Gst.parse_launch(
            "autovideosrc ! videoconvert ! videoscale ! videorate ! "
            f"{camera_encoding(width, height, fps, bitrate)} ! "
            "appsink name=encoded max-buffers=3 drop=true sync=false"
        )
        if self.capture.set_state(Gst.State.PLAYING) == Gst.StateChangeReturn.FAILURE:
            raise ValueError("The camera could not start.")
        self.want = (width, height, fps)

    def end_capture(self):
        if self.capture:
            self.capture.set_state(Gst.State.NULL)
        self.capture = self.want = None

    def send_camera(self):
        message = self.capture.get_bus().pop_filtered(Gst.MessageType.ERROR)
        if message:
            raise ValueError(message.parse_error()[0].message)
        if time.monotonic() >= self.next_targets:
            self.next_targets = time.monotonic() + 0.3
            target = self.node.call("video_targets", call=self.call)
            if target and all(target.get(k) for k in ("width", "height", "fps", "bitrate")):
                shape = (
                    max(16, min(1920, target["width"])),
                    max(16, min(1080, target["height"])),
                    max(1, min(60, target["fps"])),
                )
                if shape != self.want:
                    self.start_capture(*shape, target["bitrate"])
                encoder = self.capture.get_by_name("encoder")
                encoder.set_property("bitrate", encoder_bitrate(encoder.get_factory().get_name(), target["bitrate"]))
                if target["keyframe"]:
                    encoder.get_static_pad("src").send_event(
                        GstVideo.video_event_new_upstream_force_key_unit(Gst.CLOCK_TIME_NONE, True, 0)
                    )
        sink = self.capture.get_by_name("encoded")
        for _ in range(3):
            sample = sink.emit("try-pull-sample", 0)
            if not sample:
                break
            buffer = sample.get_buffer()
            caps = sample.get_caps().get_structure(0)
            key = not buffer.has_flags(Gst.BufferFlags.DELTA_UNIT)
            codec = caps.get_value("codec_data") if key else None
            config = contents(codec) if codec else b""
            packet = (
                HEADER.pack(
                    1,
                    1,
                    int(key),
                    0,
                    bytes(32),
                    self.number & 0xFFFFFFFF,
                    time.time_ns() // 1000,
                    caps.get_value("width"),
                    caps.get_value("height"),
                    len(config),
                )
                + config
                + contents(buffer)
            )
            self.node.lib.mycel_native_video_push(
                self.node.handle, self.cid, packet, len(packet), self.number
            )
            self.number += 1

    def frame(self, packet):
        if len(packet) <= HEADER.size:
            return
        version, source, flags, _, peer, seq, _, width, height, length = HEADER.unpack_from(packet)
        if (
            version != 1
            or source not in (0, 1)
            or not 0 < width <= 4096
            or not 0 < height <= 4096
            or HEADER.size + length >= len(packet)
        ):
            return
        ident = (source, peer)
        key = bool(flags & 1)
        item = self.readers.get(ident)
        if not item:
            if not key or not length or len(self.readers) >= 16:
                return
            pipeline = Gst.parse_launch(
                f"appsrc name=input format=time is-live=true do-timestamp=true ! h264parse ! {self.decoder} ! "
                "videoconvert ! videoscale ! video/x-raw,format=RGBA,width=320,height=180,pixel-aspect-ratio=1/1 ! appsink name=render sync=false drop=true max-buffers=1"
            )
            picture = Gtk.Picture()
            picture.set_size_request(200, 120)
            picture.set_alternative_text("Your camera" if source else "Participant video")
            self.tiles.append(picture)
            item = self.readers[ident] = [pipeline, picture, None, None, False]
            pipeline.set_state(Gst.State.PLAYING)
        pipeline, picture, previous, last, waiting = item
        if last is not None and (last + 1) & 0xFFFFFFFF != seq and not key:
            waiting = True
        item[3], item[4] = seq, waiting and not key
        if item[4]:
            if time.monotonic() >= getattr(self, "next_key", 0):
                self.next_key = time.monotonic() + 1
                self.node.call("video_keyframe", call=self.call, source="remote" if not source else "local")
            return
        appsrc = pipeline.get_by_name("input")
        cfg = packet[HEADER.size : HEADER.size + length]
        if key and cfg and cfg != previous:
            # Caps parser accepts the exact AVCDecoderConfigurationRecord as a buffer.
            caps = Gst.Caps.from_string(
                f"video/x-h264,alignment=au,stream-format=avc,codec_data=(buffer){cfg.hex()}"
            )
            appsrc.set_property("caps", caps)
            item[2] = cfg
        appsrc.emit("push-buffer", Gst.Buffer.new_wrapped(packet[HEADER.size + length :]))

    def tick(self):
        if self.capture:
            try:
                self.send_camera()
            except Exception as error:
                self.toggle.set_active(False)
                self.status.set_text(str(error))
        for _ in range(16):
            size = ctypes.c_size_t()
            pointer = self.node.lib.mycel_native_video_next(self.node.handle, self.cid, ctypes.byref(size))
            if not pointer:
                break
            try:
                self.frame(ctypes.string_at(pointer, size.value))
            finally:
                self.node.lib.mycel_native_video_free(pointer, size)
        for pipeline, picture, *_ in self.readers.values():
            sample = pipeline.get_by_name("render").emit("try-pull-sample", 0)
            if sample:
                data = contents(sample.get_buffer())
                picture.set_paintable(
                    Gdk.MemoryTexture.new(320, 180, Gdk.MemoryFormat.R8G8B8A8, GLib.Bytes.new(data), 1280)
                )
                self.status.set_text("")
        return True

    def stop(self, *_):
        GLib.source_remove(self.timer)
        self.end_capture()
        try:
            self.node.call("set_camera", call=self.call, on=False)
        except ValueError:
            pass
        self.node.call("native_video_unsubscribe", call=self.call)
        for pipeline, *_ in self.readers.values():
            pipeline.set_state(Gst.State.NULL)
        self.closed()
        return False


class Photo:
    """Preview the camera through GTK; only the frame chosen with the shutter is saved."""

    def __init__(self, parent, path, picked, error):
        self.path, self.picked, self.error = path, picked, error
        self.frame = None
        self.pipeline = Gst.parse_launch(
            "autovideosrc ! videoconvert ! videoscale ! "
            "video/x-raw,width=960,height=540 ! jpegenc quality=88 ! appsink name=photo max-buffers=1 drop=true sync=false"
        )
        self.window = Gtk.Window(title="Take a photo", transient_for=parent, modal=True)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.picture = Gtk.Picture()
        self.picture.set_size_request(400, 225)
        box.append(self.picture)
        self.capture = Gtk.Button(label="Use photo", sensitive=False)
        self.capture.connect("clicked", self.choose)
        box.append(self.capture)
        self.window.set_child(box)
        self.window.connect("close-request", self.close)
        if self.pipeline.set_state(Gst.State.PLAYING) == Gst.StateChangeReturn.FAILURE:
            self.pipeline.set_state(Gst.State.NULL)
            raise ValueError("Choose an available camera.")
        self.timer = GLib.timeout_add(100, self.preview)
        self.window.present()

    def preview(self):
        message = self.pipeline.get_bus().pop_filtered(Gst.MessageType.ERROR)
        if message:
            self.window.close()
            self.error(message.parse_error()[0].message)
            return False
        sample = self.pipeline.get_by_name("photo").emit("try-pull-sample", 0)
        if sample:
            self.frame = contents(sample.get_buffer())
            self.picture.set_paintable(Gdk.Texture.new_from_bytes(GLib.Bytes.new(self.frame)))
            self.capture.set_sensitive(True)
        return True

    def choose(self, _):
        if self.frame:
            self.path.write_bytes(self.frame)
            self.picked()
        self.window.close()

    def close(self, *_):
        GLib.source_remove(self.timer)
        self.pipeline.set_state(Gst.State.NULL)
        return False
