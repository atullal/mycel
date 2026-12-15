package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.provider.Settings;
import android.view.Gravity;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * Denied permissions (SCREENS.md section 11, gap audit A-M6). Each denied state says what Mycel
 * can't do, then offers Open settings, which goes straight to Mycel's page in system settings.
 */
final class Permissions {
    private Permissions() {}

    /** Mycel's App info page, where Permissions lists what it may use. */
    static void openSettings(Activity a) {
        Intent open =
                new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
                        .setData(Uri.fromParts("package", a.getPackageName(), null))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        a.startActivity(open);
    }

    /**
     * The denied sheet (Paper 21): a 56 fill circle with the feature's glyph, the title in
     * empty-title type, the reason and the way to fix it in body ink-2, then Open settings and
     * Not now.
     */
    static void deniedSheet(Activity a, int glyph, int title, int body) {
        MycelSheet sheet = new MycelSheet(a, null);
        LinearLayout content = MycelUi.column(a);
        content.setPadding(MycelUi.dp(a, 24), MycelUi.dp(a, 8), MycelUi.dp(a, 24), MycelUi.dp(a, 12));
        FrameLayout circle = new FrameLayout(a);
        circle.setBackground(MycelUi.circle(MycelUi.color(a, R.color.mycel_fill)));
        circle.addView(
                MycelUi.glyph(a, glyph, 26, MycelUi.color(a, R.color.mycel_ink)),
                new FrameLayout.LayoutParams(MycelUi.dp(a, 26), MycelUi.dp(a, 26), Gravity.CENTER));
        content.addView(circle, new LinearLayout.LayoutParams(MycelUi.dp(a, 56), MycelUi.dp(a, 56)));
        TextView t = MycelUi.text(a, a.getString(title), MycelUi.Type.EMPTY_TITLE, MycelUi.color(a, R.color.mycel_ink));
        MycelUi.heading(t);
        LinearLayout.LayoutParams tAt = new LinearLayout.LayoutParams(-1, -2);
        tAt.topMargin = MycelUi.dp(a, 20);
        content.addView(t, tAt);
        TextView b = MycelUi.text(a, a.getString(body), MycelUi.Type.BODY, MycelUi.color(a, R.color.mycel_ink_2));
        LinearLayout.LayoutParams bAt = new LinearLayout.LayoutParams(-1, -2);
        bAt.topMargin = MycelUi.dp(a, 8);
        content.addView(b, bAt);
        sheet.body.addView(content);
        sheet.button(a.getString(R.string.open_settings), MycelUi.PRIMARY, () -> openSettings(a));
        sheet.button(a.getString(R.string.not_now), MycelUi.QUIET, null);
        sheet.show();
    }

    /** A toast that says what's off, with Open settings (camera in a call, saving a photo). */
    static void deniedToast(Activity a, int message) {
        MycelUi.toast(a, a.getString(message), a.getString(R.string.open_settings), () -> openSettings(a), 0);
    }
}
