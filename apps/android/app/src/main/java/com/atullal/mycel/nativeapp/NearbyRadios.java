package com.atullal.mycel.nativeapp;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.os.*;

import java.util.*;

/** Holds foreground multicast discovery and the separately consented Bluetooth transport. */
final class NearbyRadios {
    static final int PERMISSION_REQUEST = 75;
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final Set<Activity> visible = Collections.newSetFromMap(new WeakHashMap<>());
    private static NativeBle driver;
    private static boolean session;
    private static android.net.wifi.WifiManager.MulticastLock multicast;
    private static Context application;
    private static final Runnable stop =
            () -> {
                if (visible.isEmpty() && !session) {
                    close();
                    if (multicast != null) {
                        try {
                            if (multicast.isHeld()) multicast.release();
                        } finally {
                            multicast = null;
                        }
                    }
                }
            };

    private static String[] permissions() {
        if (Build.VERSION.SDK_INT >= 31)
            return new String[] {
                Manifest.permission.BLUETOOTH_SCAN,
                Manifest.permission.BLUETOOTH_ADVERTISE,
                Manifest.permission.BLUETOOTH_CONNECT
            };
        return new String[] {Manifest.permission.ACCESS_FINE_LOCATION};
    }

    static boolean granted(Context context) {
        for (String p : permissions())
            if (context.checkSelfPermission(p) != PackageManager.PERMISSION_GRANTED) return false;
        return true;
    }

    static void foreground(Activity app) {
        visible.add(app);
        hold(app);
    }

    // All lifecycle callbacks, including the service's, run on the main looper.
    static void session(Context context, boolean on) {
        session = on;
        if (on) hold(context);
        else stop.run();
    }

    private static void hold(Context app) {
        if (multicast == null) {
            android.net.wifi.WifiManager wifi =
                    app.getApplicationContext()
                            .getSystemService(android.net.wifi.WifiManager.class);
            if (wifi != null)
                try {
                    android.net.wifi.WifiManager.MulticastLock lock =
                            wifi.createMulticastLock("Mycel LAN discovery");
                    lock.setReferenceCounted(false);
                    lock.acquire();
                    multicast = lock;
                } catch (SecurityException ignored) {
                    /* Other routes remain available. */
                }
        }
        application = app.getApplicationContext();
        main.removeCallbacks(stop);
        restore();
    }

    static void background(Activity app) {
        visible.remove(app);
        main.removeCallbacks(stop);
        main.postDelayed(stop, 3500);
    }

    static void restore() {
        if (Build.VERSION.SDK_INT < 29
                || application == null
                || (visible.isEmpty() && !session)
                || Core.profileId() == null) return;
        if (!Core.profileSettings(application).getBoolean("nearbyBluetooth", false)
                || !granted(application)) {
            close();
            return;
        }
        if (driver == null) {
            driver = new NativeBle(application);
            driver.start();
        }
    }

    /** Mycel restarted in place: the Bluetooth link belonged to the old node, so start it again. */
    static void restarted() {
        close();
        restore();
    }

    private static void close() {
        if (driver != null) {
            driver.shutdown();
            driver = null;
        }
    }

    static void settings(ChatsActivity app) {
        if (Build.VERSION.SDK_INT < 29
                || !app.getPackageManager().hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)) {
            new AlertDialog.Builder(app)
                    .setTitle("Nearby Bluetooth")
                    .setMessage(
                            "Nearby Bluetooth needs Android 10 or later and a Bluetooth LE"
                                    + " adapter.")
                    .setPositiveButton("Close", null)
                    .show();
            return;
        }
        boolean enabled = Core.profileSettings(app).getBoolean("nearbyBluetooth", false);
        String text =
                "When Mycel is open, nearby devices can discover an identifier"
                    + " for this device and exchange encrypted messages over Bluetooth. They see your name only if you share it. Android controls radio"
                    + " access.";
        if (Build.VERSION.SDK_INT < 31)
            text += " Android requires location permission for Bluetooth scanning on this version.";
        if (enabled)
            text += "\n\n" + (driver == null ? "Nearby Bluetooth is paused" : driver.status);
        new AlertDialog.Builder(app)
                .setTitle("Nearby Bluetooth")
                .setMessage(text)
                .setNegativeButton("Close", null)
                .setPositiveButton(
                        enabled ? "Turn off" : "Enable",
                        (d, i) -> {
                            if (enabled) {
                                Core.profileSettings(app)
                                        .edit()
                                        .putBoolean("nearbyBluetooth", false)
                                        .apply();
                                NearbySession.end(app);
                                close();
                            } else if (granted(app)) enable(app);
                            else app.requestPermissions(permissions(), PERMISSION_REQUEST);
                        })
                .show();
    }

    /** Whether this device can run the Bluetooth transport at all. */
    static boolean supported(Context c) {
        return Build.VERSION.SDK_INT >= 29
                && c.getPackageManager().hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE);
    }

    static boolean enabled(Context c) {
        return Core.profileId() != null && Core.profileSettings(c).getBoolean("nearbyBluetooth", false);
    }

    /** What turning it on shares, for the consent sheet. */
    static String disclosure() {
        String text =
                "When Mycel is open, nearby devices can discover an identifier"
                        + " for this device and exchange encrypted messages over Bluetooth. They see your name only if you share it. Android controls radio"
                        + " access.";
        if (Build.VERSION.SDK_INT < 31)
            text += " Android requires location permission for Bluetooth scanning on this version.";
        return text;
    }

    /** The settings toggle: off stops the radio; on asks Android for the radios first. */
    static void set(ChatsActivity app, boolean on) {
        if (!on) {
            Core.profileSettings(app).edit().putBoolean("nearbyBluetooth", false).apply();
            NearbySession.end(app);
            close();
        } else if (granted(app)) enable(app);
        else app.requestPermissions(permissions(), PERMISSION_REQUEST);
    }

    static void permissionResult(ChatsActivity app) {
        if (granted(app)) enable(app);
        else app.toast("Nearby Bluetooth needs the requested permissions");
    }

    private static void enable(ChatsActivity app) {
        Core.profileSettings(app).edit().putBoolean("nearbyBluetooth", true).apply();
        restore();
    }

    private NearbyRadios() {}
}
