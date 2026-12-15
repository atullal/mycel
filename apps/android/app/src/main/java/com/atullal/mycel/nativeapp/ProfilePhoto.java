package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;

/**
 * Your profile photo (DESIGN.md 7.21): a 512 x 512 JPEG at about 0.8 quality, never over
 * 256 KB, with no EXIF, so neither location nor camera data leaves the device. Also the one
 * place photos are decoded upright (gap audit A-M9).
 */
final class ProfilePhoto {
    private ProfilePhoto() {}

    static final int SIDE = 512;
    static final int MAX_BYTES = 262_144;

    /**
     * Decodes an image the right way up, its longer side at most maxSide. ImageDecoder (API 28+)
     * applies the EXIF orientation itself; below that the bitmap is turned by hand. Null if the
     * image can't be read.
     */
    static Bitmap decodeOriented(Context c, Uri uri, int maxSide) {
        try {
            if (Build.VERSION.SDK_INT >= 28) {
                return ImageDecoder.decodeBitmap(
                        ImageDecoder.createSource(c.getContentResolver(), uri),
                        (decoder, info, src) -> {
                            int w = info.getSize().getWidth(), h = info.getSize().getHeight();
                            double scale = Math.min(1, maxSide / (double) Math.max(w, h));
                            // Software pixels: the crop, the QR reader and the JPEG encoder read them.
                            decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                            decoder.setTargetSize(
                                    Math.max(1, (int) Math.round(w * scale)),
                                    Math.max(1, (int) Math.round(h * scale)));
                        });
            }
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inJustDecodeBounds = true;
            try (InputStream in = c.getContentResolver().openInputStream(uri)) {
                BitmapFactory.decodeStream(in, null, opts);
            }
            if (opts.outWidth <= 0 || opts.outHeight <= 0) return null;
            opts.inSampleSize = 1;
            while (Math.max(opts.outWidth, opts.outHeight) / (opts.inSampleSize * 2) >= maxSide)
                opts.inSampleSize *= 2;
            opts.inJustDecodeBounds = false;
            Bitmap bitmap;
            try (InputStream in = c.getContentResolver().openInputStream(uri)) {
                bitmap = BitmapFactory.decodeStream(in, null, opts);
            }
            if (bitmap == null) return null;
            Matrix m = orientation(c, uri);
            float scale = Math.min(1f, maxSide / (float) Math.max(bitmap.getWidth(), bitmap.getHeight()));
            if (scale < 1f) m.postScale(scale, scale);
            if (m.isIdentity()) return bitmap;
            Bitmap turned = Bitmap.createBitmap(bitmap, 0, 0, bitmap.getWidth(), bitmap.getHeight(), m, true);
            if (turned != bitmap) bitmap.recycle();
            return turned;
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            return null;
        }
    }

    /** The EXIF orientation as a matrix; identity when there is none. */
    private static Matrix orientation(Context c, Uri uri) {
        Matrix m = new Matrix();
        try (InputStream in = c.getContentResolver().openInputStream(uri)) {
            if (in == null) return m;
            int o =
                    new android.media.ExifInterface(in)
                            .getAttributeInt(
                                    android.media.ExifInterface.TAG_ORIENTATION,
                                    android.media.ExifInterface.ORIENTATION_NORMAL);
            switch (o) {
                case android.media.ExifInterface.ORIENTATION_FLIP_HORIZONTAL:
                    m.postScale(-1, 1);
                    break;
                case android.media.ExifInterface.ORIENTATION_ROTATE_180:
                    m.postRotate(180);
                    break;
                case android.media.ExifInterface.ORIENTATION_FLIP_VERTICAL:
                    m.postScale(1, -1);
                    break;
                case android.media.ExifInterface.ORIENTATION_TRANSPOSE:
                    m.postRotate(90);
                    m.postScale(-1, 1);
                    break;
                case android.media.ExifInterface.ORIENTATION_ROTATE_90:
                    m.postRotate(90);
                    break;
                case android.media.ExifInterface.ORIENTATION_TRANSVERSE:
                    m.postRotate(270);
                    m.postScale(-1, 1);
                    break;
                case android.media.ExifInterface.ORIENTATION_ROTATE_270:
                    m.postRotate(270);
                    break;
                default:
                    break;
            }
        } catch (IOException | RuntimeException ignored) {
            // Formats without EXIF (PNG, most WebP) are already upright.
        }
        return m;
    }

    /**
     * Encodes a square crop as the profile photo: scaled to 512, flattened onto white (a JPEG has
     * no transparency), at quality 80 and lower until it fits 256 KB. Bitmap.compress writes no
     * metadata, so the file carries no EXIF. The file lives in the cache until set_photo copies it.
     */
    static File prepare(Context c, Bitmap squareCrop) throws IOException {
        Bitmap out = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(out);
        canvas.drawColor(Color.WHITE);
        int side = Math.min(squareCrop.getWidth(), squareCrop.getHeight());
        Rect from =
                new Rect(
                        (squareCrop.getWidth() - side) / 2,
                        (squareCrop.getHeight() - side) / 2,
                        (squareCrop.getWidth() + side) / 2,
                        (squareCrop.getHeight() + side) / 2);
        canvas.drawBitmap(
                squareCrop, from, new Rect(0, 0, SIDE, SIDE), new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG));
        byte[] bytes = null;
        ByteArrayOutputStream buffer = new ByteArrayOutputStream(96 * 1024);
        try {
            for (int quality = 80; quality >= 20; quality -= 10) {
                buffer.reset();
                if (!out.compress(Bitmap.CompressFormat.JPEG, quality, buffer))
                    throw new IOException("Couldn’t encode the photo");
                if (buffer.size() <= MAX_BYTES) {
                    bytes = buffer.toByteArray();
                    break;
                }
            }
        } finally {
            out.recycle();
        }
        if (bytes == null) throw new IOException("The photo is too detailed to fit 256 KB");
        File dir = new File(c.getCacheDir(), "profile-photo");
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("Couldn’t prepare the photo");
        File[] old = dir.listFiles();
        if (old != null) for (File f : old) f.delete();
        File file = new File(dir, "Photo-" + System.currentTimeMillis() + ".jpg");
        try (FileOutputStream stream = new FileOutputStream(file)) {
            stream.write(bytes);
        }
        return file;
    }
}
