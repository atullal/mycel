package com.atullal.mycel.nativeapp;

import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.view.Gravity;
import android.widget.*;

import com.google.zxing.BarcodeFormat;
import com.journeyapps.barcodescanner.BarcodeEncoder;

import org.json.*;

import java.util.*;

final class DeviceLinks {
    private final ChatsActivity app;

    DeviceLinks(ChatsActivity app) {
        this.app = app;
    }

    void open(JSONArray conversations) {
        app.command(
                "link_devices",
                records ->
                        app.command(
                                "link_pending",
                                result -> {
                                    JSONObject pending = (JSONObject) result;
                                    String step = pending.optString("step", "none");
                                    Map<String, Runnable> choices = new LinkedHashMap<>();
                                    if ("none".equals(step))
                                        choices.put("Link a device", () -> app.confirm(
                                                app.getString(R.string.link_preview_title),
                                                app.getString(R.string.link_preview_body),
                                                app.getString(R.string.link_choose), () -> offer(conversations)));
                                    else {
                                        boolean offer = "offer".equals(step);
                                        choices.put(
                                                offer
                                                        ? "Show pending offer"
                                                        : "Show pending response",
                                                () ->
                                                        code(
                                                                offer
                                                                        ? "Link offer"
                                                                        : "Device response",
                                                                pending.optString("code"),
                                                                offer
                                                                        ? "Open this code on the"
                                                                                + " device you want"
                                                                                + " to link."
                                                                        : "Return this response to"
                                                                                + " the authorizing"
                                                                                + " device."));
                                        choices.put(
                                                "Cancel pending link",
                                                () ->
                                                        app.confirm(
                                                                "Cancel this link?",
                                                                "The unfinished code will no longer"
                                                                        + " work on this device.",
                                                                "Cancel link",
                                                                () ->
                                                                        app.command(
                                                                                "link_cancel",
                                                                                ok ->
                                                                                        open(
                                                                                                conversations))));
                                    }
                                    choices.put(
                                            "Enter a linking code",
                                            () ->
                                                    app.askCode(
                                                            "Enter linking code",
                                                            "",
                                                            "Review",
                                                            this::preview));
                                    choices.put("Scan linking QR", app::scanLinkCode);
                                    for (JSONObject d :
                                            ChatsActivity.objects((JSONArray) records)) {
                                        String id = d.optString("id");
                                        choices.put(
                                                d.optString("name")
                                                        + " · "
                                                        + d.optString("role")
                                                        + " · "
                                                        + d.optString("state")
                                                        + " · "
                                                        + id.substring(0, Math.min(6, id.length())),
                                                () -> device(d));
                                    }
                                    app.menu("Linked devices", choices);
                                }));
    }

    private void offer(JSONArray conversations) {
        List<JSONObject> eligible = new ArrayList<>();
        for (JSONObject c : ChatsActivity.objects(conversations))
            if (!c.optBoolean("direct")
                    && c.optBoolean("active")
                    && !c.optBoolean("request")
                    && "admin".equals(c.optString("myRole"))) eligible.add(c);
        String[] names = new String[eligible.size()];
        boolean[] selected = new boolean[names.length];
        for (int i = 0; i < names.length; i++) names[i] = eligible.get(i).optString("title");
        AlertDialog.Builder dialog =
                new AlertDialog.Builder(app).setTitle("Groups for this device");
        if (names.length > 0)
            dialog.setMultiChoiceItems(names, selected, (d, i, on) -> selected[i] = on);
        else
            dialog.setMessage(
                    "You have no groups to share yet. A linked device has its own direct chats.");
        dialog.setNegativeButton("Cancel", null)
                .setPositiveButton(
                        "Create offer",
                        (d, w) -> {
                            JSONArray groups = new JSONArray();
                            for (int i = 0; i < selected.length; i++)
                                if (selected[i]) groups.put(eligible.get(i).optString("id"));
                            app.command(
                                    "link_offer",
                                    out ->
                                            code(
                                                    "Link offer",
                                                    ((JSONObject) out).optString("code"),
                                                    "Open this code on the device you want to"
                                                            + " link."),
                                    "groups",
                                    groups);
                        })
                .show();
    }

    void preview(String code) {
        String value = code.trim();
        if (value.isEmpty()) return;
        app.command(
                "link_preview",
                out -> {
                    JSONObject p = (JSONObject) out;
                    String step = p.optString("step");
                    String action =
                            step.equals("authorize")
                                    ? "Authorize"
                                    : step.equals("finish") ? "Finish" : "Accept";
                    String details =
                            p.optString("name")
                                    + "\nDevice ID: "
                                    + p.optString("id")
                                    + "\nGroups: "
                                    + groupNames(p.optJSONArray("groups"))
                                    + "\n"
                                    + app.getString(R.string.link_preview_body) + "\n"
                                    + "Expires "
                                    + java.text.DateFormat.getTimeInstance()
                                            .format(new Date(p.optLong("expiresAt")));
                    app.confirm(
                            action + " device link?",
                            details,
                            action,
                            () ->
                                    app.command(
                                            "link_confirm",
                                            done -> {
                                                JSONObject r = (JSONObject) done;
                                                String next = r.optString("step");
                                                if (next.equals("linked"))
                                                    app.toast("Device linked");
                                                else if (!r.isNull("code"))
                                                    code(
                                                            next.equals("receipt")
                                                                    ? "Link receipt"
                                                                    : "Device response",
                                                            r.optString("code"),
                                                            next.equals("receipt")
                                                                    ? "Finish on the companion"
                                                                            + " device using this"
                                                                            + " receipt."
                                                                    : "Return this response to the"
                                                                          + " authorizing device.");
                                            },
                                            "code",
                                            value));
                },
                "code",
                value);
    }

