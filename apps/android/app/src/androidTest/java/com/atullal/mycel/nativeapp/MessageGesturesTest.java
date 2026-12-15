package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.app.Application;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.os.Binder;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.concurrent.FutureTask;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Render the real timeline without starting a profile, opening files or contacting a peer. */
@RunWith(AndroidJUnit4.class)
public final class MessageGesturesTest {
    private final Instrumentation runner = InstrumentationRegistry.getInstrumentation();

    private static void set(ChatsActivity activity, String field, Object value) throws Exception {
        Field f = ChatsActivity.class.getDeclaredField(field);
        f.setAccessible(true);
        f.set(activity, value);
    }

    private LinearLayout timeline(JSONArray messages) throws Exception {
        Context app = runner.getTargetContext();
        Intent intent = new Intent(app, ChatsActivity.class);
        ActivityInfo info = app.getPackageManager().getActivityInfo(intent.getComponent(), 0);
        ChatsActivity activity = (ChatsActivity) runner.newActivity(ChatsActivity.class, app, new Binder(),
                (Application) app.getApplicationContext(), intent, info, "Test", null, null, null);
        LinearLayout timeline = MycelUi.column(activity);
        set(activity, "chatScroll", new ScrollView(activity));
        set(activity, "timeline", timeline);
        set(activity, "appearance", new ChatAppearance(activity, ""));
        set(activity, "chat", new JSONObject().put("direct", true));
        set(activity, "messages", messages);
        set(activity, "prefs", app.getSharedPreferences("gesture-fixture", 0));
        Method render = ChatsActivity.class.getDeclaredMethod("fillTimeline");
        render.setAccessible(true);
        render.invoke(activity);
        timeline.measure(View.MeasureSpec.makeMeasureSpec(MycelUi.dp(activity, 360), View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
        timeline.layout(0, 0, timeline.getMeasuredWidth(), timeline.getMeasuredHeight());
        return timeline;
    }

    private static boolean acceptsDown(View view, float x, float y) {
        MotionEvent event = MotionEvent.obtain(0, 0, MotionEvent.ACTION_DOWN, x, y, 0);
        try {
            return view.dispatchTouchEvent(event);
        } finally {
            event.setAction(MotionEvent.ACTION_CANCEL);
            view.dispatchTouchEvent(event);
            event.recycle();
        }
    }

    @Test
    public void onlyTheBubbleOwnsMessageGesturesOnEitherSide() throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            for (boolean mine : new boolean[]{true, false}) {
                JSONObject text = new JSONObject().put("id", "one").put("body", "Hi").put("isMine", mine);
                LinearLayout timeline = timeline(new JSONArray().put(text));
                ViewGroup row = (ViewGroup) timeline.getChildAt(timeline.getChildCount() - 1);
                View bubble = row.getChildAt(0);
                float y = bubble.getHeight() / 2f;
                float empty = bubble.getLeft() > 0 ? 1 : row.getWidth() - 1;
                assertTrue(empty < bubble.getLeft() || empty >= bubble.getRight());
                assertFalse("The empty gutter cannot own a press", acceptsDown(row, empty, y));
                assertTrue(acceptsDown(row, (bubble.getLeft() + bubble.getRight()) / 2f, y));
                assertTrue(bubble.isLongClickable());
            }
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }

    @Test
    public void quoteAndFileTilesHaveDistinctTapAndHoldActions() throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            JSONArray files = new JSONArray()
                    .put(new JSONObject().put("name", "local.txt").put("localPath", "local.txt"))
                    .put(new JSONObject().put("name", "pending.txt").put("blob", "example"));
            JSONObject reply = new JSONObject().put("id", "two").put("replyTo", "one").put("attachments", files);
            LinearLayout timeline = timeline(new JSONArray().put(reply));
            ViewGroup row = (ViewGroup) timeline.getChildAt(timeline.getChildCount() - 1);
            ViewGroup bubble = (ViewGroup) row.getChildAt(0);
            for (int i = 0; i < 3; i++) {
                View control = bubble.getChildAt(i);
                assertTrue(control.isClickable());
                assertTrue("Missing hold on " + control.getContentDescription(), control.isLongClickable());
            }
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }
}
