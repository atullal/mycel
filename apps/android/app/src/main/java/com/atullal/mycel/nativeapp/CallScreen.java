package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * Calls on true black (DESIGN.md 7.18). Incoming: caller avatar 96, the name in callName white
 * 24 below it, a line 15/20 white at 60 % with the call type and route. Decline and accept are
 * 64 circles, glyph 28 white, labels 13/16 white at 70 % 8 below, centres 112 apart; a 48
 * message circle (white at 12 %) sits 28 above the pair. Active calls keep the same layout with
 * mute, video and end in place of the pair.
 */
final class CallScreen {
    interface Actions {
        void accept();

        /** Accept a video call with the camera on. */
        void acceptVideo();

        void decline();

        void message();

        void end();

        void mute(boolean muted);

        void video();

        void minimise();
    }

    private final Activity a;
    private final Dialog dialog;
    private final TextView line;
    final String id;

    CallScreen(Activity a, String id, String peerId, String name, String subtitle, boolean incoming,
            boolean muted, boolean videoAllowed, Actions actions) {
        this(a, id, peerId, name, subtitle, incoming, false, muted, videoAllowed, actions);
    }

    /** As above; a video call adds "Accept with video" under the pair. */
    CallScreen(Activity a, String id, String peerId, String name, String subtitle, boolean incoming, boolean video,
            boolean muted, boolean videoAllowed, Actions actions) {
        this.a = a;
        this.id = id;
        dialog = new Dialog(a, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
        FrameLayout root = new FrameLayout(a);
        root.setBackgroundColor(MycelUi.color(a, R.color.mycel_brand_black));
        root.setFitsSystemWindows(true);

        LinearLayout top = MycelUi.column(a);
        top.setGravity(Gravity.CENTER_HORIZONTAL);
        top.addView(
                MycelUi.avatar(a, peerId, name, 96, null, Color.BLACK),
                new LinearLayout.LayoutParams(MycelUi.dp(a, 96), MycelUi.dp(a, 96)));
        TextView who = MycelUi.text(a, name, MycelUi.Type.CALL_NAME, Color.WHITE);
        who.setGravity(Gravity.CENTER);
        MycelUi.heading(who);
        LinearLayout.LayoutParams whoAt = new LinearLayout.LayoutParams(-2, -2);
        whoAt.topMargin = MycelUi.dp(a, 24);
        top.addView(who, whoAt);
        line = MycelUi.tabular(MycelUi.text(a, subtitle, MycelUi.Type.PREVIEW, MycelUi.color(a, R.color.mycel_on_black_2)));
        line.setGravity(Gravity.CENTER);
        line.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        LinearLayout.LayoutParams lineAt = new LinearLayout.LayoutParams(-2, -2);
        lineAt.topMargin = MycelUi.dp(a, 6);
        top.addView(line, lineAt);
        FrameLayout.LayoutParams topAt = new FrameLayout.LayoutParams(-1, -2, Gravity.TOP);
        topAt.topMargin = MycelUi.dp(a, 96);
        root.addView(top, topAt);

        LinearLayout bottom = MycelUi.column(a);
        bottom.setGravity(Gravity.CENTER_HORIZONTAL);
        if (incoming) {
            bottom.addView(control(R.drawable.ic_message_circle_lg, 48, 22,
                    MycelUi.color(a, R.color.mycel_on_black_fill), "Message", 0, () -> {
                        dismiss();
                        actions.message();
                    }));
            LinearLayout pair = MycelUi.row(a);
            pair.setGravity(Gravity.CENTER);
            pair.addView(control(R.drawable.ic_phone_lg, 64, 28, MycelUi.color(a, R.color.mycel_danger),
                    "Decline", 135, actions::decline));
            pair.addView(new View(a), new LinearLayout.LayoutParams(MycelUi.dp(a, 112 - 80), 1));
            pair.addView(control(R.drawable.ic_phone_lg, 64, 28, MycelUi.color(a, R.color.mycel_call_accept),
                    "Accept", 0, actions::accept));
            LinearLayout.LayoutParams pairAt = new LinearLayout.LayoutParams(-2, -2);
            pairAt.topMargin = MycelUi.dp(a, 28);
            bottom.addView(pair, pairAt);
            if (video) {
                android.widget.Button withVideo = MycelUi.button(a, "Accept with video", MycelUi.QUIET, actions::acceptVideo);
                withVideo.setTextColor(Color.WHITE);
                LinearLayout.LayoutParams vAt = new LinearLayout.LayoutParams(-2, MycelUi.dp(a, 44));
                vAt.topMargin = MycelUi.dp(a, 16);
                bottom.addView(withVideo, vAt);
            }
        } else {
            LinearLayout row = MycelUi.row(a);
            row.setGravity(Gravity.CENTER | Gravity.BOTTOM);
            boolean[] on = {muted};
            LinearLayout mute = control(muted ? R.drawable.ic_mic_off_lg : R.drawable.ic_mic_lg, 64, 28,
                    MycelUi.color(a, R.color.mycel_on_black_fill), muted ? "Unmute" : "Mute", 0, null);
            mute.setOnClickListener(v -> {
                on[0] = !on[0];
                actions.mute(on[0]);
            });
            row.addView(mute);
            if (videoAllowed) {
                row.addView(new View(a), new LinearLayout.LayoutParams(MycelUi.dp(a, 24), 1));
                row.addView(control(R.drawable.ic_video_lg, 64, 28, MycelUi.color(a, R.color.mycel_on_black_fill),
                        "Video", 0, actions::video));
            }
            row.addView(new View(a), new LinearLayout.LayoutParams(MycelUi.dp(a, 24), 1));
            row.addView(control(R.drawable.ic_phone_lg, 64, 28, MycelUi.color(a, R.color.mycel_danger),
                    "End", 135, actions::end));
            bottom.addView(row);
        }
        FrameLayout.LayoutParams bottomAt = new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM);
        bottomAt.bottomMargin = MycelUi.dp(a, 56);
        root.addView(bottom, bottomAt);

        if (!incoming) {
            FrameLayout down = MycelUi.iconButton(a, R.drawable.ic_chevron_left_lg, 22, Color.WHITE, "Back to the chat", () -> {
                dismiss();
                actions.minimise();
            });
            down.getChildAt(0).setBackground(null);
            FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(MycelUi.dp(a, 44), MycelUi.dp(a, 44), Gravity.TOP | Gravity.START);
            at.setMargins(MycelUi.dp(a, 6), MycelUi.dp(a, 6), 0, 0);
            root.addView(down, at);
        }

        dialog.setContentView(root);
        Window w = dialog.getWindow();
        if (w != null) {
            w.setStatusBarColor(Color.BLACK);
            w.setNavigationBarColor(Color.BLACK);
            w.clearFlags(android.view.WindowManager.LayoutParams.FLAG_FULLSCREEN);
            new androidx.core.view.WindowInsetsControllerCompat(w, root).setAppearanceLightStatusBars(false);
            new androidx.core.view.WindowInsetsControllerCompat(w, root).setAppearanceLightNavigationBars(false);
        }
        dialog.setOnCancelListener(d -> actions.minimise());
    }

