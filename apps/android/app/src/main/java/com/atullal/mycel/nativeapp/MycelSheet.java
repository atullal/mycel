package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

/**
 * A phone sheet (DESIGN.md 7.12): raised, top radius 24, shadow-pop, a scrim of ink at 30 %, a
 * grabber 36 x 5 in line, 6 from the top. The header is 56 including the grabber: the title
 * centred in title type, a quiet "Cancel" (400) leading and a quiet action (600) trailing, both
 * slots 88 wide. Enters on ease-enter 450 ms, leaves on ease-exit 220 ms.
 */
final class MycelSheet {
    private final Activity a;
    private final Dialog dialog;
    private final FrameLayout root;
    private final LinearLayout sheet;
    final LinearLayout body;
    private final View scrim;
    private boolean closing;
    private Runnable onClose;
    private final List<View> rows = new ArrayList<>();
    private LinearLayout rowGroup;

    MycelSheet(Activity a, String title) {
        this(a, title, null, null, null);
    }

    MycelSheet(Activity a, String title, String cancel, String action, Runnable onAction) {
        this.a = a;
        dialog = new Dialog(a, android.R.style.Theme_Translucent_NoTitleBar);
        root = new FrameLayout(a);
        scrim = new View(a);
        scrim.setBackgroundColor(MycelUi.color(a, R.color.mycel_scrim));
        scrim.setOnClickListener(v -> dismiss());
        scrim.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        root.addView(scrim, new FrameLayout.LayoutParams(-1, -1));
        sheet = MycelUi.column(a);
        float r = MycelUi.dimen(a, R.dimen.mycel_r_sheet);
        android.graphics.drawable.GradientDrawable face =
                MycelUi.corners(MycelUi.color(a, R.color.mycel_raised), r, r, 0, 0);
        // shadow-pop in light starts with a 1 px ring of ink at 5 %, so a white sheet has an edge.
        if (!MycelUi.night(a))
            face.setStroke(Math.max(1, MycelUi.dp(a, 1)), MycelUi.alpha(MycelUi.color(a, R.color.mycel_ink), 0.05f));
        sheet.setBackground(face);
        sheet.setElevation(MycelUi.dp(a, 16));
        sheet.setClickable(true);
        FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM);
        root.addView(sheet, at);

        FrameLayout header = new FrameLayout(a);
        View grabber = new View(a);
        grabber.setBackground(
                MycelUi.round(MycelUi.color(a, R.color.mycel_line), MycelUi.dp(a, 2.5f)));
        FrameLayout.LayoutParams grab =
                new FrameLayout.LayoutParams(
                        MycelUi.dp(a, 36), MycelUi.dp(a, 5), Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        grab.topMargin = MycelUi.dp(a, 6);
        header.addView(grabber, grab);
        if (title != null) {
            // A long title wraps to a second line rather than losing its end.
            TextView t = MycelUi.text(a, title, MycelUi.Type.TITLE, MycelUi.color(a, R.color.mycel_ink));
            t.setMaxLines(2);
            t.setEllipsize(android.text.TextUtils.TruncateAt.END);
            t.setGravity(Gravity.CENTER);
            MycelUi.heading(t);
            FrameLayout.LayoutParams tAt = new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER_VERTICAL);
            tAt.leftMargin = tAt.rightMargin = MycelUi.dp(a, 104);
            tAt.topMargin = MycelUi.dp(a, 8);
            tAt.bottomMargin = MycelUi.dp(a, 4);
            header.addView(t, tAt);
            // Two lines clear the grabber and leave room under the header.
            t.addOnLayoutChangeListener((v, x0, y0, x1, y1, ox0, oy0, ox1, oy1) -> {
                if (t.getLineCount() > 1 && tAt.topMargin != MycelUi.dp(a, 18)) {
                    tAt.topMargin = MycelUi.dp(a, 18);
                    tAt.bottomMargin = MycelUi.dp(a, 10);
                    t.post(t::requestLayout);
                }
            });
        }
        if (cancel != null) {
            TextView c = slot(cancel, false);
            c.setOnClickListener(v -> dismiss());
            header.addView(c, slotAt(Gravity.START));
        }
        if (action != null) {
            TextView act = slot(action, true);
            act.setOnClickListener(
                    v -> {
                        if (onAction != null) onAction.run();
                    });
            header.addView(act, slotAt(Gravity.END));
        }
        header.setMinimumHeight(MycelUi.dp(a, 56));
        sheet.addView(header, new LinearLayout.LayoutParams(-1, -2));

