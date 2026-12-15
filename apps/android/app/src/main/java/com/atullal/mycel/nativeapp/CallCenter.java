package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONObject;

/** Serializes audio, lock-screen alerts and service lifetime on the main thread. */
final class CallCenter {
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static CallAudio audio;
    private static volatile JSONObject current;
    private static boolean foreground;
    private static String notified, serviceState;

    private CallCenter() {}

    static boolean wantsEvents(Context c) {
        return current != null || AlertSettings.ringCalls(c);
    }

    static boolean incoming(JSONObject call) {
        return "incoming".equals(call.optString("direction")) && "ringing".equals(call.optString("state"));
    }

    static int statusText(JSONObject call) {
        return "ringing".equals(call.optString("state")) ? R.string.call_ringing : R.string.call_connecting;
    }

    static boolean videoScreen(JSONObject call) {
        JSONObject video = call.optJSONObject("video");
        return video != null && ("on".equals(video.optString("camera")) || video.optBoolean("sending"));
    }

    static boolean isVideo(JSONObject call) {
        JSONObject video = call.optJSONObject("video");
        return videoScreen(call) || (video != null && video.optBoolean("remoteCamera"));
    }

    static CallNotifications.Caller caller(JSONObject call) {
        String name = call.optBoolean("group") ? call.optString("title") : call.optString("peerName");
        return new CallNotifications.Caller(call.optString("peer"),
                name.isEmpty() ? "Call" : name, null, false);
    }

    static void alert(Context c, JSONObject alert) {
        // Ring only from live call state. Alert events may be replayed on process startup.
        if (!"missedCall".equals(alert.optString("kind")) || !AlertSettings.ringCalls(c)) return;
        String target = alert.optString("target");
        JSONObject chat = MessageAlerts.conversation(target);
        if (chat == null || Core.profileSettings(c).getBoolean("mute/" + alert.optString("thread"), false)) return;
        String title = chat.optString("title", "Call");
        CallNotifications.missed(c, target, title,
                new CallNotifications.Caller(chat.optString("id"), title, null, false));
    }

    static void foreground(Context c, boolean visible) {
        foreground = visible;
        if (current != null) apply(c.getApplicationContext(), current);
    }

    static void update(Context c, JSONObject call) {
        main.post(() -> apply(c.getApplicationContext(), call));
    }

    static JSONObject active() {
        return current;
    }

    private static void apply(Context c, JSONObject call) {
        String id = call.optString("id"), state = call.optString("state");
        if (id.isEmpty()) return;
        if (audio == null) audio = new CallAudio(c);
        if ("ended".equals(state) || "joinable".equals(state)) {
            CallNotifications.cancelIncoming(c, id);
            if (current == null || !id.equals(current.optString("id"))) return;
            current = null;
            notified = serviceState = null;
            audio.end();
            c.stopService(new Intent(c, CallService.class));
            return;
        }
        if (current != null && !id.equals(current.optString("id"))) {
            if (!incoming(current)) return;
            CallNotifications.cancelIncoming(c, current.optString("id"));
            audio.end();
            notified = null;
        }
        current = call;
        if (incoming(call)) {
            if (foreground) {
                if (notified != null) CallNotifications.cancelIncoming(c, id);
                notified = null;
                if (!audio.ringing()) audio.ring();
            } else {
                audio.silence();
                if (!id.equals(notified) && AlertSettings.ringCalls(c)) {
                    try {
                        CallNotifications.incoming(c, call, caller(call));
                        notified = id;
                    } catch (SecurityException denied) {
                        android.util.Log.w("Mycel", "Call notifications unavailable");
                    }
                }
            }
            return;
        }
        if (notified != null) CallNotifications.cancelIncoming(c, notified);
        notified = null;
        audio.silence();
        audio.begin(isVideo(call));
        audio.ringback("ringing".equals(state) && "outgoing".equals(call.optString("direction")));
        String key = id + "/" + state + "/" + videoScreen(call);
        if (key.equals(serviceState)) return;
        try {
            c.startForegroundService(new Intent(c, CallService.class));
            serviceState = key;
        } catch (IllegalStateException | SecurityException denied) {
            android.util.Log.w("Mycel", "Background calling unavailable");
        }
    }

    static void serviceStopped() { serviceState = null; }
}
