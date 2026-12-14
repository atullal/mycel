package com.atullal.mycel.nativeapp;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaPlayer;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONObject;

import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Voice messages and audio files (DESIGN.md 7.3). A voice message is a bare play glyph 14 in a
 * 48 hit area, a dense waveform of 2-wide bars 2 apart, 4 to 28 high, filling the width (the
 * played part in the bubble's colour), and the duration in the timer role. The waveform is the
 * message's own loudness, decoded once and kept in memory. One message plays at a time, as
 * speech, with audio focus; unplugging headphones or another app taking focus pauses it.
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

    /** What a bound view shows of the player. */
    private interface Binding {
        void show(boolean playing, long positionMs, long durationMs);
    }

    private static final Map<String, Shape> shapes = new HashMap<>();
    /** Where each message was left, so a paused or seeked message resumes there. */
    private static final Map<String, Long> positions = new HashMap<>();
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final ExecutorService decoder = Executors.newSingleThreadExecutor();
    private static MediaPlayer player;
    private static String playing;
    private static boolean speech;
    private static boolean pausedByFocus;
    private static WeakReference<Binding> bound = new WeakReference<>(null);
    private static AudioManager audio;
    private static AudioFocusRequest focus;
    private static Context app;
    private static boolean noisyRegistered;

    /** Extensions of music and other audio files, shown as a file rather than a voice message. */
    private static final String[] MUSIC = {
        ".mp3", ".wav", ".flac", ".aif", ".aiff", ".wma", ".mid", ".midi", ".alac", ".ape"
    };

    /** A voice message: audio that isn't a music file someone attached. */
    static boolean isVoice(JSONObject file) {
        return file.optString("mime").startsWith("audio/") && !isMusic(file);
    }

    /** An audio attachment that plays inline as a file (see {@link #audioFile}). */
    static boolean isAudioFile(JSONObject file) {
        return file.optString("mime").startsWith("audio/") && isMusic(file);
    }

    private static boolean isMusic(JSONObject file) {
        String name = file.optString("name").toLowerCase(Locale.ROOT);
        for (String ext : MUSIC) if (name.endsWith(ext)) return true;
        return false;
    }

    private static String localPath(JSONObject file) {
        String path = file.isNull("localPath") ? null : file.optString("localPath", null);
        return path == null || path.isEmpty() ? null : path;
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

    /** The waveform: 2 wide, 2 apart, radius 1, 4 to 28 high; it fills from the start edge. */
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
            boolean rtl = getLayoutDirection() == LAYOUT_DIRECTION_RTL;
            float start = (getWidth() - (count * step - 2 * d)) / 2f;
            for (int i = 0; i < count; i++) {
                float v = 0;
                if (peaks.length > 0) {
                    int from = i * peaks.length / count, to = Math.max(from + 1, (i + 1) * peaks.length / count);
                    for (int k = from; k < to && k < peaks.length; k++) v = Math.max(v, peaks[k]);
                }
                float h = min + (max - min) * v;
                int slot = rtl ? count - 1 - i : i;
                float x = start + slot * step;
                paint.setColor((i + 0.5f) / count <= progress ? played : rest);
                bar.set(x, mid - h / 2, x + w, mid + h / 2);
                canvas.drawRoundRect(bar, d, d, paint);
            }
        }
    }

    /** Kept for tinted group bubbles, whose played colour is the sender's tone. */
    static LinearLayout view(Context c, JSONObject file, int accent, Runnable onLongPress) {
        return voice(
                c,
                file,
                accent,
                MycelUi.color(c, R.color.mycel_waveform_rest),
                MycelUi.color(c, R.color.mycel_ink_2),
                onLongPress);
    }

    /** A voice message inside your bubble (mine) or someone's. */
    static LinearLayout view(Context c, JSONObject file, boolean mine, Runnable onLongPress) {
        return mine
                ? voice(
                        c,
                        file,
                        MycelUi.color(c, R.color.mycel_mine_ink),
                        MycelUi.color(c, R.color.mycel_mine_wave_rest),
                        MycelUi.color(c, R.color.mycel_mine_meta),
                        onLongPress)
                : view(c, file, MycelUi.color(c, R.color.mycel_accent), onLongPress);
    }

    /**
     * One element for screen readers, "Voice message, 0:40", whose value is "0:12 of 0:40" and
     * which seeks 5 s at a time with the scroll actions; its button reads Play or Pause.
     */
    private static LinearLayout voice(
            Context c, JSONObject file, int played, int rest, int meta, Runnable onLongPress) {
        LinearLayout line = MycelUi.row(c);
        line.setGravity(Gravity.CENTER_VERTICAL);
        ImageView glyph = MycelUi.glyph(c, R.drawable.ic_play, 14, played);
        FrameLayout hit = playButton(c, glyph);
        line.addView(hit, new LinearLayout.LayoutParams(MycelUi.dp(c, 48), MycelUi.dp(c, 48)));
        Wave wave = new Wave(c, played, rest);
        LinearLayout.LayoutParams waveAt = new LinearLayout.LayoutParams(0, MycelUi.dp(c, 28), 1);
        line.addView(wave, waveAt);
        TextView length = MycelUi.tabular(MycelUi.text(c, "0:00", MycelUi.Type.TIMER, meta));
        length.setTextAlignment(View.TEXT_ALIGNMENT_VIEW_END);
        length.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams lengthAt = new LinearLayout.LayoutParams(-2, -2);
        lengthAt.setMarginStart(MycelUi.dp(c, 8));
        line.addView(length, lengthAt);

        String path = localPath(file);
        long[] total = {0};
        Binding binding =
                (on, at, duration) -> {
                    if (duration > 0) total[0] = duration;
                    wave.setProgress(total[0] > 0 ? Math.min(1f, at / (float) total[0]) : 0);
                    glyph.setImageResource(on ? R.drawable.ic_pause : R.drawable.ic_play);
                    hit.setContentDescription(c.getString(on ? R.string.media_pause_voice : R.string.media_play_voice));
                    length.setText(MycelUi.duration(on || at > 0 ? at : total[0]));
                    describe(line, c.getString(R.string.media_voice_message, MycelUi.duration(total[0])), at, total[0]);
                };
        line.setTag(R.id.media_player_binding, binding);
        hit.setTag(R.id.media_player_binding, binding);
        binding.show(false, 0, 0);
        line.setFocusable(true);
        line.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        if (path != null) {
            decoder.execute(
                    () -> {
                        Shape s = decode(path);
                        main.post(
                                () -> {
                                    wave.setPeaks(s.peaks);
                                    total[0] = s.durationMs;
                                    long at = savedPosition(path);
                                    binding.show(path.equals(playing) && isPlaying(), at, s.durationMs);
                                });
                    });
            if (path.equals(playing)) bound = new WeakReference<>(binding);
            hit.setOnClickListener(v -> toggle(c, path, binding, true));
            seekable(line, path, binding, total);
        } else {
            MycelUi.enable(hit, false);
        }
        longPress(line, onLongPress);
        longPress(hit, onLongPress);
        return line;
    }

    /**
     * An audio file that isn't a voice message: a 40 tile with play, the file name (preview, 500,
     * middle-truncated) and "Audio · 3:20" or, while it plays, "0:12 of 3:20".
     */
    static LinearLayout audioFile(Context c, JSONObject file, boolean mine, Runnable onLongPress) {
        int ink = MycelUi.color(c, mine ? R.color.mycel_mine_ink : R.color.mycel_ink);
        int detailInk = MycelUi.color(c, mine ? R.color.mycel_mine_meta : R.color.mycel_ink_3);
        int glyphInk = MycelUi.color(c, mine ? R.color.mycel_mine_ink : R.color.mycel_accent);
        int tileFill =
                mine
                        ? MycelUi.alpha(MycelUi.color(c, R.color.mycel_mine_ink), 0.18f)
                        : MycelUi.color(c, R.color.mycel_surface_2);
        LinearLayout row = MycelUi.row(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        ImageView glyph = MycelUi.glyph(c, R.drawable.ic_play, 20, glyphInk);
        FrameLayout hit = new FrameLayout(c);
        FrameLayout tile = new FrameLayout(c);
        tile.setBackground(MycelUi.round(tileFill, MycelUi.dp(c, 8)));
        tile.addView(glyph, new FrameLayout.LayoutParams(MycelUi.dp(c, 20), MycelUi.dp(c, 20), Gravity.CENTER));
        hit.addView(tile, new FrameLayout.LayoutParams(MycelUi.dp(c, 40), MycelUi.dp(c, 40), Gravity.CENTER));
        hit.setClickable(true);
        MycelUi.focusable(hit);
        hit.setForeground(MycelUi.focusOnly(c, false));
        hit.setAccessibilityDelegate(buttonRole());
        row.addView(hit, new LinearLayout.LayoutParams(MycelUi.dp(c, 48), MycelUi.dp(c, 48)));
        LinearLayout text = MycelUi.column(c);
        String name = file.optString("name", "Audio");
        TextView title = MycelUi.text(c, name, MycelUi.Type.PREVIEW, ink);
        title.setTypeface(MycelUi.medium(c));
        title.setSingleLine(true);
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        text.addView(title, new LinearLayout.LayoutParams(-1, -2));
        TextView detail = MycelUi.tabular(MycelUi.text(c, "", MycelUi.Type.META, detailInk));
        text.addView(detail, new LinearLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams textAt = new LinearLayout.LayoutParams(0, -2, 1);
        textAt.setMarginStart(MycelUi.dp(c, 8));
        row.addView(text, textAt);
        title.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        detail.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);

        String path = localPath(file);
        String size = android.text.format.Formatter.formatShortFileSize(c, file.optLong("size"));
        long[] total = {0};
        Binding binding =
                (on, at, duration) -> {
                    if (duration > 0) total[0] = duration;
                    String length = total[0] > 0 ? MycelUi.duration(total[0]) : size;
                    detail.setText(
                            on || at > 0
                                    ? c.getString(R.string.media_position_of, MycelUi.duration(at), MycelUi.duration(total[0]))
                                    : c.getString(R.string.media_audio_detail, length));
                    glyph.setImageResource(on ? R.drawable.ic_pause : R.drawable.ic_play);
                    hit.setContentDescription(c.getString(on ? R.string.media_pause_audio : R.string.media_play_audio, name));
                    describe(row, c.getString(R.string.media_audio_file, name, length), at, total[0]);
                };
        binding.show(false, 0, 0);
        row.setFocusable(true);
        row.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        if (path != null) {
            decoder.execute(
                    () -> {
                        long duration = durationOf(path);
                        main.post(() -> binding.show(path.equals(playing) && isPlaying(), savedPosition(path), duration));
                    });
            if (path.equals(playing)) bound = new WeakReference<>(binding);
            hit.setOnClickListener(v -> toggle(c, path, binding, false));
            seekable(row, path, binding, total);
        } else {
            MycelUi.enable(hit, false);
        }
        row.setTag(R.id.media_player_binding, binding);
        longPress(row, onLongPress);
        longPress(hit, onLongPress);
        return row;
    }

    private static FrameLayout playButton(Context c, ImageView glyph) {
        FrameLayout hit = new FrameLayout(c);
        hit.addView(glyph, new FrameLayout.LayoutParams(MycelUi.dp(c, 14), MycelUi.dp(c, 14), Gravity.CENTER));
        hit.setClickable(true);
        MycelUi.focusable(hit);
        hit.setForeground(MycelUi.focusOnly(c, true));
        hit.setAccessibilityDelegate(buttonRole());
        return hit;
    }

    private static View.AccessibilityDelegate buttonRole() {
        return new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(View host, AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName(android.widget.Button.class.getName());
            }
        };
    }

    private static void longPress(View v, Runnable run) {
        if (run == null) return;
        v.setOnLongClickListener(
                x -> {
                    run.run();
                    return true;
                });
    }

    /** The element's name and value, "0:12 of 0:40", as a range for screen readers. */
    private static void describe(View v, String name, long at, long total) {
        v.setContentDescription(name);
        if (Build.VERSION.SDK_INT >= 30)
            v.setStateDescription(
                    total > 0 && at > 0
                            ? v.getContext().getString(R.string.media_position_of, MycelUi.duration(at), MycelUi.duration(total))
                            : null);
    }

    /** Scroll forward and back seek 5 s, as TalkBack's volume keys and swipe up and down do. */
    private static void seekable(View v, String path, Binding binding, long[] total) {
        v.setAccessibilityDelegate(
                new View.AccessibilityDelegate() {
                    @Override
                    public void onInitializeAccessibilityNodeInfo(View host, AccessibilityNodeInfo info) {
                        super.onInitializeAccessibilityNodeInfo(host, info);
                        info.setClassName(android.widget.SeekBar.class.getName());
                        if (total[0] <= 0) return;
                        info.setRangeInfo(
                                AccessibilityNodeInfo.RangeInfo.obtain(
                                        AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_INT, 0, total[0] / 1000f, savedPosition(path) / 1000f));
                        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD);
                        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD);
                    }

                    @Override
                    public boolean performAccessibilityAction(View host, int action, Bundle args) {
                        if (action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD || action == AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) {
                            long step = action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD ? 5000 : -5000;
                            long to = Math.max(0, Math.min(total[0], savedPosition(path) + step));
                            seek(path, to, binding, total[0]);
                            host.sendAccessibilityEvent(AccessibilityEvent.TYPE_VIEW_SELECTED);
                            return true;
                        }
                        return super.performAccessibilityAction(host, action, args);
                    }
                });
    }

    private static long savedPosition(String path) {
        if (path.equals(playing) && player != null) {
            try {
                return player.getCurrentPosition();
            } catch (IllegalStateException ignored) {
                // Still preparing: the saved position stands.
            }
        }
        Long at = positions.get(path);
        return at == null ? 0 : at;
    }

    private static void seek(String path, long to, Binding binding, long total) {
        positions.put(path, to);
        if (path.equals(playing) && player != null) {
            try {
                player.seekTo((int) to);
            } catch (IllegalStateException ignored) {
                // Preparing: onPrepared seeks to the saved position.
            }
        }
        binding.show(path.equals(playing) && isPlaying(), to, total);
    }

    private static boolean isPlaying() {
        try {
            return player != null && player.isPlaying();
        } catch (IllegalStateException e) {
            return false;
        }
    }

    private static long durationOf(String path) {
        android.media.MediaMetadataRetriever r = new android.media.MediaMetadataRetriever();
        try {
            r.setDataSource(path);
            String d = r.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION);
            return d == null ? 0 : Long.parseLong(d);
        } catch (RuntimeException e) {
            return 0;
        } finally {
            try {
                r.release();
            } catch (java.io.IOException | RuntimeException ignored) {
                // Nothing to release.
            }
        }
    }

    private static final Runnable tick =
            new Runnable() {
                @Override
                public void run() {
                    Binding b = bound.get();
                    if (player == null) return;
                    if (b != null) {
                        try {
                            b.show(player.isPlaying(), player.getCurrentPosition(), player.getDuration());
                        } catch (IllegalStateException ignored) {
                            // Between states; the next tick catches up.
                        }
                    }
                    main.postDelayed(this, 50);
                }
            };

    private static final AudioManager.OnAudioFocusChangeListener focusChange =
            change -> {
                if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                    if (isPlaying()) {
                        pause();
                        pausedByFocus = change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT;
                    }
                } else if (change == AudioManager.AUDIOFOCUS_GAIN && pausedByFocus) {
                    pausedByFocus = false;
                    resume();
                }
            };

    /** Headphones unplugged or a Bluetooth headset gone: pause rather than play out loud. */
    private static final BroadcastReceiver noisy =
            new BroadcastReceiver() {
                @Override
                public void onReceive(Context context, Intent intent) {
                    if (AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(intent.getAction()) && isPlaying()) pause();
                }
            };

    private static AudioAttributes attributes() {
        return new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(speech ? AudioAttributes.CONTENT_TYPE_SPEECH : AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
    }

    private static boolean takeFocus() {
        focus =
                new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                        .setAudioAttributes(attributes())
                        .setOnAudioFocusChangeListener(focusChange, main)
                        .setWillPauseWhenDucked(speech)
                        .build();
        return audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
    }

    private static void releaseFocus() {
        if (audio != null && focus != null) audio.abandonAudioFocusRequest(focus);
        focus = null;
    }

    private static void listenNoisy(boolean on) {
        if (app == null || on == noisyRegistered) return;
        if (on) {
            IntentFilter f = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
            if (Build.VERSION.SDK_INT >= 33) app.registerReceiver(noisy, f, Context.RECEIVER_NOT_EXPORTED);
            else app.registerReceiver(noisy, f);
        } else {
            app.unregisterReceiver(noisy);
        }
        noisyRegistered = on;
    }

    private static void toggle(Context c, String path, Binding binding, boolean voice) {
        bound = new WeakReference<>(binding);
        if (path.equals(playing) && player != null) {
            if (isPlaying()) pause();
            else resume();
            return;
        }
        stop();
        app = c.getApplicationContext();
        audio = app.getSystemService(AudioManager.class);
        speech = voice;
        if (!takeFocus()) return;
        MediaPlayer p = new MediaPlayer();
        try {
            p.setAudioAttributes(attributes());
            p.setDataSource(path);
            p.setOnPreparedListener(
                    x -> {
                        if (player != x) return;
                        Long at = positions.get(path);
                        if (at != null && at > 0 && at < x.getDuration() - 250) x.seekTo((int) (long) at);
                        x.start();
                        main.post(tick);
                    });
            p.setOnCompletionListener(
                    x -> {
                        positions.remove(path);
                        stop();
                    });
            p.setOnErrorListener(
                    (x, what, extra) -> {
                        stop();
                        android.widget.Toast.makeText(app, R.string.media_cant_play, android.widget.Toast.LENGTH_SHORT).show();
                        return true;
                    });
            p.prepareAsync();
        } catch (Exception e) {
            p.release();
            releaseFocus();
            return;
        }
        player = p;
        playing = path;
        listenNoisy(true);
        binding.show(true, savedPosition(path), 0);
    }

    private static void pause() {
        if (player == null) return;
        try {
            player.pause();
            positions.put(playing, (long) player.getCurrentPosition());
        } catch (IllegalStateException ignored) {
            // Not started yet; stopping below is enough.
        }
        main.removeCallbacks(tick);
        listenNoisy(false);
        Binding b = bound.get();
        if (b != null) b.show(false, savedPosition(playing), 0);
    }

    private static void resume() {
        if (player == null || !takeFocus()) return;
        player.start();
        listenNoisy(true);
        main.post(tick);
    }

    /** Stops playback: the caller's onPause, a recording starting, or a call. */
    static void stop() {
        main.removeCallbacks(tick);
        if (player != null) {
            if (playing != null) {
                try {
                    long at = player.getCurrentPosition();
                    if (at > 0) positions.put(playing, at);
                } catch (IllegalStateException ignored) {
                    // Never started: nothing to remember.
                }
            }
            player.release();
            player = null;
        }
        listenNoisy(false);
        releaseFocus();
        pausedByFocus = false;
        String was = playing;
        playing = null;
        Binding b = bound.get();
        if (b != null && was != null) b.show(false, positions.containsKey(was) ? positions.get(was) : 0, 0);
    }
}