    private static String groupNames(JSONArray groups) {
        List<String> names = new ArrayList<>();
        for (JSONObject g : ChatsActivity.objects(groups)) names.add(g.optString("title"));
        return names.isEmpty() ? "None" : String.join(", ", names);
    }

    private void device(JSONObject d) {
        String name = d.optString("name", "Device");
        String info =
                "Device ID: "
                        + d.optString("id")
                        + "\nGroups: "
                        + groupNames(d.optJSONArray("groups"));
        AlertDialog.Builder dialog =
                new AlertDialog.Builder(app)
                        .setTitle(name)
                        .setMessage(info)
                        .setNegativeButton("Close", null);
        String state = d.optString("state"), id = d.optString("id");
        boolean owner = "companion".equals(d.optString("role"));
        if ("granting".equals(state)
                || "revoking".equals(state)
                || (owner && "linked".equals(state))) {
            dialog.setNeutralButton(
                    "linked".equals(state) ? "Show receipt" : "Retry",
                    (ignored, i) ->
                            app.command(
                                    "link_retry",
                                    result -> {
                                        JSONObject updated = (JSONObject) result;
                                        if (!updated.isNull("code"))
                                            code(
                                                    "Link receipt",
                                                    updated.optString("code"),
                                                    "Finish on the companion device using this"
                                                            + " receipt.");
                                        else if ("revoked".equals(updated.optString("state")))
                                            app.toast("Device unlinked");
                                        else
                                            app.toast(
                                                    "Link "
                                                            + updated.optString("state")
                                                            + " · Remaining groups: "
                                                            + groupNames(
                                                                    updated.optJSONArray(
                                                                            "remaining")));
                                    },
                                    "id",
                                    id));
        }
        if (!"revoking".equals(state) && !"revoked".equals(state)) {
            String action = owner ? "Revoke" : "Unlink";
            dialog.setPositiveButton(
                    action,
                    (v, i) ->
                            app.confirm(
                                    action + " " + name + "?",
                                    "This ends the companion device’s membership in the linked"
                                            + " groups. Previously received messages remain on that"
                                            + " device.",
                                    action,
                                    () ->
                                            app.command(
                                                    "link_revoke",
                                                    out -> {
                                                        JSONArray remaining =
                                                                ((JSONObject) out)
                                                                        .optJSONArray("remaining");
                                                        app.toast(
                                                                remaining == null
                                                                                || remaining
                                                                                                .length()
                                                                                        == 0
                                                                        ? "Device unlinked"
                                                                        : "Retry to finish"
                                                                                + " unlinking: "
                                                                                + groupNames(
                                                                                        remaining));
                                                    },
                                                    "id",
                                                    id)));
        }
        dialog.show();
    }

    private void code(String title, String value, String guidance) {
        LinearLayout box = new LinearLayout(app);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER);
        TextView text = new TextView(app);
        text.setText(guidance);
        box.addView(text);
        // A compact offer fits QR; larger group responses still travel intact through copy/share.
        if (value.length() < 2800)
            try {
                ImageView qr = new ImageView(app);
                qr.setImageBitmap(
                        new BarcodeEncoder().encodeBitmap(value, BarcodeFormat.QR_CODE, 640, 640));
                qr.setContentDescription(title + " QR code");
                box.addView(
                        qr, -1, Math.round(app.getResources().getDisplayMetrics().density * 210));
            } catch (Exception ignored) {
            }
        AlertDialog d =
                new AlertDialog.Builder(app)
                        .setTitle(title)
                        .setView(box)
                        .setNegativeButton("Done", null)
                        .setNeutralButton("Copy code", null)
                        .setPositiveButton("Share", null)
                        .create();
        d.setOnShowListener(
                v -> {
                    d.getButton(AlertDialog.BUTTON_NEUTRAL)
                            .setOnClickListener(
                                    b -> {
                                        app.getSystemService(ClipboardManager.class)
                                                .setPrimaryClip(
                                                        ClipData.newPlainText(
                                                                "Mycel linking code", value));
                                        app.toast("Code copied");
                                    });
                    d.getButton(AlertDialog.BUTTON_POSITIVE)
                            .setOnClickListener(
                                    b ->
                                            app.startActivity(
                                                    Intent.createChooser(
                                                            new Intent(Intent.ACTION_SEND)
                                                                    .setType("text/plain")
                                                                    .putExtra(
                                                                            Intent.EXTRA_TEXT,
                                                                            value),
                                                            null)));
                });
        d.show();
    }
}
