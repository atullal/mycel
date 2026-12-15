package com.atullal.mycel.nativeapp;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;

import androidx.core.app.RemoteInput;

import org.json.JSONObject;

/**
 * Reply and Mark as read from a message alert. Mycel may not be running, so the core opens
 * first; the work runs off the main thread while the broadcast is kept alive.
 */
public final class MessageActionReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        String action = intent.getAction();
        String thread = intent.getStringExtra(MessageAlerts.EXTRA_THREAD);
        String target = intent.getStringExtra(MessageAlerts.EXTRA_TARGET);
        if (thread == null || target == null) return;
        String reply = null;
        if (MessageAlerts.ACTION_REPLY.equals(action)) {
            Bundle typed = RemoteInput.getResultsFromIntent(intent);
            CharSequence text = typed == null ? null : typed.getCharSequence(MessageAlerts.REPLY_KEY);
            reply = text == null ? "" : text.toString().trim();
            if (reply.isEmpty()) return;
        } else if (!MessageAlerts.ACTION_MARK_READ.equals(action)) return;
        Context app = context.getApplicationContext();
        PendingResult pending = goAsync();
        String body = reply;
        new Thread(
                        () -> {
                            try {
                                handle(app, thread, target, body);
                            } finally {
                                pending.finish();
                            }
                        },
                        "mycel-alert-action")
                .start();
    }

    /**
     * Replying sends the message and marks the chat read: you've seen what you answered, so the
     * alert goes on every device. Mark as read does only the second half.
     */
    private static void handle(Context c, String thread, String target, String reply) {
        try {
            Core.ensureOpen(c);
            JSONObject chat = MessageAlerts.conversation(target);
            if (chat == null) {
                MessageAlerts.withdraw(c, thread, null);
                return;
            }
            String id = chat.getString("id");
            if (reply != null) {
                Core.run("send_message", Core.args("id", id, "body", reply));
                ChatShortcuts.reportUsed(c, id);
            }
            Core.run("mark_read", Core.args("id", id));
            MessageAlerts.withdraw(c, thread, null);
        } catch (Exception e) {
            android.util.Log.w("Mycel", "Alert action failed: " + e.getClass().getSimpleName());
            if (reply != null) MessageAlerts.replyFailed(c, thread, target);
        }
    }
}
