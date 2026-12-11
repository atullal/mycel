package com.atullal.mycel.nativeapp;

import android.app.AlertDialog;
import android.net.Uri;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.*;

final class DeliverySettings {
    private final ChatsActivity app;

    DeliverySettings(ChatsActivity app) {
        this.app = app;
    }

    /** The delivery device: what it does, and set up, change or turn off. */
    void keeper() {
        app.command(
                "keeper_preferences",
                r -> {
                    JSONObject s = (JSONObject) r;
                    boolean on = s.optBoolean("enabled");
                    String body =
                            "A delivery device holds encrypted messages for chats you administer. It"
                                    + " can see routing metadata."
                                    + (on
                                            ? "\n\n"
                                                    + s.optString("keeperName")
                                                    + " · "
                                                    + s.optInt("managedConversations")
                                                    + " managed chats"
                                            : "");
                    AlertDialog.Builder b =
                            new AlertDialog.Builder(app)
                                    .setTitle("Delivery device")
                                    .setMessage(body)
                                    .setNegativeButton("Close", null)
                                    .setPositiveButton(
                                            on ? "Change device" : "Set up",
                                            (d, i) ->
                                                    app.askCode(
                                                            "Paste the delivery device’s code",
                                                            "",
                                                            "Review",
                                                            this::preview));
                    if (on)
                        b.setNeutralButton(
                                "Turn off",
                                (d, i) ->
                                        app.confirm(
                                                "Turn off the delivery device?",
                                                "This removes automatically assigned storage"
                                                        + " memberships from chats you administer.",
                                                "Turn off",
                                                () ->
                                                        app.command(
                                                                "set_default_keeper",
                                                                v -> keeper(),
                                                                "enabled",
                                                                false)));
                    b.show();
                });
    }

    private void preview(String value) {
        String code = value;
        if (value.startsWith("mycel://")
                || value.startsWith("mycel-native://")
                || value.startsWith("https://")) {
            Uri u = Uri.parse(value);
            boolean valid =
                    (("mycel".equals(u.getScheme()) || "mycel-native".equals(u.getScheme()))
                                    && "invite".equals(u.getAuthority())
                                    && u.getPath().isEmpty())
                            || ("https".equals(u.getScheme())
                                    && "atullal.xyz".equals(u.getAuthority())
                                    && "/mycel/invite/".equals(u.getPath()));
            if (!valid || u.getQuery() != null || u.getFragment() == null) {
                app.toast("Invalid Mycel invitation");
                return;
            }
            code = u.getFragment();
        }
        final String full = code;
        app.command(
                "preview_invite",
                r -> {
                    JSONObject p = (JSONObject) r;
                    app.confirm(
                            "Use " + p.optString("name") + " as your delivery device?",
                            "Encrypted messages for chats you administer may be held on this"
                                    + " device. Its operator can see routing metadata.",
                            "Use device",
                            () ->
                                    app.command(
                                            "set_default_keeper",
                                            v -> keeper(),
                                            "enabled",
                                            true,
                                            "code",
                                            full));
                },
                "code",
                full);
    }

    void addToGroup(String chat, JSONArray contacts) {
        List<JSONObject> choices = new ArrayList<>();
        for (JSONObject c : ChatsActivity.objects(contacts))
            if (!c.optBoolean("awaitingKeys")) choices.add(c);
        if (choices.isEmpty()) {
            app.toast("Save the delivery device’s signed invitation first");
            return;
        }
        String[] labels = new String[choices.size()];
        for (int i = 0; i < labels.length; i++) labels[i] = choices.get(i).optString("name");
        new AlertDialog.Builder(app)
                .setTitle("Choose a delivery device")
                .setItems(
                        labels,
                        (d, i) ->
                                app.confirm(
                                        "Add " + labels[i] + "?",
                                        "It will hold encrypted messages for this chat and observe"
                                                + " routing metadata.",
                                        "Add",
                                        () ->
                                                app.command(
                                                        "add_keeper",
                                                        r -> app.toast("Delivery device added"),
                                                        "id",
                                                        chat,
                                                        "keeper",
                                                        choices.get(i).optString("id"))))
                .setNegativeButton("Cancel", null)
                .show();
    }
}
