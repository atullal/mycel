package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.function.Consumer;

/** Preview is transient. Only an explicit selection followed by Apply writes a preference. */
final class ChatColorSheet {
    private final Activity activity;
    private final MycelSheet sheet;
    private final Map<String, ImageView> checks = new LinkedHashMap<>();
    private final TextView preview;
    private String pending;
    private boolean picked;

    ChatColorSheet(Activity activity, String current, Consumer<String> apply) {
        this.activity = activity;
        sheet = new MycelSheet(activity, null, activity.getString(R.string.share_cancel), null, null);
        TextView title = MycelUi.text(activity, activity.getString(R.string.chat_color),
                MycelUi.Type.TITLE, MycelUi.color(activity, R.color.mycel_ink));
        title.setGravity(Gravity.CENTER);
        MycelUi.heading(title);
        sheet.body.addView(title, -1, -2);

        TextView note = MycelUi.text(activity, activity.getString(R.string.chat_color_note),
                MycelUi.Type.META, MycelUi.color(activity, R.color.mycel_ink_2));
        note.setGravity(Gravity.CENTER);
        note.setPadding(dp(20), dp(6), dp(20), dp(18));
        sheet.body.addView(note, -1, -2);
        preview = MycelUi.text(activity, activity.getString(R.string.chat_color_sample), MycelUi.Type.BODY, 0);
        preview.setPadding(dp(14), dp(10), dp(14), dp(10));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.gravity = Gravity.END;
        at.setMargins(dp(20), 0, dp(20), dp(16));
        sheet.body.addView(preview, at);

        option(ChatAppearance.DEFAULT);
        for (String choice : MycelChatColors.choices()) option(choice);
        showColor(current);
        sheet.button(activity.getString(R.string.chat_color_apply), MycelUi.PRIMARY, () -> {
            if (picked) apply.accept(pending);
        });
    }

    void show() { sheet.show(); }

    private int dp(int value) { return MycelUi.dp(activity, value); }

    private void option(String choice) {
        ChatAppearance colors = new ChatAppearance(activity, choice);
        String label = activity.getString(ChatAppearance.label(choice));
        ImageView check = MycelUi.glyph(activity, R.drawable.ic_check_lg, 22, colors.accent);
        check.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout row = MycelUi.listRow(activity, 0, label, null, check, () -> {
            picked = true;
            showColor(choice);
        });
        View swatch = new View(activity);
        swatch.setBackground(gradient(colors, dp(14)));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(28), dp(28));
        at.setMarginEnd(dp(12));
        row.addView(swatch, 0, at);
        row.setTag(56);
        checks.put(choice, check);
        sheet.addRow(row);
    }

    private GradientDrawable gradient(ChatAppearance colors, int radius) {
        GradientDrawable fill = new GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM, new int[] {colors.top, colors.bottom});
        fill.setCornerRadius(radius);
        return fill;
    }

    private void showColor(String choice) {
        pending = choice;
        ChatAppearance colors = new ChatAppearance(activity, choice);
        preview.setBackground(gradient(colors, dp(18)));
        preview.setTextColor(colors.ink);
        for (Map.Entry<String, ImageView> option : checks.entrySet()) {
            boolean selected = choice.equals(option.getKey());
            ImageView check = option.getValue();
            check.setVisibility(selected ? View.VISIBLE : View.INVISIBLE);
            ((View) check.getParent()).setSelected(selected);
        }
    }
}
