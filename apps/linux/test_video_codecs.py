"""Local-only GStreamer checks. Run python3 apps/linux/test_video_codecs.py."""

import unittest
from unittest.mock import patch

import mycel_media as media
from mycel_media import Gst


class VideoCodecs(unittest.TestCase):
    def test_units_and_limits(self):
        for name, low, typical, high in (
            ("x264enc", 16, 450, 8000),
            ("openh264enc", 16_000, 450_000, 8_000_000),
        ):
            self.assertEqual(media.encoder_bitrate(name, 0), low)
            self.assertEqual(media.encoder_bitrate(name, 450_000), typical)
            self.assertEqual(media.encoder_bitrate(name, 10_000_000), high)

    def test_selection(self):
        for preferred, fallback in (("x264enc", "openh264enc"), ("avdec_h264", "openh264dec")):
            with patch.object(Gst.ElementFactory, "find", return_value=True):
                self.assertEqual(media.h264_codec(preferred, fallback), preferred)
            with patch.object(Gst.ElementFactory, "find", side_effect=lambda name: name == fallback):
                self.assertEqual(media.h264_codec(preferred, fallback), fallback)
            with patch.object(Gst.ElementFactory, "find", return_value=None):
                with self.assertRaisesRegex(ValueError, "OpenH264"):
                    media.h264_codec(preferred, fallback)

    def test_camera_round_trip(self):
        # Exercise the installed codecs using a synthetic source. Reuse the
        # call's constrained-baseline AVC format without opening a camera.
        decoder = media.h264_codec("avdec_h264", "openh264dec")
        pipeline = Gst.parse_launch(
            "videotestsrc num-buffers=10 ! "
            f"{media.camera_encoding(320, 180, 15, 450_000)} ! "
            f"h264parse ! {decoder} ! videoconvert ! video/x-raw,format=RGBA ! "
            "appsink name=render sync=false"
        )
        try:
            pipeline.set_state(Gst.State.PLAYING)
            sample = pipeline.get_by_name("render").emit("try-pull-sample", 5 * Gst.SECOND)
            self.assertIsNotNone(sample)
            self.assertEqual(sample.get_buffer().get_size(), 320 * 180 * 4)
        finally:
            pipeline.set_state(Gst.State.NULL)


if __name__ == "__main__":
    unittest.main()
