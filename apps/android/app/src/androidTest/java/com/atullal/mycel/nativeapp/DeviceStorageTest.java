package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.content.Context;
import android.graphics.Bitmap;
import android.media.ExifInterface;
import android.net.Uri;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import org.junit.Test;
import org.junit.runner.RunWith;

import java.io.*;
import java.security.*;
import java.util.UUID;

@RunWith(AndroidJUnit4.class)
public final class DeviceStorageTest {
    private final Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();

    @Test
    public void diagnosticsDoNotCopyPeerDataOrUnrecognizedModeStrings() throws Exception {
        String secret = "unique-identifier.invalid";
        org.json.JSONObject net =
                new org.json.JSONObject()
                        .put("mode", secret)
                        .put("addresses", new org.json.JSONArray().put(secret))
                        .put("onlinePeers", new org.json.JSONArray().put(secret));
        org.json.JSONObject forwarding =
                new org.json.JSONObject()
                        .put("enabled", true)
                        .put("heldBundles", 9)
                        .put("name", secret);
        String preview = SupportDiagnostics.preview(net, forwarding);
        assertFalse(preview.contains(secret));
        assertTrue(preview.contains("Unknown"));
        assertTrue(preview.contains("Pending"));
    }

    @Test
    public void wrappedSeedsAreCreateOnlyAndLossOfTheKeyFailsClosed() throws Exception {
        String account = "test-" + UUID.randomUUID();
        StringBuilder alias = new StringBuilder("mycel-identity-");
        for (byte b : MessageDigest.getInstance("SHA-256").digest(account.getBytes("UTF-8")))
            alias.append(String.format("%02x", b & 255));
        KeyStore vault = KeyStore.getInstance("AndroidKeyStore");
        vault.load(null);
        File record = new File(context.getNoBackupFilesDir(), alias + ".sealed");
        byte[] seed = new byte[32];
        new SecureRandom().nextBytes(seed);
        try {
            assertNull(DeviceVault.read(context, account));
            DeviceVault.add(context, account, seed);
            DeviceVault.add(context, account, seed);
            assertArrayEquals(seed, DeviceVault.read(context, account));
            byte[] other = seed.clone();
            other[0] ^= 1;
            assertThrows(KeyStoreException.class, () -> DeviceVault.add(context, account, other));
            long pos = record.length() - 1;
            try (RandomAccessFile file = new RandomAccessFile(record, "rw")) {
                file.seek(pos);
                int b = file.read();
                file.seek(pos);
                file.write(b ^ 1);
                assertThrows(
                        GeneralSecurityException.class, () -> DeviceVault.read(context, account));
                file.seek(pos);
                file.write(b);
            }
            assertArrayEquals(seed, DeviceVault.read(context, account));
            vault.deleteEntry(alias.toString());
            assertThrows(KeyStoreException.class, () -> DeviceVault.read(context, account));
            assertThrows(KeyStoreException.class, () -> DeviceVault.add(context, account, seed));
        } finally {
            if (vault.containsAlias(alias.toString())) vault.deleteEntry(alias.toString());
            record.delete();
        }
    }

    @Test
    public void sharedPhotoIsReencodedWithoutPrivateExif() throws Exception {
        File input = File.createTempFile("test-photo-", ".jpg", context.getCacheDir()),
                output = null;
        try {
            Bitmap source = Bitmap.createBitmap(64, 32, Bitmap.Config.ARGB_8888);
            try (FileOutputStream stream = new FileOutputStream(input)) {
                assertTrue(source.compress(Bitmap.CompressFormat.JPEG, 95, stream));
            } finally {
                source.recycle();
            }
            ExifInterface exif = new ExifInterface(input.getPath());
            exif.setAttribute(ExifInterface.TAG_USER_COMMENT, "private camera note");
            exif.setAttribute(ExifInterface.TAG_ORIENTATION, "6");
            exif.setAttribute(ExifInterface.TAG_GPS_LATITUDE, "30/1,10/1,5/1");
            exif.setAttribute(ExifInterface.TAG_GPS_LATITUDE_REF, "N");
            exif.saveAttributes();
            output =
                    PrivateMedia.prepare(
                            context, Uri.fromFile(input), "image/jpeg", context.getCacheDir());
            ExifInterface shared = new ExifInterface(output.getPath());
            assertNull(shared.getAttribute(ExifInterface.TAG_USER_COMMENT));
            assertNull(shared.getAttribute(ExifInterface.TAG_GPS_LATITUDE));
            android.graphics.BitmapFactory.Options size =
                    new android.graphics.BitmapFactory.Options();
            size.inJustDecodeBounds = true;
            android.graphics.BitmapFactory.decodeFile(output.getPath(), size);
            assertEquals(32, size.outWidth);
            assertEquals(64, size.outHeight);
            assertNotNull(
                    new ExifInterface(input.getPath())
                            .getAttribute(ExifInterface.TAG_GPS_LATITUDE));
        } finally {
            input.delete();
            if (output != null) output.delete();
        }
    }
}
