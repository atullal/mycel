package com.atullal.mycel.nativeapp;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONArray;
import org.json.JSONObject;

import java.lang.ref.WeakReference;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

/**
 * Observes the running node even when the activity is hidden. OS process death ends this observer.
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
    private volatile WeakReference<ChatsActivity> activity = new WeakReference<>(null);
    private volatile String openChat;
    private long cursor = 0;

    private NativeEvents(Context app) {
        context = app;
        settings = Core.profileSettings(app);
        notifications = app.getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(
                new NotificationChannel(
                        "chats", "Messages", NotificationManager.IMPORTANCE_DEFAULT));
        notifications.createNotificationChannel(
                new NotificationChannel("calls", "Calls", NotificationManager.IMPORTANCE_HIGH));
        worker.scheduleWithFixedDelay(this::read, 0, 900, TimeUnit.MILLISECONDS);
    }

    void foreground(ChatsActivity current, String chat) {
        activity = new WeakReference<>(current);
        openChat = chat;
    }

    void background(ChatsActivity current) {
        if (activity.get() == current) {
            activity = new WeakReference<>(null);
            openChat = null;
        }
    }

    boolean enabled() {
        return settings.getBoolean("notifications", false)
                && notifications.areNotificationsEnabled();
    }

    void setEnabled(boolean on) {
        settings.edit().putBoolean("notifications", on).apply();
        if (!on) notifications.cancelAll();
    }

    private void read() {
        if (activity.get() == null && !enabled()) return;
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
            for (JSONObject c : latestCalls.values())
                dispatch(new JSONObject().put("type", "callUpdated").put("call", c));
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
        String prefix = "mycel/" + thread + "/";
        for (android.service.notification.StatusBarNotification n :
                notifications.getActiveNotifications()) {
            String tag = n.getTag();
            if (tag != null && (key == null ? tag.startsWith(prefix) : tag.equals(prefix + key)))
                notifications.cancel(tag, n.getId());
        }
    }

    private void alert(JSONObject a) throws Exception {
        String thread = a.getString("thread"), key = a.getString("key"), kind = a.getString("kind");
        if (!enabled() || settings.getBoolean("mute/" + thread, false)) return;
        String focused = openChat;
        if (activity.get() != null
                && (!a.optBoolean("foreground")
                        || (focused != null
                                && thread.equals(
                                        Core.run("alert_thread", Core.args("id", focused))))))
            return;
        boolean call = kind.endsWith("Call");
        String text;
        switch (kind) {
            case "incomingCall":
                text = "Incoming call";
                break;
            case "missedCall":
                text = "Missed call";
                break;
            case "messageRequest":
                text = "New message request";
                break;
            case "groupInvitation":
                text = "Group invitation";
                break;
            default:
                text = "New message";
        }
        post(
                call ? "calls" : "chats",
                a.getString("target"),
                "mycel/" + thread + "/" + key,
                "Mycel",
                text,
                call ? Notification.CATEGORY_CALL : Notification.CATEGORY_MESSAGE);
    }

    private void post(
            String channel, String id, String tag, String title, String text, String category) {
        Intent open =
                new Intent(context, ChatsActivity.class)
                        .setAction(OPEN_CHAT)
                        .setData(
                                new Uri.Builder()
                                        .scheme("mycel-inbox")
                                        .authority("chat")
                                        .appendPath(id)
                                        .build());
        PendingIntent tap =
                PendingIntent.getActivity(
                        context,
                        0,
                        open,
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification n =
                new Notification.Builder(context, channel)
                        .setSmallIcon(R.drawable.chats)
                        .setContentTitle(title)
                        .setContentText(text)
                        .setContentIntent(tap)
                        .setAutoCancel(true)
                        .setCategory(category)
                        .setVisibility(Notification.VISIBILITY_PRIVATE)
                        .build();
        notifications.notify(tag, 1, n);
    }
}
