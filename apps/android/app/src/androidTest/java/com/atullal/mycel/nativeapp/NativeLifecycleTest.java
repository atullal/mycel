package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.content.Context;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.KeyStore;
import java.security.MessageDigest;

@RunWith(AndroidJUnit4.class)
public final class NativeLifecycleTest {
    private static JSONObject profile() throws Exception {
        return (JSONObject) Core.run("get_profile", new JSONObject());
    }

    private static void removeTree(File file) throws Exception {
        if (Files.isDirectory(file.toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS)) {
            File[] children = file.listFiles();
            assertNotNull(children);
            for (File child : children) removeTree(child);
        }
        Files.delete(file.toPath());
    }

    @Test
    public void vaultExceptionAndRestartKeepTheOriginalProfile() throws Exception {
        Context app = InstrumentationRegistry.getInstrumentation().getTargetContext()
                .getApplicationContext();
        // Never close an existing node or modify the application's normal profile.
        assertNull(Core.profileId());
        assertTrue(new JSONObject(Core.call("get_profile", "{}")).has("error"));
        File root = Files.createTempDirectory(app.getCacheDir().toPath(), "jni-test-").toFile();
        String path = root.getPath();
        KeyStore keys = KeyStore.getInstance("AndroidKeyStore");
        keys.load(null);
        java.util.List<String> existing = java.util.Collections.list(keys.aliases());
        File record = null;
        String alias = null;
        try {
            Core.result(Core.openWithMode(path, app, "lan"));
            String id = profile().getString("id");
            String name = "Árbol 🌳";
            Core.run("set_name", Core.args("name", name));
            assertEquals(name, profile().getString("name"));
            assertTrue(new JSONObject(Core.call("get_profile", "{")).has("error"));
            assertEquals(id, profile().getString("id"));
            byte[] info = Core.bleInfo(1);
            assertNotNull(info);
            Core.result(Core.close());
            assertNull(Core.bleInfo(1));
            assertFalse(Core.bleRx(1, info));
            assertNull(Core.videoNext("closed"));

            byte[] marker = Files.readAllBytes(new File(root, "identity-state.json").toPath());
            String account = new JSONObject(new String(marker, StandardCharsets.UTF_8))
                    .getString("account");
            StringBuilder key = new StringBuilder("mycel-identity-");
            for (byte b : MessageDigest.getInstance("SHA-256")
                    .digest(account.getBytes(StandardCharsets.UTF_8)))
                key.append(String.format(java.util.Locale.ROOT, "%02x", b & 255));
            assertFalse(existing.contains(key.toString()));
            assertTrue(keys.containsAlias(key.toString()));
            alias = key.toString();
            record = new File(app.getNoBackupFilesDir(), alias + ".sealed");

            // Trigger a Java exception on the attached Rust worker. The next open
            // must still be able to use the retained Context and DeviceVault class.
            byte[] sealed = Files.readAllBytes(record.toPath());
            try {
                Files.write(record.toPath(), new byte[] {0});
                assertTrue(new JSONObject(Core.open(path, app)).has("error"));
                assertTrue(new JSONObject(Core.call("get_profile", "{}")).has("error"));
            } finally {
                Files.write(record.toPath(), sealed);
            }
            for (int i = 0; i < 3; i++) {
                Core.result(Core.open(path, app));
                assertEquals(id, profile().getString("id"));
                assertEquals(name, profile().getString("name"));
                assertNotNull(Core.bleInfo(1));
                assertFalse(Core.bleEvent("unknown", null, 0, null));
                Core.result(Core.close());
                assertEquals(0, Core.revision());
            }
        } finally {
            Core.close();
            if (record != null) Files.deleteIfExists(record.toPath());
            if (alias != null) keys.deleteEntry(alias);
            removeTree(root);
        }
    }
}
