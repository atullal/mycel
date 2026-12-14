package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.content.Context;
import android.content.SharedPreferences;
import androidx.core.graphics.ColorUtils;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

import java.util.UUID;

@RunWith(AndroidJUnit4.class)
public final class ChatAppearanceTest {
    private final Context app = InstrumentationRegistry.getInstrumentation().getTargetContext();

    @Test
    public void localColorIsIsolatedByProfileAndStableThreadAndCanBeReset() throws Exception {
        String a = "appearance-a-" + UUID.randomUUID(), b = "appearance-b-" + UUID.randomUUID();
        SharedPreferences first = app.getSharedPreferences(a, Context.MODE_PRIVATE);
        SharedPreferences second = app.getSharedPreferences(b, Context.MODE_PRIVATE);
        JSONObject direct = new JSONObject().put("id", "old").put("threadKey", "stable");
        JSONObject linked = new JSONObject().put("id", "new").put("threadKey", "stable");
        JSONObject notes = new JSONObject().put("id", "notes").put("selfChat", true);
        try {
            ChatAppearance.save(first, direct, "pine");
            assertEquals("pine", ChatAppearance.read(first, linked));
            assertEquals("", ChatAppearance.read(second, direct));
            assertEquals("", ChatAppearance.read(first, notes));
            ChatAppearance.save(first, notes, "cranberry");
            ChatAppearance.save(first, linked, ChatAppearance.DEFAULT);
            assertEquals("", ChatAppearance.read(first, direct));
            assertEquals("cranberry", ChatAppearance.read(first, notes));
            assertEquals(1, first.getAll().size());
            String key = first.getAll().keySet().iterator().next();
            first.edit().putString(key, "future-color").apply();
            assertEquals("", ChatAppearance.read(first, notes));
            assertEquals("future-color", first.getString(key, ""));
            ChatAppearance.save(first, notes, ChatAppearance.DEFAULT);
            assertTrue(first.getAll().isEmpty());
        } finally {
            app.deleteSharedPreferences(a);
            app.deleteSharedPreferences(b);
        }
    }

    @Test
    public void palettesMatchTheDefaultAndKeepTextAndReceiptsLegible() {
        ChatAppearance fallback = new ChatAppearance(app, ChatAppearance.DEFAULT);
        assertEquals(fallback.middle, new ChatAppearance(app, "petrol").middle);
        assertEquals(fallback.middle, new ChatAppearance(app, "unknown").middle);
        for (String id : MycelChatColors.choices()) {
            ChatAppearance colors = new ChatAppearance(app, id);
            assertNotEquals(R.string.chat_color_default, ChatAppearance.label(id));
            for (int fill : new int[]{colors.top, colors.middle, colors.bottom}) {
                assertTrue(id, ColorUtils.calculateContrast(colors.ink, fill) >= 4.5);
                assertTrue(id, ColorUtils.calculateContrast(colors.meta, fill) >= 4.5);
                assertTrue(id, ColorUtils.calculateContrast(colors.delivered, fill) >= 3);
                assertTrue(id, ColorUtils.calculateContrast(colors.read, fill) >= 3);
            }
        }
    }
}
