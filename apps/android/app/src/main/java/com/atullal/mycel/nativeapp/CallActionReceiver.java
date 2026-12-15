package com.atullal.mycel.nativeapp;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import org.json.JSONObject;

/** Notification buttons are bound to a particular call, including after process death. */
public final class CallActionReceiver extends BroadcastReceiver {
    static final String DECLINE = "com.atullal.mycel.DECLINE";
    static final String HANG_UP = "com.atullal.mycel.HANG_UP";

    @Override public void onReceive(Context context, Intent intent) {
        String id = intent.getStringExtra(CallActivity.EXTRA_CALL);
        boolean decline = DECLINE.equals(intent.getAction());
        if (id == null || (!decline && !HANG_UP.equals(intent.getAction()))) return;
        PendingResult result = goAsync();
        Context app = context.getApplicationContext();
        Core.worker.execute(() -> {
            try {
                Core.ensureOpen(app);
                JSONObject call = CallActivity.find(id);
                if (call != null && decline == CallCenter.incoming(call)) {
                    Core.run(decline ? "decline_call" : "end_call", Core.args("call", id));
                }
            } catch (Exception failed) {
                android.util.Log.w("Mycel", "Could not update call");
            } finally {
                CallNotifications.cancelIncoming(app, id);
                result.finish();
            }
        });
    }
}
