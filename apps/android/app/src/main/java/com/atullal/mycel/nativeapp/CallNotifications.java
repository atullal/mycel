package com.atullal.mycel.nativeapp;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.Build;

import org.json.JSONObject;

/**
 * Call notifications (SCREENS.md 7.1, 7.5 and 10): the incoming call as CallStyle with a
 * full-screen intent, the ongoing call of the call service, and the missed call with Call back.
 * What they name follows Show in alerts: Nothing shows "Incoming call" and no person.
 */
final class CallNotifications {
    private CallNotifications() {}

    static final int ONGOING_ID = 0x6d63;
    private static final int INCOMING_ID = 0x6d64;
    private static final int MISSED_ID = 0x6d65;

    /** Who a call is with, as an alert may show them. */
    static final class Caller {
        final String id, name;
        final Bitmap photo;
        final boolean nearby;

        Caller(String id, String name, Bitmap photo, boolean nearby) {
            this.id = id;
            this.name = name;
            this.photo = photo;
            this.nearby = nearby;
        }
    }

    private static boolean hidden(Context c) {
        try {
            return AlertSettings.show(c) == AlertSettings.Show.NOTHING;
        } catch (IllegalStateException notOpen) {
            return true;
        }
    }

    private static int flags() {
        return PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
    }

    /** The call screen for this call, as an activity intent. */
    static PendingIntent screen(Context c, JSONObject call, String action, int request) {
        Intent i =
                new Intent(c, CallActivity.class)
                        .setAction(action)
                        .setData(new Uri.Builder().scheme("mycel-call").appendPath(call.optString("id")).build())
                        .putExtra(CallActivity.EXTRA_CALL, call.optString("id"))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        return PendingIntent.getActivity(c, request, i, flags());
    }

    static PendingIntent broadcast(Context c, String action, String callId, int request) {
        Intent i =
                new Intent(c, CallActionReceiver.class)
                        .setAction(action)
                        .setData(new Uri.Builder().scheme("mycel-call").appendPath(callId).build())
                        .putExtra(CallActivity.EXTRA_CALL, callId);
        return PendingIntent.getBroadcast(c, request, i, flags());
    }

    private static Notification.Builder base(Context c, String channel) {
        return new Notification.Builder(c, Channels.ensure(c, channel))
                .setSmallIcon(R.drawable.ic_stat_mycel)
                .setColor(MycelUi.light(c, R.color.mycel_accent))
                .setCategory(Notification.CATEGORY_CALL)
                .setVisibility(Notification.VISIBILITY_PRIVATE);
    }

    @androidx.annotation.RequiresApi(28)
    private static android.app.Person person(Context c, Caller who) {
        android.app.Person.Builder p = new android.app.Person.Builder().setImportant(true);
        if (hidden(c) || who == null) return p.setName(c.getString(R.string.call_incoming)).build();
        p.setName(who.name).setKey(who.id);
        if (who.photo != null) p.setIcon(Icon.createWithAdaptiveBitmap(who.photo));
        return p.build();
    }

    private static String kind(Context c, JSONObject call) {
        return c.getString(CallCenter.isVideo(call) ? R.string.call_video : R.string.call_audio);
    }

