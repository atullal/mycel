package com.atullal.mycel.nativeapp;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Bundle;
import android.service.notification.StatusBarNotification;

import androidx.core.app.NotificationCompat;
import androidx.core.app.NotificationManagerCompat;
import androidx.core.app.Person;
import androidx.core.app.RemoteInput;
import androidx.core.content.LocusIdCompat;
import androidx.core.graphics.drawable.IconCompat;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

/**
 * Message, request and invitation alerts (SCREENS.md section 10): one notification per chat,
 * replaced as messages arrive. What it says follows Show in alerts. Name and message and Name
 * only are conversation notifications (MessagingStyle with a Person, linked to the chat's
 * sharing shortcut); Nothing is a plain "New message" with no name, photo or shortcut. Every
 * method here blocks on the core, so callers run it off the main thread.
 */
final class MessageAlerts {
    private MessageAlerts() {}

    static final String ACTION_REPLY = "com.atullal.mycel.REPLY";
    static final String ACTION_MARK_READ = "com.atullal.mycel.MARK_READ";
    static final String EXTRA_THREAD = "com.atullal.mycel.extra.THREAD";
    static final String EXTRA_TARGET = "com.atullal.mycel.extra.TARGET";
    static final String REPLY_KEY = "reply";

    /** Marks Mycel's message alerts, and the alert key each one shows, in its extras. */
    private static final String KIND = "mycel.kind";
    private static final String KEY = "mycel.key";
    private static final String COUNT = "mycel.count";
    private static final String GROUP = "mycel.chats";
    private static final String SUMMARY_TAG = "mycel/summary";
    private static final int ID = 1;
    /** Messages shown in one alert with Name and message: the newest few, like the platform. */
    private static final int SHOWN = 6;

    static String tag(String thread) {
        return "mycel/" + thread;
    }

    /** Posts or replaces the alert for a message, message request or group invitation. */
    static void post(Context c, JSONObject alert) throws Exception {
        String kind = alert.getString("kind");
        String thread = alert.getString("thread");
        String target = alert.getString("target");
        AlertSettings.Show show = AlertSettings.show(c);
        JSONObject chat = conversation(target);
        boolean request = kind.equals("messageRequest") || kind.equals("groupInvitation");
        NotificationCompat.Builder b = base(c, request ? Channels.REQUESTS : Channels.MESSAGES, thread, target);
        b.getExtras().putString(KIND, request ? "request" : "message");
        b.getExtras().putString(KEY, alert.optString("key"));
        if (request) request(c, b, kind, chat, show);
        else if (show == AlertSettings.Show.NOTHING || chat == null) hidden(c, b, chat, thread, target);
        else named(c, b, chat, show, thread, target);
        if (android.os.Build.VERSION.SDK_INT >= 33
                && c.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                        != android.content.pm.PackageManager.PERMISSION_GRANTED) return;
        NotificationManagerCompat.from(c).notify(tag(thread), ID, b.build());
        summary(c);
    }

