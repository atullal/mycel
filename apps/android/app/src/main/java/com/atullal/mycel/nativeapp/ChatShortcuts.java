package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.net.Uri;

import androidx.core.app.Person;
import androidx.core.content.LocusIdCompat;
import androidx.core.content.pm.ShortcutInfoCompat;
import androidx.core.content.pm.ShortcutManagerCompat;
import androidx.core.graphics.drawable.IconCompat;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Chats as sharing shortcuts: Direct Share targets in the system share sheet (SCREENS.md
 * section 16), and the shortcut each conversation notification links to. The shortcut id is the
 * conversation id, so a share or an alert opens the same chat.
 */
final class ChatShortcuts {
    private ChatShortcuts() {}

    static final String SHARE_TARGET = "com.atullal.mycel.nativeapp.category.SHARE_TARGET";
    /** Share sheets show a handful of people; more only churns the rate-limited publish. */
    private static final int MOST = 8;

    private static final ExecutorService worker = Executors.newSingleThreadExecutor();
    private static String published = "";

    /** Publishes the most recent chats as share targets, in the background. */
    static void publish(Context c, JSONArray conversations) {
        if (conversations == null) return;
        Context app = c.getApplicationContext();
        JSONArray snapshot;
        try {
            snapshot = new JSONArray(conversations.toString());
        } catch (Exception e) {
            return;
        }
        worker.execute(() -> publishNow(app, snapshot));
    }

    private static void publishNow(Context c, JSONArray conversations) {
        List<JSONObject> chats = new ArrayList<>();
        for (int i = 0; i < conversations.length(); i++) {
            JSONObject chat = conversations.optJSONObject(i);
            if (chat != null && shareable(chat)) chats.add(chat);
        }
        Collections.sort(chats, (a, b) -> Long.compare(sentAt(b), sentAt(a)));
        int most = Math.min(MOST, ShortcutManagerCompat.getMaxShortcutCountPerActivity(c));
        if (chats.size() > most) chats = new ArrayList<>(chats.subList(0, most));
        // Skip a publish that would change nothing: the system rate-limits it.
        StringBuilder signature = new StringBuilder();
        for (JSONObject chat : chats) {
            signature.append(chat.optString("id")).append('\u0001')
                    .append(MessageAlerts.title(c, chat)).append('\u0001')
                    .append(photoBlob(chat)).append('\u0002');
        }
        synchronized (ChatShortcuts.class) {
            if (signature.toString().equals(published)) return;
            published = signature.toString();
        }
        List<ShortcutInfoCompat> shortcuts = new ArrayList<>();
        for (int rank = 0; rank < chats.size(); rank++) shortcuts.add(build(c, chats.get(rank), rank));
        try {
            ShortcutManagerCompat.setDynamicShortcuts(c, shortcuts);
        } catch (Exception e) {
            synchronized (ChatShortcuts.class) {
                published = "";
            }
            android.util.Log.w("Mycel", "Could not publish chat shortcuts: " + e.getClass().getSimpleName());
        }
    }

    /**
     * Makes sure a chat has its shortcut, for a conversation notification that links to it, and
     * returns its id. Blocking; workers only.
     */
    static String ensure(Context c, JSONObject chat) {
        String id = chat.optString("id");
        try {
            ShortcutManagerCompat.pushDynamicShortcut(c, build(c, chat, 0));
        } catch (Exception e) {
            android.util.Log.w("Mycel", "Could not push a chat shortcut: " + e.getClass().getSimpleName());
        }
        return id;
    }

    /** Tells the system this chat was just used, so it ranks higher in the share sheet. */
    static void reportUsed(Context c, String chatId) {
        if (chatId == null) return;
        Context app = c.getApplicationContext();
        worker.execute(() -> ShortcutManagerCompat.reportShortcutUsed(app, chatId));
    }

    /** Removes a chat's shortcut, for a chat that was left, deleted or blocked. */
    static void remove(Context c, String chatId) {
        if (chatId == null) return;
        Context app = c.getApplicationContext();
        worker.execute(
                () -> {
                    List<String> ids = Collections.singletonList(chatId);
                    ShortcutManagerCompat.removeLongLivedShortcuts(app, ids);
                    synchronized (ChatShortcuts.class) {
                        published = "";
                    }
                });
    }

    private static ShortcutInfoCompat build(Context c, JSONObject chat, int rank) {
        String id = chat.optString("id");
        String title = MessageAlerts.title(c, chat);
        JSONObject other = chat.optBoolean("direct") ? MycelUi.otherMember(chat) : null;
        int px = Math.max(MycelUi.dp(c, 48), ShortcutManagerCompat.getIconMaxWidth(c));
        Bitmap face = other != null
                ? Avatars.circle(c, other.optString("id"), title, Avatars.photoOf(other), px)
                : Avatars.circle(c, id, title, null, px);
        Intent open = new Intent(c, ChatsActivity.class)
                .setAction(NativeEvents.OPEN_CHAT)
                .setData(new Uri.Builder().scheme("mycel-inbox").authority("chat").appendPath(id).build());
        Set<String> categories = new HashSet<>();
        categories.add(SHARE_TARGET);
        ShortcutInfoCompat.Builder b = new ShortcutInfoCompat.Builder(c, id)
                .setShortLabel(title)
                .setLongLabel(title)
                .setIcon(IconCompat.createWithBitmap(face))
                .setIntent(open)
                .setLongLived(true)
                .setLocusId(new LocusIdCompat(id))
                .setCategories(categories)
                .setRank(rank);
        if (other != null) {
            b.setPerson(new Person.Builder()
                    .setKey(other.optString("id"))
                    .setName(title)
                    .setIcon(IconCompat.createWithBitmap(face))
                    .build());
        }
        return b.build();
    }

    /** Chats you can send into: active, not a waiting request. */
    static boolean shareable(JSONObject chat) {
        return chat.optBoolean("active", true) && !chat.optBoolean("request");
    }

    static long sentAt(JSONObject chat) {
        JSONObject last = chat.optJSONObject("lastMessage");
        return last == null ? 0 : last.optLong("sentAt");
    }

    private static String photoBlob(JSONObject chat) {
        JSONObject other = chat.optBoolean("direct") ? MycelUi.otherMember(chat) : null;
        JSONObject photo = Avatars.photoOf(other);
        return photo == null ? "" : photo.optString("blob");
    }
}
