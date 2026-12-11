package com.atullal.mycel.nativeapp;

import android.content.Context;

import java.util.function.Consumer;

/**
 * A Google-free build can send signed wake requests when an operator configures an HTTPS broker.
 */
final class WakeDelivery {
    /** The wake service's host name, from the HTTPS address set when the app was built. */
    static String host() {
        String host = android.net.Uri.parse(BuildConfig.WAKE_ENDPOINT).getHost();
        return host == null ? BuildConfig.WAKE_ENDPOINT : host;
    }

    static boolean available() {
        return !BuildConfig.WAKE_ENDPOINT.isEmpty();
    }

    static boolean receives() {
        return false;
    }

    static boolean enabled(Context c) {
        return Core.profileSettings(c).getBoolean("wake-sender", false);
    }

    static void set(Context context, boolean on, Consumer<String> result) {
        Core.worker.execute(
                () -> {
                    try {
                        Core.run(
                                on ? "wake_sender" : "wake_disable",
                                on
                                        ? Core.args("endpoint", BuildConfig.WAKE_ENDPOINT)
                                        : Core.args());
                        Core.profileSettings(context).edit().putBoolean("wake-sender", on).apply();
                        result.accept(on ? "Contact wakeups enabled" : "Contact wakeups disabled");
                    } catch (Exception e) {
                        result.accept("Couldn’t update the wake service");
                    }
                });
    }
}
