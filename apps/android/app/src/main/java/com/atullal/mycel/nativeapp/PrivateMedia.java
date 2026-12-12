package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.graphics.*;
import android.media.*;
import android.net.Uri;

import java.io.*;
import java.nio.ByteBuffer;
import java.util.HashMap;
import java.util.Map;

/** Build an explicit sharing copy. Original-file attachments remain byte-for-byte intact. */
final class PrivateMedia {
    static File prepare(Context context, Uri source, String mime, File directory) throws Exception {
        if (!directory.isDirectory() && !directory.mkdirs())
            throw new IOException("Couldn’t prepare media");
        if (mime != null && mime.startsWith("video/")) return remux(context, source, directory);
        Bitmap bitmap;
        if (android.os.Build.VERSION.SDK_INT >= 28) {
            bitmap =
                    ImageDecoder.decodeBitmap(
                            ImageDecoder.createSource(context.getContentResolver(), source),
                            (decoder, info, src) -> {
                                int w = info.getSize().getWidth(), h = info.getSize().getHeight();
                                double scale = Math.min(1, 4096.0 / Math.max(w, h));
                                decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                                decoder.setTargetSize(
                                        Math.max(1, (int) (w * scale)),
                                        Math.max(1, (int) (h * scale)));
                            });
        } else {
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inJustDecodeBounds = true;
            try (InputStream in = context.getContentResolver().openInputStream(source)) {
                BitmapFactory.decodeStream(in, null, opts);
            }
            if (opts.outWidth <= 0 || opts.outHeight <= 0)
                throw new IOException("Unsupported photo");
            opts.inSampleSize = 1;
            while (Math.max(opts.outWidth, opts.outHeight) / opts.inSampleSize > 4096)
                opts.inSampleSize *= 2;
            opts.inJustDecodeBounds = false;
            try (InputStream in = context.getContentResolver().openInputStream(source)) {
                bitmap = BitmapFactory.decodeStream(in, null, opts);
            }
            if (bitmap == null) throw new IOException("Unsupported photo");
            try (InputStream in = context.getContentResolver().openInputStream(source)) {
                int o =
                        new android.media.ExifInterface(in)
                                .getAttributeInt(android.media.ExifInterface.TAG_ORIENTATION, 1);
                Matrix m = new Matrix();
                if (o == 3 || o == 4) m.postRotate(180);
                if (o == 5 || o == 6) m.postRotate(90);
                if (o == 7 || o == 8) m.postRotate(270);
                if (o == 2 || o == 4 || o == 5 || o == 7) m.postScale(-1, 1);
                if (!m.isIdentity()) {
                    Bitmap oriented =
                            Bitmap.createBitmap(
                                    bitmap, 0, 0, bitmap.getWidth(), bitmap.getHeight(), m, true);
                    if (oriented != bitmap) bitmap.recycle();
                    bitmap = oriented;
                }
            } catch (IOException ignored) {
                /* Some image formats have no EXIF. */
            }
        }
        boolean alpha = bitmap.hasAlpha();
        File out = File.createTempFile("Photo-", alpha ? ".png" : ".jpg", directory);
        boolean success = false;
        try (FileOutputStream stream = new FileOutputStream(out)) {
            if (!bitmap.compress(
                    alpha ? Bitmap.CompressFormat.PNG : Bitmap.CompressFormat.JPEG, 92, stream))
                throw new IOException("Couldn’t prepare photo");
            success = true;
            return out;
        } finally {
            bitmap.recycle();
            if (!success) out.delete();
        }
    }

    private static File remux(Context context, Uri uri, File directory) throws Exception {
        File out = File.createTempFile("Video-", ".mp4", directory);
        MediaExtractor extractor = new MediaExtractor();
        MediaMuxer muxer = null;
        boolean success = false;
        try {
            extractor.setDataSource(context, uri, null);
            muxer = new MediaMuxer(out.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
            Map<Integer, Integer> tracks = new HashMap<>();
            int bufferSize = 2 * 1024 * 1024;
            for (int i = 0; i < extractor.getTrackCount(); i++) {
                MediaFormat f = extractor.getTrackFormat(i);
                String type = f.getString(MediaFormat.KEY_MIME);
                if (type == null || (!type.startsWith("audio/") && !type.startsWith("video/")))
                    continue;
                if (type.startsWith("video/") && f.containsKey(MediaFormat.KEY_ROTATION)) {
                    int r = f.getInteger(MediaFormat.KEY_ROTATION);
                    if (r == 90 || r == 180 || r == 270) muxer.setOrientationHint(r);
                }
                if (f.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE))
                    bufferSize =
                            Math.max(
                                    bufferSize,
                                    Math.min(
                                            32 * 1024 * 1024,
                                            f.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE)));
                tracks.put(i, muxer.addTrack(f));
                extractor.selectTrack(i);
            }
            if (tracks.isEmpty()) throw new IOException("No playable tracks");
            muxer.start();
            ByteBuffer buf = ByteBuffer.allocateDirect(bufferSize);
            MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
            while (extractor.getSampleTrackIndex() >= 0) {
                if (android.os.Build.VERSION.SDK_INT >= 28
                        && extractor.getSampleSize() > buf.capacity()) {
                    long wanted = extractor.getSampleSize();
                    if (wanted > 32 * 1024 * 1024) throw new IOException("Video sample too large");
                    buf = ByteBuffer.allocateDirect((int) wanted);
                }
                buf.clear();
                int len = extractor.readSampleData(buf, 0);
                if (len < 0) break;
                int flags =
                        (extractor.getSampleFlags() & MediaExtractor.SAMPLE_FLAG_SYNC) != 0
                                ? MediaCodec.BUFFER_FLAG_KEY_FRAME
                                : 0;
                info.set(0, len, extractor.getSampleTime(), flags);
                muxer.writeSampleData(tracks.get(extractor.getSampleTrackIndex()), buf, info);
                extractor.advance();
            }
            muxer.stop();
            success = true;
            return out;
        } finally {
            extractor.release();
            if (muxer != null) muxer.release();
            if (!success) out.delete();
        }
    }
}
