package com.atullal.mycel.nativeapp;

import android.app.ActivityManager;
import android.content.Context;
import android.text.InputType;
import android.view.WindowManager;
import android.widget.EditText;
import android.widget.LinearLayout;

/** Only Android clears the sandbox, including prior restored profiles and all permissions. */
final class DeviceReset {
    private DeviceReset() {}

    static void review(ChatsActivity app) {
        String word = app.getString(R.string.erase_word);
        MycelSheet sheet = new MycelSheet(app, app.getString(R.string.erase_title),
                app.getString(android.R.string.cancel), null, null);
        sheet.note(app.getString(R.string.erase_body));
        sheet.note(app.getString(R.string.erase_scope));
        if (WakeDelivery.available()) sheet.note(app.getString(R.string.erase_wake));
        String prompt = app.getString(R.string.erase_type, word);
        sheet.note(prompt);
        EditText confirm = new EditText(app);
        confirm.setHint(word);
        confirm.setContentDescription(prompt);
        confirm.setSingleLine();
        confirm.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        confirm.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);
        confirm.setSaveEnabled(false);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.setMarginStart(MycelUi.dp(app, 20));
        at.setMarginEnd(MycelUi.dp(app, 20));
        sheet.body.addView(confirm, at);
        android.widget.Button erase = MycelUi.button(app, app.getString(R.string.erase_action),
                MycelUi.DESTRUCTIVE, () -> {
                    if (!word.equals(confirm.getText().toString().trim())) {
                        confirm.setError(prompt);
                        confirm.requestFocus();
                        return;
                    }
                    sheet.dismiss();
                    app.toast(app.getString(R.string.erase_running));
                    Context context = app.getApplicationContext();
                    Core.worker.execute(() -> {
                        // A broker may be unreachable. Offline users can still erase this phone.
                        try {
                            Core.run("wake_disable", Core.args());
                        } catch (Exception ignored) {
                            // The remote registration expires without renewals.
                        }
                        try {
                            if (context.getSystemService(ActivityManager.class).clearApplicationUserData()) return;
                        } catch (SecurityException ignored) {
                            // Device management can prohibit this operation.
                        }
                        app.runOnUiThread(() -> {
                            if (!app.isDestroyed() && !app.isFinishing())
                                app.alert(app.getString(R.string.erase_title), app.getString(R.string.erase_error));
                        });
                    });
                });
        LinearLayout.LayoutParams button = new LinearLayout.LayoutParams(at);
        button.topMargin = MycelUi.dp(app, 16);
        sheet.body.addView(erase, button);
        sheet.dialog().getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        sheet.show();
    }
}
