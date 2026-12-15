package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.content.SharedPreferences;

/**
 * The Notifications settings (SCREENS.md section 6 and 10), kept per profile. Mycel builds every
 * alert on this device; the wake service never sees names or text.
 */
final class AlertSettings {
    private AlertSettings() {}

    /** What an alert shows: the sender and the text, the sender only (the default), or nothing. */
    enum Show {
        NAME_AND_MESSAGE("nameAndMessage"),
        NAME_ONLY("nameOnly"),
        NOTHING("nothing");

        final String key;

        Show(String key) {
            this.key = key;
        }
    }

    private static SharedPreferences prefs(Context c) {
        return Core.profileSettings(c.getApplicationContext());
    }

    /** Message alerts: on by default (gap audit A-H2). The system permission still applies. */
    static boolean messages(Context c) {
        return prefs(c).getBoolean("notifications", true);
    }

    static void setMessages(Context c, boolean on) {
        prefs(c).edit().putBoolean("notifications", on).apply();
    }

    static Show show(Context c) {
        String v = prefs(c).getString("alertContent", Show.NAME_ONLY.key);
        for (Show s : Show.values()) if (s.key.equals(v)) return s;
        return Show.NAME_ONLY;
    }

    static void setShow(Context c, Show s) {
        prefs(c).edit().putString("alertContent", s.key).apply();
    }

    /** Ring for calls in the background: on by default. Off, a call still shows in the app. */
    static boolean ringCalls(Context c) {
        return prefs(c).getBoolean("ringCalls", true);
    }

    static void setRingCalls(Context c, boolean on) {
        prefs(c).edit().putBoolean("ringCalls", on).apply();
    }
}
