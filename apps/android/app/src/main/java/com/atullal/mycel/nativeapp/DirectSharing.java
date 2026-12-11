package com.atullal.mycel.nativeapp;

import android.app.AlertDialog;

import org.json.*;

import java.util.*;
import java.util.function.Consumer;

/** Each original participant explicitly authorizes the devices joining a new conversation. */
final class DirectSharing {
    private final ChatsActivity app;
    private final String original;

    DirectSharing(ChatsActivity app, String original) {
        this.app = app;
        this.original = original;
    }

    void open() {
        app.command("direct_share_state", state -> show((JSONObject) state), "id", original);
    }

    private void show(JSONObject state) {
        String step = state.optString("step");
        Map<String, Runnable> actions = new LinkedHashMap<>();
        if ("none".equals(step)) {
            actions.put(
                    "Choose linked devices",
                    () ->
                            choose(
                                    devices ->
                                            app.command(
                                                    "direct_share_offer",
                                                    out -> show((JSONObject) out),
                                                    "id",
                                                    original,
                                                    "devices",
                                                    devices)));
        }
        if (!state.isNull("code")) {
            String action = switchLabel(step);
            actions.put(
                    "Send " + action + " in this chat",
                    () ->
                            app.confirm(
                                    "Send " + action + "?",
                                    "They will review the signed code in this private chat.",
                                    "Send",
                                    () ->
                                            app.command(
                                                    "send_message",
                                                    ignored -> {
                                                        app.toast("Sent to the original chat");
                                                        app.select(original);
                                                    },
                                                    "id",
                                                    original,
                                                    "body",
                                                    state.optString("code"))));
        }
        actions.put(
                "Enter a sharing code",
                () -> app.askCode("Enter private chat sharing code", "", "Review", this::preview));
        if (!state.isNull("conversation"))
            actions.put(
                    "Open shared chat", () -> app.select(state.optString("conversation")));
        if ("pending".equals(step))
            actions.put(
                    "Retry device memberships",
                    () ->
                            app.command(
                                    "direct_share_retry",
                                    out -> show((JSONObject) out),
                                    "id",
                                    original));
        if ("offer".equals(step) || "response".equals(step))
            actions.put(
                    "Cancel unfinished request",
                    () ->
                            app.confirm(
                                    "Cancel sharing request?",
                                    "This cancels your pending local approval.",
                                    "Cancel request",
                                    () ->
                                            app.command(
                                                    "direct_share_clear",
                                                    out -> open(),
                                                    "id",
                                                    original)));
        app.menu("Share with my other devices", actions);
    }

    private static String switchLabel(String step) {
        if ("response".equals(step)) return "response";
        if ("receipt".equals(step)) return "receipt";
        return "offer";
    }

    void preview(String code) {
        app.command(
                "direct_share_preview",
                out -> {
                    JSONObject p = (JSONObject) out;
                    String step = p.optString("step"),
                            action =
                                    "accept".equals(step)
                                            ? "Choose my devices"
                                            : "authorize".equals(step) ? "Authorize" : "Finish";
                    String details =
                            p.optString("name")
                                    + " wants to share future messages in a new chat. Your"
                                    + " existing private messages stay on their original devices."
                                    + " Each linked device sends under its own identity.\n\n"
                                    + "Their devices: "
                                    + deviceNames(p.optJSONArray("devices"));
                    if (!p.isNull("ownDevices"))
                        details += "\nYour devices: " + deviceNames(p.optJSONArray("ownDevices"));
                    app.confirm(
                            "Review devices",
                            details,
                            action,
                            () -> {
                                Consumer<JSONArray> confirm =
                                        devices ->
                                                app.command(
                                                        "direct_share_confirm",
                                                        done -> show((JSONObject) done),
                                                        "id",
                                                        original,
                                                        "code",
                                                        code,
                                                        "devices",
                                                        devices);
                                if ("accept".equals(step)) choose(confirm);
                                else confirm.accept(new JSONArray());
                            });
                },
                "id",
                original,
                "code",
                code.trim());
    }

    private static String deviceNames(JSONArray devices) {
        List<String> names = new ArrayList<>();
        for (JSONObject d : ChatsActivity.objects(devices))
            names.add(d.optString("name") + " · " + d.optString("id"));
        return names.isEmpty() ? "None" : String.join("\n", names);
    }

    private void choose(Consumer<JSONArray> done) {
        app.command(
                "link_devices",
                result -> {
                    List<JSONObject> devices = new ArrayList<>();
                    for (JSONObject d : ChatsActivity.objects((JSONArray) result))
                        if ("companion".equals(d.optString("role"))
                                && "linked".equals(d.optString("state"))) devices.add(d);
                    String[] labels = new String[devices.size()];
                    boolean[] selected = new boolean[labels.length];
                    for (int i = 0; i < labels.length; i++)
                        labels[i] =
                                devices.get(i).optString("name")
                                        + " · "
                                        + devices.get(i).optString("id");
                    AlertDialog.Builder b =
                            new AlertDialog.Builder(app).setTitle("Choose your devices");
                    if (devices.isEmpty())
                        b.setMessage(
                                "You have no linked devices. The other person can choose theirs. The"
                                        + " original chat history stays on its current devices.");
                    else
                        b.setMultiChoiceItems(
                                labels,
                                selected,
                                (dialog, index, checked) -> selected[index] = checked);
                    b.setNegativeButton("Cancel", null)
                            .setPositiveButton(
                                    "Continue",
                                    (dialog, which) -> {
                                        JSONArray ids = new JSONArray();
                                        for (int i = 0; i < selected.length; i++)
                                            if (selected[i])
                                                ids.put(devices.get(i).optString("id"));
                                        if (ids.length() > 6) {
                                            app.toast("Choose up to six devices");
                                            return;
                                        }
                                        done.accept(ids);
                                    })
                            .show();
                });
    }
}
