package com.atullal.mycel.nativeapp;

import java.util.concurrent.TimeUnit;

/** Process-local only. All inputs come from elapsedRealtime, which counts screen-off time. */
final class NearbyDeadline {
    static final long LENGTH = TimeUnit.MINUTES.toMillis(15);
    private long end;

    boolean begin(long now) {
        if (remaining(now) > 0) return false;
        end = now + LENGTH;
        return true;
    }

    long remaining(long now) {
        return Math.max(0, end - now);
    }

    void clear() {
        end = 0;
    }
}
