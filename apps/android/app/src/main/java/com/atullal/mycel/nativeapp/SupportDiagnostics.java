package com.atullal.mycel.nativeapp;

import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.os.Build;

import org.json.*;

/** Construct the support preview from an explicit allowlist; protocol fields never pass through. */
final class SupportDiagnostics {
    static void open(ChatsActivity app) {
        app.command(
                "network_status",
                net ->
                        app.command(
                                "carrier_status",
                                carrier -> {
                                    String summary =
                                            preview((JSONObject) net, (JSONObject) carrier);
                                    new AlertDialog.Builder(app)
                                            .setTitle("Diagnostics")
                                            .setMessage(summary)
                                            .setNegativeButton("Close", null)
                                            .setPositiveButton(
                                                    "Copy",
                                                    (d, i) -> {
                                                        app.getSystemService(ClipboardManager.class)
                                                                .setPrimaryClip(
                                                                        ClipData.newPlainText(
                                                                                "Mycel diagnostics",
                                                                                summary));
                                                        app.toast("Diagnostics copied");
                                                    })
                                            .show();
                                }));
    }

    static String preview(JSONObject net, JSONObject carrier) {
        String mode = net.optString("mode");
        String label =
                "internet".equals(mode)
                        ? "Available networks"
                        : "lan".equals(mode) ? "Local only" : "Unknown";
        JSONArray peers = net.optJSONArray("onlinePeers");
        boolean reachable = peers != null && peers.length() > 0;
        String queue =
                !carrier.optBoolean("enabled")
                        ? "Off"
                        : carrier.optLong("heldBundles") > 0 ? "Pending" : "Empty";
        return "Mycel "
                + BuildConfig.VERSION_NAME
                + " ("
                + BuildConfig.VERSION_CODE
                + ")\nAndroid API "
                + Build.VERSION.SDK_INT
                + "\nNetwork mode · "
                + label
                + "\nReachable peers · "
                + (reachable ? "Available" : "None currently")
                + "\nNearby forwarding queue · "
                + queue;
    }

    private SupportDiagnostics() {}
}