    private LinearLayout control(int glyph, int size, int glyphSize, int fill, String label, float rotate, Runnable run) {
        LinearLayout box = MycelUi.column(a);
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        FrameLayout circle = new FrameLayout(a);
        circle.setBackground(MycelUi.circle(fill));
        ImageView g = MycelUi.glyph(a, glyph, glyphSize, Color.WHITE);
        g.setRotation(rotate);
        circle.addView(g, new FrameLayout.LayoutParams(MycelUi.dp(a, glyphSize), MycelUi.dp(a, glyphSize), Gravity.CENTER));
        box.addView(circle, new LinearLayout.LayoutParams(MycelUi.dp(a, size), MycelUi.dp(a, size)));
        TextView t = MycelUi.text(a, label, MycelUi.Type.META, MycelUi.color(a, R.color.mycel_on_black_3));
        t.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tAt = new LinearLayout.LayoutParams(MycelUi.dp(a, 80), -2);
        tAt.topMargin = MycelUi.dp(a, 8);
        box.addView(t, tAt);
        box.setContentDescription(label);
        box.setClickable(true);
        box.setFocusable(true);
        if (run != null) box.setOnClickListener(v -> run.run());
        return box;
    }

    void setLine(String value) {
        line.setText(value);
    }

    boolean showing() {
        return dialog.isShowing();
    }

    void show() {
        dialog.show();
    }

    void dismiss() {
        if (dialog.isShowing() && !a.isDestroyed()) dialog.dismiss();
    }
}
