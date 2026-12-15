package com.atullal.mycel.nativeapp;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.graphics.Color;
import android.os.Build;
import android.os.PersistableBundle;
import android.text.BidiFormatter;
import android.view.Gravity;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.integration.android.IntentIntegrator;
import com.journeyapps.barcodescanner.BarcodeEncoder;

import org.json.JSONObject;

import java.util.Collections;
import java.util.Date;

/** The admin issues a signed offer and separately approves each signed reply. */
final class GroupInvitations {
    private final ChatsActivity app;

    GroupInvitations(ChatsActivity app) {
        this.app = app;
    }

    static boolean isGroupCode(String code) {
        return code.startsWith("MG1-") || code.startsWith("MR1-");
    }

    private String text(int id, Object... args) {
        return app.getString(id, args);
    }

    private int dp(int value) {
        return MycelUi.dp(app, value);
    }

    private MycelSheet sheet(int title) {
        return new MycelSheet(app, text(title), text(android.R.string.cancel), null, null);
    }

    void open(String groupId) {
        MycelSheet options = sheet(R.string.group_codes);
        if (groupId != null) {
            options.note(text(R.string.group_limit));
            options.action(R.drawable.ic_qr, text(R.string.group_create), false, () ->
                    app.confirm(text(R.string.group_confirm_create), text(R.string.group_create_detail),
                            text(R.string.group_create), () ->
                                    app.command("group_invite_create", out -> show((JSONObject) out, groupId),
                                            "id", groupId)));
        } else {
            options.note(text(R.string.group_scan_detail));
        }
        options.action(R.drawable.ic_scan, text(R.string.group_scan), false, this::scan);
        options.action(R.drawable.ic_pencil, text(R.string.group_enter), false, () ->
                app.askCode(text(R.string.group_codes), "", text(R.string.group_review), this::preview));
        if (groupId != null) addRevoke(options, groupId);
        options.show();
    }

    private void scan() {
        new IntentIntegrator(app)
                .setDesiredBarcodeFormats(Collections.singletonList("QR_CODE"))
                .setPrompt(text(R.string.group_scan))
                .setBeepEnabled(false)
                .initiateScan();
    }

    private void addRevoke(MycelSheet options, String groupId) {
        options.action(R.drawable.ic_trash_lg, text(R.string.group_revoke), true, () ->
                app.confirm(text(R.string.group_confirm_revoke), text(R.string.group_revoke_detail),
                        text(R.string.group_revoke), () ->
                                app.command("group_invite_revoke",
                                        ignored -> app.toast(text(R.string.group_revoked)), "id", groupId)));
    }

    private String expiry(JSONObject packet) {
        return android.text.format.DateFormat.getTimeFormat(app).format(new Date(packet.optLong("expiresAt")));
    }

    // Names and group titles are peer supplied. Keep the verification text visibly separate.
    private String display(String value) {
        return BidiFormatter.getInstance().unicodeWrap(value.replaceAll("[\\p{Cc}\\p{Cf}\\p{Zl}\\p{Zp}]", " ").trim());
    }

    void preview(String input) {
        String code = input.trim();
        if (!isGroupCode(code) || code.length() > 2300) {
            app.alert(text(R.string.group_codes), text(R.string.group_invalid));
            return;
        }
        app.command("group_invite_preview", out -> {
            JSONObject p = (JSONObject) out;
            boolean approving = "approve".equals(p.optString("step"));
            if ((!approving && !"respond".equals(p.optString("step")))
                    || approving != code.startsWith("MR1-")
                    || p.optString("reference").isEmpty()) {
                app.alert(text(R.string.group_codes), text(R.string.group_invalid));
                return;
            }
            MycelSheet review = sheet(approving ? R.string.group_approve_heading : R.string.group_offer_heading);
            review.note(text(approving ? R.string.group_member : R.string.group_admin,
                    display(p.optString("title")), display(p.optString("name"))));
            review.note(text(R.string.group_compare, p.optString("reference"), expiry(p)));
            review.note(text(approving ? R.string.group_approve_detail : R.string.group_reply_detail));
            review.button(text(approving ? R.string.group_approve : R.string.group_reply), MycelUi.PRIMARY, () -> {
                if (approving) {
                    app.command("group_invite_approve", result -> {
                        app.toast(text(R.string.group_approved));
                        app.select(((JSONObject) result).optString("id"));
                    }, "code", code);
                } else {
                    app.command("group_invite_respond", result -> show((JSONObject) result, null), "code", code);
                }
            });
            review.show();
        }, "code", code);
    }

    private void show(JSONObject packet, String groupId) {
        boolean offer = groupId != null;
        String code = packet.optString("code");
        MycelSheet view = sheet(offer ? R.string.group_offer_heading : R.string.group_response_heading);
        TextView title = MycelUi.text(app, display(packet.optString("title")), MycelUi.Type.NAME,
                MycelUi.color(app, R.color.mycel_ink));
        title.setGravity(Gravity.CENTER);
        title.setPadding(dp(20), 0, dp(20), dp(12));
        view.body.addView(title, -1, -2);
        try {
            ImageView qr = new ImageView(app);
            qr.setImageBitmap(new BarcodeEncoder().encodeBitmap(code, BarcodeFormat.QR_CODE, 960, 960));
            qr.setContentDescription(text(offer ? R.string.group_offer_heading : R.string.group_response_heading));
            qr.setBackground(MycelUi.round(Color.WHITE, dp(16)));
            qr.setPadding(dp(10), dp(10), dp(10), dp(10));
            int edge = Math.min(dp(280), app.getResources().getDisplayMetrics().widthPixels - dp(40));
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(edge, edge);
            at.gravity = Gravity.CENTER_HORIZONTAL;
            at.bottomMargin = dp(14);
            view.body.addView(qr, at);
        } catch (Exception e) {
            view.note(text(R.string.group_cannot_display));
        }
        view.note(text(R.string.group_compare, packet.optString("reference"), expiry(packet)));
        view.note(text(offer ? R.string.group_show_offer : R.string.group_show_response));
        if (offer) view.action(R.drawable.ic_scan, text(R.string.group_scan_reply), false, this::scan);
        view.action(R.drawable.ic_copy, text(R.string.group_copy), false, () -> {
            ClipData data = ClipData.newPlainText(text(R.string.group_codes), code);
            if (Build.VERSION.SDK_INT >= 33) {
                PersistableBundle extras = new PersistableBundle();
                extras.putBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE, true);
                data.getDescription().setExtras(extras);
            }
            app.getSystemService(ClipboardManager.class).setPrimaryClip(data);
            app.toast(text(R.string.group_copied));
        });
        view.action(R.drawable.ic_share, text(R.string.group_share), false,
                () -> app.startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND)
                        .setType("text/plain").putExtra(Intent.EXTRA_TEXT, code), null)));
        if (offer) addRevoke(view, groupId);
        view.show();
    }
}