    /** Takes a chat's alert away: all of it, or only if it shows this key. */
    static void withdraw(Context c, String thread, String key) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        String tag = tag(thread);
        for (StatusBarNotification n : nm.getActiveNotifications()) {
            if (!tag.equals(n.getTag())) continue;
            String shown = n.getNotification().extras.getString(KEY);
            if (key == null || key.equals(shown)) nm.cancel(n.getTag(), n.getId());
        }
        summary(c);
    }

    /** Takes every message alert away (message alerts turned off). Calls stay. */
    static void withdrawAll(Context c) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        for (StatusBarNotification n : nm.getActiveNotifications())
            if (n.getNotification().extras.getString(KIND) != null || SUMMARY_TAG.equals(n.getTag()))
                nm.cancel(n.getTag(), n.getId());
    }

    /**
     * Replaces a chat's alert after a reply that couldn't be sent, so the system stops waiting
     * on the reply field and the person learns to open the chat.
     */
    static void replyFailed(Context c, String thread, String target) {
        NotificationCompat.Builder b = base(c, Channels.MESSAGES, thread, target)
                .setContentText(c.getString(R.string.notify_reply_failed))
                .setOnlyAlertOnce(true);
        b.getExtras().putString(KIND, "message");
        if (android.os.Build.VERSION.SDK_INT >= 33
                && c.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                        != android.content.pm.PackageManager.PERMISSION_GRANTED) return;
        NotificationManagerCompat.from(c).notify(tag(thread), ID, b.build());
    }

    // ------------------------------------------------------------------ building

    private static NotificationCompat.Builder base(Context c, String channel, String thread, String target) {
        Channels.ensure(c, channel);
        return new NotificationCompat.Builder(c, channel)
                .setSmallIcon(R.drawable.ic_stat_mycel)
                .setColor(MycelUi.color(c, R.color.mycel_accent))
                .setContentIntent(open(c, thread, target))
                .setAutoCancel(true)
                .setCategory(NotificationCompat.CATEGORY_MESSAGE)
                .setGroup(GROUP)
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE);
    }

    /** Nothing: no name, photo or text, only how many; Mark as read is the one action. */
    private static void hidden(Context c, NotificationCompat.Builder b, JSONObject chat, String thread, String target) {
        int unread = chat == null ? 1 : Math.max(1, chat.optInt("unread"));
        b.setContentText(count(c, unread))
                .setNumber(unread)
                .setPublicVersion(publicVersion(c, Channels.MESSAGES, R.string.notify_new_message))
                .addAction(markRead(c, thread, target));
        b.getExtras().putInt(COUNT, unread);
        if (chat != null) b.setWhen(sentAt(chat));
    }

    /** Name only and Name and message: a conversation notification with the people in it. */
    private static void named(
            Context c, NotificationCompat.Builder b, JSONObject chat, AlertSettings.Show show, String thread, String target)
            throws Exception {
        String id = chat.getString("id");
        boolean direct = chat.optBoolean("direct");
        int unread = Math.max(1, chat.optInt("unread"));
        Person me = new Person.Builder().setKey(Core.profileId()).setName(c.getString(R.string.notify_you)).build();
        NotificationCompat.MessagingStyle style = new NotificationCompat.MessagingStyle(me);
        List<JSONObject> said = show == AlertSettings.Show.NAME_AND_MESSAGE ? recent(id, unread) : new ArrayList<>();
        if (!said.isEmpty()) {
            if (!direct) style.setConversationTitle(title(c, chat)).setGroupConversation(true);
            for (JSONObject m : said)
                style.addMessage(describe(c, m), m.optLong("sentAt"), person(c, chat, m.optString("author"), m.optString("authorName")));
        } else if (unread == 1) {
            JSONObject last = chat.optJSONObject("lastMessage");
            if (!direct) style.setConversationTitle(title(c, chat)).setGroupConversation(true);
            String author = last == null ? null : last.optString("author");
            Person from = author == null || last.optBoolean("isMine")
                    ? chatPerson(c, chat)
                    : person(c, chat, author, last.optString("authorName"));
            style.addMessage(c.getString(R.string.notify_new_message), sentAt(chat), from);
        } else {
            // Several: "{n} new messages" under the chat's own name and picture.
            style.addMessage(count(c, unread), sentAt(chat), chatPerson(c, chat));
        }
        String shortcut = ChatShortcuts.ensure(c, chat);
        b.setStyle(style)
                .setNumber(unread)
                .setShortcutId(shortcut)
                .setLocusId(new LocusIdCompat(shortcut))
                .setWhen(sentAt(chat))
                .setPublicVersion(publicVersion(c, Channels.MESSAGES, R.string.notify_new_message));
        b.getExtras().putInt(COUNT, unread);
        if (chat.optBoolean("active", true) && !chat.optBoolean("request")) b.addAction(reply(c, thread, target));
        b.addAction(markRead(c, thread, target));
    }

    /** "{Name} wants to message you", "{Name} invited you to {group}", or the nameless forms. */
    private static void request(
            Context c, NotificationCompat.Builder b, String kind, JSONObject chat, AlertSettings.Show show) throws Exception {
        boolean invitation = kind.equals("groupInvitation");
        int hidden = invitation ? R.string.notify_invitation_hidden : R.string.notify_request_hidden;
        b.setPublicVersion(publicVersion(c, Channels.REQUESTS, hidden)).setCategory(NotificationCompat.CATEGORY_SOCIAL);
        if (show == AlertSettings.Show.NOTHING || chat == null) {
            b.setContentText(c.getString(hidden));
            return;
        }
        JSONObject from;
        String text;
        if (invitation) {
            from = member(chat, chat.optString("invitedBy"));
            String name = from == null ? c.getString(R.string.notify_someone) : name(c, from.optString("name"));
            text = c.getString(R.string.notify_invitation, name, title(c, chat));
        } else {
            from = MycelUi.otherMember(chat);
            String name = from == null ? title(c, chat) : name(c, from.optString("name"));
            text = c.getString(R.string.notify_request, name);
        }
        b.setContentText(text).setStyle(new NotificationCompat.BigTextStyle().bigText(text)).setWhen(sentAt(chat));
        Bitmap face = from == null
                ? Avatars.circle(c, chat.optString("id"), title(c, chat), null, iconPx(c))
                : Avatars.circle(c, from.optString("id"), from.optString("name"), Avatars.photoOf(from), iconPx(c));
        b.setLargeIcon(face);
    }

    /** The alert shown on a locked screen while notifications are set to hide sensitive content. */
    private static Notification publicVersion(Context c, String channel, int text) {
        return new NotificationCompat.Builder(c, channel)
                .setSmallIcon(R.drawable.ic_stat_mycel)
                .setColor(MycelUi.color(c, R.color.mycel_accent))
                .setContentText(c.getString(text))
                .build();
    }

    /**
     * Groups the chats' alerts under one summary once there are two or more. The summary
     * itself names no one; it only carries the total.
     */
    private static void summary(Context c) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        int chats = 0, total = 0;
        for (StatusBarNotification n : nm.getActiveNotifications()) {
            Bundle extras = n.getNotification().extras;
            if (extras.getString(KIND) == null) continue;
            chats++;
            total += Math.max(1, extras.getInt(COUNT, 1));
        }
        if (chats < 2) {
            nm.cancel(SUMMARY_TAG, ID);
            return;
        }
        Notification s = new NotificationCompat.Builder(c, Channels.ensure(c, Channels.MESSAGES))
                .setSmallIcon(R.drawable.ic_stat_mycel)
                .setColor(MycelUi.color(c, R.color.mycel_accent))
                .setContentText(count(c, total))
                .setGroup(GROUP)
                .setGroupSummary(true)
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
                .setAutoCancel(true)
                .build();
        nm.notify(SUMMARY_TAG, ID, s);
    }

    // ------------------------------------------------------------------ actions

    private static PendingIntent open(Context c, String thread, String target) {
        Intent open = new Intent(c, ChatsActivity.class)
                .setAction(NativeEvents.OPEN_CHAT)
                .setData(new Uri.Builder().scheme("mycel-inbox").authority("chat").appendPath(target).build());
        return PendingIntent.getActivity(
                c, thread.hashCode(), open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private static Intent action(Context c, String action, String thread, String target) {
        return new Intent(c, MessageActionReceiver.class)
                .setAction(action)
                .setData(new Uri.Builder().scheme("mycel-alert").authority(action).appendPath(thread).build())
                .putExtra(EXTRA_THREAD, thread)
                .putExtra(EXTRA_TARGET, target);
    }

    private static NotificationCompat.Action reply(Context c, String thread, String target) {
        // Mutable so the system can add the typed reply; the explicit component keeps it ours.
        PendingIntent pi = PendingIntent.getBroadcast(
                c, thread.hashCode(), action(c, ACTION_REPLY, thread, target),
                PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        String label = c.getString(R.string.notify_reply);
        return new NotificationCompat.Action.Builder(IconCompat.createWithResource(c, R.drawable.ic_reply), label, pi)
                .addRemoteInput(new RemoteInput.Builder(REPLY_KEY).setLabel(label).build())
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                .setShowsUserInterface(false)
                .setAllowGeneratedReplies(false)
                .build();
    }

    private static NotificationCompat.Action markRead(Context c, String thread, String target) {
        PendingIntent pi = PendingIntent.getBroadcast(
                c, thread.hashCode(), action(c, ACTION_MARK_READ, thread, target),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new NotificationCompat.Action.Builder(
                        IconCompat.createWithResource(c, R.drawable.ic_check), c.getString(R.string.notify_mark_read), pi)
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ)
                .setShowsUserInterface(false)
                .build();
    }

    // ------------------------------------------------------------------ reading the core

    /** The chat an alert is about, or null once it's gone, declined or no longer active. */
    static JSONObject conversation(String target) {
        try {
            Object id = Core.run("alert_route", Core.args("target", target));
            if (!(id instanceof String)) return null;
            return (JSONObject) Core.run("get_conversation", Core.args("id", id));
        } catch (Exception e) {
            return null;
        }
    }

    /** The newest unread messages from other people, oldest first. */
    private static List<JSONObject> recent(String id, int unread) {
        List<JSONObject> out = new ArrayList<>();
        try {
            JSONArray page = (JSONArray) Core.run("list_messages", Core.args("id", id, "limit", Math.min(unread, SHOWN)));
            for (int i = 0; i < page.length(); i++) {
                JSONObject m = page.optJSONObject(i);
                if (m != null && !m.optBoolean("isMine")) out.add(m);
            }
        } catch (Exception ignored) {
            // Without the messages, the alert falls back to Name only.
        }
        return out;
    }

    /** What a message says in an alert: its text, or Photo, Voice message or File: {name}. */
    private static String describe(Context c, JSONObject m) {
        if (m.optBoolean("deleted")) return c.getString(R.string.notify_message_deleted);
        String body = (m.isNull("displayBody") ? m.optString("body") : m.optString("displayBody")).trim();
        if (!body.isEmpty()) return body;
        JSONArray files = m.optJSONArray("attachments");
        JSONObject first = files == null ? null : files.optJSONObject(0);
        if (first == null) return c.getString(R.string.notify_new_message);
        String mime = first.optString("mime");
        if (mime.startsWith("image/")) return c.getString(R.string.notify_photo);
        if (mime.startsWith("video/")) return c.getString(R.string.notify_video);
        if (VoiceNotes.isVoice(first)) return c.getString(R.string.notify_voice_message);
        return c.getString(R.string.notify_file, first.optString("name"));
    }

    private static Person person(Context c, JSONObject chat, String id, String name) {
        JSONObject m = member(chat, id);
        String shown = name(c, m != null && !m.optString("name").isEmpty() ? m.optString("name") : name);
        Bitmap face = Avatars.circle(c, id, shown, Avatars.photoOf(m), iconPx(c));
        return new Person.Builder().setKey(id).setName(shown).setIcon(IconCompat.createWithBitmap(face)).build();
    }

    /** The chat as one sender: the other person in a direct chat, the group itself otherwise. */
    private static Person chatPerson(Context c, JSONObject chat) {
        if (chat.optBoolean("direct")) {
            JSONObject other = MycelUi.otherMember(chat);
            if (other != null) return person(c, chat, other.optString("id"), other.optString("name"));
        }
        String id = chat.optString("id"), title = title(c, chat);
        Bitmap face = Avatars.circle(c, id, title, null, iconPx(c));
        return new Person.Builder().setKey(id).setName(title).setIcon(IconCompat.createWithBitmap(face)).build();
    }

    static JSONObject member(JSONObject chat, String id) {
        JSONArray members = chat.optJSONArray("members");
        for (int i = 0; members != null && id != null && i < members.length(); i++) {
            JSONObject m = members.optJSONObject(i);
            if (m != null && id.equals(m.optString("id"))) return m;
        }
        return null;
    }

    static String title(Context c, JSONObject chat) {
        String t = chat.optString("title").trim();
        if (t.isEmpty() && chat.optBoolean("direct")) {
            JSONObject other = MycelUi.otherMember(chat);
            if (other != null) t = other.optString("name").trim();
        }
        return t.isEmpty() ? c.getString(R.string.notify_someone) : t;
    }

    private static String name(Context c, String name) {
        return name == null || name.trim().isEmpty() ? c.getString(R.string.notify_someone) : name.trim();
    }

    private static long sentAt(JSONObject chat) {
        JSONObject last = chat.optJSONObject("lastMessage");
        long t = last == null ? 0 : last.optLong("sentAt");
        return t > 0 ? t : System.currentTimeMillis();
    }

    private static String count(Context c, int n) {
        return n == 1
                ? c.getString(R.string.notify_new_message)
                : c.getResources().getQuantityString(R.plurals.notify_new_messages, n, n);
    }

    /** Large enough for the conversation avatar at its biggest (48 dp at the screen's density). */
    private static int iconPx(Context c) {
        return MycelUi.dp(c, 48);
    }
}
