package com.atullal.mycel.nativeapp;

import android.app.NotificationChannel;
import android.app.NotificationChannelGroup;
import android.app.NotificationManager;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.RingtoneManager;

/**
 * The notification channels (SCREENS.md section 10), in one group, each with a description.
 * Channels are made on first use, so nothing appears in system settings before Mycel posts it.
 */
final class Channels {
    private Channels() {}

    static final String GROUP = "mycel";
    static final String MESSAGES = "messages";
    /**
     * Incoming calls. Not the spec's "calls": builds before 2026-12 made a "calls" channel with
     * the notification blip, and a channel's sound can't change after it exists (recreating a
     * deleted id restores its old settings). A fresh id gets the ringtone on every install.
     */
    static final String CALLS = "incoming_calls";
    static final String MISSED_CALLS = "missed_calls";
    static final String REQUESTS = "requests";
    static final String NEARBY = "nearby_session";
    /** Silent channel dedicated to the call service. */
    static final String ONGOING = "ongoing_call";

    private static final String[] LEGACY = {"chats", "calls"};

    /** Makes the channel if needed and returns its id. */
    static String ensure(Context c, String id) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        if (nm.getNotificationChannel(id) != null) return id;
        for (String old : LEGACY) if (nm.getNotificationChannel(old) != null) nm.deleteNotificationChannel(old);
        nm.createNotificationChannelGroup(new NotificationChannelGroup(GROUP, "Mycel"));
        NotificationChannel ch;
        switch (id) {
            case CALLS:
                ch = new NotificationChannel(id, "Incoming calls", NotificationManager.IMPORTANCE_HIGH);
                ch.setDescription("Rings when someone calls you.");
                ch.setSound(
                        RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),
                        new AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                                .build());
                ch.enableVibration(true);
                ch.setVibrationPattern(new long[] {0, 1000, 1000});
                break;
            case MISSED_CALLS:
                ch = new NotificationChannel(id, "Missed calls", NotificationManager.IMPORTANCE_DEFAULT);
                ch.setDescription("Calls you didn’t answer, with Call back.");
                break;
            case REQUESTS:
                ch = new NotificationChannel(id, "Message requests and invitations", NotificationManager.IMPORTANCE_LOW);
                ch.setDescription("People who aren’t in your contacts, and invitations to groups.");
                break;
            case NEARBY:
                ch = new NotificationChannel(id, c.getString(R.string.session_title), NotificationManager.IMPORTANCE_LOW);
                ch.setDescription(c.getString(R.string.session_channel));
                ch.setSound(null, null);
                break;
            case ONGOING:
                ch = new NotificationChannel(id, "Ongoing calls", NotificationManager.IMPORTANCE_LOW);
                ch.setDescription("Shows while you’re on a call.");
                ch.setSound(null, null);
                break;
            default:
                ch = new NotificationChannel(MESSAGES, "Messages", NotificationManager.IMPORTANCE_DEFAULT);
                ch.setDescription("New messages in your chats.");
        }
        ch.setGroup(GROUP);
        nm.createNotificationChannel(ch);
        return ch.getId();
    }
}
