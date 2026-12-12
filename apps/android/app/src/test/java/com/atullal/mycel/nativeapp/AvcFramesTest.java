package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import org.junit.Test;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;

public final class AvcFramesTest {
    @Test
    public void codecParameterSetsAndFramesRoundTrip() {
        byte[] sps = {103, 66, 0, 31}, pps = {104, 1}, annex = {0, 0, 1, 101, 9, 0, 0, 0, 1, 6, 8};
        byte[] cfg = AvcFrames.avcConfig(sps, pps), payload = AvcFrames.payload(annex, false);
        assertArrayEquals(new byte[] {0, 0, 0, 2, 101, 9, 0, 0, 0, 2, 6, 8}, payload);
        assertArrayEquals(
                new byte[] {0, 0, 0, 1, 101, 9, 0, 0, 0, 1, 6, 8},
                AvcFrames.payload(payload, true));
        byte[][] decoded = AvcFrames.csd(cfg);
        assertArrayEquals(new byte[] {0, 0, 0, 1, 103, 66, 0, 31}, decoded[0]);
        assertArrayEquals(new byte[] {0, 0, 0, 1, 104, 1}, decoded[1]);
        ByteBuffer b =
                ByteBuffer.wrap(AvcFrames.pack(payload, cfg, 640, 360, 182))
                        .order(ByteOrder.LITTLE_ENDIAN);
        assertEquals(1, b.get(0));
        assertEquals(1, b.get(1));
        assertEquals(1, b.get(2));
        assertEquals(182, b.getInt(36));
        assertEquals(640, b.getShort(48));
        assertEquals(360, b.getShort(50));
        assertEquals(cfg.length, b.getShort(52));
    }

    @Test
    public void lengthPrefixCanResembleAStartCode() {
        byte[] nal = new byte[256];
        nal[0] = 101;
        byte[] avcc = ByteBuffer.allocate(260).putInt(256).put(nal).array();
        assertArrayEquals(nal, AvcFrames.units(avcc).get(0));
    }

    @Test(expected = IllegalArgumentException.class)
    public void rejectsTruncatedParameterSets() {
        AvcFrames.csd(new byte[] {1, 66, 0, 31, -1, -31, 0, 16, 103});
    }
}
