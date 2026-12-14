package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Shader;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.LruCache;

import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/**
 * Profile photos for avatars (decision 9). A photo is an attachment: its local file, or the blob
 * fetched with fetch_attachment, which can wait on the network, so it runs on its own threads
 * and never on Core.worker. Decoded squares are cached by blob and size.
 */
final class Avatars {
    private Avatars() {}

    private static final LruCache<String, Bitmap> cache =
            new LruCache<String, Bitmap>(8 * 1024 * 1024) {
                @Override
                protected int sizeOf(String key, Bitmap value) {
                    return value.getByteCount();
                }
            };
    private static final ExecutorService loader = Executors.newFixedThreadPool(2);
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final Map<String, List<Consumer<Bitmap>>> waiting = new HashMap<>();
    /** Blobs that couldn't be fetched, and when: they're tried again after a minute. */
    private static final Map<String, Long> failed = new HashMap<>();

    /** The photo attachment of a profile, contact or member, or null. */
    static JSONObject photoOf(JSONObject person) {
        if (person == null) return null;
        JSONObject p = person.optJSONObject("photo");
        return p != null && !p.optString("blob").isEmpty() ? p : null;
    }

    private static String key(JSONObject photo, int px) {
        return photo.optString("blob") + "@" + px;
    }

    /** A cached square, or null; never blocks. */
    static Bitmap cached(JSONObject photo, int px) {
        return photo == null ? null : cache.get(key(photo, px));
    }

    /** Loads the photo as a px square on a worker, then calls back on the main thread. */
    static void load(Context c, JSONObject photo, int px, Consumer<Bitmap> done) {
        if (photo == null) return;
        String k = key(photo, px);
        Bitmap hit = cache.get(k);
        if (hit != null) {
            done.accept(hit);
            return;
        }
        synchronized (waiting) {
            Long when = failed.get(photo.optString("blob"));
            if (when != null && SystemClock.elapsedRealtime() - when < 60_000) return;
            List<Consumer<Bitmap>> queue = waiting.get(k);
            if (queue != null) {
                queue.add(done);
                return;
            }
            queue = new ArrayList<>();
            queue.add(done);
            waiting.put(k, queue);
        }
        Context app = c.getApplicationContext();
        loader.execute(
                () -> {
                    Bitmap b = loadNow(app, photo, px);
                    List<Consumer<Bitmap>> queue;
                    synchronized (waiting) {
                        queue = waiting.remove(k);
                    }
                    if (b == null || queue == null) return;
                    main.post(() -> {
                        for (Consumer<Bitmap> q : queue) q.accept(b);
                    });
                });
    }

    /** Blocking: for workers that build notifications. Null if the photo isn't available. */
    static Bitmap loadNow(Context c, JSONObject photo, int px) {
        if (photo == null) return null;
        String k = key(photo, px);
        Bitmap hit = cache.get(k);
        if (hit != null) return hit;
        String blob = photo.optString("blob");
        try {
            String path = photo.isNull("localPath") ? null : photo.optString("localPath", null);
            if (path == null || path.isEmpty()) {
                Core.ensureOpen(c);
                path = (String) Core.run("fetch_attachment", Core.args("blob", blob));
            }
            Bitmap square = square(path, px);
            if (square == null) throw new java.io.IOException("Unreadable photo");
            cache.put(k, square);
            return square;
        } catch (Exception e) {
            synchronized (waiting) {
                failed.put(blob, SystemClock.elapsedRealtime());
            }
            return null;
        }
    }

    /** The file decoded and centre-cropped to a px square. */
    private static Bitmap square(String path, int px) {
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(path, o);
        if (o.outWidth <= 0 || o.outHeight <= 0) return null;
        o.inSampleSize = 1;
        while (Math.min(o.outWidth, o.outHeight) / (o.inSampleSize * 2) >= px) o.inSampleSize *= 2;
        o.inJustDecodeBounds = false;
        Bitmap full = BitmapFactory.decodeFile(path, o);
        if (full == null) return null;
        int side = Math.min(full.getWidth(), full.getHeight());
        Rect from = new Rect((full.getWidth() - side) / 2, (full.getHeight() - side) / 2, 0, 0);
        from.right = from.left + side;
        from.bottom = from.top + side;
        Bitmap out = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888);
        Paint p = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG);
        new Canvas(out).drawBitmap(full, from, new Rect(0, 0, px, px), p);
        if (full != out) full.recycle();
        return out;
    }

    /**
     * A round avatar bitmap for notifications and shortcuts: the photo, or the initials in
     * avatar-ink on the person's tint, with the 1 px avatar-edge ring. Blocking.
     */
    static Bitmap circle(Context c, String id, String name, JSONObject photo, int px) {
        Bitmap out = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(out);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        float r = px / 2f;
        Bitmap face = loadNow(c, photo, px);
        if (face != null) {
            p.setShader(new BitmapShader(face, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP));
            canvas.drawCircle(r, r, r, p);
            p.setShader(null);
        } else {
            p.setColor(MycelUi.tint(c, id));
            canvas.drawCircle(r, r, r, p);
            Paint t = new Paint(Paint.ANTI_ALIAS_FLAG);
            t.setColor(MycelUi.avatarInk(c, id));
            t.setTypeface(MycelUi.semibold(c));
            t.setTextAlign(Paint.Align.CENTER);
            t.setTextSize(px * 0.375f);
            String letters = MycelUi.initials(name);
            Paint.FontMetrics m = t.getFontMetrics();
            canvas.drawText(letters, r, r - (m.ascent + m.descent) / 2, t);
        }
        p.setStyle(Paint.Style.STROKE);
        float edge = Math.max(1f, px / 48f);
        p.setStrokeWidth(edge);
        p.setColor(MycelUi.color(c, R.color.mycel_avatar_edge));
        canvas.drawCircle(r, r, r - edge / 2, p);
        return out;
    }

    /** Clears the cache for a blob that changed (your own photo, set or removed). */
    static void forget(JSONObject photo) {
        if (photo == null) return;
        String prefix = photo.optString("blob") + "@";
        for (String k : new ArrayList<>(cache.snapshot().keySet()))
            if (k.startsWith(prefix)) cache.remove(k);
    }
}
