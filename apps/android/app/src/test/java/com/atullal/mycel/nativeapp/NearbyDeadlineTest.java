package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import org.junit.Test;

public final class NearbyDeadlineTest {
    @Test public void elapsedTimeExpiresAtExactlyFifteenMinutesWithoutRenewal() {
        NearbyDeadline session = new NearbyDeadline();
        long start = 70_000;
        assertEquals(0, session.remaining(start));
        assertTrue(session.begin(start));
        assertEquals(900_000, session.remaining(start));
        assertFalse(session.begin(start + 880_000));
        assertEquals(1, session.remaining(start + 899_999));
        assertEquals(0, session.remaining(start + 900_000));
        assertEquals(0, session.remaining(start + 1_500_000));
    }

    @Test public void stoppingOrRecreatingTheProcessRequiresAnotherExplicitStart() {
        NearbyDeadline session = new NearbyDeadline();
        assertTrue(session.begin(200));
        assertEquals(0, new NearbyDeadline().remaining(250));
        session.clear();
        assertEquals(0, session.remaining(250));
        assertTrue(session.begin(2_000));
        assertEquals(900_000, session.remaining(2_000));
    }
}
