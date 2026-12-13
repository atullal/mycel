package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;

import java.io.*;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.Arrays;

import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;

/** Called by the native identity store. The AES key stays in AndroidKeyStore. */
@androidx.annotation.Keep
final class DeviceVault {
    private static final long VERSION = 0x4d5943454c414b31L;
    private static final int SEED = 32, IV = 12, TAG = 16;

    static synchronized byte[] read(Context context, String account) throws Exception {
        String name = name(account);
        return readRecord(context.getNoBackupFilesDir(), name);
    }

    static synchronized void add(Context context, String account, byte[] seed) throws Exception {
        if (seed == null || seed.length != SEED)
            throw new IllegalArgumentException("Invalid device identity");
        String name = name(account);
        File dir = context.getNoBackupFilesDir();
        try (RandomAccessFile guard =
                        new RandomAccessFile(new File(dir, "mycel-identity-vault.lock"), "rw");
                FileLock ignored = guard.getChannel().lock()) {
            byte[] previous = readRecord(dir, name);
            if (previous != null) {
                try {
                    if (!MessageDigest.isEqual(seed, previous))
                        throw new KeyStoreException(
                                "A different identity already occupies this account");
                } finally {
                    Arrays.fill(previous, (byte) 0);
                }
                return;
            }
            KeyStore keys = keys();
            SecretKey key;
            if (keys.containsAlias(name)) key = existingKey(keys, name);
            else {
                KeyGenerator generator =
                        KeyGenerator.getInstance(
                                KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
                generator.init(
                        new KeyGenParameterSpec.Builder(
                                        name,
                                        KeyProperties.PURPOSE_ENCRYPT
                                                | KeyProperties.PURPOSE_DECRYPT)
                                .setKeySize(256)
                                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                                .setRandomizedEncryptionRequired(true)
                                .setUserAuthenticationRequired(false)
                                .build());
                key = generator.generateKey();
            }
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.ENCRYPT_MODE, key);
            cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
            byte[] iv = cipher.getIV(), sealed = cipher.doFinal(seed);
            if (iv.length != IV || sealed.length != SEED + TAG)
                throw new GeneralSecurityException("Unexpected encryption format");
            File temporary = File.createTempFile(name, ".new", dir);
            try {
                try (FileOutputStream raw = new FileOutputStream(temporary);
                        DataOutputStream out = new DataOutputStream(raw)) {
                    out.writeLong(VERSION);
                    out.write(iv);
                    out.write(sealed);
                    out.flush();
                    raw.getFD().sync();
                }
                Os.rename(temporary.getPath(), record(dir, name).getPath());
                FileDescriptor directory = Os.open(dir.getPath(), OsConstants.O_RDONLY, 0);
                try {
                    Os.fsync(directory);
                } finally {
                    Os.close(directory);
                }
                byte[] saved = readRecord(dir, name);
                try {
                    if (saved == null || !MessageDigest.isEqual(seed, saved))
                        throw new KeyStoreException("Device identity could not be verified");
                } finally {
                    if (saved != null) Arrays.fill(saved, (byte) 0);
                }
            } finally {
                temporary.delete();
            }
        }
    }

    private static String name(String account) throws GeneralSecurityException {
        if (account == null || account.isEmpty() || account.length() > 1024)
            throw new KeyStoreException("Invalid identity account");
        byte[] id =
                MessageDigest.getInstance("SHA-256")
                        .digest(account.getBytes(StandardCharsets.UTF_8));
        StringBuilder name = new StringBuilder("mycel-identity-");
        for (byte b : id) {
            name.append(Character.forDigit((b >>> 4) & 15, 16));
            name.append(Character.forDigit(b & 15, 16));
        }
        return name.toString();
    }

    private static File record(File dir, String name) {
        return new File(dir, name + ".sealed");
    }

    private static KeyStore keys() throws Exception {
        KeyStore keys = KeyStore.getInstance("AndroidKeyStore");
        keys.load(null);
        return keys;
    }

    private static SecretKey existingKey(KeyStore keys, String name) throws Exception {
        Key key = keys.getKey(name, null);
        if (!(key instanceof SecretKey))
            throw new KeyStoreException("Device identity key is unavailable");
        return (SecretKey) key;
    }

    private static byte[] readRecord(File dir, String name) throws Exception {
        File file = record(dir, name);
        try {
            Os.stat(file.getPath());
        } catch (ErrnoException e) {
            if (e.errno == OsConstants.ENOENT) return null;
            throw e;
        }
        byte[] iv = new byte[IV], sealed = new byte[SEED + TAG];
        try (DataInputStream in = new DataInputStream(new FileInputStream(file))) {
            if (in.readLong() != VERSION)
                throw new IOException("Unsupported device identity format");
            in.readFully(iv);
            in.readFully(sealed);
            if (in.read() != -1) throw new IOException("Invalid device identity record");
        }
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(
                Cipher.DECRYPT_MODE, existingKey(keys(), name), new GCMParameterSpec(TAG * 8, iv));
        cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
        return cipher.doFinal(sealed);
    }

    private DeviceVault() {}
}
