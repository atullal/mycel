package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.content.SharedPreferences;

import org.json.JSONObject;

import java.util.Arrays;

/** Stored in the active profile's local preferences. Chat appearance never enters a message. */
final class ChatAppearance {
    static final String DEFAULT = "";

    private static String key(JSONObject chat) {
        String thread = chat.optString("threadKey");
        if (thread.isEmpty()) thread = chat.optString("id");
        return thread.isEmpty() ? null : "appearance/color/" + thread;
    }

    private static boolean known(String choice) {
        return Arrays.asList(MycelChatColors.choices()).contains(choice);
    }

    static String read(SharedPreferences profile, JSONObject chat) {
        String key = key(chat);
        String saved = key == null ? DEFAULT : profile.getString(key, DEFAULT);
        // Leave a newer client's unrecognized choice untouched until the user picks a color.
        return known(saved) ? saved : DEFAULT;
    }

    static void save(SharedPreferences profile, JSONObject chat, String choice) {
        String key = key(chat);
        if (key == null) return;
        if (DEFAULT.equals(choice)) profile.edit().remove(key).apply();
        else if (known(choice)) profile.edit().putString(key, choice).apply();
    }

    static int label(String choice) {
        switch (choice) {
            case "petrol": return R.string.chat_color_petrol;
            case "cranberry": return R.string.chat_color_cranberry;
            case "pine": return R.string.chat_color_pine;
            case "periwinkle": return R.string.chat_color_periwinkle;
            default: return R.string.chat_color_default;
        }
    }

    final int top, middle, bottom, ink, meta, delivered, read, accent, accentInk, accentHover;

    ChatAppearance(Context context, String choice) {
        boolean dark = MycelUi.night(context);
        boolean contrast = MycelUi.increasedContrast(context);
        middle = MycelChatColors.color(choice, context.getColor(R.color.mycel_mine), "mine", dark);
        top = contrast ? middle : MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_top), "mine-top", dark);
        bottom = contrast ? middle : MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_bottom), "mine-bottom", dark);
        ink = MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_ink), "mine-ink", dark);
        meta = contrast ? ink : MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_meta), "mine-meta", dark);
        delivered = contrast ? MycelUi.color(context, R.color.mycel_mine_delivered)
                : MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_delivered), "mine-delivered", dark);
        read = MycelChatColors.color(choice, context.getColor(R.color.mycel_mine_read), "mine-read", dark);
        accent = MycelChatColors.color(choice, context.getColor(R.color.mycel_accent), "accent", dark);
        accentInk = MycelChatColors.color(choice, context.getColor(R.color.mycel_accent_ink), "accent-ink", dark);
        accentHover = MycelChatColors.color(choice, context.getColor(R.color.mycel_accent_hover), "accent-hover", dark);
    }
}
