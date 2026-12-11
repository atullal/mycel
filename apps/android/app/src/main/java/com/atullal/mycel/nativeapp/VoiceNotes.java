package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaPlayer;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.Map;

/**
 * Voice notes (DESIGN.md 7.3, revised 2026-12-10): a bare play glyph 14 with a 32 hit area, a
 * dense waveform of 2-wide bars 2 apart, 4 to 28 high, filling the width, the played part in the
 * bubble's colour and the rest in ink at 18 %, and the duration 12/16 ink-2, tabular. The
 * waveform is the note's own loudness, decoded once from the audio file and kept in memory.
 */
final class VoiceNotes {
    private VoiceNotes() {}

    static final class Shape {
        final float[] peaks;
        final long durationMs;

        Shape(float[] peaks, long durationMs) {
            this.peaks = peaks;
            this.durationMs = durationMs;
        }
    }

    private static final Map<String, Shape> shapes = new HashMap<>();
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static MediaPlayer player;
    private static String playing;
    private static Wave playingWave;
    private static ImageView playingGlyph;

    static boolean isVoice(org.json.JSONObject file) {
        return file.optString("mime").startsWith("audio/");
    }

    /** Reads loudness in 96 buckets (RMS of 16-bit PCM). Runs on a worker thread. */
    static Shape decode(String path) {
        synchronized (shapes) {
            Shape known = shapes.get(path);
            if (known != null) return known;
        }
        Shape shape = new Shape(new float[0], 0);
        MediaExtractor ex = new MediaExtractor();
        MediaCodec codec = null;
        try {
            ex.setDataSource(path);
            int track = -1;
            MediaFormat format = null;
            for (int i = 0; i < ex.getTrackCount(); i++) {
                MediaFormat f = ex.getTrackFormat(i);
                if (f.getString(MediaFormat.KEY_MIME).startsWith("audio/")) {
                    track = i;
                    format = f;
                    break;
                }
            }
            if (track < 0) return shape;
            ex.selectTrack(track);
            long duration = format.containsKey(MediaFormat.KEY_DURATION) ? format.getLong(MediaFormat.KEY_DURATION) / 1000 : 0;
            codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME));
            codec.configure(format, null, null, 0);
            codec.start();
            java.util.ArrayList<Float> blocks = new java.util.ArrayList<>();
            double sum = 0;
            int n = 0, per = 1024;
            boolean inputDone = false, outputDone = false;
            MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
            while (!outputDone) {
                if (!inputDone) {
                    int in = codec.dequeueInputBuffer(10_000);
                    if (in >= 0) {
                        ByteBuffer buf = codec.getInputBuffer(in);
                        int size = ex.readSampleData(buf, 0);
                        if (size < 0) {
                            codec.queueInputBuffer(in, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                            inputDone = true;
                        } else {
                            codec.queueInputBuffer(in, 0, size, ex.getSampleTime(), 0);
                            ex.advance();
                        }
                    }
                }
                int out = codec.dequeueOutputBuffer(info, 10_000);
                if (out >= 0) {
                    ByteBuffer buf = codec.getOutputBuffer(out);
                    if (buf != null && info.size > 0) {
                        buf.position(info.offset);
                        buf.limit(info.offset + info.size);
                        java.nio.ShortBuffer pcm = buf.order(ByteOrder.LITTLE_ENDIAN).asShortBuffer();
                        while (pcm.hasRemaining()) {
                            float s = pcm.get() / 32768f;
                            sum += s * s;
                            if (++n == per) {
                                blocks.add((float) Math.sqrt(sum / n));
                                sum = 0;
                                n = 0;
                            }
                        }
                    }
                    codec.releaseOutputBuffer(out, false);
                    if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) outputDone = true;
                }
            }
            int buckets = 96;
            float[] peaks = new float[buckets];
            float max = 1e-6f;
            for (int b = 0; b < buckets && !blocks.isEmpty(); b++) {
                int from = b * blocks.size() / buckets, to = Math.max(from + 1, (b + 1) * blocks.size() / buckets);
                float m = 0;
                for (int i = from; i < to && i < blocks.size(); i++) m = Math.max(m, blocks.get(i));
                peaks[b] = m;
                max = Math.max(max, m);
            }
            for (int b = 0; b < buckets; b++) peaks[b] = (float) Math.sqrt(peaks[b] / max);
            shape = new Shape(peaks, duration);
        } catch (Exception ignored) {
            // An unreadable file keeps a flat waveform; the note still plays if the player can.
        } finally {
            if (codec != null) {
                try {
                    codec.stop();
                } catch (Exception ignored) {
                }
                codec.release();
            }
            ex.release();
        }
        synchronized (shapes) {
            shapes.put(path, shape);
        }
        return shape;
    }

    /** The waveform: 2 wide, 2 apart, radius 1, 4 to 28 high, played part in the bubble's colour. */
    static final class Wave extends View {
        private float[] peaks = new float[0];
        private float progress;
        private final int played, rest;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF bar = new RectF();

        Wave(Context c, int played, int rest) {
            super(c);
            this.played = played;
            this.rest = rest;
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void setPeaks(float[] p) {
            peaks = p;
            invalidate();
        }

        void setProgress(float p) {
            progress = p;
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float d = getResources().getDisplayMetrics().density;
            float w = 2 * d, step = 4 * d, min = 4 * d, max = 28 * d, mid = getHeight() / 2f;
            int count = (int) ((getWidth() + 2 * d) / step);
            if (count <= 0) return;
            float start = (getWidth() - (count * step - 2 * d)) / 2f;
            for (int i = 0; i < count; i++) {
                float v = 0;
                if (peaks.length > 0) {
                    int from = i * peaks.length / count, to = Math.max(from + 1, (i + 1) * peaks.length / count);
                    for (int k = from; k < to && k < peaks.length; k++) v = Math.max(v, peaks[k]);
                }
                float h = min + (max - min) * v;
                float x = start + i * step;
                paint.setColor((i + 0.5f) / count <= progress ? played : rest);
                bar.set(x, mid - h / 2, x + w, mid + h / 2);
                canvas.drawRoundRect(bar, d, d, paint);
            }
        }
    }

    /**
     * The voice-note content inside a bubble: play, waveform, duration. accent is the bubble's
     * colour (accent on theirs and mine, the sender's tone on a group tint).
     */
    static LinearLayout view(Context c, org.json.JSONObject file, int accent, Runnable onLongPress) {
        LinearLayout line = MycelUi.row(c);
        FrameLayout hit = new FrameLayout(c);
        ImageView play = MycelUi.glyph(c, R.drawable.ic_play, 14, accent);
        hit.addView(play, new FrameLayout.LayoutParams(MycelUi.dp(c, 14), MycelUi.dp(c, 14), Gravity.CENTER));
        hit.setContentDescription("Play voice note");
        line.addView(hit, new LinearLayout.LayoutParams(MycelUi.dp(c, 32), MycelUi.dp(c, 32)));
        Wave wave = new Wave(c, accent, MycelUi.color(c, R.color.mycel_waveform_rest));
        LinearLayout.LayoutParams waveAt = new LinearLayout.LayoutParams(0, MycelUi.dp(c, 28), 1);
        waveAt.leftMargin = MycelUi.dp(c, 6);
        line.addView(wave, waveAt);
        TextView length =
                MycelUi.tabular(
                        MycelUi.text(c, "0:00", MycelUi.Type.BUBBLE_META, MycelUi.color(c, R.color.mycel_ink_2)));
        LinearLayout.LayoutParams lengthAt = new LinearLayout.LayoutParams(-2, -2);
        lengthAt.leftMargin = MycelUi.dp(c, 6);
        line.addView(length, lengthAt);
        String path = file.isNull("localPath") ? null : file.optString("localPath");
        if (path != null) {
            Core.worker.execute(
                    () -> {
                        Shape s = decode(path);
                        main.post(
                                () -> {
                                    wave.setPeaks(s.peaks);
                                    length.setText(MycelUi.duration(s.durationMs));
                                    line.setContentDescription("Voice note, " + MycelUi.duration(s.durationMs));
                                });
                    });
            if (path.equals(playing)) {
                playingWave = wave;
                playingGlyph = play;
                play.setImageResource(R.drawable.ic_pause);
            }
            hit.setOnClickListener(v -> toggle(path, wave, play));
        }
        if (onLongPress != null)
            line.setOnLongClickListener(
                    v -> {
                        onLongPress.run();
                        return true;
                    });
        return line;
    }

    private static final Runnable tick =
            new Runnable() {
                @Override
                public void run() {
                    if (player == null || playingWave == null) return;
                    try {
                        int d = player.getDuration();
                        if (d > 0) playingWave.setProgress(player.getCurrentPosition() / (float) d);
                    } catch (IllegalStateException ignored) {
                    }
                    main.postDelayed(this, 50);
                }
            };

    private static void toggle(String path, Wave wave, ImageView glyph) {
        if (path.equals(playing) && player != null) {
            if (player.isPlaying()) {
                player.pause();
                glyph.setImageResource(R.drawable.ic_play);
                main.removeCallbacks(tick);
            } else {
                player.start();
                glyph.setImageResource(R.drawable.ic_pause);
                main.post(tick);
            }
            return;
        }
        stop();
        MediaPlayer p = new MediaPlayer();
        try {
            p.setDataSource(path);
            p.setOnPreparedListener(
                    x -> {
                        if (player != x) return;
                        x.start();
                        main.post(tick);
                    });
            p.setOnCompletionListener(x -> stop());
            p.prepareAsync();
        } catch (Exception e) {
            p.release();
            return;
        }
        player = p;
        playing = path;
        playingWave = wave;
        playingGlyph = glyph;
        glyph.setImageResource(R.drawable.ic_pause);
    }

    static void stop() {
        main.removeCallbacks(tick);
        if (player != null) {
            player.release();
            player = null;
        }
        if (playingWave != null) playingWave.setProgress(0);
        if (playingGlyph != null) playingGlyph.setImageResource(R.drawable.ic_play);
        playing = null;
        playingWave = null;
        playingGlyph = null;
    }
}