        ScrollView scroller = new ScrollView(a);
        body = MycelUi.column(a);
        body.setPadding(0, 0, 0, MycelUi.dp(a, 16));
        scroller.addView(body);
        sheet.addView(scroller, new LinearLayout.LayoutParams(-1, -2));
        root.setOnApplyWindowInsetsListener(
                (v, insets) -> {
                    sheet.setPadding(0, 0, 0, insets.getSystemWindowInsetBottom());
                    int max = (int) (a.getResources().getDisplayMetrics().heightPixels * 0.88f);
                    scroller.getLayoutParams().height = -2;
                    sheet.measure(
                            View.MeasureSpec.makeMeasureSpec(v.getWidth() > 0 ? v.getWidth() : a.getResources().getDisplayMetrics().widthPixels, View.MeasureSpec.EXACTLY),
                            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
                    if (sheet.getMeasuredHeight() > max)
                        scroller.getLayoutParams().height =
                                max - header.getMeasuredHeight() - insets.getSystemWindowInsetBottom();
                    return insets;
                });

        dialog.setContentView(root);
        Window w = dialog.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
            w.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
            w.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
            w.setDimAmount(0f);
            w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
            w.setNavigationBarColor(MycelUi.color(a, R.color.mycel_raised));
            w.setWindowAnimations(0);
        }
        dialog.setOnCancelListener(d -> finish());
    }

    private TextView slot(String label, boolean strong) {
        TextView t =
                MycelUi.text(a, label, MycelUi.Type.BODY, MycelUi.color(a, R.color.mycel_accent));
        if (strong) t.setTypeface(MycelUi.semibold(a));
        t.setGravity(strong ? Gravity.END | Gravity.CENTER_VERTICAL : Gravity.START | Gravity.CENTER_VERTICAL);
        t.setPadding(MycelUi.dp(a, 16), 0, MycelUi.dp(a, 16), 0);
        t.setSingleLine(true);
        t.setMinWidth(MycelUi.dp(a, 88));
        t.setBackground(MycelUi.pressable(a, Color.TRANSPARENT, MycelUi.dp(a, 12)));
        return t;
    }

    private FrameLayout.LayoutParams slotAt(int side) {
        FrameLayout.LayoutParams at =
                new FrameLayout.LayoutParams(-2, MycelUi.dp(a, 44), side | Gravity.CENTER_VERTICAL);
        at.topMargin = MycelUi.dp(a, 4);
        return at;
    }

    MycelSheet onClose(Runnable r) {
        onClose = r;
        return this;
    }

    /** A plain line of text under the header: preview 15/20 ink-2, 16 in. */
    MycelSheet note(String value) {
        TextView t = MycelUi.text(a, value, MycelUi.Type.PREVIEW, MycelUi.color(a, R.color.mycel_ink_2));
        t.setPadding(MycelUi.dp(a, 20), 0, MycelUi.dp(a, 20), MycelUi.dp(a, 12));
        body.addView(t);
        return this;
    }

    /** An action row (52, optional icon tile, chevron-free). Danger rows use the danger colour. */
    MycelSheet action(int icon, String label, boolean danger, Runnable run) {
        LinearLayout r =
                MycelUi.listRow(
                        a,
                        icon,
                        label,
                        null,
                        new View(a),
                        () -> {
                            dismiss();
                            run.run();
                        });
        if (danger) ((TextView) r.getChildAt(icon != 0 ? 1 : 0)).setTextColor(MycelUi.color(a, R.color.mycel_danger));
        addRow(r);
        return this;
    }

    /** Rows share one group with inset hairlines. */
    void addRow(View r) {
        if (rowGroup == null) {
            rowGroup = MycelUi.column(a);
            body.addView(rowGroup, new LinearLayout.LayoutParams(-1, -2));
        }
        if (!rows.isEmpty()) {
            View rule = new View(a);
            rule.setBackgroundColor(MycelUi.color(a, R.color.mycel_line_soft));
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, MycelUi.hairPx(a));
            Object inset = r.getTag();
            at.setMarginStart(MycelUi.dp(a, inset instanceof Integer ? (Integer) inset : 16));
            rowGroup.addView(rule, at);
        }
        rows.add(r);
        rowGroup.addView(r, new LinearLayout.LayoutParams(-1, -2));
    }

    /** Ends the current row group so the next rows start a new one. */
    void endGroup() {
        rowGroup = null;
        rows.clear();
    }

    /** A full-width button under the content, 20 in. */
    MycelSheet button(String label, int kind, Runnable run) {
        android.widget.Button b =
                MycelUi.button(
                        a,
                        label,
                        kind,
                        () -> {
                            dismiss();
                            if (run != null) run.run();
                        });
        b.setMinHeight(MycelUi.dp(a, 48));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.setMargins(MycelUi.dp(a, 20), MycelUi.dp(a, 8), MycelUi.dp(a, 20), 0);
        body.addView(b, at);
        return this;
    }

    MycelSheet show() {
        dialog.show();
        sheet.setVisibility(View.INVISIBLE);
        sheet.post(
                () -> {
                    sheet.setVisibility(View.VISIBLE);
                    if (MycelUi.reducedMotion(a)) return;
                    sheet.setTranslationY(sheet.getHeight());
                    sheet.animate()
                            .translationY(0)
                            .setDuration(MycelUi.DUR_ENTER)
                            .setInterpolator(MycelUi.EASE_ENTER);
                    scrim.setAlpha(0f);
                    scrim.animate().alpha(1f).setDuration(MycelUi.DUR_ENTER).setInterpolator(MycelUi.EASE_ENTER);
                });
        return this;
    }

    void dismiss() {
        if (closing) return;
        closing = true;
        if (MycelUi.reducedMotion(a) || !dialog.isShowing()) {
            finish();
            return;
        }
        sheet.animate()
                .translationY(sheet.getHeight())
                .setDuration(MycelUi.DUR_EXIT)
                .setInterpolator(MycelUi.EASE_EXIT)
                .withEndAction(this::finish);
        scrim.animate().alpha(0f).setDuration(MycelUi.DUR_EXIT).setInterpolator(MycelUi.EASE_EXIT);
    }

    private void finish() {
        closing = true;
        if (dialog.isShowing() && !a.isDestroyed()) dialog.dismiss();
        if (onClose != null) {
            Runnable r = onClose;
            onClose = null;
            r.run();
        }
    }

    Dialog dialog() {
        return dialog;
    }
}
