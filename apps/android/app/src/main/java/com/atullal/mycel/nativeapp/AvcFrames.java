package com.atullal.mycel.nativeapp;

import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** H.264 byte-stream conversion at the Android MediaCodec / Mycel UiFrame boundary. */
final class AvcFrames {
    static final int HEADER = 54, MAX_DATA = 4 * 1024 * 1024, MAX_CONFIG = 1024;
    static final byte[] START = {0, 0, 0, 1};

    private AvcFrames() {}

    static byte[] bytes(ByteBuffer data) {
        byte[] b = new byte[data.remaining()];
        data.duplicate().get(b);
        return b;
    }

    private static int start(byte[] a, int i) {
        if (i + 3 > a.length || a[i] != 0 || a[i + 1] != 0) return 0;
        if (a[i + 2] == 1) return 3;
        return i + 4 <= a.length && a[i + 2] == 0 && a[i + 3] == 1 ? 4 : 0;
    }

    static List<byte[]> units(byte[] b) {
        List<byte[]> out = new ArrayList<>();
        if (b.length == 0 || b.length > MAX_DATA)
            throw new IllegalArgumentException("Invalid H.264 size");
        // Try a fully valid length-prefixed stream before detecting start codes. A NAL can be
        // exactly 256 bytes.
        ByteBuffer lengths = ByteBuffer.wrap(b);
        boolean avcc = true;
        while (lengths.hasRemaining()) {
            if (lengths.remaining() < 4) {
                avcc = false;
                break;
            }
            int len = lengths.getInt();
            if (len < 1 || len > lengths.remaining()) {
                avcc = false;
                break;
            }
            byte[] nal = new byte[len];
            lengths.get(nal);
            out.add(nal);
        }
        if (avcc && !out.isEmpty()) return out;
        out.clear();
        int i = 0, mark = start(b, 0);
        if (mark == 0) {
            out.add(b);
            return out;
        }
        while (i < b.length) {
            int first = i + mark, j = first;
            while (j < b.length && start(b, j) == 0) j++;
            if (j > first) out.add(Arrays.copyOfRange(b, first, j));
            i = j;
            mark = start(b, j);
        }
        if (out.isEmpty()) throw new IllegalArgumentException("Empty H.264 stream");
        return out;
    }

    static byte[] payload(byte[] data, boolean annexB) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        for (byte[] n : units(data)) {
            if (annexB) out.write(START, 0, 4);
            else {
                int size = n.length;
                out.write(size >>> 24);
                out.write(size >>> 16);
                out.write(size >>> 8);
                out.write(size);
            }
            out.write(n, 0, n.length);
        }
        return out.toByteArray();
    }

    static byte[] avcConfig(byte[] sps, byte[] pps) {
        if (sps == null
                || pps == null
                || sps.length < 4
                || pps.length < 1
                || sps.length + pps.length + 11 > MAX_CONFIG) return null;
        ByteBuffer b = ByteBuffer.allocate(sps.length + pps.length + 11);
        b.put((byte) 1)
                .put(sps, 1, 3)
                .put((byte) 255)
                .put((byte) 225)
                .putShort((short) sps.length)
                .put(sps)
                .put((byte) 1)
                .putShort((short) pps.length)
                .put(pps);
        return b.array();
    }

    static byte[][] csd(byte[] cfg) {
        ByteBuffer b = ByteBuffer.wrap(cfg);
        if (b.remaining() < 7 || b.get(0) != 1 || (b.get(4) & 3) != 3)
            throw new IllegalArgumentException("Invalid AVC configuration");
        b.position(5);
        int ns = b.get() & 31;
        ByteArrayOutputStream sps = new ByteArrayOutputStream(), pps = new ByteArrayOutputStream();
        readSets(b, ns, sps);
        if (!b.hasRemaining()) throw new IllegalArgumentException("Missing PPS");
        readSets(b, b.get() & 255, pps);
        return new byte[][] {sps.toByteArray(), pps.toByteArray()};
    }

    private static void readSets(ByteBuffer b, int n, ByteArrayOutputStream dest) {
        if (n == 0) throw new IllegalArgumentException("Missing parameter set");
        for (int i = 0; i < n; i++) {
            if (b.remaining() < 2) throw new IllegalArgumentException("Invalid parameter set");
            int len = b.getShort() & 65535;
            if (len < 1 || len > b.remaining())
                throw new IllegalArgumentException("Invalid parameter length");
            byte[] a = new byte[len];
            b.get(a);
            dest.write(START, 0, 4);
            dest.write(a, 0, len);
        }
    }

    static byte[] pack(byte[] data, byte[] config, int w, int h, long sequence) {
        int cfg = config == null ? 0 : config.length;
        if (data.length < 1 || data.length > MAX_DATA || cfg > MAX_CONFIG)
            throw new IllegalArgumentException("Invalid video frame size");
        ByteBuffer b =
                ByteBuffer.allocate(HEADER + cfg + data.length).order(ByteOrder.LITTLE_ENDIAN);
        b.put((byte) 1).put((byte) 1).put((byte) (cfg > 0 ? 1 : 0));
        b.position(36);
        b.putInt((int) sequence)
                .putLong(System.currentTimeMillis() * 1000L)
                .putShort((short) w)
                .putShort((short) h)
                .putShort((short) cfg);
        if (config != null) b.put(config);
        b.put(data);
        return b.array();
    }
}