    /**
     * The incoming call: CallStyle on Android 12+, with Decline and the system's Answer, and a
     * full-screen intent to the call screen so a locked phone shows it. Rings through the Incoming
     * calls channel, insistently, until answered or withdrawn. When Android 14 refuses Mycel
     * full-screen intents, a heads-up with the same actions still rings.
     */
    static void incoming(Context c, JSONObject call, Caller who) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        String id = call.optString("id");
        PendingIntent full = screen(c, call, CallActivity.ACTION_SHOW, 1);
        PendingIntent answer = screen(c, call, CallActivity.ACTION_ANSWER, 2);
        PendingIntent decline = broadcast(c, CallActionReceiver.DECLINE, id, 3);
        boolean fullScreen = canUseFullScreenIntent(c);
        String text = hidden(c) ? null : who != null && who.nearby ? c.getString(R.string.call_with_nearby, kind(c, call)) : kind(c, call);
        Notification.Builder b =
                base(c, Channels.CALLS)
                        .setContentIntent(full)
                        .setOngoing(true)
                        .setOnlyAlertOnce(true)
                        .setShowWhen(false);
        if (text != null) b.setContentText(text);
        if (fullScreen) b.setFullScreenIntent(full, true);
        if (Build.VERSION.SDK_INT >= 31 && fullScreen) {
            b.setStyle(Notification.CallStyle.forIncomingCall(person(c, who), decline, answer));
            if (who != null && who.photo != null && !hidden(c)) b.setLargeIcon(who.photo);
        } else {
            b.setContentTitle(hidden(c) || who == null ? c.getString(R.string.call_incoming) : who.name);
            if (who != null && who.photo != null && !hidden(c)) b.setLargeIcon(who.photo);
            b.addAction(new Notification.Action.Builder(Icon.createWithResource(c, R.drawable.ic_call_phone_off), c.getString(R.string.call_decline), decline).build());
            b.addAction(new Notification.Action.Builder(Icon.createWithResource(c, R.drawable.ic_phone_lg), c.getString(R.string.call_answer), answer).build());
            if (Build.VERSION.SDK_INT >= 28 && who != null && !hidden(c)) b.addPerson(person(c, who));
        }
        Notification n = b.build();
        n.flags |= Notification.FLAG_INSISTENT;
        nm.notify(tag(id), INCOMING_ID, n);
    }

    static void cancelIncoming(Context c, String callId) {
        c.getSystemService(NotificationManager.class).cancel(tag(callId), INCOMING_ID);
    }

    private static String tag(String callId) {
        return "call/" + callId;
    }

    /**
     * The call service's notification: CallStyle.forOngoingCall with Hang up, so the status bar
     * shows the call chip and its timer. Tapping it returns to the call screen.
     */
    static Notification ongoing(Context c, JSONObject call, Caller who) {
        String id = call.optString("id");
        PendingIntent open =
                CallCenter.videoScreen(call)
                        ? PendingIntent.getActivity(c, 4, VideoCallActivity.intent(c, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), flags())
                        : screen(c, call, CallActivity.ACTION_SHOW, 4);
        PendingIntent hangUp = broadcast(c, CallActionReceiver.HANG_UP, id, 5);
        Notification.Builder b =
                base(c, Channels.ONGOING)
                        .setContentIntent(open)
                        .setOngoing(true)
                        .setOnlyAlertOnce(true);
        long connected = call.optLong("connectedAt");
        boolean active = "active".equals(call.optString("state")) && connected > 0;
        if (active) b.setWhen(connected).setUsesChronometer(true).setShowWhen(true);
        else b.setShowWhen(false).setContentText(c.getString(CallCenter.statusText(call)));
        if (Build.VERSION.SDK_INT >= 31) {
            android.app.Person p = hidden(c) ? new android.app.Person.Builder().setName(c.getString(R.string.call_ongoing)).build() : person(c, who);
            b.setStyle(Notification.CallStyle.forOngoingCall(p, hangUp));
        } else {
            b.setContentTitle(hidden(c) || who == null ? c.getString(R.string.call_ongoing) : who.name);
            b.addAction(new Notification.Action.Builder(Icon.createWithResource(c, R.drawable.ic_call_phone_off), c.getString(R.string.call_hang_up), hangUp).build());
        }
        if (who != null && who.photo != null && !hidden(c)) b.setLargeIcon(who.photo);
        return b.build();
    }

    /**
     * A missed call (SCREENS.md 10): title their name, body "Missed call", with Call back. One per
     * chat, replaced by the next, and it alerts once.
     */
    static void missed(Context c, String conversation, String title, Caller who) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        Intent chat =
                new Intent(c, ChatsActivity.class)
                        .setAction(NativeEvents.OPEN_CHAT)
                        .setData(new Uri.Builder().scheme("mycel-inbox").authority("chat").appendPath(conversation).build())
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        Intent back =
                new Intent(c, CallActivity.class)
                        .setAction(CallActivity.ACTION_CALL_BACK)
                        .putExtra(CallActivity.EXTRA_CONVERSATION, conversation)
                        .putExtra(CallActivity.EXTRA_TITLE, title)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        int request = conversation.hashCode();
        Notification.Builder b =
                base(c, Channels.MISSED_CALLS)
                        .setCategory(Notification.CATEGORY_MISSED_CALL)
                        .setContentText(c.getString(R.string.call_missed))
                        .setContentIntent(PendingIntent.getActivity(c, request, chat, flags()))
                        .setAutoCancel(true)
                        .setOnlyAlertOnce(true)
                        .setShowWhen(true)
                        .setWhen(System.currentTimeMillis())
                        .addAction(
                                new Notification.Action.Builder(
                                                Icon.createWithResource(c, R.drawable.ic_phone_lg),
                                                c.getString(R.string.call_back),
                                                PendingIntent.getActivity(c, request + 1, back, flags()))
                                        .build());
        if (!hidden(c) && title != null && !title.isEmpty()) {
            b.setContentTitle(title);
            if (who != null && who.photo != null) b.setLargeIcon(who.photo);
        }
        nm.notify(missedTag(conversation), MISSED_ID, b.build());
    }

    static void cancelMissed(Context c, String conversation) {
        c.getSystemService(NotificationManager.class).cancel(missedTag(conversation), MISSED_ID);
    }

    private static String missedTag(String conversation) {
        return "missed/" + conversation;
    }

    /**
     * Android 14 lets people take full-screen intents away from apps that aren't the dialer or an
     * alarm clock. Without it a locked phone only lights up with the heads-up.
     */
    static boolean canUseFullScreenIntent(Context c) {
        return Build.VERSION.SDK_INT < 34 || c.getSystemService(NotificationManager.class).canUseFullScreenIntent();
    }

    /** The system page where Mycel's full-screen intents can be allowed again (Android 14+). */
    static Intent fullScreenSettings(Context c) {
        if (Build.VERSION.SDK_INT >= 34)
            return new Intent(android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT)
                    .setData(Uri.fromParts("package", c.getPackageName(), null));
        return new Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, c.getPackageName());
    }
}
