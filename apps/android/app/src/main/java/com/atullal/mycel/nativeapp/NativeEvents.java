package com.atullal.mycel.nativeapp;

import android.app.NotificationManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONArray;
import org.json.JSONObject;

import java.lang.ref.WeakReference;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

/**
 * Observes the running node even when the activity is hidden. Calls go to CallCenter; message,
 * request and invitation alerts to MessageAlerts. OS process death ends this observer.
 */
final class NativeEvents {
    static final String OPEN_CHAT = "com.atullal.mycel.OPEN_CHAT";
    private static NativeEvents instance;

    static synchronized NativeEvents get(Context context) {
        if (instance == null) instance = new NativeEvents(context.getApplicationContext());
        return instance;
    }

    private final Context context;
    private final NotificationManager notifications;
    private final SharedPreferences settings;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ScheduledExecutorService worker = Executors.newSingleThreadScheduledExecutor();
    /**
     * Builds message alerts. Fetching a sender's photo can wait on the network, and that must
     * never hold up the next call event.
     */
    private final ExecutorService alerts = Executors.newSingleThreadExecutor();
    private volatile WeakReference<ChatsActivity> activity = new WeakReference<>(null);
    private volatile String openChat;
    private long cursor = 0;

    private NativeEvents(Context app) {
        context = app;
        settings = Core.profileSettings(app);
        notifications = app.getSystemService(NotificationManager.class);
        worker.scheduleWithFixedDelay(this::read, 0, 900, TimeUnit.MILLISECONDS);
    }

    void foreground(ChatsActivity current, String chat) {
        CallCenter.foreground(context, true);
        activity = new WeakReference<>(current);
        openChat = chat;
    }

    void background(ChatsActivity current) {
        if (activity.get() == current) {
            CallCenter.foreground(context, false);
            activity = new WeakReference<>(null);
            openChat = null;
        }
    }

    /** Message alerts: Mycel's setting (on by default) and the system's permission. */
    boolean enabled() {
        return AlertSettings.messages(context) && notifications.areNotificationsEnabled();
    }

    void setEnabled(boolean on) {
        AlertSettings.setMessages(context, on);
        if (!on) alerts.execute(() -> MessageAlerts.withdrawAll(context));
    }

    private void read() {
        if (activity.get() == null && !enabled() && !CallCenter.wantsEvents(context)) return;
        try {
            JSONObject batch =
                    (JSONObject)
                            Core.run(
                                    "native_events",
                                    cursor < 0 ? new JSONObject() : Core.args("after", cursor));
            Map<String, JSONObject> latestCalls = new LinkedHashMap<>();
            JSONArray events = batch.getJSONArray("events");
            for (int i = 0; i < events.length(); i++) {
                JSONObject e = events.getJSONObject(i);
                String type = e.optString("type");
                if (type.equals("alert")) alert(e.getJSONObject("alert"));
                else if (type.equals("alertWithdrawn"))
                    withdraw(e.getString("thread"), e.isNull("key") ? null : e.getString("key"));
                else if (type.equals("callIncoming") || type.equals("callUpdated")) {
                    JSONObject c = e.getJSONObject("call");
                    latestCalls.put(c.getString("id"), c);
                } else if (type.equals("typing") || type.equals("transferProgress")) dispatch(e);
            }
            if (batch.optBoolean("reset")) {
                JSONArray calls = (JSONArray) Core.run("call_status", new JSONObject());
                for (int i = 0; i < calls.length(); i++) {
                    JSONObject c = calls.getJSONObject(i);
                    latestCalls.put(c.getString("id"), c);
                }
            }
            for (JSONObject c : latestCalls.values()) {
                CallCenter.update(context, c);
                dispatch(new JSONObject().put("type", "callUpdated").put("call", c));
            }
            cursor = batch.getLong("cursor");
        } catch (Exception e) {
            android.util.Log.w(
                    "Mycel", "Could not refresh native events: " + e.getClass().getSimpleName());
        }
    }

    private void dispatch(JSONObject event) {
        ChatsActivity target = activity.get();
        if (target != null)
            main.post(
                    () -> {
                        if (activity.get() == target) target.onNativeEvent(event);
                    });
    }

    private void withdraw(String thread, String key) {
        alerts.execute(() -> MessageAlerts.withdraw(context, thread, key));
    }

    private void alert(JSONObject a) throws Exception {
        String kind = a.getString("kind");
        if (kind.equals("incomingCall") || kind.equals("missedCall")) {
            CallCenter.alert(context, a);
            return;
        }
        String thread = a.getString("thread");
        if (!enabled() || settings.getBoolean("mute/" + thread, false)) return;
        // Never alert about the chat on screen; while Mycel is in front, the core says which
        // alerts still belong in the shade.
        String focused = openChat;
        if (activity.get() != null
                && (!a.optBoolean("foreground")
                        || (focused != null
                                && thread.equals(
                                        Core.run("alert_thread", Core.args("id", focused))))))
            return;
        alerts.execute(
                () -> {
                    try {
                        MessageAlerts.post(context, a);
                    } catch (Exception e) {
                        android.util.Log.w(
                                "Mycel", "Could not post an alert: " + e.getClass().getSimpleName());
                    }
                });
    }
}
