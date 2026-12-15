package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.text.SpannableString;
import android.text.Spanned;
import android.text.style.ForegroundColorSpan;
import android.text.style.RelativeSizeSpan;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

import org.json.JSONArray;
import org.json.JSONObject;

/** Each original participant explicitly authorizes the devices joining a new conversation. */
final class DirectSharing {
    private static final int MAX_DEVICES = 6;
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
            actions.put(app.getString(R.string.direct_choose), () -> choose(null, devices ->
                    app.command("direct_share_offer", out -> show((JSONObject) out),
                            "id", original, "devices", devices)));
        }
        if (!state.isNull("code")) {
            int label;
            switch (step) {
                case "offer": label = R.string.direct_send_request; break;
                case "response": label = R.string.direct_send_response; break;
                case "receipt": label = R.string.direct_send_approval; break;
                default:
                    app.toast(app.getString(R.string.direct_invalid));
                    return;
            }
            actions.put(app.getString(label), () -> {
                String details = sendDetails(app, state);
                if (details == null) {
                    app.toast(app.getString(R.string.direct_invalid));
                    return;
                }
                app.confirm(app.getString(R.string.direct_send_title), details, app.getString(R.string.direct_send),
                        () -> app.command("send_message", ignored -> {
                            app.toast(app.getString(R.string.direct_sent));
                            app.select(original);
                        }, "id", original, "body", state.optString("code")));
            });
        }
        actions.put(app.getString(R.string.direct_enter), () ->
                app.askCode(app.getString(R.string.direct_code), "", app.getString(R.string.group_review), this::preview));
        if (!state.isNull("conversation"))
            actions.put(app.getString(R.string.direct_open), () -> app.select(state.optString("conversation")));
        if ("pending".equals(step))
            actions.put(app.getString(R.string.direct_retry), () ->
                    app.command("direct_share_retry", out -> show((JSONObject) out), "id", original));
        if ("offer".equals(step) || "response".equals(step))
            actions.put(app.getString(R.string.direct_cancel), () ->
                    app.confirm(app.getString(R.string.direct_cancel_title),
                            app.getString(R.string.direct_cancel_detail), app.getString(R.string.direct_cancel),
                            () -> app.command("direct_share_clear", out -> open(), "id", original)));
        app.menu(app.getString(R.string.direct_title), actions);
    }

    // On a retry, show the local selection signed into this step, even if the
    // current list of linked devices has changed since the original review.
    static String sendDetails(Context c, JSONObject state) {
        JSONArray signed = state.optJSONArray("devices");
        if (!validList(signed)) return null;
        StringBuilder detail = new StringBuilder(c.getString(R.string.direct_send_detail))
                .append("\n\n").append(c.getString(R.string.direct_ours));
        if (signed.length() == 0) detail.append("\n").append(c.getString(R.string.settings_no_device));
        for (JSONObject device : ChatsActivity.objects(signed))
            detail.append("\n\n").append(caption(c, device));
        return detail.toString();
    }

    void preview(String code) {
        String trimmed = code.trim();
        app.command("direct_share_preview", out -> {
            JSONObject preview = (JSONObject) out;
            Consumer<JSONArray> confirm = devices ->
                    app.command("direct_share_confirm", done -> show((JSONObject) done),
                            "id", original, "code", trimmed, "devices", devices);
            if ("accept".equals(preview.optString("step")) && canReview(preview)) choose(preview, confirm);
            else review(preview, null, confirm);
        }, "id", original, "code", trimmed);
    }

    // Only the first step chooses local companions. Later steps must display
    // both signed lists and pass no replacement device IDs to the core.
    static boolean canReview(JSONObject preview) {
        String step = preview.optString("step");
        JSONArray theirs = preview.optJSONArray("devices");
        if (!validList(theirs)) return false;
        if ("accept".equals(step)) return true;
        JSONArray ours = preview.optJSONArray("ownDevices");
        return ("authorize".equals(step) || "finish".equals(step))
                && validList(ours) && ours.length() + theirs.length() > 0;
    }

    private static boolean validList(JSONArray devices) {
        if (devices == null || devices.length() > MAX_DEVICES) return false;
        for (int i = 0; i < devices.length(); i++) {
            JSONObject item = devices.optJSONObject(i);
            if (item == null || !item.optString("id").matches("[0-9a-f]{64}")) return false;
        }
        return true;
    }

    private void choose(JSONObject offer, Consumer<JSONArray> done) {
        app.command("link_devices", out -> review(offer, (JSONArray) out, done));
    }

    private void review(JSONObject preview, JSONArray local, Consumer<JSONArray> done) {
        MycelSheet sheet = new MycelSheet(app, app.getString(R.string.direct_title),
                app.getString(R.string.share_cancel), null, null);
        sheet.body.addView(reviewBody(app, preview, local, devices -> {
            sheet.dismiss();
            done.accept(devices);
        }));
        sheet.show();
    }

    // Keep an untrusted name on its own line. Its direction must never
    // change the order of the identifier or introduce a second device.
    private static String name(Context c, JSONObject record, int fallback) {
        String value = record.optString("name")
                .replaceAll("[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]", "")
                .replaceAll("[\\s\\p{Z}\\p{Cc}]+", " ").trim();
        return value.isEmpty() ? c.getString(fallback) : "\u2068" + value + "\u2069";
    }

    private static CharSequence caption(Context c, JSONObject device) {
        String title = name(c, device, R.string.direct_unnamed);
        SpannableString text = new SpannableString(title + "\n\u2066" + device.optString("id") + "\u2069");
        text.setSpan(new RelativeSizeSpan(0.82f), title.length() + 1, text.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        text.setSpan(new ForegroundColorSpan(MycelUi.color(c, R.color.mycel_ink_2)),
                title.length() + 1, text.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        return text;
    }

    private static void line(LinearLayout body, CharSequence text, boolean heading) {
        Context c = body.getContext();
        TextView label = MycelUi.text(c, text, heading ? MycelUi.Type.NAME : MycelUi.Type.PREVIEW,
                MycelUi.color(c, heading ? R.color.mycel_ink : R.color.mycel_ink_2));
        if (heading) MycelUi.heading(label);
        label.setPadding(0, 0, 0, MycelUi.dp(c, 10));
        body.addView(label);
    }

    private static void signedDevices(LinearLayout body, String title, JSONArray devices) {
        Context c = body.getContext();
        line(body, title, true);
        if (devices.length() == 0) line(body, c.getString(R.string.settings_no_device), false);
        for (JSONObject device : ChatsActivity.objects(devices)) line(body, caption(c, device), false);
    }

    /** No preview starts a new request. An incoming request includes only the sender's list. */
    static LinearLayout reviewBody(Context c, JSONObject preview, JSONArray local, Consumer<JSONArray> done) {
        LinearLayout body = MycelUi.column(c);
        int margin = MycelUi.dp(c, 20);
        body.setPadding(margin, 0, margin, 0);
        line(body, c.getString(R.string.direct_notice), false);
        if (preview != null) {
            if (!canReview(preview)) {
                line(body, c.getString(R.string.direct_invalid), false);
                return body;
            }
            String peer = name(c, preview, R.string.direct_contact);
            signedDevices(body, c.getString(R.string.direct_theirs, peer), preview.optJSONArray("devices"));
            if (!"accept".equals(preview.optString("step"))) {
                signedDevices(body, c.getString(R.string.direct_ours), preview.optJSONArray("ownDevices"));
                int label = "authorize".equals(preview.optString("step")) ? R.string.direct_create : R.string.direct_join;
                addButton(body, label, () -> done.accept(new JSONArray()));
                return body;
            }
        }

        boolean required = preview != null && preview.optJSONArray("devices").length() == 0;
        List<CheckBox> choices = new ArrayList<>();
        line(body, c.getString(R.string.settings_links), true);
        List<JSONObject> devices = ChatsActivity.objects(local);
        devices.removeIf(d -> !"companion".equals(d.optString("role")) || !"linked".equals(d.optString("state")));
        if (devices.isEmpty()) {
            int note = required ? R.string.direct_link_first
                    : preview == null ? R.string.direct_empty_offer : R.string.direct_empty_reply;
            line(body, c.getString(note), false);
            if (required) return body;
        } else {
            line(body, c.getString(required ? R.string.direct_required : R.string.direct_optional), false);
        }
        for (JSONObject device : devices) {
            CheckBox box = new CheckBox(c);
            MycelUi.type(box, MycelUi.Type.BODY);
            box.setTextColor(MycelUi.color(c, R.color.mycel_ink));
            box.setText(caption(c, device));
            box.setSingleLine(false);
            box.setMinHeight(MycelUi.dp(c, 48));
            int space = MycelUi.dp(c, 8);
            box.setPaddingRelative(space, space, 0, space);
            choices.add(box);
            body.addView(box);
        }

        Button next = addButton(body, R.string.intro_continue, () -> {
            JSONArray ids = new JSONArray();
            for (int i = 0; i < choices.size(); i++)
                if (choices.get(i).isChecked()) ids.put(devices.get(i).optString("id"));
            for (CheckBox choice : choices) choice.setEnabled(false);
            done.accept(ids);
        });
        MycelUi.enable(next, !required);
        for (CheckBox box : choices) {
            box.setOnCheckedChangeListener((button, checked) -> {
                int count = 0;
                for (CheckBox choice : choices) if (choice.isChecked()) count++;
                if (count > MAX_DEVICES) {
                    button.setChecked(false);
                    return;
                }
                MycelUi.enable(next, count > 0 || !required);
                for (CheckBox choice : choices)
                    MycelUi.enable(choice, choice.isChecked() || count < MAX_DEVICES);
            });
        }
        return body;
    }

    private static Button addButton(LinearLayout body, int label, Runnable submit) {
        Context c = body.getContext();
        Button button = MycelUi.button(c, c.getString(label), MycelUi.PRIMARY, null);
        button.setMinHeight(MycelUi.dp(c, 48));
        button.setOnClickListener(v -> {
            if (!v.isEnabled()) return;
            MycelUi.enable(v, false);
            submit.run();
        });
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.topMargin = MycelUi.dp(c, 8);
        body.addView(button, at);
        return button;
    }
}
